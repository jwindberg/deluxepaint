//! Settings dialogs built from a list of controls: DeluxePaint V's Spacing,
//! Airbrush Settings and Gridding requesters. Each row is a set of choice
//! buttons, a number (typed, stepped with − and +, or slid), or buttons.

use dpaint_engine::Rect;

use crate::dp::{Dp, Key, Why};
use crate::requesters::{button, centered, hslider, window};
use crate::screen::{ACCENT, BORDER, DISABLED, Screen, TEXT, WHITE};
use crate::text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormKind {
    Spacing,
    Airbrush,
    Grid,
    Translucency,
    Perspective,
    CanvasSize,
    Scale,
    FrameCount,
    AddFrames,
    CopyFrames,
    DeleteFrames,
    ClearFrames,
    GoTo,
    PlayRange,
    FrameRate,
    AnimBrushPickup,
    AnimBrushSettings,
    LightTable,
    Morph,
    FramePalette,
}

impl FormKind {
    /// The animation requesters (`anim.rs`).
    pub fn is_anim(self) -> bool {
        use FormKind::*;
        matches!(
            self,
            FrameCount
                | AddFrames
                | CopyFrames
                | DeleteFrames
                | ClearFrames
                | GoTo
                | PlayRange
                | FrameRate
                | AnimBrushPickup
                | AnimBrushSettings
                | LightTable
                | Morph
                | FramePalette
        )
    }
}

/// Two numbers kept in proportion while a choice row says so (its first
/// option): a width and height.
pub struct Aspect {
    pub w_row: usize,
    pub h_row: usize,
    pub choice_row: usize,
    /// Width over height.
    pub ratio: f64,
}

pub enum Ctl {
    Choice {
        label: &'static str,
        options: &'static [&'static str],
        value: usize,
    },
    Number {
        label: &'static str,
        value: i32,
        min: i32,
        max: i32,
        slider: bool,
    },
    /// A button that closes the dialog and does something (by its index in
    /// the row).
    Action { label: &'static str },
}

pub struct FormReq {
    pub kind: FormKind,
    x: i32,
    y: i32,
    pub ctls: Vec<Ctl>,
    /// The number being typed into, and whether typing has begun (the
    /// first digit replaces the value).
    focus: Option<usize>,
    typed: bool,
    drag: Option<usize>,
    pub aspect: Option<Aspect>,
}

const W: i32 = 460;
const ROW_H: i32 = 34;
const TOP: i32 = 44;
const CTL_X: i32 = 110;
const FIELD_W: i32 = 56;
const SLIDER_X: i32 = CTL_X + FIELD_W + 70;
const SLIDER_W: i32 = W - SLIDER_X - 22;

fn height(n: usize) -> i32 {
    TOP + n as i32 * ROW_H + 52
}

fn row_y(i: usize) -> i32 {
    TOP + i as i32 * ROW_H
}

fn choice_rect(row: usize, k: usize, n: usize) -> Rect {
    let w = ((W - CTL_X - 18) / n as i32 - 6).min(100);
    Rect::new(CTL_X + k as i32 * (w + 6), row_y(row), w, 24)
}

fn field_rect(row: usize) -> Rect {
    Rect::new(CTL_X, row_y(row), FIELD_W, 24)
}

fn minus_rect(row: usize) -> Rect {
    Rect::new(CTL_X + FIELD_W + 6, row_y(row), 26, 24)
}

fn plus_rect(row: usize) -> Rect {
    Rect::new(CTL_X + FIELD_W + 36, row_y(row), 26, 24)
}

fn slider_rect(row: usize) -> Rect {
    Rect::new(SLIDER_X, row_y(row) + 5, SLIDER_W, 14)
}

fn cancel_rect(n: usize) -> Rect {
    Rect::new(W - 184, height(n) - 38, 80, 24)
}

fn ok_rect(n: usize) -> Rect {
    Rect::new(W - 96, height(n) - 38, 80, 24)
}

impl FormReq {
    pub fn new(dp: &Dp, kind: FormKind, ctls: Vec<Ctl>) -> Self {
        let (x, y) = centered(dp, W, height(ctls.len()));
        Self {
            kind,
            x,
            y,
            ctls,
            focus: None,
            typed: false,
            drag: None,
            aspect: None,
        }
    }

    pub fn title(&self) -> &'static str {
        match self.kind {
            FormKind::Spacing => "Spacing",
            FormKind::Airbrush => "Airbrush Settings",
            FormKind::Grid => "Grid",
            FormKind::Translucency => "Translucency",
            FormKind::Perspective => "Perspective",
            FormKind::CanvasSize => "Canvas Size",
            FormKind::Scale => "Scale Picture",
            FormKind::FrameCount => "Set Frame Count",
            FormKind::AddFrames => "Add Frames",
            FormKind::CopyFrames => "Copy Frame",
            FormKind::DeleteFrames => "Delete Frames",
            FormKind::ClearFrames => "Clear Frames",
            FormKind::GoTo => "Go to Frame",
            FormKind::PlayRange => "Play Range",
            FormKind::FrameRate => "Frame Rate",
            FormKind::AnimBrushPickup => "Pick Up AnimBrush",
            FormKind::AnimBrushSettings => "AnimBrush Settings",
            FormKind::LightTable => "LightTable",
            FormKind::Morph => "Morph to Spare",
            FormKind::FramePalette => "Set Frame Palette",
        }
    }

    pub fn number(&self, i: usize) -> i32 {
        match self.ctls[i] {
            Ctl::Number { value, .. } => value,
            _ => 0,
        }
    }

    pub fn choice(&self, i: usize) -> usize {
        match self.ctls[i] {
            Ctl::Choice { value, .. } => value,
            _ => 0,
        }
    }

    fn set_number(&mut self, i: usize, v: i32) {
        if let Ctl::Number {
            value, min, max, ..
        } = &mut self.ctls[i]
        {
            *value = v.clamp(*min, *max);
        }
        self.link(i);
    }

    /// After row i changed: its partner in proportion follows.
    fn link(&mut self, i: usize) {
        let Some(a) = &self.aspect else { return };
        if self.choice(a.choice_row) != 0 {
            return;
        }
        let (wr, hr, ratio) = (a.w_row, a.h_row, a.ratio);
        let set = |c: &mut Ctl, v: f64| {
            if let Ctl::Number { value, min, max, .. } = c {
                *value = (v.round() as i32).clamp(*min, *max);
            }
        };
        if i == wr || i == a.choice_row {
            let w = self.number(wr) as f64;
            set(&mut self.ctls[hr], w / ratio);
        } else if i == hr {
            let h = self.number(hr) as f64;
            set(&mut self.ctls[wr], h * ratio);
        }
    }

    fn slide(&mut self, i: usize, lx: i32) {
        if let Ctl::Number { min, max, .. } = self.ctls[i] {
            let r = slider_rect(i);
            let v = min + ((lx - r.x) * (max - min) + r.w / 2) / r.w.max(1);
            self.set_number(i, v);
        }
    }

    /// Ends typing: a value left out of range is pulled in.
    fn unfocus(&mut self) {
        if let Some(i) = self.focus.take() {
            let v = self.number(i);
            self.set_number(i, v);
        }
    }
}

pub enum Outcome {
    Open,
    Cancel,
    Ok,
    /// An action button: the row it is on.
    Action(usize),
}

pub fn mouse(f: &mut FormReq, why: Why, x: i32, y: i32) -> Outcome {
    let (lx, ly) = (x - f.x, y - f.y);
    let n = f.ctls.len();
    match why {
        Why::Down => {
            for i in 0..n {
                if let Ctl::Number { slider: true, .. } = f.ctls[i] {
                    let r = slider_rect(i);
                    if Rect::new(r.x - 6, r.y - 4, r.w + 12, r.h + 8).contains(lx, ly) {
                        f.unfocus();
                        f.drag = Some(i);
                        f.slide(i, lx);
                    }
                }
            }
        }
        Why::Moved | Why::Looped => {
            if let Some(i) = f.drag {
                f.slide(i, lx);
            }
        }
        Why::Up => {
            if f.drag.take().is_some() {
                return Outcome::Open;
            }
            if cancel_rect(n).contains(lx, ly) {
                return Outcome::Cancel;
            }
            if ok_rect(n).contains(lx, ly) {
                f.unfocus();
                return Outcome::Ok;
            }
            for i in 0..n {
                match &mut f.ctls[i] {
                    Ctl::Choice { options, value, .. } => {
                        let k = options.len();
                        if let Some(j) = (0..k).find(|&j| choice_rect(i, j, k).contains(lx, ly)) {
                            *value = j;
                            f.link(i);
                        }
                    }
                    Ctl::Number { value, .. } => {
                        let v = *value;
                        if field_rect(i).contains(lx, ly) {
                            f.unfocus();
                            f.focus = Some(i);
                            f.typed = false;
                        } else if minus_rect(i).contains(lx, ly) {
                            f.unfocus();
                            f.set_number(i, v - 1);
                        } else if plus_rect(i).contains(lx, ly) {
                            f.unfocus();
                            f.set_number(i, v + 1);
                        }
                    }
                    Ctl::Action { .. } => {
                        if choice_rect(i, 0, 3).contains(lx, ly) {
                            f.unfocus();
                            return Outcome::Action(i);
                        }
                    }
                }
            }
        }
    }
    Outcome::Open
}

pub fn key(f: &mut FormReq, k: &Key) -> Outcome {
    match k {
        Key::Return => {
            f.unfocus();
            return Outcome::Ok;
        }
        Key::Esc => return Outcome::Cancel,
        Key::Tab => {
            // On to the next number.
            let n = f.ctls.len();
            let start = f.focus.map_or(0, |i| i + 1);
            f.unfocus();
            f.focus = (0..n)
                .map(|k| (start + k) % n)
                .find(|&i| matches!(f.ctls[i], Ctl::Number { .. }));
            f.typed = false;
        }
        Key::Char(c) if c.is_ascii_digit() => {
            if let Some(i) = f.focus {
                let d = c.to_digit(10).unwrap() as i32;
                let v = if f.typed { f.number(i) * 10 + d } else { d };
                f.typed = true;
                if let Ctl::Number { value, max, .. } = &mut f.ctls[i] {
                    *value = v.min(*max * 10);
                }
                f.link(i);
            }
        }
        Key::Backspace => {
            if let Some(i) = f.focus {
                f.typed = true;
                if let Ctl::Number { value, .. } = &mut f.ctls[i] {
                    *value /= 10;
                }
                f.link(i);
            }
        }
        Key::Up | Key::Down => {
            if let Some(i) = f.focus {
                let v = f.number(i) + if matches!(k, Key::Up) { 1 } else { -1 };
                f.set_number(i, v);
            }
        }
        _ => {}
    }
    Outcome::Open
}

pub fn draw(s: &mut Screen, f: &FormReq) {
    let n = f.ctls.len();
    let r = Rect::new(f.x, f.y, W, height(n));
    window(s, r, f.title());
    let at = |b: Rect| Rect::new(r.x + b.x, r.y + b.y, b.w, b.h);
    for (i, c) in f.ctls.iter().enumerate() {
        let base = r.y + row_y(i) + 16;
        match c {
            Ctl::Choice {
                label,
                options,
                value,
            } => {
                s.text(label, r.x + 18, base, TEXT);
                for (j, o) in options.iter().enumerate() {
                    button(s, o, at(choice_rect(i, j, options.len())), j == *value, false);
                }
            }
            Ctl::Number {
                label,
                value,
                min,
                max,
                slider,
            } => {
                s.text(label, r.x + 18, base, TEXT);
                let fr = at(field_rect(i));
                let focused = f.focus == Some(i);
                s.fill_rect(fr, WHITE);
                s.frame(fr, if focused { ACCENT } else { BORDER });
                let t = value.to_string();
                let tx = fr.right() - 8 - text::width(&t);
                s.text(&t, tx, base, TEXT);
                if focused {
                    s.fill_rect(Rect::new(fr.right() - 6, fr.y + 5, 1, fr.h - 10), TEXT);
                }
                button(s, "−", at(minus_rect(i)), false, false);
                button(s, "+", at(plus_rect(i)), false, false);
                if *slider {
                    hslider(s, at(slider_rect(i)), value - min, max - min);
                } else {
                    let hint = format!("{min} to {max}");
                    s.text(&hint, r.x + SLIDER_X, base, DISABLED);
                }
            }
            Ctl::Action { label } => {
                button(s, label, at(choice_rect(i, 0, 3)), false, false);
            }
        }
    }
    button(s, "Cancel", at(cancel_rect(n)), false, false);
    button(s, "OK", at(ok_rect(n)), false, true);
}
