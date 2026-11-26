use crate::graphics::{glyph, HEIGHT, WIDTH};
use crate::layout::{ElementKind, Layout};
use std::fmt::Write;

pub fn export_c(layout: &Layout) -> String {
    let mut output = String::from(
        "/* E-Ink screen exported by DisplayEmulator. Compatible with C99 and C++. */\n\
         #ifndef DISPLAY_LAYOUT_H\n\
         #define DISPLAY_LAYOUT_H\n\n\
         #include <math.h>\n\
         #include <stdbool.h>\n\
         #include <stddef.h>\n\
         #include <stdint.h>\n\
         #include <string.h>\n\n",
    );
    writeln!(output, "#define DISPLAY_LAYOUT_WIDTH {WIDTH}").unwrap();
    writeln!(output, "#define DISPLAY_LAYOUT_HEIGHT {HEIGHT}").unwrap();
    output.push_str(C_PREAMBLE);
    for ascii in b' '..=b'~' {
        let [a, b, c, d, e, f, g] = glyph(char::from(ascii));
        writeln!(
            output,
            "    {{{a:2}, {b:2}, {c:2}, {d:2}, {e:2}, {f:2}, {g:2}}}, /* 0x{ascii:02X} */"
        )
        .unwrap();
    }
    output.push_str(C_PRIMITIVES);
    output.push_str(C_RENDER_START);
    for element in &layout.elements {
        let (x, y) = (element.x, element.y);
        match &element.kind {
            ElementKind::Text {
                text,
                scale,
                binding,
            } => {
                let text = c_string(text);
                let value = match binding {
                    Some(binding) => {
                        format!(
                            "display_layout_resolve(options, {}, {text})",
                            c_string(binding)
                        )
                    }
                    None => text,
                };
                writeln!(
                    output,
                    "    display_layout_text(framebuffer, {x}, {y}, {value}, {scale});"
                )
                .unwrap();
            }
            ElementKind::Line { dx, dy } => {
                writeln!(
                    output,
                    "    display_layout_line(framebuffer, {x}, {y}, {}, {});",
                    x + dx,
                    y + dy
                )
                .unwrap();
            }
            ElementKind::Rect {
                width,
                height,
                filled,
            } => {
                writeln!(
                    output,
                    "    display_layout_rect(framebuffer, {x}, {y}, {width}, {height}, {filled});"
                )
                .unwrap();
            }
            ElementKind::Circle { radius } => {
                writeln!(
                    output,
                    "    display_layout_circle(framebuffer, {}, {}, {radius});",
                    x + radius,
                    y + radius
                )
                .unwrap();
            }
            ElementKind::History { width, height } => {
                writeln!(
                    output,
                    "    display_layout_history(framebuffer, {x}, {y}, {width}, {height}, options);"
                )
                .unwrap();
            }
        }
    }
    output.push_str("}\n\n#endif /* DISPLAY_LAYOUT_H */\n");
    output
}

fn c_string(value: &str) -> String {
    let mut output = String::from("\"");
    for byte in value.bytes() {
        match byte {
            b'"' => output.push_str("\\\""),
            b'\\' => output.push_str("\\\\"),
            b'?' => output.push_str("\\?"), // Prevent C99 trigraphs in literal text.
            b'\n' => output.push_str("\\n"),
            b' '..=b'~' => output.push(char::from(byte)),
            _ => write!(output, "\\{byte:03o}").unwrap(),
        }
    }
    output.push('"');
    output
}

const C_PREAMBLE: &str = r#"
#define DISPLAY_LAYOUT_STRIDE ((DISPLAY_LAYOUT_WIDTH + 7) / 8)
#define DISPLAY_LAYOUT_BUFFER_SIZE (DISPLAY_LAYOUT_STRIDE * DISPLAY_LAYOUT_HEIGHT)

/* Return a null-terminated string valid until the next resolver call, or NULL for the fallback. */
typedef const char *(*display_layout_resolve_text_fn)(void *context, const char *binding);

typedef struct {
    display_layout_resolve_text_fn resolve_text;
    void *context;
    /* Equally spaced plot samples, from 0 (bottom) to 1000 (top). */
    const uint16_t *history_samples;
    size_t history_sample_count; /* NULL samples or zero count uses demo data. */
    uint32_t demo_tick;
} display_layout_options_t;

static const uint8_t display_layout_font[][7] = {
"#;

const C_PRIMITIVES: &str = r#"};

static inline void display_layout_pixel(uint8_t *framebuffer, int x, int y)
{
    if (x >= 0 && x < DISPLAY_LAYOUT_WIDTH && y >= 0 && y < DISPLAY_LAYOUT_HEIGHT) {
        size_t byte = (size_t)y * DISPLAY_LAYOUT_STRIDE + (size_t)x / 8;
        uint8_t mask = (uint8_t)(0x80u >> (x % 8));
        framebuffer[byte] &= (uint8_t)~mask;
    }
}

static inline void display_layout_line(uint8_t *framebuffer, int x0, int y0, int x1, int y1)
{
    int dx = x0 < x1 ? x1 - x0 : x0 - x1;
    int dy = y0 < y1 ? y0 - y1 : y1 - y0;
    int sx = x0 < x1 ? 1 : -1;
    int sy = y0 < y1 ? 1 : -1;
    int error = dx + dy;

    for (;;) {
        display_layout_pixel(framebuffer, x0, y0);
        if (x0 == x1 && y0 == y1) {
            break;
        }

        int e2 = error * 2;
        if (e2 >= dy) {
            error += dy;
            x0 += sx;
        }
        if (e2 <= dx) {
            error += dx;
            y0 += sy;
        }
    }
}

static inline void display_layout_rect(uint8_t *framebuffer, int x, int y,
                                       int width, int height, bool filled)
{
    if (width <= 0 || height <= 0) {
        return;
    }

    int right = x + width - 1;
    int bottom = y + height - 1;
    if (filled) {
        for (int row = y; row <= bottom; ++row) {
            for (int column = x; column <= right; ++column) {
                display_layout_pixel(framebuffer, column, row);
            }
        }
    } else {
        display_layout_line(framebuffer, x, y, right, y);
        display_layout_line(framebuffer, x, bottom, right, bottom);
        display_layout_line(framebuffer, x, y, x, bottom);
        display_layout_line(framebuffer, right, y, right, bottom);
    }
}

static inline void display_layout_circle(uint8_t *framebuffer, int cx, int cy, int radius)
{
    int x = radius;
    int y = 0;
    int error = 1 - radius;

    while (x >= y) {
        display_layout_pixel(framebuffer, cx + x, cy + y);
        display_layout_pixel(framebuffer, cx + y, cy + x);
        display_layout_pixel(framebuffer, cx - y, cy + x);
        display_layout_pixel(framebuffer, cx - x, cy + y);
        display_layout_pixel(framebuffer, cx - x, cy - y);
        display_layout_pixel(framebuffer, cx - y, cy - x);
        display_layout_pixel(framebuffer, cx + y, cy - x);
        display_layout_pixel(framebuffer, cx + x, cy - y);

        ++y;
        if (error < 0) {
            error += 2 * y + 1;
        } else {
            --x;
            error += 2 * (y - x) + 1;
        }
    }
}

static inline void display_layout_text(uint8_t *framebuffer, int x, int y,
                                       const char *text, int scale)
{
    int origin_x = x;
    const unsigned char *next = (const unsigned char *)text;

    if (scale < 1) {
        return;
    }

    while (*next != '\0') {
        unsigned int ch = *next++;
        if (ch == '\n') {
            x = origin_x;
            y += 8 * scale;
            continue;
        }

        if (ch >= 0xC0) {
            /* Treat an unsupported UTF-8 character as one placeholder. */
            while ((*next & 0xC0u) == 0x80u) {
                ++next;
            }
        }
        if (ch >= 'a' && ch <= 'z') {
            ch -= 'a' - 'A';
        }
        if (ch < ' ' || ch > '~') {
            ch = '?';
        }

        const uint8_t *glyph = display_layout_font[ch - ' '];
        for (int row = 0; row < 7; ++row) {
            for (int col = 0; col < 5; ++col) {
                if ((glyph[row] & (0x10u >> col)) != 0) {
                    display_layout_rect(framebuffer, x + col * scale, y + row * scale, scale, scale, true);
                }
            }
        }
        x += 6 * scale;
    }
}

static inline const char *display_layout_resolve(const display_layout_options_t *options,
                                                  const char *binding, const char *fallback)
{
    if (options != NULL && options->resolve_text != NULL) {
        const char *resolved = options->resolve_text(options->context, binding);
        if (resolved != NULL) {
            return resolved;
        }
    }
    return fallback;
}

static inline int display_layout_sample_y(uint16_t sample, int plot_height)
{
    unsigned int value = sample > 1000 ? 1000 : sample;
    return (int)((1000 - value) * (unsigned int)plot_height / 1000);
}

static inline void display_layout_history(uint8_t *framebuffer, int x, int y,
                                          int width, int height, const display_layout_options_t *options)
{
    if (width <= 0 || height <= 0) {
        return;
    }

    int span = width - 1;
    int rise = height - 1;
    int axis = 105 * rise / 110;
    display_layout_line(framebuffer, x, y + axis, x + span, y + axis);
    display_layout_line(framebuffer, x, y, x, y + axis);
    for (int tick = 0; tick <= 6; ++tick) {
        int tx = x + tick * span / 6;
        display_layout_line(framebuffer, tx, y + 100 * rise / 110, tx, y + rise);
    }

    if (options != NULL && options->history_samples != NULL && options->history_sample_count != 0) {
        size_t count = options->history_sample_count;
        int last_x = x;
        int last_y = y + display_layout_sample_y(options->history_samples[0], axis);
        display_layout_pixel(framebuffer, last_x, last_y);
        for (size_t index = 1; index < count; ++index) {
            int px = x + (int)((uint64_t)index * (unsigned int)span / (count - 1));
            int py = y + display_layout_sample_y(options->history_samples[index], axis);
            display_layout_line(framebuffer, last_x, last_y, px, py);
            last_x = px;
            last_y = py;
        }
    } else {
        uint32_t tick = options == NULL ? 0 : options->demo_tick;
        int last_x = x;
        int last_y = y + 55 * rise / 110;
        for (int shift = 1; shift <= 710; ++shift) {
            double position = 40 + shift;
            int curve = 50 - (int)(28.0 * sin((position + (double)tick * 17.0) / 72.0)
                                   + 10.0 * cos(position / 29.0));
            int px = x + shift * span / 720;
            int py = y + curve * rise / 110;
            display_layout_line(framebuffer, last_x, last_y, px, py);
            last_x = px;
            last_y = py;
        }
    }
}

"#;

const C_RENDER_START: &str = r#"/*
 * Supply DISPLAY_LAYOUT_BUFFER_SIZE bytes. Rows run top to bottom, MSB first,
 * with 1 for white and 0 for black. Send the result using your panel driver.
 * Pass NULL for options to draw the fallback text and default demo graph.
 */
static inline void display_layout_render(uint8_t *framebuffer, const display_layout_options_t *options)
{
    memset(framebuffer, 0xFF, DISPLAY_LAYOUT_BUFFER_SIZE);
    (void)options;

"#;
