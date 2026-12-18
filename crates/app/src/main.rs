//! DeluxePaint, re-created from Dan Silva's 1986 Amiga source, in a modern
//! window: a menu bar, a tool panel, a status bar and a picture of any size
//! in up to 32 colors.
//!
//! Usage: DeluxePaint [WIDTHxHEIGHT] [depth] [picture]

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod dp;
mod draw;
mod files;
mod history;
mod formats;
mod library;
mod anim;
mod camera;
mod clipboard;
mod confirm;
mod forms;
mod icons;
mod input;
mod menus;
mod mixer;
mod movereq;
mod modes;
mod pan;
mod popup;
mod panel;
mod prefs;
mod fonts;
mod fontreq;
mod print;
#[cfg(target_os = "macos")]
mod macos;
mod icon;
mod render;
mod newreq;
mod rgbmode;
mod requesters;
mod screen;
mod snapshot;
mod strip;
mod text;
mod tips;

use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use dpaint_engine::art;
use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as WKey, KeyLocation, ModifiersState, NamedKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::window::{CursorIcon, CustomCursor, CustomCursorSource, Window, WindowId};

use crate::dp::{Dp, Format, Key, Why};
use crate::render::Pointer;
use crate::screen::Screen;

/// Color cycling and the airbrush run at the Amiga's 60 Hz.
const TICK: Duration = Duration::from_micros(16_667);

/// The default picture size.
const DEFAULT_SIZE: (i32, i32) = (800, 600);

struct Graphics {
    window: Rc<Window>,
    surface: Surface<Rc<Window>, Rc<Window>>,
    fill_cursor: Option<CustomCursor>,
    pointer: Option<Pointer>,
}

struct App {
    dp: Dp,
    screen: Screen,
    graphics: Option<Graphics>,
    /// Physical pixels to a logical one.
    scale: u32,
    buttons: u8,
    next_tick: Instant,
    start_file: Option<PathBuf>,
    title: String,
}

/// The fill cursor, a paint can, from DeluxePaint's sprite: black outline,
/// white inside.
fn fill_cursor_source(scale: u32) -> Option<CustomCursorSource> {
    let words = &art::FILL_CURS[2..];
    let s = scale.max(1) as usize;
    let rows: Vec<&[u16]> = words
        .chunks(2)
        .take_while(|p| p.len() == 2 && !(p[0] == 0xffff && p[1] == 0xffff))
        .collect();
    let (w, h) = (16 * s, rows.len() * s);
    let mut rgba = vec![0u8; w * h * 4];
    for (y, pair) in rows.iter().enumerate() {
        for x in 0..16 {
            let bit = 0x8000 >> x;
            let v = u8::from(pair[0] & bit != 0) | (u8::from(pair[1] & bit != 0) << 1);
            if v == 0 {
                continue;
            }
            let c = if v == 3 {
                [255, 255, 255, 255]
            } else {
                [0, 0, 0, 255]
            };
            for dy in 0..s {
                for dx in 0..s {
                    let i = ((y * s + dy) * w + x * s + dx) * 4;
                    rgba[i..i + 4].copy_from_slice(&c);
                }
            }
        }
    }
    CustomCursor::from_rgba(rgba, w as u16, h as u16, (6 * s) as u16, (h - 1) as u16).ok()
}

impl App {
    fn new(dp: Dp, start_file: Option<PathBuf>) -> Self {
        let screen = Screen::new(dp.sw(), dp.sh());
        Self {
            dp,
            screen,
            graphics: None,
            scale: 1,
            buttons: 0,
            next_tick: Instant::now(),
            start_file,
            title: String::new(),
        }
    }

    fn fit(&mut self, size: PhysicalSize<u32>) {
        let s = self.scale.max(1);
        self.dp
            .set_screen_size((size.width / s) as i32, (size.height / s) as i32);
    }

    fn to_screen(&self, x: f64, y: f64) -> (i32, i32) {
        let s = self.scale as f64;
        ((x / s).floor() as i32, (y / s).floor() as i32)
    }

    fn redraw(&mut self) {
        render::compose(&self.dp, &mut self.screen);
        let Some(g) = &mut self.graphics else { return };
        let size = g.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        if g.surface.resize(w, h).is_err() {
            return;
        }
        let Ok(mut buf) = g.surface.buffer_mut() else {
            return;
        };
        buf.fill(0x4a4a4e);
        let cols = self.dp.display_colors();
        self.screen.present(
            &cols,
            &mut buf,
            size.width as usize,
            size.height as usize,
            self.scale,
        );
        let _ = buf.present();
    }

    /// Shows the pointer the current mode wants, and the picture's name in
    /// the title bar.
    fn update_window(&mut self) {
        let want = render::pointer(&self.dp);
        let title = format!("{} — DeluxePaint", self.dp.doc_name());
        let Some(g) = &mut self.graphics else { return };
        if title != self.title {
            g.window.set_title(&title);
            self.title = title;
        }
        if g.pointer == Some(want) {
            return;
        }
        g.pointer = Some(want);
        g.window.set_cursor_visible(want != Pointer::Hidden);
        match want {
            Pointer::Fill if g.fill_cursor.is_some() => {
                g.window.set_cursor(g.fill_cursor.clone().unwrap());
            }
            Pointer::Arrow | Pointer::Hidden => g.window.set_cursor(CursorIcon::Default),
            Pointer::Cross | Pointer::Fill => g.window.set_cursor(CursorIcon::Crosshair),
            Pointer::Wait => g.window.set_cursor(CursorIcon::Wait),
            Pointer::Move => g.window.set_cursor(CursorIcon::Move),
            Pointer::Grab => g.window.set_cursor(CursorIcon::Grab),
            Pointer::Grabbing => g.window.set_cursor(CursorIcon::Grabbing),
        }
    }

    fn handle_requests(&mut self, event_loop: &ActiveEventLoop) {
        while !self.dp.requests.is_empty() {
            let r = self.dp.requests.remove(0);
            self.buttons = 0;
            self.dp.capture = None;
            if files::handle(&mut self.dp, r) {
                let win = self.graphics.as_ref().map(|g| {
                    let s = g.window.inner_size().to_logical::<f64>(g.window.scale_factor());
                    ((s.width, s.height), g.window.is_maximized())
                });
                self.dp.save_prefs(win);
                event_loop.exit();
                return;
            }
        }
    }

    fn request_redraw(&mut self) {
        self.update_window();
        if let Some(g) = &self.graphics {
            g.window.request_redraw();
        }
    }
}

/// A numeric-keypad key, whether Num Lock is on or not (Perspective's
/// keys).
fn pad_key(key: &WKey) -> Option<Key> {
    let c = match key {
        WKey::Character(s) => s.chars().next()?,
        WKey::Named(n) => match n {
            NamedKey::Enter => '\n',
            NamedKey::Home => '7',
            NamedKey::ArrowUp => '8',
            NamedKey::PageUp => '9',
            NamedKey::ArrowLeft => '4',
            NamedKey::Clear => '5',
            NamedKey::ArrowRight => '6',
            NamedKey::End => '1',
            NamedKey::ArrowDown => '2',
            NamedKey::PageDown => '3',
            NamedKey::Insert => '0',
            NamedKey::Delete => '.',
            _ => return None,
        },
        _ => return None,
    };
    Some(Key::Pad(c))
}

fn map_key(key: &WKey) -> Option<Key> {
    Some(match key {
        WKey::Character(s) => Key::Char(s.chars().next()?),
        WKey::Named(n) => match n {
            NamedKey::F1 => Key::F(1),
            NamedKey::F2 => Key::F(2),
            NamedKey::F3 => Key::F(3),
            NamedKey::F4 => Key::F(4),
            NamedKey::F5 => Key::F(5),
            NamedKey::F6 => Key::F(6),
            NamedKey::F7 => Key::F(7),
            NamedKey::F8 => Key::F(8),
            NamedKey::F9 => Key::F(9),
            NamedKey::F10 => Key::F(10),
            // The Amiga's Help key; F11 stands in for it.
            NamedKey::Help | NamedKey::F11 => Key::Help,
            NamedKey::Tab => Key::Tab,
            NamedKey::Escape => Key::Esc,
            NamedKey::Enter => Key::Return,
            NamedKey::Backspace => Key::Backspace,
            NamedKey::Delete => Key::Delete,
            NamedKey::ArrowLeft => Key::Left,
            NamedKey::ArrowRight => Key::Right,
            NamedKey::ArrowUp => Key::Up,
            NamedKey::ArrowDown => Key::Down,
            NamedKey::Space => Key::Char(' '),
            _ => return None,
        },
        _ => return None,
    })
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.graphics.is_some() {
            return;
        }
        // Room for the picture and the chrome, within most of the monitor.
        let mon = event_loop
            .primary_monitor()
            .or_else(|| event_loop.available_monitors().next());
        let (avail, sf) = mon.map_or((PhysicalSize::new(1600, 1000), 1.0), |m| {
            (m.size(), m.scale_factor())
        });
        let avail = avail.to_logical::<f64>(sf);
        let want_w = (self.dp.canvas.w + panel::WIDTH + 40) as f64;
        let want_h = (self.dp.canvas.h + dp::MBAR_H + dp::STATUS_H + 40) as f64;
        // The size it had last time, if it fits.
        let (want_w, want_h, maximized) = match self.dp.prefs.as_ref() {
            Some(p) if p.window.is_some() => {
                let (w, h) = p.window.unwrap();
                (w, h, p.maximized)
            }
            Some(p) => (want_w, want_h, p.maximized),
            None => (want_w, want_h, false),
        };
        let attrs = Window::default_attributes()
            .with_title("DeluxePaint")
            .with_window_icon(winit::window::Icon::from_rgba(icon::rgba(64), 64, 64).ok())
            .with_maximized(maximized)
            .with_inner_size(LogicalSize::new(
                want_w.clamp(640.0, avail.width * 0.95),
                want_h.clamp(560.0, avail.height * 0.95),
            ))
            .with_min_inner_size(LogicalSize::new(480.0, 520.0));
        let window = Rc::new(
            event_loop
                .create_window(attrs)
                .expect("creating the window"),
        );
        self.scale = (window.scale_factor().round() as u32).max(1);
        let context = Context::new(window.clone()).expect("creating the graphics context");
        let surface = Surface::new(&context, window.clone()).expect("creating the surface");
        let fill_cursor =
            fill_cursor_source(self.scale).map(|s| event_loop.create_custom_cursor(s));
        // The window may open on a monitor other than the primary one:
        // keep it within the monitor it is actually on.
        if let Some(m) = window.current_monitor() {
            let wsf = m.scale_factor();
            let max = m.size().to_logical::<f64>(wsf);
            let cur = window.inner_size().to_logical::<f64>(wsf);
            let (w, h) = (
                cur.width.min(max.width * 0.9),
                cur.height.min(max.height * 0.9),
            );
            if w < cur.width || h < cur.height {
                let _ = window.request_inner_size(LogicalSize::new(w, h));
            }
        }
        self.fit(window.inner_size());
        self.graphics = Some(Graphics {
            window,
            surface,
            fill_cursor,
            pointer: None,
        });
        if let Some(p) = self.start_file.take() {
            self.dp.open_path(&p);
        }
        self.request_redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                // Closing the window is quitting: ask about unsaved changes.
                self.dp.guarded(crate::confirm::After::Quit);
                self.handle_requests(event_loop);
                self.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                // Moved to a monitor with another scale: re-lay out at the
                // new scale and rebuild the cursor at its size.
                self.scale = (scale_factor.round() as u32).max(1);
                let scale = self.scale;
                if let Some(g) = &mut self.graphics {
                    g.fill_cursor =
                        fill_cursor_source(scale).map(|s| event_loop.create_custom_cursor(s));
                    g.pointer = None;
                    let size = g.window.inner_size();
                    self.fit(size);
                }
                self.request_redraw();
            }
            WindowEvent::Resized(size) => {
                self.fit(size);
                self.request_redraw();
            }
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::ModifiersChanged(m) => {
                let s = m.state();
                self.dp.shift = s.contains(ModifiersState::SHIFT);
                self.dp.ctrl =
                    s.contains(ModifiersState::CONTROL) || s.contains(ModifiersState::SUPER);
                self.dp.alt = s.contains(ModifiersState::ALT);
                // The magnifier zoom button's icon follows Shift.
                self.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = self.to_screen(position.x, position.y);
                let but = if self.buttons & 1 != 0 {
                    1
                } else if self.buttons & 2 != 0 {
                    2
                } else if self.buttons & 4 != 0 {
                    4
                } else {
                    0
                };
                input::mouse(&mut self.dp, Why::Moved, but, x, y);
                self.request_redraw();
            }
            WindowEvent::CursorLeft { .. } => {
                if self.dp.inside && self.dp.capture.is_none() {
                    self.dp.leave_w();
                }
                self.dp.menu.hover = None;
                self.request_redraw();
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let but = match button {
                    MouseButton::Left => 1,
                    MouseButton::Right => 2,
                    MouseButton::Middle => 4,
                    _ => return,
                };
                let (x, y) = self.dp.pointer;
                if state == ElementState::Pressed {
                    self.buttons |= but;
                    input::mouse(&mut self.dp, Why::Down, but, x, y);
                } else {
                    self.buttons &= !but;
                    input::mouse(&mut self.dp, Why::Up, but, x, y);
                }
                self.handle_requests(event_loop);
                self.request_redraw();
            }
            WindowEvent::PinchGesture { delta, .. } => {
                // A trackpad pinch zooms the view around the pointer.
                self.dp.pinch += delta;
                while self.dp.pinch.abs() >= 0.12 {
                    let d = self.dp.pinch.signum();
                    self.dp.pinch -= d * 0.12;
                    let at = self.dp.pointer;
                    match self.dp.pane_at(at.0, at.1) {
                        Some(crate::dp::Pane::Mag) => self.dp.mag_zoom_at(d as i32, at),
                        Some(_) => self.dp.zoom_step(d as i32, Some(at)),
                        None => self.dp.zoom_step(d as i32, None),
                    }
                }
                self.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x * 40.0, y * 40.0),
                    MouseScrollDelta::PixelDelta(p) => (
                        p.x as f32 / self.scale as f32,
                        p.y as f32 / self.scale as f32,
                    ),
                };
                if self.dp.ctrl {
                    // Ctrl+wheel: zoom the view around the pointer.
                    self.dp.wheel_zoom += dy;
                    while self.dp.wheel_zoom.abs() >= 40.0 {
                        let d = self.dp.wheel_zoom.signum();
                        self.dp.wheel_zoom -= d * 40.0;
                        let at = self.dp.pointer;
                        match self.dp.pane_at(at.0, at.1) {
                            Some(crate::dp::Pane::Mag) => self.dp.mag_zoom_at(d as i32, at),
                            Some(_) => self.dp.zoom_step(d as i32, Some(at)),
                            None => self.dp.zoom_step(d as i32, None),
                        }
                    }
                    let (x, y) = self.dp.pointer;
                    input::mouse(&mut self.dp, Why::Moved, 0, x, y);
                    self.request_redraw();
                    return;
                }
                let (dx, dy) = if self.dp.shift { (dy, dx) } else { (dx, dy) };
                self.dp.mw_scroll(dx.round() as i32, dy.round() as i32);
                let (x, y) = self.dp.pointer;
                input::mouse(&mut self.dp, Why::Moved, 0, x, y);
                self.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let space = event.logical_key == WKey::Named(NamedKey::Space);
                if event.state != ElementState::Pressed {
                    if space {
                        self.dp.space_released();
                        self.request_redraw();
                    }
                    return;
                }
                if space && event.repeat {
                    return;
                }
                // With Ctrl, the key as if no modifier were held.
                let key = if self.dp.ctrl {
                    event.key_without_modifiers()
                } else {
                    event.logical_key.clone()
                };
                let k = if event.location == KeyLocation::Numpad {
                    pad_key(&event.key_without_modifiers())
                } else {
                    map_key(&key)
                };
                if let Some(k) = k {
                    self.dp.key(k);
                    self.handle_requests(event_loop);
                    self.request_redraw();
                }
            }
            WindowEvent::Focused(false) => {
                // Buttons released elsewhere won't be reported.
                if self.buttons != 0 {
                    let (x, y) = self.dp.pointer;
                    let but = if self.buttons & 1 != 0 {
                        1
                    } else if self.buttons & 2 != 0 {
                        2
                    } else {
                        4
                    };
                    self.buttons = 0;
                    input::mouse(&mut self.dp, Why::Up, but, x, y);
                }
                // A Space released elsewhere won't be either.
                self.dp.space_released();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(target_os = "macos")]
        for p in macos::take_opened_files() {
            self.dp.open_from_system(&p);
            self.handle_requests(event_loop);
            self.request_redraw();
        }
        let now = Instant::now();
        if now >= self.next_tick {
            self.dp.tick();
            self.next_tick = now + TICK;
            if self.dp.cycling
                || self.dp.down
                || self.dp.text.active
                || self.dp.playing()
                || self.dp.move_showing()
                || self.dp.font_req_waiting()
                || self.dp.tip_waiting()
            {
                self.request_redraw();
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_tick));
    }
}

/// Parses "WIDTHxHEIGHT".
fn parse_size(s: &str) -> Option<(i32, i32)> {
    let (w, h) = s.split_once(['x', 'X', '×'])?;
    let (w, h) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    ((1..=8192).contains(&w) && (1..=8192).contains(&h)).then_some((w, h))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--snapshot") {
        let out = args
            .get(i + 1)
            .cloned()
            .unwrap_or_else(|| "snapshot.png".into());
        let script = args.get(i + 2).cloned().unwrap_or_default();
        let size = args
            .get(i + 3)
            .and_then(|s| parse_size(s))
            .unwrap_or((1024, 720));
        snapshot::run(&out, &script, size);
        return;
    }
    let mut size = DEFAULT_SIZE;
    let mut depth = 5;
    let mut file = None;
    for arg in args.iter().skip(1) {
        if let Some(s) = parse_size(arg) {
            size = s;
        } else if arg.len() == 1 && arg.chars().all(|c| c.is_ascii_digit()) {
            depth = arg.parse().unwrap_or(5);
        } else {
            file = Some(PathBuf::from(arg));
        }
    }
    let mut dp = Dp::new(Format::new(depth), size.0, size.1);
    dp.apply_prefs(&prefs::Prefs::load());
    if dp.new_settings.rgb {
        // The first blank picture is the kind File ▸ New… last made.
        dp.make_rgb();
    }
    dp.find_fonts();
    dp.mark_saved();
    let event_loop = EventLoop::new().expect("starting the event loop");
    #[cfg(target_os = "macos")]
    macos::listen_for_opened_files();
    let mut app = App::new(dp, file);
    event_loop
        .run_app(&mut app)
        .expect("running the event loop");
}
