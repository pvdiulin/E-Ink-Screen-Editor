use crate::graphics::{Graphics, HEIGHT, WIDTH};
use std::{
    borrow::Cow,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

pub const MAX_ELEMENTS: usize = 256;
pub const MAX_TEXT_BYTES: usize = 160;
pub const MAX_BINDING_BYTES: usize = 48;
pub const MAX_TEXT_SCALE: i32 = 12;

const FORMAT_HEADER: &str = "eink-layout\t1";
const MAX_LAYOUT_BYTES: usize = 128 * 1024;
const HIT_TOLERANCE: i32 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub elements: Vec<Element>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    pub x: i32,
    pub y: i32,
    pub kind: ElementKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ElementKind {
    Text {
        text: String,
        scale: i32,
        binding: Option<String>,
    },
    Line {
        dx: i32,
        dy: i32,
    },
    Rect {
        width: i32,
        height: i32,
        filled: bool,
    },
    Circle {
        radius: i32,
    },
    History {
        width: i32,
        height: i32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Bounds {
    fn contains(self, x: i32, y: i32, padding: i32) -> bool {
        x >= self.x - padding
            && x < self.x + self.width + padding
            && y >= self.y - padding
            && y < self.y + self.height + padding
    }
}

impl Default for Layout {
    fn default() -> Self {
        let text = |x, y, text: &str, scale, binding: Option<&str>| Element {
            x,
            y,
            kind: ElementKind::Text {
                text: text.into(),
                scale,
                binding: binding.map(str::to_owned),
            },
        };
        let card = |x| Element {
            x,
            y: 110,
            kind: ElementKind::Rect {
                width: 360,
                height: 165,
                filled: false,
            },
        };
        Self {
            elements: vec![
                text(28, 24, "ESP32 E-INK DASHBOARD", 3, None),
                text(665, 30, "WIFI OK", 2, None),
                Element {
                    x: 25,
                    y: 85,
                    kind: ElementKind::Line { dx: 750, dy: 0 },
                },
                card(25),
                card(415),
                text(45, 130, "TEMPERATURE", 2, None),
                text(435, 130, "HUMIDITY", 2, None),
                text(45, 180, "23.8 C", 5, Some("temperature")),
                text(435, 180, "45 %", 5, Some("humidity")),
                text(30, 310, "24 HOUR HISTORY", 2, None),
                Element {
                    x: 40,
                    y: 335,
                    kind: ElementKind::History {
                        width: 721,
                        height: 111,
                    },
                },
                text(30, 455, "00:00", 1, None),
                text(710, 455, "24:00", 1, None),
            ],
        }
    }
}

impl Layout {
    pub fn draw(&self, graphics: &mut Graphics, tick: u32) {
        graphics.clear(false);
        for element in &self.elements {
            element.draw(graphics, tick);
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let source = self.encode()?;
        write_atomically(path, source.as_bytes())
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let mut source = String::new();
        File::open(path)?
            .take(MAX_LAYOUT_BYTES as u64 + 1)
            .read_to_string(&mut source)?;
        if source.len() > MAX_LAYOUT_BYTES {
            return Err(invalid("Layout file is too large"));
        }
        let mut lines = source.lines();
        if lines.next() != Some(FORMAT_HEADER) {
            return Err(invalid("Unsupported layout file format"));
        }
        let mut elements = Vec::new();
        for (index, line) in lines.enumerate() {
            if elements.len() == MAX_ELEMENTS {
                return Err(invalid("Too many elements in the layout"));
            }
            let element = Element::decode(line)
                .map_err(|error| invalid(format!("Line {}: {error}", index + 2)))?;
            elements.push(element);
        }
        Ok(Self { elements })
    }

    fn encode(&self) -> io::Result<String> {
        if self.elements.len() > MAX_ELEMENTS {
            return Err(invalid("Too many elements in the layout"));
        }
        let mut source = String::from(FORMAT_HEADER);
        source.push('\n');
        for element in &self.elements {
            element.validate()?;
            source.push_str(&element.encode());
            source.push('\n');
        }
        Ok(source)
    }
}

impl Element {
    fn draw(&self, graphics: &mut Graphics, tick: u32) {
        let (x, y) = (self.x, self.y);
        match &self.kind {
            ElementKind::Text { scale, .. } => {
                let text = self.display_text(tick);
                graphics.text(x, y, &text, *scale, true);
            }
            ElementKind::Line { dx, dy } => graphics.line(x, y, x + dx, y + dy, true),
            ElementKind::Rect {
                width,
                height,
                filled,
            } => graphics.rect(x, y, *width, *height, true, *filled),
            ElementKind::Circle { radius } => {
                graphics.circle(x + radius, y + radius, *radius, true)
            }
            ElementKind::History { width, height } => {
                draw_history(graphics, x, y, *width, *height, tick);
            }
        }
    }

    pub fn display_text(&self, tick: u32) -> Cow<'_, str> {
        match &self.kind {
            ElementKind::Text { text, binding, .. } => match binding.as_deref() {
                Some("temperature") => Cow::Owned(format!("{}.8 C", 23 + tick % 5)),
                Some("humidity") => Cow::Owned(format!("{} %", 45 + tick % 7)),
                _ => Cow::Borrowed(text),
            },
            _ => Cow::Borrowed(""),
        }
    }

    pub fn bounds(&self, tick: u32) -> Bounds {
        let (x, y) = (self.x, self.y);
        let (x, y, width, height) = match self.kind {
            ElementKind::Text { scale, .. } => {
                let text = self.display_text(tick);
                let mut longest = 1;
                let mut lines = 0;
                for line in text.split('\n') {
                    longest = longest.max(line.chars().count() as i32);
                    lines += 1;
                }
                (x, y, (longest * 6 - 1) * scale, (lines * 8 - 1) * scale)
            }
            ElementKind::Line { dx, dy } => {
                (x + dx.min(0), y + dy.min(0), dx.abs() + 1, dy.abs() + 1)
            }
            ElementKind::Rect { width, height, .. } | ElementKind::History { width, height } => {
                (x, y, width, height)
            }
            ElementKind::Circle { radius } => (x, y, 2 * radius + 1, 2 * radius + 1),
        };
        Bounds {
            x,
            y,
            width,
            height,
        }
    }

    pub fn hit_test(&self, x: i32, y: i32, tick: u32) -> bool {
        let bounds = self.bounds(tick);
        if !bounds.contains(x, y, HIT_TOLERANCE) {
            return false;
        }
        match self.kind {
            ElementKind::Rect { filled: false, .. } => {
                (x - bounds.x).abs() <= HIT_TOLERANCE
                    || (x - (bounds.x + bounds.width - 1)).abs() <= HIT_TOLERANCE
                    || (y - bounds.y).abs() <= HIT_TOLERANCE
                    || (y - (bounds.y + bounds.height - 1)).abs() <= HIT_TOLERANCE
            }
            ElementKind::Circle { radius } => {
                let dx = f64::from(x - self.x - radius);
                let dy = f64::from(y - self.y - radius);
                (dx.hypot(dy) - f64::from(radius)).abs() <= f64::from(HIT_TOLERANCE)
            }
            ElementKind::Line { dx, dy } => {
                let (vx, vy) = (f64::from(dx), f64::from(dy));
                let (px, py) = (f64::from(x - self.x), f64::from(y - self.y));
                let length_squared = vx * vx + vy * vy;
                let projection = if length_squared == 0.0 {
                    0.0
                } else {
                    ((px * vx + py * vy) / length_squared).clamp(0.0, 1.0)
                };
                (px - projection * vx).hypot(py - projection * vy) <= f64::from(HIT_TOLERANCE)
            }
            _ => true,
        }
    }

    fn validate(&self) -> io::Result<()> {
        if !(0..WIDTH as i32).contains(&self.x) || !(0..HEIGHT as i32).contains(&self.y) {
            return Err(invalid("Element origin is outside the screen"));
        }
        match &self.kind {
            ElementKind::Text {
                text,
                scale,
                binding,
            } => {
                if !valid_text(text) || !(1..=MAX_TEXT_SCALE).contains(scale) {
                    return Err(invalid("Invalid text or text scale"));
                }
                if let Some(binding) = binding {
                    if !valid_binding(binding) {
                        return Err(invalid("Invalid text binding"));
                    }
                }
            }
            ElementKind::Line { dx, dy } => {
                if !(-(WIDTH as i32 - 1)..WIDTH as i32).contains(dx)
                    || !(-(HEIGHT as i32 - 1)..HEIGHT as i32).contains(dy)
                {
                    return Err(invalid("Line dimensions are out of range"));
                }
            }
            ElementKind::Rect { width, height, .. } | ElementKind::History { width, height } => {
                if !(1..=WIDTH as i32).contains(width) || !(1..=HEIGHT as i32).contains(height) {
                    return Err(invalid("Element dimensions are out of range"));
                }
            }
            ElementKind::Circle { radius } => {
                if !(0..HEIGHT as i32 / 2).contains(radius) {
                    return Err(invalid("Circle radius is out of range"));
                }
            }
        }
        Ok(())
    }

    fn encode(&self) -> String {
        let (x, y) = (self.x, self.y);
        match &self.kind {
            ElementKind::Text {
                text,
                scale,
                binding,
            } => format!(
                "text\t{x}\t{y}\t{scale}\t{}\t{}",
                binding.as_deref().unwrap_or(""),
                text.replace('\\', "\\\\").replace('\n', "\\n")
            ),
            ElementKind::Line { dx, dy } => format!("line\t{x}\t{y}\t{dx}\t{dy}"),
            ElementKind::Rect {
                width,
                height,
                filled,
            } => format!("rect\t{x}\t{y}\t{width}\t{height}\t{}", i32::from(*filled)),
            ElementKind::Circle { radius } => format!("circle\t{x}\t{y}\t{radius}"),
            ElementKind::History { width, height } => {
                format!("history\t{x}\t{y}\t{width}\t{height}")
            }
        }
    }

    fn decode(line: &str) -> io::Result<Self> {
        let mut fields = line.split('\t');
        let record = fields.next().unwrap_or_default();
        let x = number(fields.next(), "x")?;
        let y = number(fields.next(), "y")?;
        let kind = match record {
            "text" => {
                let scale = number(fields.next(), "scale")?;
                let binding = match field(fields.next(), "binding")? {
                    "" => None,
                    value => Some(value.to_owned()),
                };
                let text = decode_text(field(fields.next(), "text")?)?;
                ElementKind::Text {
                    text,
                    scale,
                    binding,
                }
            }
            "line" => ElementKind::Line {
                dx: number(fields.next(), "dx")?,
                dy: number(fields.next(), "dy")?,
            },
            "rect" => ElementKind::Rect {
                width: number(fields.next(), "width")?,
                height: number(fields.next(), "height")?,
                filled: match field(fields.next(), "filled")? {
                    "0" => false,
                    "1" => true,
                    _ => return Err(invalid("Rectangle fill must be 0 or 1")),
                },
            },
            "circle" => ElementKind::Circle {
                radius: number(fields.next(), "radius")?,
            },
            "history" => ElementKind::History {
                width: number(fields.next(), "width")?,
                height: number(fields.next(), "height")?,
            },
            _ => return Err(invalid("Unknown element type")),
        };
        if fields.next().is_some() {
            return Err(invalid("Unexpected extra field"));
        }
        let element = Self { x, y, kind };
        element.validate()?;
        Ok(element)
    }
}

impl ElementKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Text { .. } => "Text",
            Self::Line { .. } => "Line",
            Self::Rect { .. } => "Box",
            Self::Circle { .. } => "Circle",
            Self::History { .. } => "History",
        }
    }
}

pub fn valid_text(text: &str) -> bool {
    text.len() <= MAX_TEXT_BYTES
        && text
            .bytes()
            .all(|byte| byte == b'\n' || byte.is_ascii_graphic() || byte == b' ')
}

pub fn valid_binding(binding: &str) -> bool {
    let mut bytes = binding.bytes();
    binding.len() <= MAX_BINDING_BYTES
        && bytes
            .next()
            .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn draw_history(graphics: &mut Graphics, x: i32, y: i32, width: i32, height: i32, tick: u32) {
    let scale_x = |offset| x + offset * (width - 1) / 720;
    let scale_y = |offset| y + offset * (height - 1) / 110;
    graphics.line(x, scale_y(105), scale_x(720), scale_y(105), true);
    graphics.line(x, y, x, scale_y(105), true);
    for offset in (0..=720).step_by(120) {
        let mark_x = scale_x(offset);
        graphics.line(mark_x, scale_y(100), mark_x, scale_y(110), true);
    }
    let mut last = (x, scale_y(55));
    for offset in 1..=710 {
        let demo_x = f64::from(40 + offset);
        let waveform =
            28.0 * ((demo_x + f64::from(tick) * 17.0) / 72.0).sin() + 10.0 * (demo_x / 29.0).cos();
        let point = (scale_x(offset), scale_y(50 - waveform as i32));
        graphics.line(last.0, last.1, point.0, point.1, true);
        last = point;
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn field<'a>(value: Option<&'a str>, name: &str) -> io::Result<&'a str> {
    value.ok_or_else(|| invalid(format!("Missing {name}")))
}

fn number(value: Option<&str>, name: &str) -> io::Result<i32> {
    field(value, name)?
        .parse()
        .map_err(|_| invalid(format!("Invalid {name}")))
}

fn decode_text(value: &str) -> io::Result<String> {
    let mut result = String::new();
    let mut chars = value.chars();
    while let Some(character) = chars.next() {
        if character == '\\' {
            match chars.next() {
                Some('n') => result.push('\n'),
                Some('\\') => result.push('\\'),
                _ => return Err(invalid("Invalid text escape")),
            }
        } else {
            result.push(character);
        }
    }
    Ok(result)
}

pub(crate) fn write_atomically(path: &Path, contents: &[u8]) -> io::Result<()> {
    static NEXT_FILE: AtomicU64 = AtomicU64::new(0);
    let mut temporary_name = path
        .file_name()
        .ok_or_else(|| invalid("Missing layout file name"))?
        .to_os_string();
    let id = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
    temporary_name.push(format!(".{}.{id}.tmp", std::process::id()));
    let temporary = path.with_file_name(temporary_name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let result = file.write_all(contents).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}
