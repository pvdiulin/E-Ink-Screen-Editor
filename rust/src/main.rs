mod c_export;
mod editor;
mod graphics;
mod layout;
mod ui;

use graphics::{Graphics, HEIGHT, WIDTH};
use layout::{write_atomically, ElementKind, Layout};
use sdl2::{
    event::{Event, WindowEvent},
    keyboard::{Keycode, Mod},
    messagebox::{
        show_message_box, ButtonData, ClickedButton, MessageBoxButtonFlag, MessageBoxFlag,
    },
    mouse::MouseButton,
    pixels::PixelFormatEnum,
    render::{Texture, UpdateTextureError},
    surface::Surface,
    video::Window,
    VideoSubsystem,
};
use std::{
    error::Error,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
};
use ui::{screen_rect, Action, Ui, SCREEN_X, SCREEN_Y, WINDOW_HEIGHT, WINDOW_WIDTH};

const LAYOUT_FILE: &str = "layout.eink";
const C_FILE: &str = "display_layout.h";
const SCREENSHOT_FILE: &str = "screenshot.bmp";

struct App {
    layout: Layout,
    saved: Layout,
    initial_read_failed: bool,
    ui: Ui,
    tick: u32,
    redraw: Option<bool>,
}

impl App {
    fn new() -> Self {
        let mut ui = Ui::default();
        let (layout, initial_read_failed) = match load_or_default() {
            Ok(layout) => (layout, false),
            Err(error) => {
                ui.status = format!("Could not open {LAYOUT_FILE} / {error}");
                (Layout::default(), true)
            }
        };
        Self {
            saved: layout.clone(),
            initial_read_failed,
            layout,
            ui,
            tick: 0,
            redraw: Some(false),
        }
    }

    fn dirty(&self) -> bool {
        self.layout != self.saved || self.ui.pending_input(&self.layout)
    }

    fn redraw(&mut self, partial: bool) {
        self.redraw = Some(partial && self.redraw.unwrap_or(true));
    }

    fn commit_input(&mut self) -> bool {
        if !self.ui.focused() {
            return true;
        }
        if self.ui.accept_input(&mut self.layout, self.tick) {
            self.redraw(false);
            true
        } else {
            false
        }
    }

    fn refresh(&mut self, partial: bool) {
        self.tick = self.tick.wrapping_add(1);
        self.redraw(partial);
        self.ui.status = if partial {
            "Partial refresh"
        } else {
            "Full refresh"
        }
        .to_owned();
    }

    fn report(&mut self, result: io::Result<()>, operation: &str, file: &str) -> bool {
        match result {
            Ok(()) => {
                self.ui.status = format!("{operation} {file}");
                println!("{}", self.ui.status);
                true
            }
            Err(error) => {
                self.ui.status = format!("Could not write {file} / {error}");
                eprintln!("{}", self.ui.status);
                false
            }
        }
    }

    fn confirm_discard(&self, window: &Window, message: &str) -> bool {
        !self.dirty() || confirm(window, "Unsaved layout", message, "Discard")
    }

    fn action(&mut self, action: Action, window: &Window) {
        if !self.commit_input() {
            return;
        }
        self.ui.editor.finish_drag();
        match action {
            Action::TogglePreview => {
                self.ui.preview = !self.ui.preview;
                self.ui.status = if self.ui.preview {
                    "Display preview / R and P refresh the demo values"
                } else {
                    "Drag an element or select one with Tab"
                }
                .to_owned();
            }
            Action::Reload => {
                if !self.confirm_discard(window, "Discard edits and reload layout.eink?") {
                    return;
                }
                match Layout::load(Path::new(LAYOUT_FILE)) {
                    Ok(layout) => {
                        self.layout = layout;
                        self.saved = self.layout.clone();
                        self.initial_read_failed = false;
                        self.ui.editor.clear_selection();
                        self.redraw(false);
                        self.ui.status = format!("Loaded {LAYOUT_FILE}");
                    }
                    Err(error) => {
                        self.ui.status = format!("Could not open {LAYOUT_FILE} / {error}")
                    }
                }
            }
            Action::Save => {
                if self.initial_read_failed
                    && !confirm(
                        window,
                        "Replace layout file",
                        "Replace the layout.eink that could not be opened?",
                        "Replace",
                    )
                {
                    return;
                }
                let saved = self.layout.save(Path::new(LAYOUT_FILE));
                if self.report(saved, "Saved", LAYOUT_FILE) {
                    self.saved = self.layout.clone();
                    self.initial_read_failed = false;
                }
            }
            Action::Export => {
                let path = Path::new(C_FILE);
                let source = c_export::export_c(&self.layout);
                let exported = match write_new_export(path, source.as_bytes()) {
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                        if confirm(
                            window,
                            "Replace C export",
                            "Replace the existing display_layout.h?",
                            "Replace",
                        ) {
                            write_atomically(path, source.as_bytes()).map(|()| true)
                        } else {
                            Ok(false)
                        }
                    }
                    result => result.map(|()| true),
                };
                match exported {
                    Ok(true) => {
                        self.report(Ok(()), "Exported", C_FILE);
                    }
                    Ok(false) => self.ui.status = "Export canceled".to_owned(),
                    Err(error) => {
                        self.report(Err(error), "Exported", C_FILE);
                    }
                }
            }
            Action::Screenshot => {
                let saved = save_screenshot(&self.layout, self.tick);
                self.report(saved, "Saved", SCREENSHOT_FILE);
            }
            Action::Add(kind) => {
                if self.ui.editor.add(&mut self.layout, kind, self.tick) {
                    self.redraw(false);
                    self.ui.status = "Element added".to_owned();
                } else {
                    self.ui.status = "The layout has reached its element limit".to_owned();
                }
            }
            Action::Select(backwards) => self.ui.editor.select_next(&self.layout, backwards),
            Action::Remove => {
                if self.ui.editor.delete(&mut self.layout) {
                    self.redraw(false);
                    self.ui.status = "Element removed".to_owned();
                }
            }
            Action::Focus(field) => self.ui.focus(field, &self.layout),
            Action::ToggleFill => {
                if let Some(element) = self.ui.editor.selected_element_mut(&mut self.layout) {
                    if let ElementKind::Rect { filled, .. } = &mut element.kind {
                        *filled = !*filled;
                        self.redraw(false);
                    }
                }
            }
            Action::Refresh(partial) => self.refresh(partial),
        }
    }

    fn mouse_down(&mut self, window: &Window, x: i32, y: i32) {
        if let Some(action) = self.ui.action_at(&self.layout, x, y) {
            self.action(action, window);
        } else if !self.ui.preview && self.commit_input() {
            if screen_rect().contains_point((x, y)) {
                self.ui
                    .editor
                    .select_at(&self.layout, x - SCREEN_X, y - SCREEN_Y, self.tick);
            } else {
                self.ui.editor.clear_selection();
            }
        }
    }

    fn mouse_move(&mut self, x: i32, y: i32, left: bool) {
        if !left {
            self.ui.editor.finish_drag();
        } else if !self.ui.preview
            && self
                .ui
                .editor
                .drag_to(&mut self.layout, x - SCREEN_X, y - SCREEN_Y, self.tick)
        {
            self.redraw(false);
        }
    }

    // Returns true when the window should close.
    fn key(
        &mut self,
        window: &Window,
        video: &VideoSubsystem,
        key: Keycode,
        mods: Mod,
        repeat: bool,
    ) -> bool {
        let ctrl = mods.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD);
        let shift = mods.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD);
        if self.ui.focused() {
            match key {
                Keycode::Escape => self.ui.cancel_input(),
                Keycode::Return | Keycode::KpEnter => {
                    self.commit_input();
                }
                Keycode::Backspace => self.ui.backspace(),
                Keycode::A if ctrl => self.ui.select_input(true),
                Keycode::End | Keycode::Right => self.ui.select_input(false),
                Keycode::V if ctrl => {
                    if let Ok(text) = video.clipboard().clipboard_text() {
                        self.ui.type_text(&text);
                    }
                }
                Keycode::S if ctrl && !repeat => self.action(Action::Save, window),
                _ => {}
            }
            return false;
        }

        if !self.ui.preview {
            let (dx, dy) = match key {
                Keycode::Left => (-1, 0),
                Keycode::Right => (1, 0),
                Keycode::Up => (0, -1),
                Keycode::Down => (0, 1),
                _ => (0, 0),
            };
            if dx != 0 || dy != 0 {
                let step = if shift { 10 } else { 1 };
                if self
                    .ui
                    .editor
                    .nudge(&mut self.layout, dx * step, dy * step, self.tick)
                {
                    self.redraw(false);
                }
                return false;
            }
        }
        if repeat {
            return false;
        }

        let action = match key {
            Keycode::Escape => {
                return self.confirm_discard(window, "Discard edits and exit the editor?")
            }
            Keycode::E if ctrl => Action::Export,
            Keycode::E => Action::TogglePreview,
            Keycode::S if ctrl => Action::Save,
            Keycode::S => Action::Screenshot,
            Keycode::O if ctrl => Action::Reload,
            Keycode::R => Action::Refresh(false),
            Keycode::P => Action::Refresh(true),
            Keycode::Tab if !self.ui.preview => Action::Select(shift),
            Keycode::Delete if !self.ui.preview => Action::Remove,
            _ => return false,
        };
        self.action(action, window);
        false
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    if let Some(command) = args.next() {
        if command != "--export-c" {
            return Err("Usage: eink-simulator [--export-c [output.h]]".into());
        }
        let output = args.next().unwrap_or_else(|| C_FILE.into());
        if args.next().is_some() {
            return Err("Usage: eink-simulator [--export-c [output.h]]".into());
        }
        let layout = load_or_default()?;
        write_new_export(Path::new(&output), c_export::export_c(&layout).as_bytes())?;
        println!("Exported {}", Path::new(&output).display());
        return Ok(());
    }

    let sdl = sdl2::init().map_err(io::Error::other)?;
    let video = sdl.video().map_err(io::Error::other)?;
    let mut window = video
        .window("E-Ink Screen Editor", WINDOW_WIDTH, WINDOW_HEIGHT)
        .position_centered()
        .resizable()
        .build()?;
    window.set_minimum_size(720, 392)?;
    let mut canvas = window.into_canvas().present_vsync().build()?;
    canvas
        .set_logical_size(WINDOW_WIDTH, WINDOW_HEIGHT)
        .map_err(io::Error::other)?;
    let creator = canvas.texture_creator();
    let mut texture =
        creator.create_texture_streaming(PixelFormatEnum::ARGB8888, WIDTH as u32, HEIGHT as u32)?;
    let mut graphics = Graphics::default();
    let mut visible = vec![0xffff_ffffu32; WIDTH * HEIGHT];
    let mut app = App::new();
    let mut events = sdl.event_pump().map_err(io::Error::other)?;
    let text_input = video.text_input();
    text_input.stop();

    'running: loop {
        if let Some(partial) = app.redraw.take() {
            app.layout.draw(&mut graphics, app.tick);
            update_texture(&graphics, &mut visible, partial, &mut texture)?;
        }

        app.ui
            .draw(&mut canvas, &texture, &app.layout, app.tick, app.dirty())
            .map_err(io::Error::other)?;
        canvas.present();

        let first_event = events.wait_event();
        for event in std::iter::once(first_event).chain(events.poll_iter()) {
            let was_focused = app.ui.focused();
            match event {
                Event::Quit { .. } => {
                    if app.confirm_discard(canvas.window(), "Discard edits and exit the editor?") {
                        break 'running;
                    }
                }
                Event::KeyDown {
                    keycode: Some(key),
                    keymod,
                    repeat,
                    ..
                } => {
                    if app.key(canvas.window(), &video, key, keymod, repeat) {
                        break 'running;
                    }
                }
                Event::TextInput { text, .. } => app.ui.type_text(&text),
                Event::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    ..
                } => {
                    app.mouse_down(canvas.window(), x, y);
                }
                Event::MouseMotion {
                    mousestate, x, y, ..
                } => app.mouse_move(x, y, mousestate.left()),
                Event::MouseButtonUp {
                    mouse_btn: MouseButton::Left,
                    ..
                }
                | Event::Window {
                    win_event: WindowEvent::FocusLost,
                    ..
                } => app.ui.editor.finish_drag(),
                Event::RenderDeviceReset { .. } | Event::RenderTargetsReset { .. } => {
                    app.redraw(false)
                }
                _ => {}
            }
            if was_focused != app.ui.focused() {
                if app.ui.focused() {
                    text_input.start();
                } else {
                    text_input.stop();
                }
            }
        }
    }
    Ok(())
}

fn write_new_export(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let result = file.write_all(contents).and_then(|()| file.sync_all());
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

fn load_or_default() -> io::Result<Layout> {
    match Layout::load(Path::new(LAYOUT_FILE)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Layout::default()),
        result => result,
    }
}

fn confirm(window: &Window, title: &str, message: &str, accept: &str) -> bool {
    let buttons = [
        ButtonData {
            flags: MessageBoxButtonFlag::ESCAPEKEY_DEFAULT
                | MessageBoxButtonFlag::RETURNKEY_DEFAULT,
            button_id: 0,
            text: "Cancel",
        },
        ButtonData {
            flags: MessageBoxButtonFlag::NOTHING,
            button_id: 1,
            text: accept,
        },
    ];
    match show_message_box(
        MessageBoxFlag::WARNING,
        &buttons,
        title,
        message,
        window,
        None,
    ) {
        Ok(ClickedButton::CustomButton(button)) => button.button_id == 1,
        _ => false,
    }
}

fn update_texture(
    graphics: &Graphics,
    visible: &mut [u32],
    partial: bool,
    texture: &mut Texture<'_>,
) -> Result<(), UpdateTextureError> {
    for (pixel, &gray) in visible.iter_mut().zip(graphics.buffer()) {
        let argb = 0xff00_0000 | u32::from(gray) * 0x01_01_01;
        if !partial || *pixel != argb {
            *pixel = argb;
        }
    }
    // SDL ARGB8888 takes the native byte representation of the pixels.
    let bytes = unsafe {
        std::slice::from_raw_parts(
            visible.as_ptr().cast::<u8>(),
            std::mem::size_of_val(visible),
        )
    };
    texture.update(None, bytes, WIDTH * std::mem::size_of::<u32>())
}

fn save_screenshot(layout: &Layout, tick: u32) -> io::Result<()> {
    let mut graphics = Graphics::default();
    layout.draw(&mut graphics, tick);
    let mut surface = Surface::new(WIDTH as u32, HEIGHT as u32, PixelFormatEnum::ARGB8888)
        .map_err(io::Error::other)?;
    let pitch = surface.pitch() as usize;
    surface.with_lock_mut(|pixels| {
        for (row, grayscale) in pixels
            .chunks_mut(pitch)
            .zip(graphics.buffer().chunks_exact(WIDTH))
        {
            for (pixel, &gray) in row.chunks_exact_mut(4).zip(grayscale) {
                pixel.copy_from_slice(&(0xff00_0000 | u32::from(gray) * 0x01_01_01).to_ne_bytes());
            }
        }
    });
    surface.save_bmp(SCREENSHOT_FILE).map_err(io::Error::other)
}
