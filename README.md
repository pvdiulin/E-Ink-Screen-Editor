# E-Ink Screen Editor (800 × 480)

Edit and preview a monochrome E-Ink screen in a native Rust/SDL2 app and export the layout as C for ESP32.

## Run on Windows

From the project directory, run the existing release build.

```powershell
.\target\release\eink-simulator.exe
```

To rebuild, use stable Rust for MSVC, Visual Studio Build Tools with C++ support, and CMake on PATH. SDL2 is built from source on the first build. For CMake 4, set the policy minimum for the bundled SDL2 dependency before running Cargo.

```powershell
$env:CMAKE_POLICY_VERSION_MINIMUM = '3.5'
cargo +stable-x86_64-pc-windows-msvc build --release --locked
```

Keep SDL2.dll next to the executable. On other platforms with a native compiler and CMake installed, run `cargo run --release`.

## Edit the screen

- Drag an element on the display. For outlines, grab the edge. Tab and Shift+Tab cycle through elements.
- Move a selected element by one pixel with the arrow keys or ten pixels with Shift+arrow. The inspector accepts exact positions and dimensions.
- Use Text, Box, Line, Circle, or Chart to add an element. Delete removes the selection. Click a field in the inspector and press Enter to apply or Esc to cancel.
- Save or Ctrl+S writes `layout.eink` in the working directory. The app loads it on startup. Reload or Ctrl+O opens that saved layout again.
- Preview or E hides the selection overlay. R updates the demo values with a full refresh, and P uses the partial refresh path. BMP or S saves just the 800 × 480 screen to `screenshot.bmp`.
- Export C or Ctrl+E writes `display_layout.h` in the working directory using the current on-screen layout. The editor asks before replacing an existing header.

Text uses the built-in 5 × 7 ASCII font. Set **C Data Key** on a text element to supply its value from firmware. The editor simulates the demo keys `temperature` and `humidity`. For custom keys it previews the text entered in **Text / Fallback**.

## Use the C code on ESP32

The generated header implements the drawing in C99. Update the drawing calls in `display_layout_render` when custom firmware needs additional drawing. Keep your sensor code in a separate C file so you can re-export the layout while preserving the firmware logic.

Include `display_layout.h` in the firmware. Render into a caller-owned buffer, then send it to the driver for your panel. The 48,000-byte buffer is row-major, 100 bytes per row, most significant bit first, with 1 for white and 0 for black. Adapt byte or bit order if your driver expects a different format.

```c
#include "display_layout.h"

static uint8_t frame[DISPLAY_LAYOUT_BUFFER_SIZE];

typedef struct {
    const char *temperature;
    const char *humidity;
} readings_t;

static const char *read_label(void *context, const char *key)
{
    const readings_t *readings = context;
    if (strcmp(key, "temperature") == 0) return readings->temperature;
    if (strcmp(key, "humidity") == 0) return readings->humidity;
    return NULL;
}

const uint8_t *render_screen(const char *temperature, const char *humidity,
                             const uint16_t *history, size_t count)
{
    readings_t readings = { temperature, humidity };
    const display_layout_options_t options = {
        .resolve_text = read_label,
        .context = &readings,
        .history_samples = history,
        .history_sample_count = count,
    };
    display_layout_render(frame, &options);
    return frame;
}
```

Pass evenly spaced history samples in the range 0–1000 with 0 at the bottom. A null text result uses the label's fallback. Omit history samples to draw the demo curve. Pass `NULL` as the options pointer to render with all fallbacks.

The executable can also export a saved layout from the working directory without opening a window. Give it an unused output filename.

```powershell
.\target\release\eink-simulator.exe --export-c my_display.h
```

## Project files

- `rust/src/graphics.rs` implements the framebuffer and drawing primitives.
- `rust/src/layout.rs` defines the editable elements, demo layout, and layout file format.
- `rust/src/editor.rs` handles element selection and positioning.
- `rust/src/ui.rs` and `rust/src/main.rs` implement the SDL2 interface.
- `rust/src/c_export.rs` generates the C renderer.

