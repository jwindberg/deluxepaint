//! File ▸ New…: the new picture's size, kind (indexed or RGB), number of
//! colors and background, in one dialog. DeluxePaint V set size and
//! colors in its Screen Format requester; this follows modern paint
//! programs' New dialogs. The choices are remembered.

use dpaint_engine::{Pixel, Rect, palette};

use crate::dp::{Dp, MAX_PIC};
use crate::dp::Why;
use crate::menus::NEW_SIZES;
use crate::requesters::{button, centered, window};
use crate::screen::{ACCENT, BORDER, BUTTON, DISABLED, Screen, TEXT, WHITE};
use crate::text;

/// What the picture starts filled with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NewBg {
    /// The current background color.
    Current,
    White,
    Black,
}

/// The New dialog's choices, kept between uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NewSettings {
    pub w: i32,
    pub h: i32,
    pub rgb: bool,
    /// Bitplanes of an indexed picture: 2^depth colors.
    pub depth: u32,
    pub bg: NewBg,
}

impl NewSettings {
    /// As kept in the settings file: `640x480 rgb 5 current`.
    pub fn to_pref(self) -> String {
        let bg = match self.bg {
            NewBg::Current => "current",
            NewBg::White => "white",
            NewBg::Black => "black",
        };
        let kind = if self.rgb { "rgb" } else { "indexed" };
        format!("{}x{} {kind} {} {bg}", self.w, self.h, self.depth)
    }

    pub fn from_pref(s: &str) -> Option<NewSettings> {
        let mut it = s.split_whitespace();
        let (w, h) = it.next()?.split_once('x')?;
        let (w, h) = (w.parse().ok()?, h.parse().ok()?);
        let rgb = it.next()? == "rgb";
        let depth = it.next()?.parse().ok()?;
        let bg = match it.next()? {
            "white" => NewBg::White,
            "black" => NewBg::Black,
            _ => NewBg::Current,
        };
        Some(NewSettings {
            w: i32::clamp(w, 1, MAX_PIC),
            h: i32::clamp(h, 1, MAX_PIC),
            rgb,
            depth: u32::clamp(depth, 1, 8),
            bg,
        })
    }
}

pub struct NewReq {
    x: i32,
    y: i32,
    s: NewSettings,
    /// The window's painting area: Fit Window's size.
    fit: (i32, i32),
    /// The size field being typed into (0 width, 1 height), and whether
    /// typing has begun (the first digit replaces the value).
    focus: Option<usize>,
    typed: bool,
}

// The layout.
const W: i32 = 540;
const H: i32 = 352;
const CTL_X: i32 = 116;
const ROW_SIZE: i32 = 44;
const ROW_W: i32 = 116;
const ROW_H: i32 = 150;
const ROW_KIND: i32 = 196;
const ROW_COLORS: i32 = 230;
const ROW_BG: i32 = 264;
const FIELD_W: i32 = 64;
const SWAP: Rect = Rect { x: CTL_X + FIELD_W + 76, y: ROW_W + 17, w: 80, h: 24 };
const CANCEL: Rect = Rect { x: W - 184, y: H - 38, w: 80, h: 24 };
const CREATE: Rect = Rect { x: W - 96, y: H - 38, w: 80, h: 24 };
const KINDS: [&str; 2] = ["Indexed", "RGB"];
const BGS: [(&str, NewBg); 3] = [("Current", NewBg::Current), ("White", NewBg::White), ("Black", NewBg::Black)];

fn preset_rect(i: usize) -> Rect {
    let (col, row) = ((i % 4) as i32, (i / 4) as i32);
    Rect::new(CTL_X + col * 102, ROW_SIZE + row * 30, 96, 24)
}

fn field_rect(row: usize) -> Rect {
    Rect::new(CTL_X, if row == 0 { ROW_W } else { ROW_H }, FIELD_W, 24)
}

fn minus_rect(row: usize) -> Rect {
    let f = field_rect(row);
    Rect::new(f.right() + 6, f.y, 26, 24)
}

fn plus_rect(row: usize) -> Rect {
    let f = field_rect(row);
    Rect::new(f.right() + 36, f.y, 26, 24)
}

fn kind_rect(i: usize) -> Rect {
    Rect::new(CTL_X + i as i32 * 102, ROW_KIND, 96, 24)
}

fn depth_rect(d: u32) -> Rect {
    Rect::new(CTL_X + (d as i32 - 1) * 50, ROW_COLORS, 46, 24)
}

fn bg_rect(i: usize) -> Rect {
    Rect::new(CTL_X + i as i32 * 102, ROW_BG, 96, 24)
}

impl NewReq {
    pub fn new(dp: &Dp) -> NewReq {
        let (x, y) = centered(dp, W, H);
        let mb = dp.main_box();
        NewReq { x, y, s: dp.new_settings, fit: (mb.w, mb.h), focus: None, typed: false }
    }

    fn preset(&self, i: usize) -> (i32, i32) {
        match NEW_SIZES[i] {
            (0, 0) => self.fit,
            size => size,
        }
    }

    fn size(&mut self, row: usize) -> &mut i32 {
        if row == 0 { &mut self.s.w } else { &mut self.s.h }
    }

    /// Ends typing: a size left out of range is pulled in.
    fn unfocus(&mut self) {
        self.focus = None;
        self.s.w = self.s.w.clamp(1, MAX_PIC);
        self.s.h = self.s.h.clamp(1, MAX_PIC);
    }

    fn step(&mut self, row: usize, by: i32) {
        self.unfocus();
        let v = self.size(row);
        *v = (*v + by).clamp(1, MAX_PIC);
    }
}

/// What the mouse did in the dialog.
pub enum Outcome {
    Open,
    Cancel,
    Create(NewSettings),
}

pub fn mouse(q: &mut NewReq, why: Why, x: i32, y: i32) -> Outcome {
    if why != Why::Up {
        return Outcome::Open;
    }
    let (lx, ly) = (x - q.x, y - q.y);
    if let Some(i) = (0..NEW_SIZES.len()).find(|&i| preset_rect(i).contains(lx, ly)) {
        q.unfocus();
        (q.s.w, q.s.h) = q.preset(i);
    } else if let Some(row) = (0..2).find(|&r| field_rect(r).contains(lx, ly)) {
        q.unfocus();
        q.focus = Some(row);
        q.typed = false;
    } else if let Some(row) = (0..2).find(|&r| minus_rect(r).contains(lx, ly)) {
        q.step(row, -1);
    } else if let Some(row) = (0..2).find(|&r| plus_rect(r).contains(lx, ly)) {
        q.step(row, 1);
    } else if SWAP.contains(lx, ly) {
        q.unfocus();
        (q.s.w, q.s.h) = (q.s.h, q.s.w);
    } else if let Some(i) = (0..2).find(|&i| kind_rect(i).contains(lx, ly)) {
        q.s.rgb = i == 1;
    } else if let Some(d) = (1..=8).find(|&d| depth_rect(d).contains(lx, ly)) {
        if !q.s.rgb {
            q.s.depth = d;
        }
    } else if let Some(i) = (0..BGS.len()).find(|&i| bg_rect(i).contains(lx, ly)) {
        q.s.bg = BGS[i].1;
    } else if CANCEL.contains(lx, ly) {
        return Outcome::Cancel;
    } else if CREATE.contains(lx, ly) {
        q.unfocus();
        return Outcome::Create(q.s);
    }
    Outcome::Open
}

pub fn key(q: &mut NewReq, k: &crate::dp::Key) -> Outcome {
    use crate::dp::Key;
    match k {
        Key::Return => {
            q.unfocus();
            return Outcome::Create(q.s);
        }
        Key::Esc => return Outcome::Cancel,
        Key::Tab => {
            let next = q.focus.map_or(0, |r| (r + 1) % 2);
            q.unfocus();
            q.focus = Some(next);
            q.typed = false;
        }
        Key::Char(c) if c.is_ascii_digit() => {
            if let Some(row) = q.focus {
                let d = c.to_digit(10).unwrap() as i32;
                let typed = q.typed;
                let v = q.size(row);
                *v = if typed { (*v * 10 + d).min(MAX_PIC * 10) } else { d };
                q.typed = true;
            }
        }
        Key::Backspace => {
            if let Some(row) = q.focus {
                q.typed = true;
                *q.size(row) /= 10;
            }
        }
        Key::Up | Key::Down => {
            if let Some(row) = q.focus {
                let by = if matches!(k, Key::Up) { 1 } else { -1 };
                q.step(row, by);
                q.focus = Some(row);
            }
        }
        _ => {}
    }
    Outcome::Open
}

/// A button that can't be used now.
fn off_button(s: &mut Screen, label: &str, r: Rect) {
    s.fill_rect(r, BUTTON);
    s.frame(r, BORDER);
    s.text_in(label, r, DISABLED);
}

pub fn draw(s: &mut Screen, q: &NewReq) {
    let r = Rect::new(q.x, q.y, W, H);
    window(s, r, "New Picture");
    let at = |b: Rect| Rect::new(r.x + b.x, r.y + b.y, b.w, b.h);
    let label = |s: &mut Screen, t: &str, y: i32| s.text(t, r.x + 18, r.y + y + 16, TEXT);
    label(s, "Size", ROW_SIZE);
    for (i, &size) in NEW_SIZES.iter().enumerate() {
        let name = match size {
            (0, 0) => "Fit Window".to_string(),
            (w, h) => format!("{w} × {h}"),
        };
        button(s, &name, at(preset_rect(i)), q.preset(i) == (q.s.w, q.s.h), false);
    }
    for (row, name, y) in [(0, "Width", ROW_W), (1, "Height", ROW_H)] {
        label(s, name, y);
        let fr = at(field_rect(row));
        let focused = q.focus == Some(row);
        s.fill_rect(fr, WHITE);
        s.frame(fr, if focused { ACCENT } else { BORDER });
        let t = if row == 0 { q.s.w } else { q.s.h }.to_string();
        s.text(&t, fr.right() - 8 - text::width(&t), fr.y + 16, TEXT);
        if focused {
            s.fill_rect(Rect::new(fr.right() - 6, fr.y + 5, 1, fr.h - 10), TEXT);
        }
        button(s, "−", at(minus_rect(row)), false, false);
        button(s, "+", at(plus_rect(row)), false, false);
    }
    button(s, "Swap", at(SWAP), false, false);
    let pixels = format!("1 to {MAX_PIC} pixels");
    s.text(&pixels, r.x + SWAP.right() + 14, r.y + SWAP.y + 16, DISABLED);
    label(s, "Kind", ROW_KIND);
    for (i, k) in KINDS.iter().enumerate() {
        button(s, k, at(kind_rect(i)), (i == 1) == q.s.rgb, false);
    }
    label(s, "Colors", ROW_COLORS);
    for d in 1..=8 {
        let n = (1u32 << d).to_string();
        if q.s.rgb {
            off_button(s, &n, at(depth_rect(d)));
        } else {
            button(s, &n, at(depth_rect(d)), d == q.s.depth, false);
        }
    }
    label(s, "Background", ROW_BG);
    for (i, (name, bg)) in BGS.iter().enumerate() {
        button(s, name, at(bg_rect(i)), q.s.bg == *bg, false);
    }
    button(s, "Cancel", at(CANCEL), false, false);
    button(s, "Create", at(CREATE), false, true);
}

impl Dp {
    /// File ▸ New…
    pub fn show_new(&mut self) {
        self.abort_imode();
        if self.inside {
            self.leave_w();
        }
        self.requester = Some(crate::requesters::Requester::New(Box::new(NewReq::new(self))));
    }

    /// Makes the new picture the dialog chose (after any unsaved work
    /// was dealt with).
    pub fn new_from_settings(&mut self) {
        let s = self.new_settings;
        self.abort_imode();
        let bg_rgb = match s.bg {
            NewBg::Current => self.pixel_rgb(self.ps.bg),
            NewBg::White => 0xffffff,
            NewBg::Black => 0,
        };
        let bg = self.ps.bg;
        self.resize_picture(s.w, s.h, bg);
        if s.rgb {
            self.make_rgb();
        } else {
            self.take_indexed();
            self.set_depth(s.depth);
        }
        let n = self.n_colors;
        let px = match s.bg {
            // The background as converted with the rest.
            NewBg::Current if self.rgb || (self.ps.bg as usize) < n => self.ps.bg,
            _ if self.rgb => bg_rgb,
            _ => palette::nearest(&self.colors[..n], n, bg_rgb) as Pixel,
        };
        self.canvas.pixels.fill(px);
        self.undo = self.canvas.clone();
        self.cp_chg_bg(px);
        self.pic_path = None;
        self.anim.path = None;
        self.mark_saved();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_the_settings_file() {
        let s = NewSettings { w: 1234, h: 567, rgb: true, depth: 6, bg: NewBg::White };
        assert_eq!(NewSettings::from_pref(&s.to_pref()), Some(s));
        assert_eq!(NewSettings::from_pref("nonsense"), None);
        let big = NewSettings::from_pref("99999x0 indexed 12 black").unwrap();
        assert_eq!((big.w, big.h, big.depth, big.bg), (MAX_PIC, 1, 8, NewBg::Black));
    }
}
