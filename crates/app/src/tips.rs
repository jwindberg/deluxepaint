//! Tooltips: what a tool panel or animation strip control is, its
//! shortcut and what the right button does, shown when the pointer rests
//! on it.

use dpaint_engine::Rect;

use crate::dp::{Dp, Pickup};
use crate::panel::{self, Part};
use crate::screen::{BORDER, DISABLED, FACE, Screen, TEXT};
use crate::text;

/// Ticks the pointer rests before a tip shows (about half a second).
pub const DELAY: u32 = 30;

/// A tip waiting or showing.
pub struct Tip {
    /// What it belongs to: a new target starts a new tip.
    key: (u8, i32, bool),
    title: String,
    keys: String,
    more: Vec<String>,
    /// The control, which the tip goes beside.
    at: Rect,
    since: u32,
    /// Shown straight away: another tip was just showing.
    now: bool,
    /// A button was pressed on the control: no tip until the pointer
    /// leaves it.
    gone: bool,
}

struct Target {
    key: (u8, i32, bool),
    title: String,
    keys: &'static str,
    more: Vec<String>,
    at: Rect,
}

fn target(key: (u8, i32, bool), title: &str, keys: &'static str, more: &[&str], at: Rect) -> Option<Target> {
    Some(Target { key, title: title.into(), keys, more: more.iter().map(|s| s.to_string()).collect(), at })
}

/// The tool buttons, by number (`act_button`): name, key, right button.
/// For the shapes the hollow half's, then the filled half's.
fn tool(i: i32, hollow: bool, pickup: Pickup) -> (&'static str, &'static str, &'static [&'static str]) {
    match (i, hollow) {
        (0, _) => ("Dotted Freehand", "S", &["Dots where the pointer passes"]),
        (1, _) => ("Freehand", "D", &["Shift+D: with the 1-pixel pen"]),
        (2, _) => ("Line", "V", &["Right-click or double-click: Spacing"]),
        (3, _) => ("Curve", "Q", &["Drag the line, then bend it", "Right-click or double-click: Spacing"]),
        (4, _) => ("Fill", "F", &["Right-click or double-click: Fill Type"]),
        (5, _) => ("Airbrush", "A", &["Right-click or double-click: settings"]),
        (6, true) => ("Rectangle", "R", &["Right-click or double-click: Spacing"]),
        (6, false) => ("Filled Rectangle", "Shift+R", &["Right-click or double-click: Fill Type"]),
        (7, true) => ("Circle", "C", &["Right-click or double-click: Spacing"]),
        (7, false) => ("Filled Circle", "Shift+C", &["Right-click or double-click: Fill Type"]),
        (8, true) => ("Ellipse", "E", &["Right-click or double-click: Spacing"]),
        (8, false) => ("Filled Ellipse", "Shift+E", &["Right-click or double-click: Fill Type"]),
        (9, true) => ("Polygon", "", &["Click the corners; Space finishes", "Right-click or double-click: Spacing"]),
        (9, false) => ("Filled Polygon", "", &["Click the corners; Space finishes", "Right-click or double-click: Fill Type"]),
        (10, _) => (
            match pickup {
                Pickup::Rect => "Brush Selector: Rectangle",
                Pickup::Lasso => "Brush Selector: Lasso",
                Pickup::Wand => "Brush Selector: Magic Wand",
            },
            "B",
            &[
                "Picks up part of the picture as the brush;",
                "the right button cuts it out",
                "Right-click: Rectangle, Lasso, Magic Wand,",
                "or the last brush (Shift+B)",
                "Esc puts the brush down",
                "Picture > Crop to Brush crops to it",
            ],
        ),
        (11, _) => ("Text", "T", &["Right-click or double-click: Choose Font"]),
        (12, _) => ("Grid", "G", &["Right-click or double-click: settings"]),
        (13, _) => ("Symmetry", "/", &["Right-click or double-click: settings"]),
        (14, _) => ("Magnifier", "M", &["A zoomed view beside the picture"]),
        (15, _) => ("Magnifier Zoom", ">", &["Shift or right-click: zoom out (<)"]),
        (16, _) => ("Undo", "Ctrl+Z", &["Right-click: Redo (Ctrl+Shift+Z)"]),
        (18, _) => ("Eraser", "", &["Paints the background color with the brush", "The right button paints the foreground"]),
        (19, _) => ("Hand", "", &["Drag to move around the picture", "Or hold Space, or drag with the middle button"]),
        _ => ("Clear Picture", "Shift+K", &["Right-click, with frames: Clear Frames"]),
    }
}

fn find(dp: &Dp, x: i32, y: i32) -> Option<Target> {
    if dp.cp_showing {
        let l = panel::layout(dp);
        match panel::part_at(&l, x, y) {
            Some(Part::Pens) => {
                let (n, at) = panel::pen_tip(&l, x, y)?;
                let (title, keys) = match n {
                    0 => ("1-Pixel Pen", "."),
                    1..=3 => ("Round Brush", ""),
                    4..=7 => ("Square Brush", ""),
                    _ => ("Dotted Brush", ""),
                };
                return target(
                    (1, n as i32, false),
                    title,
                    keys,
                    &["Right-click and drag: any size", "+ and − change the size"],
                    at,
                );
            }
            Some(Part::Tools) => {
                let (i, hollow, at) = panel::tool_tip(dp, &l, x, y);
                let (title, keys, more) = tool(i, hollow, dp.pickup);
                let hollow = hollow && (6..=9).contains(&i);
                return target((2, i, hollow), title, keys, more, at);
            }
            Some(Part::ColorDisplay) => {
                return target(
                    (3, 0, false),
                    "Foreground and Background",
                    "",
                    &["Click: pick a color from the picture (,)", "Right-click: Color Mixer (P)"],
                    l.cdisp,
                );
            }
            Some(Part::Colors) => {
                let (c, at) = panel::color_tip(dp, &l, x, y);
                let rgb = dp.colors[c];
                let title = format!("Color {c}: #{rgb:06x}");
                return target(
                    (4, c as i32, false),
                    &title,
                    "",
                    &["Click: paint with it", "Right-click: the background color", "[ and ] step through"],
                    at,
                );
            }
            None => {}
        }
    }
    let (b, at) = crate::strip::btn_tip(dp, x, y)?;
    use crate::strip::Btn;
    let (title, keys, more): (&str, &str, &[&str]) = match b {
        Btn::First => ("First Frame", "", &[]),
        Btn::Prev => ("Previous Frame", "1", &[]),
        Btn::Play => ("Play", "4", &["Right-click: play once (5)", "Space stops"]),
        Btn::PingPong => ("Play Back and Forth", "6", &[]),
        Btn::Next => ("Next Frame", "2", &[]),
        Btn::Last => ("Last Frame", "", &[]),
        Btn::Add => ("Add a Frame", "Alt+=", &["Right-click: Add Frames…"]),
        Btn::Delete => ("Delete Frames…", "", &[]),
        Btn::LightTable => ("LightTable", "L", &["Shows other frames behind this one", "Right-click: LightTable settings"]),
    };
    target((5, b as i32, false), title, keys, more, at)
}

impl Dp {
    /// The pointer moved (no button down): starts, keeps or ends a tip.
    pub fn tip_hover(&mut self, x: i32, y: i32) {
        let free = self.capture.is_none() && self.requester.is_none() && !self.menu.open;
        let found = free.then(|| find(self, x, y)).flatten();
        let Some(t) = found else {
            self.tip = None;
            return;
        };
        if self.tip.as_ref().is_some_and(|old| old.key == t.key) {
            return;
        }
        // Moving between controls while a tip shows: the next one at once.
        let now = self.tip.as_ref().is_some_and(|old| self.tip_shown(old));
        self.tip = Some(Tip {
            key: t.key,
            title: t.title,
            keys: t.keys.into(),
            more: t.more,
            at: t.at,
            since: self.ticks,
            now,
            gone: false,
        });
    }

    /// A button pressed: the tip goes until the pointer leaves the
    /// control.
    pub fn tip_press(&mut self) {
        if let Some(t) = self.tip.as_mut() {
            t.gone = true;
        }
    }

    fn tip_shown(&self, t: &Tip) -> bool {
        !t.gone && (t.now || self.ticks.wrapping_sub(t.since) >= DELAY)
    }

    /// Whether a tip is about to show (the window redraws until it does).
    pub fn tip_waiting(&self) -> bool {
        self.tip
            .as_ref()
            .is_some_and(|t| !t.gone && !t.now && self.ticks.wrapping_sub(t.since) <= DELAY)
    }

    /// Shows the tip now (the snapshot tool).
    pub fn tip_now(&mut self) {
        if let Some(t) = self.tip.as_mut() {
            t.now = true;
        }
    }
}

const PAD: i32 = 8;
const LINE: i32 = 18;

/// Draws the tip, if one is showing: beside its control, kept on screen.
pub fn draw(s: &mut Screen, dp: &Dp) {
    let Some(t) = dp.tip.as_ref().filter(|t| dp.tip_shown(t)) else { return };
    let head = text::width(&t.title) + if t.keys.is_empty() { 0 } else { 24 + text::width(&t.keys) };
    let w = t.more.iter().map(|m| text::width(m)).fold(head, i32::max) + 2 * PAD;
    let h = (1 + t.more.len() as i32) * LINE + 2 * PAD - 4;
    let (sw, sh) = (dp.sw(), dp.sh());
    // Left of controls at the right edge, else right of them; below the
    // pointer's row for the strip at the bottom.
    let mut x = if t.at.x + t.at.w / 2 > sw / 2 { t.at.x - w - 6 } else { t.at.right() + 6 };
    let mut y = t.at.y;
    if t.at.bottom() > sh - 60 {
        (x, y) = (t.at.x, t.at.y - h - 6);
    }
    x = x.clamp(2, (sw - w - 2).max(2));
    y = y.clamp(2, (sh - h - 2).max(2));
    let r = Rect::new(x, y, w, h);
    s.begin_layer(Rect::new(r.x, r.y, r.w + 2, r.h + 2));
    s.popup(r, FACE);
    s.frame(r, BORDER);
    let base = y + PAD + text::ASCENT;
    s.text(&t.title, x + PAD, base, TEXT);
    if !t.keys.is_empty() {
        s.text(&t.keys, r.right() - PAD - text::width(&t.keys), base, DISABLED);
    }
    for (i, m) in t.more.iter().enumerate() {
        s.text(m, x + PAD, base + (i as i32 + 1) * LINE, DISABLED);
    }
}
