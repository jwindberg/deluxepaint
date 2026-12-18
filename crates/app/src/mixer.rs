//! The Color Mixer (DeluxePaint V's Palette ▸ Mixer, PALETTE.C's controls
//! before it): a panel that stays up while you paint. It shows the Color
//! Set, 256 slots whose first ones are the palette and the rest spare
//! colors to try things with; RGB and HSV sliders; Copy, Exchange,
//! Spread, Select, Delete, Pick, Scale, Undo and Revert; a mixing area to
//! blend colors in like paint, with a well at each end; and the ranges'
//! colors, speed and direction.

use dpaint_engine::Rect;
use dpaint_engine::cycle::{MAX_CYCLES, Range};
use dpaint_engine::palette::{self, Hsv, MAX_COLORS, Rgb};

use crate::dp::{Dp, MBAR_H, Why};
use crate::requesters::{button, hslider, index_from_rate, rate_from_index, window};
use crate::screen::{BORDER, DISABLED, Screen, TEXT};

pub const W: i32 = 580;
pub const H: i32 = 468;
const TITLE_H: i32 = 30;

// The Color Set: 16 × 16 cells.
const GRID_X: i32 = 16;
const GRID_Y: i32 = 42;
const CELL: i32 = 14;

const SAMPLE: Rect = Rect { x: 256, y: 42, w: 308, h: 36 };
const SL_X: i32 = 282;
const SL_W: i32 = 200;
const SL_Y: i32 = 106;
const SL_DY: i32 = 22;
const SL_H: i32 = 14;
const SLIDER_NAMES: [&str; 6] = ["R", "G", "B", "H", "S", "V"];

// The mixing area and its wells.
const AREA: Rect = Rect { x: 50, y: 304, w: 480, h: 72 };
const WELL_L: Rect = Rect { x: 16, y: 304, w: 28, h: 72 };
const WELL_R: Rect = Rect { x: 536, y: 304, w: 28, h: 72 };

const SPEED: Rect = Rect { x: 436, y: 397, w: 120, h: SL_H };

/// What the next click on a slot (or the mixing area) does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Normal,
    Copy,
    Exchange,
    Spread,
    Select,
    Delete,
    Pick,
    Range,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    Title(i32, i32),
    Slider(usize),
    Speed,
    /// Painting in the mixing area: the brush's load and the last point.
    Paint([f32; 3], (i32, i32)),
}

/// The Color Set: the palette, then the spare colors.
#[derive(Clone, Copy)]
struct SetState {
    colors: [Rgb; MAX_COLORS],
    used: [bool; MAX_COLORS],
}

pub struct Mixer {
    pub x: i32,
    pub y: i32,
    /// The slot being edited.
    pub cur: usize,
    /// Slots chosen with Shift or Alt (for Delete).
    sel: Vec<bool>,
    pub mode: Mode,
    hsv: Hsv,
    range: usize,
    undo: Option<SetState>,
    orig: SetState,
    orig_ranges: [Range; MAX_CYCLES],
    /// The mixing area's colors, row by row.
    area: Vec<Rgb>,
    wells: [Option<Rgb>; 2],
    drag: Option<Drag>,
    /// The foreground color last seen, to follow it when it changes
    /// elsewhere.
    last_fg: dpaint_engine::Pixel,
}

/// Buttons: label, place (relative), and what they do.
const BUTTONS: [(&str, Rect); 10] = [
    ("Copy", Rect { x: 256, y: 240, w: 56, h: 24 }),
    ("Exchange", Rect { x: 318, y: 240, w: 78, h: 24 }),
    ("Spread", Rect { x: 402, y: 240, w: 66, h: 24 }),
    ("Select", Rect { x: 474, y: 240, w: 62, h: 24 }),
    ("Delete", Rect { x: 256, y: 270, w: 60, h: 24 }),
    ("Pick", Rect { x: 322, y: 270, w: 52, h: 24 }),
    ("Scale", Rect { x: 380, y: 270, w: 56, h: 24 }),
    ("Undo", Rect { x: 442, y: 270, w: 52, h: 24 }),
    ("Revert", Rect { x: 500, y: 270, w: 64, h: 24 }),
    ("Range", Rect { x: 16, y: 392, w: 60, h: 24 }),
];
const MODES: [Mode; 10] = [
    Mode::Copy,
    Mode::Exchange,
    Mode::Spread,
    Mode::Select,
    Mode::Delete,
    Mode::Pick,
    Mode::Normal, // Scale
    Mode::Normal, // Undo
    Mode::Normal, // Revert
    Mode::Range,
];
const REVERSE: Rect = Rect { x: 304, y: 392, w: 74, h: 24 };
const CANCEL: Rect = Rect { x: W - 192, y: H - 40, w: 84, h: 24 };
const OK: Rect = Rect { x: W - 100, y: H - 40, w: 84, h: 24 };
const CLOSE: Rect = Rect { x: W - 34, y: 4, w: 26, h: 22 };

fn range_button(i: usize) -> Rect {
    Rect::new(82 + i as i32 * 27, 392, 24, 24)
}

fn cell(i: usize) -> Rect {
    let (c, r) = ((i % 16) as i32, (i / 16) as i32);
    Rect::new(GRID_X + c * CELL, GRID_Y + r * CELL, CELL, CELL)
}

fn slider_rect(i: usize) -> Rect {
    Rect::new(SL_X, SL_Y + i as i32 * SL_DY, SL_W, SL_H)
}

/// The slider scales: 0–255 inside; H shows degrees and S and V percent.
fn shown(i: usize, v: i32) -> String {
    match i {
        3 => format!("{}°", (v * 360 + 128) / 256),
        4 | 5 => format!("{}%", (v * 100 + 127) / 255),
        _ => v.to_string(),
    }
}

fn hit(r: Rect, lx: i32, ly: i32) -> bool {
    r.contains(lx, ly)
}

fn grow(r: Rect, dx: i32, dy: i32) -> Rect {
    Rect::new(r.x - dx, r.y - dy, r.w + 2 * dx, r.h + 2 * dy)
}

fn rgb_f(c: Rgb) -> [f32; 3] {
    [palette::red(c) as f32, palette::green(c) as f32, palette::blue(c) as f32]
}

fn f_rgb(c: [f32; 3]) -> Rgb {
    let g = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    palette::rgb(g(c[0]), g(c[1]), g(c[2]))
}

impl Mixer {
    fn new(dp: &Dp) -> Mixer {
        let x = (dp.sw() - W - 76).max(0);
        let y = MBAR_H + 16;
        let cur = dp.pixel_slot(dp.ps.fg).unwrap_or(0);
        Mixer {
            x,
            y,
            cur,
            sel: vec![false; MAX_COLORS],
            mode: Mode::Normal,
            hsv: palette::rgb_to_hsv(dp.colors[cur]),
            range: dp.cur_range,
            undo: None,
            orig: dp.set_state(),
            orig_ranges: dp.ranges,
            area: vec![0xffffff; (AREA.w * AREA.h) as usize],
            wells: [None; 2],
            drag: None,
            last_fg: dp.ps.fg,
        }
    }

    pub fn rect(&self) -> Rect {
        Rect::new(self.x, self.y, W, H)
    }
}

impl Dp {
    fn set_state(&self) -> SetState {
        SetState { colors: self.colors, used: self.set_used }
    }

    fn load_set(&mut self, s: SetState) {
        // Keep cycling's working copy in step.
        for i in 0..MAX_COLORS {
            if self.colors[i] != s.colors[i] {
                self.set_color(i, s.colors[i]);
            }
        }
        self.set_used = s.used;
    }

    /// A Color Set slot holds a color: every palette slot does.
    pub fn slot_used(&self, i: usize) -> bool {
        i < self.n_colors || self.set_used[i]
    }

    /// A slot's color; empty slots paint white.
    fn slot(&self, i: usize) -> Rgb {
        if self.slot_used(i) { self.colors[i] } else { 0xffffff }
    }

    fn set_slot(&mut self, i: usize, c: Rgb) {
        if self.rgb {
            // Colors picked from the slot change with it.
            let old = self.colors[i];
            if self.ps.fg == old {
                self.ps.fg = c;
            }
            if self.ps.bg == old {
                self.ps.bg = c;
            }
        }
        self.set_color(i, c);
        if i >= self.n_colors {
            self.set_used[i] = true;
        }
    }

    /// The mixer is showing.
    pub fn mixer_up(&self) -> bool {
        self.mixer_shown && self.mixer.is_some()
    }

    /// Picture ▸ Color Mixer and `p`: shows or hides it. Hidden, it keeps
    /// its mixing area; OK or Cancel close it.
    pub fn toggle_mixer(&mut self) {
        if self.mixer_up() {
            self.mixer_shown = false;
            return;
        }
        match self.mixer.as_mut() {
            Some(m) => {
                // Revert goes back to here.
                m.orig = SetState { colors: self.colors, used: self.set_used };
                m.orig_ranges = self.ranges;
                m.undo = None;
            }
            None => self.mixer = Some(Box::new(Mixer::new(self))),
        }
        self.mixer_shown = true;
        self.mixer_follow();
    }

    /// The right button on the color indicator: always shows it.
    pub fn show_mixer(&mut self) {
        if !self.mixer_up() {
            self.toggle_mixer();
        }
    }

    fn close_mixer(&mut self) {
        self.mixer = None;
        self.mixer_shown = false;
        self.set_cyc_paint();
    }

    /// The mixer follows the foreground color when it changes elsewhere
    /// (the panel's palette, the dropper, keys).
    pub fn mixer_follow(&mut self) {
        let fg = self.ps.fg;
        let colors = self.colors;
        let Some(m) = self.mixer.as_mut() else { return };
        if m.last_fg != fg {
            m.last_fg = fg;
            let slot = if self.rgb {
                colors[..self.n_colors].iter().position(|&c| c == fg)
            } else {
                Some(fg as usize)
            };
            if let Some(i) = slot {
                m.cur = i;
                m.hsv = palette::rgb_to_hsv(colors[m.cur]);
            }
        }
    }

    /// The mouse over the mixer, or held after going down on it.
    pub fn mixer_mouse(&mut self, why: Why, but: u8, x: i32, y: i32) {
        let Some(mut m) = self.mixer.take() else { return };
        let keep = mouse(self, &mut m, why, but, x, y);
        if keep && self.mixer.is_none() {
            self.mixer = Some(m);
        }
        if !keep {
            self.close_mixer();
        }
    }

    /// The status bar's hint while the mixer waits for a click.
    pub fn mixer_hint(&self) -> Option<&'static str> {
        let m = self.mixer.as_ref().filter(|_| self.mixer_shown)?;
        Some(match m.mode {
            Mode::Normal => return None,
            Mode::Copy => "Copy: click the slot or the mixing area to copy the color into",
            Mode::Exchange => "Exchange: click the slot to swap the color with",
            Mode::Spread => "Spread: click the slot at the spread's other end",
            Mode::Select => "Select: click the last slot of the colors to select",
            Mode::Delete => "Delete: click the slot (or with Select, the last of the slots) to empty",
            Mode::Pick => "Pick: click a color in the mixing area to put in the slot",
            Mode::Range => "Range: click the color at the range's other end",
        })
    }
}

/// The slot under a point, relative to the mixer.
fn slot_at(lx: i32, ly: i32) -> Option<usize> {
    let gx = lx - GRID_X;
    let gy = ly - GRID_Y;
    if gx < 0 || gy < 0 || gx >= 16 * CELL || gy >= 16 * CELL {
        return None;
    }
    Some((gy / CELL * 16 + gx / CELL) as usize)
}

fn save_undo(dp: &Dp, m: &mut Mixer) {
    m.undo = Some(dp.set_state());
}

/// Spreads the colors between two slots through HSV, as PALETTE.C's
/// Spread does (`SpreadColors`).
fn spread(dp: &mut Dp, from: usize, to: usize) {
    let mut first = palette::rgb_to_hsv(dp.slot(from));
    let mut last = palette::rgb_to_hsv(dp.slot(to));
    if last.s == 0 {
        last.h = first.h;
    }
    if first.s == 0 {
        first.h = last.h;
    }
    if last.v == 0 {
        last.s = first.s;
    }
    if first.v == 0 {
        first.s = last.s;
    }
    let mut dh = last.h - first.h;
    let main_arc = 128 + 256 / 12;
    if dh > main_arc {
        dh -= 256;
    }
    if dh < -main_arc {
        dh += 256;
    }
    let (ds, dv) = (last.s - first.s, last.v - first.v);
    let lim = to as i32 - from as i32;
    if lim == 0 {
        return;
    }
    let di = lim.signum();
    let mut i = 0;
    while i != lim {
        let c = palette::hsv_to_rgb(Hsv {
            h: (first.h + dh * i / lim).rem_euclid(256),
            s: first.s + ds * i / lim,
            v: first.v + dv * i / lim,
        });
        dp.set_slot((from as i32 + i) as usize, c);
        i += di;
    }
}

/// Chooses a slot: palette slots become the foreground (right button:
/// background); a spare color paints as the palette color nearest it.
fn choose(dp: &mut Dp, m: &mut Mixer, id: usize, but: u8) {
    m.cur = id;
    m.hsv = palette::rgb_to_hsv(dp.slot(id));
    let idx = if dp.rgb {
        // Any color paints as itself.
        dp.slot(id)
    } else if id < dp.n_colors {
        id as dpaint_engine::Pixel
    } else {
        palette::nearest(&dp.colors, dp.n_colors, dp.slot(id)) as dpaint_engine::Pixel
    };
    if but == 2 {
        dp.cp_chg_bg(idx);
    } else {
        dp.cp_chg_col(idx);
    }
    m.last_fg = dp.ps.fg;
}

/// A click on a slot, finishing the mode if one is waiting.
fn click_slot(dp: &mut Dp, m: &mut Mixer, id: usize, but: u8, shift: bool, alt: bool) {
    let prev = m.cur;
    match m.mode {
        Mode::Normal | Mode::Pick => {
            if shift {
                m.sel[id] = !m.sel[id];
                return;
            }
            if alt {
                select(m, prev, id);
                return;
            }
            m.sel.iter_mut().for_each(|s| *s = false);
        }
        Mode::Select => {
            select(m, prev, id);
            m.mode = Mode::Normal;
            return;
        }
        Mode::Copy => {
            save_undo(dp, m);
            let c = dp.slot(prev);
            dp.set_slot(id, c);
        }
        Mode::Exchange => {
            save_undo(dp, m);
            let (a, b) = (dp.slot(prev), dp.slot(id));
            let (ua, ub) = (dp.slot_used(prev), dp.slot_used(id));
            dp.set_slot(prev, b);
            dp.set_slot(id, a);
            // An empty slot moves too, unless it would land in the palette.
            if prev >= dp.n_colors {
                dp.set_used[prev] = ub;
            }
            if id >= dp.n_colors {
                dp.set_used[id] = ua;
            }
        }
        Mode::Spread => {
            save_undo(dp, m);
            spread(dp, prev, id);
        }
        Mode::Delete => {
            save_undo(dp, m);
            // The selected slots and the one clicked; the palette's own
            // slots can't be empty.
            for i in dp.n_colors..MAX_COLORS {
                if m.sel[i] || i == id {
                    dp.set_used[i] = false;
                }
            }
            m.sel.iter_mut().for_each(|s| *s = false);
        }
        Mode::Range => {
            let n = dp.n_colors;
            if prev < n && id < n {
                let r = &mut dp.ranges[m.range];
                r.low = prev.min(id) as u8;
                r.high = prev.max(id) as u8;
            }
        }
    }
    m.mode = Mode::Normal;
    choose(dp, m, id, but);
}

fn select(m: &mut Mixer, a: usize, b: usize) {
    m.sel[a.min(b)..=a.max(b)].fill(true);
}

fn set_slider(dp: &mut Dp, m: &mut Mixer, i: usize, lx: i32) {
    let r = slider_rect(i);
    let v = (((lx - r.x) * 255 + r.w / 2) / r.w).clamp(0, 255);
    let c = dp.slot(m.cur);
    let (red, g, b) = (palette::red(c), palette::green(c), palette::blue(c));
    let c = match i {
        0 => palette::rgb(v as u8, g, b),
        1 => palette::rgb(red, v as u8, b),
        2 => palette::rgb(red, g, v as u8),
        _ => {
            match i {
                3 => m.hsv.h = v.min(255),
                4 => m.hsv.s = v,
                _ => m.hsv.v = v,
            }
            dp.set_slot(m.cur, palette::hsv_to_rgb(m.hsv));
            return;
        }
    };
    dp.set_slot(m.cur, c);
    m.hsv = palette::rgb_to_hsv(c);
}

fn speed_index(rate: i32) -> i32 {
    if rate <= 0 { 0 } else { index_from_rate(rate) + 1 }
}

fn set_speed(dp: &mut Dp, m: &Mixer, lx: i32) {
    let idx = ((lx - SPEED.x) * 64 + SPEED.w / 2) / SPEED.w;
    dp.ranges[m.range].rate = match idx.clamp(0, 64) {
        0 => 0,
        i => rate_from_index(i - 1),
    };
}

/// The wells' blend across the mixing area.
fn fill_from_wells(m: &mut Mixer) {
    let [Some(a), Some(b)] = m.wells else { return };
    let (a, b) = (rgb_f(a), rgb_f(b));
    for x in 0..AREA.w {
        let t = x as f32 / (AREA.w - 1) as f32;
        let c = f_rgb([0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t));
        for y in 0..AREA.h {
            m.area[(y * AREA.w + x) as usize] = c;
        }
    }
}

const BRUSH_R: i32 = 9;

/// One dab of wet paint: the brush lays down its load and picks up some
/// of what is under it, so colors blend as they are pushed around.
fn dab(m: &mut Mixer, load: &mut [f32; 3], cx: i32, cy: i32) {
    let mut sum = [0f32; 3];
    let mut wsum = 0f32;
    for y in (cy - BRUSH_R).max(0)..(cy + BRUSH_R + 1).min(AREA.h) {
        for x in (cx - BRUSH_R).max(0)..(cx + BRUSH_R + 1).min(AREA.w) {
            let d = (((x - cx) * (x - cx) + (y - cy) * (y - cy)) as f32).sqrt();
            if d > BRUSH_R as f32 {
                continue;
            }
            let w = 1.0 - d / (BRUSH_R as f32 + 1.0);
            let i = (y * AREA.w + x) as usize;
            let under = rgb_f(m.area[i]);
            for k in 0..3 {
                sum[k] += under[k] * w;
            }
            wsum += w;
            let a = 0.45 * w;
            m.area[i] = f_rgb([0, 1, 2].map(|k| under[k] + (load[k] - under[k]) * a));
        }
    }
    if wsum > 0.0 {
        for k in 0..3 {
            load[k] += (sum[k] / wsum - load[k]) * 0.12;
        }
    }
}

fn paint_to(m: &mut Mixer, load: &mut [f32; 3], from: (i32, i32), to: (i32, i32)) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let steps = (dx.abs().max(dy.abs()) / 2).max(1);
    for s in 1..=steps {
        dab(m, load, from.0 + dx * s / steps, from.1 + dy * s / steps);
    }
}

/// Handles the mouse; false closes the mixer.
fn mouse(dp: &mut Dp, m: &mut Mixer, why: Why, but: u8, x: i32, y: i32) -> bool {
    let (lx, ly) = (x - m.x, y - m.y);
    match why {
        Why::Down => {
            if ly < TITLE_H && !hit(CLOSE, lx, ly) {
                m.drag = Some(Drag::Title(lx, ly));
                return true;
            }
            for i in 0..6 {
                if hit(grow(slider_rect(i), 6, 4), lx, ly) {
                    save_undo(dp, m);
                    m.drag = Some(Drag::Slider(i));
                    set_slider(dp, m, i, lx);
                    return true;
                }
            }
            if hit(grow(SPEED, 6, 4), lx, ly) {
                m.drag = Some(Drag::Speed);
                set_speed(dp, m, lx);
                return true;
            }
            if let Some(id) = slot_at(lx, ly) {
                click_slot(dp, m, id, but, dp.shift, dp.alt);
                return true;
            }
            if hit(AREA, lx, ly) {
                let (ax, ay) = (lx - AREA.x, ly - AREA.y);
                let i = (ay * AREA.w + ax) as usize;
                match m.mode {
                    Mode::Pick => {
                        save_undo(dp, m);
                        let c = m.area[i];
                        let cur = m.cur;
                        dp.set_slot(cur, c);
                        m.mode = Mode::Normal;
                        choose(dp, m, cur, 1);
                    }
                    Mode::Copy => {
                        let c = dp.slot(m.cur);
                        m.area.fill(c);
                        m.mode = Mode::Normal;
                    }
                    _ => {
                        let mut load = rgb_f(dp.slot(m.cur));
                        dab(m, &mut load, ax, ay);
                        m.drag = Some(Drag::Paint(load, (ax, ay)));
                    }
                }
                return true;
            }
            for (k, well) in [WELL_L, WELL_R].iter().enumerate() {
                if hit(*well, lx, ly) {
                    m.wells[k] = Some(dp.slot(m.cur));
                    fill_from_wells(m);
                }
            }
            true
        }
        Why::Moved | Why::Looped => {
            match m.drag {
                Some(Drag::Title(gx, gy)) => {
                    m.x = (x - gx).clamp(-W + 60, dp.sw() - 60);
                    m.y = (y - gy).clamp(MBAR_H, dp.sh() - TITLE_H);
                }
                Some(Drag::Slider(i)) => set_slider(dp, m, i, lx),
                Some(Drag::Speed) => set_speed(dp, m, lx),
                Some(Drag::Paint(mut load, last)) => {
                    let p = ((lx - AREA.x).clamp(0, AREA.w - 1), (ly - AREA.y).clamp(0, AREA.h - 1));
                    if p != last {
                        paint_to(m, &mut load, last, p);
                    }
                    m.drag = Some(Drag::Paint(load, p));
                }
                None => {}
            }
            true
        }
        Why::Up => {
            if m.drag.take().is_some() {
                return true;
            }
            if hit(CLOSE, lx, ly) {
                dp.mixer_shown = false;
                return true;
            }
            if hit(CANCEL, lx, ly) {
                dp.load_set(m.orig);
                dp.ranges = m.orig_ranges;
                return false;
            }
            if hit(OK, lx, ly) {
                return false;
            }
            if hit(REVERSE, lx, ly) {
                let r = &mut dp.ranges[m.range];
                r.reverse = !r.reverse;
            }
            for i in 0..MAX_CYCLES {
                if hit(range_button(i), lx, ly) {
                    m.range = i;
                    dp.set_cur_range(i);
                }
            }
            for (k, (_, r)) in BUTTONS.iter().enumerate() {
                if !hit(*r, lx, ly) {
                    continue;
                }
                match k {
                    6 => {
                        // Scale: old 4-bit colors (0–15 a gun, stored as
                        // 0x00–0xF0) to the full 0–255.
                        save_undo(dp, m);
                        for i in 0..MAX_COLORS {
                            if dp.slot_used(i) {
                                let c = dp.colors[i];
                                if c & 0x0f0f0f == 0 {
                                    dp.set_color(i, c | c >> 4);
                                }
                            }
                        }
                    }
                    7 => {
                        if let Some(u) = m.undo {
                            m.undo = Some(dp.set_state());
                            dp.load_set(u);
                        }
                    }
                    8 => {
                        dp.load_set(m.orig);
                        dp.ranges = m.orig_ranges;
                    }
                    _ => m.mode = if m.mode == MODES[k] { Mode::Normal } else { MODES[k] },
                }
                m.hsv = palette::rgb_to_hsv(dp.slot(m.cur));
            }
            true
        }
    }
}

/// Draws the mixer.
pub fn draw(s: &mut Screen, dp: &Dp) {
    let Some(m) = dp.mixer.as_ref().filter(|_| dp.mixer_shown) else { return };
    let r = m.rect();
    window(s, r, "Color Mixer");
    let at = |b: Rect| Rect::new(r.x + b.x, r.y + b.y, b.w, b.h);
    s.text_in("×", at(CLOSE), TEXT);

    // The Color Set: palette slots edged white at the top and left, the
    // spare ones light blue; empty ones checked.
    let gw = 16 * CELL;
    let mut px = vec![0xd4d4d4u32; (gw * gw) as usize];
    let cur_range = dp.ranges[m.range];
    for i in 0..MAX_COLORS {
        let c = cell(i);
        let (ox, oy) = (c.x - GRID_X, c.y - GRID_Y);
        let used = dp.slot_used(i);
        let col = dp.colors[i];
        for y in 1..CELL {
            for x in 1..CELL {
                let v = if used {
                    col
                } else if ((x / 4) + (y / 4)) % 2 == 0 {
                    0xffffff
                } else {
                    0xcccccc
                };
                px[((oy + y) * gw + ox + x) as usize] = v;
            }
        }
        if used {
            let edge = if i < dp.n_colors { 0xffffff } else { 0x8fc0ff };
            for k in 1..CELL {
                px[((oy + 1) * gw + ox + k) as usize] = edge;
                px[((oy + k) * gw + ox + 1) as usize] = edge;
            }
        }
        // The current range, as a bar along the cell's foot.
        if cur_range.is_set() && (cur_range.low as usize..=cur_range.high as usize).contains(&i) {
            for x in 3..CELL - 2 {
                px[((oy + CELL - 3) * gw + ox + x) as usize] = 0x202020;
                px[((oy + CELL - 2) * gw + ox + x) as usize] = 0xffffff;
            }
        }
        if m.sel[i] {
            for y in 4..CELL - 3 {
                for x in 4..CELL - 3 {
                    if (x + y) % 2 == 0 {
                        px[((oy + y) * gw + ox + x) as usize] = 0xffffff;
                    } else {
                        px[((oy + y) * gw + ox + x) as usize] = 0x000000;
                    }
                }
            }
        }
    }
    // The current slot: a dark frame inside a white one.
    let c = cell(m.cur);
    let (ox, oy) = (c.x - GRID_X, c.y - GRID_Y);
    for k in 0..=CELL {
        for (x, y, v) in [
            (ox + k, oy, 0x000000),
            (ox + k, oy + CELL, 0x000000),
            (ox, oy + k, 0x000000),
            (ox + CELL, oy + k, 0x000000),
            (ox + k, oy + 1, 0xffffff),
            (ox + k, oy + CELL - 1, 0xffffff),
            (ox + 1, oy + k, 0xffffff),
            (ox + CELL - 1, oy + k, 0xffffff),
        ] {
            if x >= 0 && y >= 0 && x < gw && y < gw {
                px[(y * gw + x) as usize] = v;
            }
        }
    }
    s.picture(Rect::new(r.x + GRID_X, r.y + GRID_Y, gw, gw), px);
    // The palette's end, marked under the grid.
    s.text(
        &format!("Palette: slots 0–{}", dp.n_colors - 1),
        r.x + GRID_X,
        r.y + GRID_Y + gw + 16,
        DISABLED,
    );

    // The current color, large, and what it is.
    let sample = at(SAMPLE);
    s.picture(sample, vec![dp.slot(m.cur); (sample.w * sample.h) as usize]);
    s.frame(grow(sample, 1, 1), BORDER);
    let what = if m.cur < dp.n_colors {
        format!("Color {}", m.cur)
    } else if dp.slot_used(m.cur) && dp.rgb {
        format!("Slot {}: spare", m.cur)
    } else if dp.slot_used(m.cur) {
        format!(
            "Slot {}: spare, paints as color {}",
            m.cur,
            palette::nearest(&dp.colors, dp.n_colors, dp.slot(m.cur))
        )
    } else {
        format!("Slot {}: empty", m.cur)
    };
    s.text(&what, r.x + SAMPLE.x, r.y + SAMPLE.y + SAMPLE.h + 16, TEXT);

    let c = dp.slot(m.cur);
    let vals = [
        palette::red(c) as i32,
        palette::green(c) as i32,
        palette::blue(c) as i32,
        m.hsv.h,
        m.hsv.s,
        m.hsv.v,
    ];
    for i in 0..6 {
        let sr = at(slider_rect(i));
        s.text(SLIDER_NAMES[i], r.x + SAMPLE.x, sr.y + 11, TEXT);
        hslider(s, sr, vals[i], 255);
        s.text(&shown(i, vals[i]), sr.right() + 12, sr.y + 11, TEXT);
    }
    for (k, (label, b)) in BUTTONS.iter().enumerate() {
        let on = MODES[k] != Mode::Normal && m.mode == MODES[k];
        button(s, label, at(*b), on, false);
    }

    // The mixing area and its wells.
    let area = at(AREA);
    s.picture(area, m.area.clone());
    s.frame(grow(area, 1, 1), BORDER);
    for (k, w) in [WELL_L, WELL_R].iter().enumerate() {
        let wr = at(*w);
        match m.wells[k] {
            Some(c) => s.picture(wr, vec![c; (wr.w * wr.h) as usize]),
            None => {
                s.fill_rect(wr, crate::screen::BUTTON);
                s.text_in("+", wr, DISABLED);
            }
        }
        s.frame(grow(wr, 1, 1), BORDER);
    }

    // The ranges.
    for i in 0..MAX_CYCLES {
        let lbl = ["1", "2", "3", "4", "5", "6", "7", "8"][i];
        button(s, lbl, at(range_button(i)), m.range == i, false);
    }
    button(s, "Reverse", at(REVERSE), dp.ranges[m.range].reverse, false);
    let sp = at(SPEED);
    s.text("Speed", sp.x - 48, sp.y + 11, TEXT);
    hslider(s, sp, speed_index(dp.ranges[m.range].rate), 64);

    button(s, "Cancel", at(CANCEL), false, false);
    button(s, "OK", at(OK), false, true);
    let hint = match m.mode {
        Mode::Normal => "Paint in the mixing area; click a well to drop the color in",
        _ => "",
    };
    s.text(hint, r.x + 16, r.y + H - 22, DISABLED);
}
