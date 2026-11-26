# Repository Guidelines

## Project Structure and Module Organization

This Rust 2021 project is an 800×480 monochrome E-Ink editor and simulator with C99 export for ESP32. `Cargo.toml` and `Cargo.lock` live at the root. The binary entry point is `rust/src/main.rs`.

- `rust/src/ui.rs` renders the SDL2 editor. `main.rs` handles events, file actions, and the export CLI.
- `rust/src/layout.rs` owns the element model, demo layout, and `layout.eink` format. `editor.rs` handles selection and movement.
- `rust/src/graphics.rs` contains the framebuffer, drawing primitives, and built-in bitmap font. `c_export.rs` generates `display_layout.h`.
- Unit tests live beside the code in `rust/src/`. Build outputs go in `target/`. Git ignores `target/` and `screenshot.bmp`.

## Build, Test, and Development Commands

Run from the repository root. Windows builds use the stable MSVC Rust toolchain, Visual Studio C++ Build Tools, and CMake on PATH. Set the policy minimum when using CMake 4 with bundled SDL2.

```powershell
$env:CMAKE_POLICY_VERSION_MINIMUM = '3.5'
cargo +stable-x86_64-pc-windows-msvc build --release --locked
cargo +stable-x86_64-pc-windows-msvc test --release --locked
.\target\release\eink-simulator.exe
cargo +stable-x86_64-pc-windows-msvc fmt --check
```

These commands build the release, run unit tests, open the editor, and check formatting. Keep `SDL2.dll` beside the Windows executable. On other platforms, use `cargo run --release` with CMake and a native compiler.

## Coding Style and Naming

Use `rustfmt` with four-space indentation, `snake_case` for functions and modules, `PascalCase` for types, and `SCREAMING_SNAKE_CASE` for constants. Keep SDL2 concerns out of the layout and editor logic. Preserve saved layout compatibility and keep Rust preview and C export in sync.

## Testing Guidelines

Use Rust's built-in `#[test]` in a module gated by `#[cfg(test)]`. Name tests after the behavior they verify, such as `movement_clamps_both_ends_of_a_line`. There is no configured coverage threshold. For editor changes, check dragging, saving, reloading, and exporting. For renderer changes, compile the generated C and compare its output with the Rust preview using the same layout and data. Use a disposable working directory for smoke checks that write files.

## Commits and Pull Requests

The repository has no commits yet. Use short, imperative subjects such as “Clamp dragged elements to the display.” In pull requests, summarize the change, list verification steps, link related issues when applicable, and include a screenshot for visible UI changes.

