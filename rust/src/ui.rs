use crate::{
    editor::{Editor, NewElement},
    graphics::{glyph, HEIGHT, WIDTH},
    layout::{
        valid_binding, Element, ElementKind, Layout, MAX_BINDING_BYTES, MAX_TEXT_BYTES,
        MAX_TEXT_SCALE,
    },
};
use sdl2::{
    pixels::Color,
    rect::Rect,
    render::{Canvas, Texture},
    video::Window,
};

pub const WINDOW_WIDTH: u32 = 1120;
pub const WINDOW_HEIGHT: u32 = 610;
pub const SCREEN_X: i32 = 20;
pub const SCREEN_Y: i32 = 82;

const BACKGROUND: Color = Color::RGB(235, 239, 243);
const PANEL: Color = Color::RGB(250, 251, 252);
const INK: Color = Color::RGB(29, 40, 54);
const MUTED: Color = Color::RGB(78, 94, 111);
const BORDER: Color = Color::RGB(193, 204, 215);
const WHITE: Color = Color::RGB(255, 255, 255);
const ACCENT: Color = Color::RGB(0, 98, 103);
const SELECTION: Color = Color::RGB(0, 127, 137);

pub fn screen_rect() -> Rect {
    Rect::new(SCREEN_X, SCREEN_Y, WIDTH as u32, HEIGHT as u32)
}

#[derive(Clone, Copy)]
pub enum Action {
    TogglePreview,
    Reload,
    Save,
    Export,
    Screenshot,
    Add(NewElement),
    Select(bool),
    Remove,
    Focus(Field),
    ToggleFill,
    Refresh(bool),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Field {
    X,
    Y,
    Width,
    Height,
    DeltaX,
    DeltaY,
    Radius,
    Scale,
    Text,
    Binding,
}

impl Field {
    fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Width => "WIDTH",
            Self::Height => "HEIGHT",
            Self::DeltaX => "DELTA X",
            Self::DeltaY => "DELTA Y",
            Self::Radius => "RADIUS",
            Self::Scale => "SCALE",
            Self::Text => "TEXT / FALLBACK",
            Self::Binding => "C DATA KEY",
        }
    }

    fn get(self, element: &Element) -> String {
        use ElementKind::*;
        match (self, &element.kind) {
            (Self::X, _) => element.x.to_string(),
            (Self::Y, _) => element.y.to_string(),
            (Self::Width, Rect { width, .. } | History { width, .. }) => width.to_string(),
            (Self::Height, Rect { height, .. } | History { height, .. }) => height.to_string(),
            (Self::DeltaX, Line { dx, .. }) => dx.to_string(),
            (Self::DeltaY, Line { dy, .. }) => dy.to_string(),
            (Self::Radius, Circle { radius }) => radius.to_string(),
            (Self::Scale, Text { scale, .. }) => scale.to_string(),
            (Self::Text, Text { text, .. }) => text.clone(),
            (Self::Binding, Text { binding, .. }) => binding.clone().unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn set(
        self,
        editor: &mut Editor,
        layout: &mut Layout,
        tick: u32,
        value: &str,
    ) -> Result<(), &'static str> {
        use ElementKind::*;
        let element = editor
            .selected_element_mut(layout)
            .ok_or("Select an element first")?;
        let (x, y) = (element.x, element.y);
        let width = WIDTH as i32;
        let height = HEIGHT as i32;
        let number = |min, max| {
            value
                .trim()
                .parse::<i32>()
                .ok()
                .filter(|value| (min..=max).contains(value))
                .ok_or("Value is outside the allowed range")
        };
        match (self, &mut element.kind) {
            (Self::X, _) => {
                let x = number(0, width - 1)?;
                editor.set_position(layout, x, y, tick);
                return Ok(());
            }
            (Self::Y, _) => {
                let y = number(0, height - 1)?;
                editor.set_position(layout, x, y, tick);
                return Ok(());
            }
            (Self::Width, Rect { width: field, .. } | History { width: field, .. }) => {
                *field = number(1, width)?
            }
            (Self::Height, Rect { height: field, .. } | History { height: field, .. }) => {
                *field = number(1, height)?
            }
            (Self::DeltaX, Line { dx, .. }) => *dx = number(1 - width, width - 1)?,
            (Self::DeltaY, Line { dy, .. }) => *dy = number(1 - height, height - 1)?,
            (Self::Radius, Circle { radius }) => *radius = number(0, (height - 1) / 2)?,
            (Self::Scale, Text { scale, .. }) => *scale = number(1, MAX_TEXT_SCALE)?,
            (Self::Text, Text { text, .. }) => {
                text.clear();
                text.push_str(value);
            }
            (Self::Binding, Text { binding, .. }) => {
                if !value.is_empty() && !valid_binding(value) {
                    return Err("Use a C identifier for the data key");
                }
                *binding = (!value.is_empty()).then(|| value.to_owned());
            }
            _ => return Err("Field is unavailable for this element"),
        }
        editor.constrain_selected(layout, tick);
        Ok(())
    }
}

struct Input {
    field: Field,
    value: String,
    replace: bool,
}

pub struct Ui {
    pub editor: Editor,
    pub preview: bool,
    pub status: String,
    input: Option<Input>,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            editor: Editor::default(),
            preview: false,
            status: "Drag an element or select one with Tab".to_owned(),
            input: None,
        }
    }
}

impl Ui {
    pub fn focus(&mut self, field: Field, layout: &Layout) {
        self.input = self.editor.selected_element(layout).map(|element| Input {
            field,
            value: field.get(element),
            replace: true,
        });
    }

    pub fn focused(&self) -> bool {
        self.input.is_some()
    }

    pub fn pending_input(&self, layout: &Layout) -> bool {
        self.input.as_ref().is_some_and(|input| {
            self.editor
                .selected_element(layout)
                .is_some_and(|element| input.value != input.field.get(element))
        })
    }

    pub fn cancel_input(&mut self) {
        self.input = None;
    }

    pub fn accept_input(&mut self, layout: &mut Layout, tick: u32) -> bool {
        let Some(input) = &self.input else {
            return true;
        };
        match input
            .field
            .set(&mut self.editor, layout, tick, &input.value)
        {
            Ok(()) => {
                self.input = None;
                self.status = "Element updated".to_owned();
                true
            }
            Err(error) => {
                self.status = error.to_owned();
                false
            }
        }
    }

    pub fn type_text(&mut self, text: &str) {
        let Some(input) = &mut self.input else {
            return;
        };
        let chars = text.chars().filter(|ch| match input.field {
            Field::Text => ch.is_ascii_graphic() || *ch == ' ',
            Field::Binding => ch.is_ascii_alphanumeric() || *ch == '_',
            _ => ch.is_ascii_digit() || *ch == '-',
        });
        let mut chars = chars.peekable();
        if chars.peek().is_none() {
            return;
        }
        if input.replace {
            input.value.clear();
            input.replace = false;
        }
        let limit = match input.field {
            Field::Text => MAX_TEXT_BYTES,
            Field::Binding => MAX_BINDING_BYTES,
            _ => 4,
        };
        input
            .value
            .extend(chars.take(limit.saturating_sub(input.value.len())));
    }

    pub fn backspace(&mut self) {
        if let Some(input) = &mut self.input {
            if input.replace {
                input.value.clear();
                input.replace = false;
            } else {
                input.value.pop();
            }
        }
    }

    pub fn select_input(&mut self, replace: bool) {
        if let Some(input) = &mut self.input {
            input.replace = replace;
        }
    }

    pub fn action_at(&self, layout: &Layout, x: i32, y: i32) -> Option<Action> {
        self.controls(layout)
            .into_iter()
            .find(|control| control.rect.contains_point((x, y)))
            .map(|control| control.action)
    }

    pub fn draw(
        &self,
        canvas: &mut Canvas<Window>,
        texture: &Texture<'_>,
        layout: &Layout,
        tick: u32,
        dirty: bool,
    ) -> Result<(), String> {
        canvas.set_draw_color(BACKGROUND);
        canvas.clear();

        fill(canvas, Rect::new(0, 0, WINDOW_WIDTH, 66), INK)?;
        label(canvas, 20, 17, "E-INK SCREEN EDITOR", 3, WHITE)?;
        label(
            canvas,
            22,
            48,
            "800 X 480 / ESP32",
            1,
            Color::RGB(178, 200, 218),
        )?;

        fill(
            canvas,
            Rect::new(SCREEN_X - 1, SCREEN_Y - 1, 802, 482),
            BORDER,
        )?;
        canvas.copy(texture, None, screen_rect())?;
        if !self.preview {
            if let Some(element) = self.editor.selected_element(layout) {
                let bounds = element.bounds(tick);
                let left = bounds.x.saturating_sub(2).clamp(0, WIDTH as i32 - 1);
                let top = bounds.y.saturating_sub(2).clamp(0, HEIGHT as i32 - 1);
                let right = (bounds.x + bounds.width + 2).clamp(left + 1, WIDTH as i32);
                let bottom = (bounds.y + bounds.height + 2).clamp(top + 1, HEIGHT as i32);
                canvas.set_draw_color(SELECTION);
                canvas.draw_rect(Rect::new(
                    SCREEN_X + left,
                    SCREEN_Y + top,
                    (right - left) as u32,
                    (bottom - top) as u32,
                ))?;
            }
        }

        let panel = Rect::new(836, SCREEN_Y - 1, 264, 482);
        fill(canvas, panel, PANEL)?;
        canvas.set_draw_color(BORDER);
        canvas.draw_rect(panel)?;
        if self.preview {
            label(canvas, 852, 100, "DISPLAY PREVIEW", 2, INK)?;
            label(canvas, 852, 151, "Refresh simulated readings", 1, MUTED)?;
            label(canvas, 852, 530, "E  BACK TO EDITOR", 1, MUTED)?;
        } else {
            label(canvas, 852, 100, "ADD ELEMENT", 2, INK)?;
            label(canvas, 852, 200, "SELECTED", 1, MUTED)?;
            if let Some(element) = self.editor.selected_element(layout) {
                label(canvas, 901, 223, element.kind.label(), 2, INK)?;
                let position = self.editor.selected.map_or(0, |index| index + 1);
                label(
                    canvas,
                    901,
                    242,
                    &format!("{position} / {}", layout.elements.len()),
                    1,
                    MUTED,
                )?;
            } else {
                label(canvas, 852, 224, "Click on the display", 1, MUTED)?;
            }
            let help = if self.focused() {
                "ENTER APPLY / ESC CANCEL"
            } else {
                "TAB SELECT / ARROWS MOVE"
            };
            label(canvas, 852, 530, help, 1, MUTED)?;
        }

        for control in self.controls(layout) {
            self.draw_control(canvas, control, layout)?;
        }

        let status = if dirty {
            format!("UNSAVED  |  {}", self.status)
        } else {
            self.status.clone()
        };
        label(canvas, 21, 583, &fit(&status, 118, false), 1, INK)?;
        Ok(())
    }

    fn controls(&self, layout: &Layout) -> Vec<Control> {
        use Action::*;
        let mut controls = vec![
            Control::button(
                539,
                17,
                106,
                TogglePreview,
                if self.preview { "EDIT" } else { "PREVIEW" },
            ),
            Control::button(655, 17, 99, Reload, "RELOAD"),
            Control::button(764, 17, 99, Save, "SAVE"),
            Control::button(873, 17, 116, Export, "EXPORT C"),
            Control::button(999, 17, 101, Screenshot, "BMP"),
        ];
        if self.preview {
            controls.extend([
                Control::button(852, 179, 232, Refresh(false), "R  FULL REFRESH"),
                Control::button(852, 221, 232, Refresh(true), "P  PARTIAL REFRESH"),
            ]);
            return controls;
        }
        controls.extend([
            Control::button(852, 124, 72, Add(NewElement::Text), "TEXT"),
            Control::button(932, 124, 72, Add(NewElement::Rect), "BOX"),
            Control::button(1012, 124, 72, Add(NewElement::Line), "LINE"),
            Control::button(852, 162, 72, Add(NewElement::Circle), "CIRCLE"),
            Control::button(932, 162, 72, Add(NewElement::History), "CHART"),
        ]);
        let Some(element) = self.editor.selected_element(layout) else {
            return controls;
        };
        controls.extend([
            Control::button(1012, 162, 72, Remove, "DELETE"),
            Control::button(852, 217, 37, Select(true), "<"),
            Control::button(1047, 217, 37, Select(false), ">"),
            Control::field(852, 267, 112, Field::X),
            Control::field(972, 267, 112, Field::Y),
        ]);
        match &element.kind {
            ElementKind::Text { .. } => controls.extend([
                Control::field(852, 315, 112, Field::Scale),
                Control::field(852, 363, 232, Field::Text),
                Control::field(852, 411, 232, Field::Binding),
            ]),
            ElementKind::Rect { .. } | ElementKind::History { .. } => controls.extend([
                Control::field(852, 315, 112, Field::Width),
                Control::field(972, 315, 112, Field::Height),
            ]),
            ElementKind::Line { .. } => controls.extend([
                Control::field(852, 315, 112, Field::DeltaX),
                Control::field(972, 315, 112, Field::DeltaY),
            ]),
            ElementKind::Circle { .. } => {
                controls.push(Control::field(852, 315, 112, Field::Radius));
            }
        }
        if let ElementKind::Rect { filled, .. } = &element.kind {
            let text = if *filled { "FILL ON" } else { "FILL OFF" };
            controls.push(Control::button(852, 365, 112, ToggleFill, text));
        }
        controls
    }

    fn draw_control(
        &self,
        canvas: &mut Canvas<Window>,
        control: Control,
        layout: &Layout,
    ) -> Result<(), String> {
        let rect = control.rect;
        if let Action::Focus(field) = control.action {
            let input = self.input.as_ref().filter(|input| input.field == field);
            let text = input.map_or_else(
                || {
                    self.editor
                        .selected_element(layout)
                        .map_or_else(String::new, |element| field.get(element))
                },
                |input| input.value.clone(),
            );
            let max_chars = (rect.width() as usize - 14) / 12;
            let display = text.replace('\n', " ");
            let text = fit(&display, max_chars, input.is_some());
            fill(
                canvas,
                rect,
                if input.is_some() {
                    Color::RGB(231, 246, 246)
                } else {
                    WHITE
                },
            )?;
            canvas.set_draw_color(if input.is_some() { SELECTION } else { BORDER });
            canvas.draw_rect(rect)?;
            label(canvas, rect.x() + 7, rect.y() + 5, control.text, 1, MUTED)?;
            if input.is_some_and(|input| input.replace) && !text.is_empty() {
                fill(
                    canvas,
                    Rect::new(rect.x() + 6, rect.y() + 17, text.len() as u32 * 12 + 1, 17),
                    ACCENT,
                )?;
                label(canvas, rect.x() + 7, rect.y() + 19, &text, 2, WHITE)?;
            } else {
                label(canvas, rect.x() + 7, rect.y() + 19, &text, 2, INK)?;
                if input.is_some() {
                    let caret_x = rect.x() + 7 + text.chars().count() as i32 * 12;
                    canvas.set_draw_color(ACCENT);
                    canvas.draw_line((caret_x, rect.y() + 18), (caret_x, rect.y() + 33))?;
                }
            }
            return Ok(());
        }

        let primary = matches!(control.action, Action::Export | Action::TogglePreview);
        let toolbar = rect.y() < 66;
        let (background, foreground, border) = if primary {
            (ACCENT, WHITE, ACCENT)
        } else if toolbar {
            (Color::RGB(45, 61, 79), WHITE, Color::RGB(73, 94, 113))
        } else {
            (WHITE, INK, BORDER)
        };
        fill(canvas, rect, background)?;
        canvas.set_draw_color(border);
        canvas.draw_rect(rect)?;
        let scale = if toolbar || rect.width() >= 99 || control.text.len() == 1 {
            2
        } else {
            1
        };
        let text_width = glyph_pixels(control.text.chars().count() as i32 * 6 - 1, scale);
        let x = rect.x() + (rect.width() as i32 - text_width) / 2;
        let y = rect.y() + (rect.height() as i32 - glyph_pixels(7, scale)) / 2;
        label(canvas, x, y, control.text, scale, foreground)
    }
}

struct Control {
    rect: Rect,
    action: Action,
    text: &'static str,
}

impl Control {
    fn button(x: i32, y: i32, width: u32, action: Action, text: &'static str) -> Self {
        let height = if y < 66 { 34 } else { 29 };
        Self {
            rect: Rect::new(x, y, width, height),
            action,
            text,
        }
    }

    fn field(x: i32, y: i32, width: u32, field: Field) -> Self {
        Self {
            rect: Rect::new(x, y, width, 39),
            action: Action::Focus(field),
            text: field.label(),
        }
    }
}

fn fit(text: &str, limit: usize, tail: bool) -> String {
    let count = text.chars().count();
    if count <= limit {
        return text.to_owned();
    }
    if tail {
        text.chars().skip(count - limit).collect()
    } else {
        let mut fitted: String = text.chars().take(limit.saturating_sub(3)).collect();
        fitted.push_str("...");
        fitted
    }
}

fn fill(canvas: &mut Canvas<Window>, rect: Rect, color: Color) -> Result<(), String> {
    canvas.set_draw_color(color);
    canvas.fill_rect(rect)
}

fn label(
    canvas: &mut Canvas<Window>,
    x: i32,
    y: i32,
    text: &str,
    scale: i32,
    color: Color,
) -> Result<(), String> {
    let mut dots = Vec::new();
    for (index, ch) in text.chars().enumerate() {
        let left = x + glyph_pixels(index as i32 * 6, scale);
        for (row, bits) in ui_glyph(ch).iter().enumerate() {
            let row = row as i32;
            let top = glyph_pixels(row, scale);
            let height = glyph_pixels(row + 1, scale) - top;
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    let offset = glyph_pixels(col, scale);
                    let width = glyph_pixels(col + 1, scale) - offset;
                    dots.push(Rect::new(
                        left + offset,
                        y + top,
                        width as u32,
                        height as u32,
                    ));
                }
            }
        }
    }
    if dots.is_empty() {
        return Ok(());
    }
    canvas.set_draw_color(color);
    canvas.fill_rects(&dots)
}

fn glyph_pixels(units: i32, scale: i32) -> i32 {
    if scale == 1 {
        (units * 3 + 1) / 2
    } else {
        units * scale
    }
}

fn ui_glyph(ch: char) -> [u8; 7] {
    const LOWERCASE: [[u8; 7]; 26] = [
        [0, 0, 14, 1, 15, 17, 15],
        [16, 16, 22, 25, 17, 17, 30],
        [0, 0, 14, 17, 16, 17, 14],
        [1, 1, 13, 19, 17, 17, 15],
        [0, 0, 14, 17, 31, 16, 14],
        [6, 8, 8, 30, 8, 8, 8],
        [0, 0, 15, 17, 15, 1, 14],
        [16, 16, 22, 25, 17, 17, 17],
        [4, 0, 12, 4, 4, 4, 14],
        [2, 0, 6, 2, 2, 18, 12],
        [16, 16, 18, 20, 24, 20, 18],
        [12, 4, 4, 4, 4, 4, 14],
        [0, 0, 26, 21, 21, 17, 17],
        [0, 0, 22, 25, 17, 17, 17],
        [0, 0, 14, 17, 17, 17, 14],
        [0, 0, 30, 17, 30, 16, 16],
        [0, 0, 15, 17, 15, 1, 1],
        [0, 0, 22, 25, 16, 16, 16],
        [0, 0, 15, 16, 14, 1, 30],
        [8, 8, 30, 8, 8, 9, 6],
        [0, 0, 17, 17, 17, 19, 13],
        [0, 0, 17, 17, 17, 10, 4],
        [0, 0, 17, 17, 21, 21, 10],
        [0, 0, 17, 10, 4, 10, 17],
        [0, 0, 17, 17, 15, 1, 14],
        [0, 0, 31, 2, 4, 8, 31],
    ];
    if ch.is_ascii_lowercase() {
        return LOWERCASE[(ch as u8 - b'a') as usize];
    }
    glyph(ch)
}
