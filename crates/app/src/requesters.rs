//! Dialogs: the palette tool (PALETTE.C, DOPALETT.C), the symmetry
//! requester (SYMREQ.C), DeluxePaint V's Fill Type requester and messages.

use dpaint_engine::Rect;
use dpaint_engine::cycle::{MAX_CYCLES, Range};
use dpaint_engine::filltype::{Dither, FillStyle, FillType, Gradient};
use dpaint_engine::palette::{self, Hsv, MAX_COLORS, Rgb};

use crate::dp::{Dp, Key, MBAR_H, Why};
use crate::forms::{self, FormReq, Outcome};
use crate::screen::{
    STENCIL, ACCENT, ACCENT_TEXT, BAR, BORDER, BUTTON, DARK, DISABLED, FACE, SHADOW, Screen, TEXT, WHITE,
};
use crate::text;

/// A range's speed on the palette's slider, 0..=63, logarithmic
/// (`rateFromIndex`).
pub fn rate_from_index(i: i32) -> i32 {
    let i = i + 1;
    let base = 1 << ((i >> 3) + 5);
    base + ((i & 7) * base) / 8
}

/// The inverse (`indexFromRate`).
pub fn index_from_rate(n: i32) -> i32 {
    for j in (0..16).rev() {
        let hibit = 1 << j;
        if n & hibit != 0 {
            let m = n - hibit;
            return ((j - 5) * 8 + (m * 8) / hibit - 1).clamp(0, 63);
        }
    }
    0
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PalMode {
    Normal,
    Spread,
    Exchange,
    Copy,
    Range,
}

pub struct PaletteReq {
    x: i32,
    y: i32,
    cur: usize,
    mode: PalMode,
    range: usize,
    hsv: Hsv,
    undo: [Rgb; MAX_COLORS],
    orig: [Rgb; MAX_COLORS],
    orig_ranges: [Range; MAX_CYCLES],
    drag: Option<usize>,
}

#[derive(Clone, Copy)]
pub struct FillReq {
    x: i32,
    y: i32,
    fill: FillType,
    range: usize,
    drag: bool,
}

pub struct SymReq {
    x: i32,
    y: i32,
    n: i32,
    mirror: bool,
}

pub enum Requester {
    Palette(PaletteReq),
    Symmetry(SymReq),
    Fill(FillReq),
    Form(FormReq),
    Stencil(StencilReq),
    Message(String, String),
    /// An "Are you sure?" dialog (`confirm.rs`).
    Confirm(crate::confirm::ConfirmReq),
    /// Anim ▸ Move (`movereq.rs`).
    Move(Box<crate::movereq::MoveReq>),
    /// Anim ▸ Camera Move (`camera.rs`).
    Camera(Box<crate::camera::CamReq>),
}

/// The Make Stencil requester: the colors to protect.
pub struct StencilReq {
    x: i32,
    y: i32,
    locked: [bool; 256],
}

fn st_w(n: usize) -> i32 {
    let (cols, _, w, _) = swatch_grid(n);
    (ST_GRID.0 + cols * w + 210).max(420)
}
const ST_GRID: (i32, i32) = (18, 44);

fn stencil_h(n: usize) -> i32 {
    let (_, rows, _, h) = swatch_grid(n);
    ST_GRID.1 + rows * h + 100
}

fn stencil_swatch(n: usize, i: usize) -> Rect {
    let (_, rows, w, h) = swatch_grid(n);
    let i = i as i32;
    Rect::new(ST_GRID.0 + (i / rows) * w, ST_GRID.1 + (i % rows) * h, w, h)
}

fn stencil_buttons(n: usize) -> [(&'static str, Rect); 4] {
    let h = stencil_h(n);
    [
        ("Clear", Rect::new(18, h - 38, 70, 24)),
        ("Invert", Rect::new(94, h - 38, 70, 24)),
        ("Cancel", Rect::new(st_w(n) - 184, h - 38, 80, 24)),
        ("Make", Rect::new(st_w(n) - 96, h - 38, 80, 24)),
    ]
}

// The Fill Type dialog's layout.
const FILL_W: i32 = 444;
const FILL_H: i32 = 356;
const FILL_STYLES: [(&str, FillStyle); 4] = [
    ("Solid", FillStyle::Solid),
    ("Brush", FillStyle::Brush),
    ("Wrap", FillStyle::Wrap),
    ("Pattern", FillStyle::Pattern),
];
const DITHERS: [(&str, Dither); 4] = [
    ("None", Dither::None),
    ("Random", Dither::Random),
    ("Pattern", Dither::Pattern),
    ("Smooth", Dither::Smooth),
];
const FILL_RANDOM: Rect = Rect {
    x: 100,
    y: 274,
    w: 200,
    h: 14,
};
const FILL_CANCEL: Rect = Rect {
    x: FILL_W - 184,
    y: FILL_H - 38,
    w: 80,
    h: 24,
};
const FILL_OK: Rect = Rect {
    x: FILL_W - 96,
    y: FILL_H - 38,
    w: 80,
    h: 24,
};

fn fill_style_rect(i: usize) -> Rect {
    Rect::new(100 + i as i32 * 84, 44, 78, 24)
}
fn gradient_rect(i: usize) -> Rect {
    let (col, row) = ((i % 4) as i32, (i / 4) as i32);
    Rect::new(100 + col * 84, 84 + row * 30, 78, 24)
}
fn fill_range_rect(i: usize) -> Rect {
    Rect::new(100 + i as i32 * 30, 156, 26, 24)
}
const FILL_STRIP: Rect = Rect {
    x: 100,
    y: 190,
    w: 330,
    h: 20,
};
fn dither_rect(i: usize) -> Rect {
    Rect::new(100 + i as i32 * 84, 234, 78, 24)
}

// The palette dialog's layout, relative to its top-left corner. The
// controls are PALETTE.C's, arranged as a modern dialog.
const PAL_H: i32 = 330;
const TITLE_H: i32 = 30;
const SL_X: i32 = 44;
const SL_W: i32 = 176;
const SL_Y: i32 = 46;
const SL_DY: i32 = 24;
const SL_H: i32 = 14;
const SW_X: i32 = 266;
const SW_Y: i32 = 46;
const SPEED: Rect = Rect {
    x: 76,
    y: 262,
    w: 144,
    h: SL_H,
};
const SLIDER_MAX: [i32; 6] = [255; 6];
const SLIDER_NAMES: [&str; 6] = ["R", "G", "B", "H", "S", "V"];

fn slider_rect(i: usize) -> Rect {
    Rect::new(SL_X, SL_Y + i as i32 * SL_DY, SL_W, SL_H)
}

/// The swatch grid for n colors: columns, rows and cell size. Colors run
/// down the columns, as in DeluxePaint's panel.
fn swatch_grid(n: usize) -> (i32, i32, i32, i32) {
    match n {
        0..=32 => (((n + 7) / 8) as i32, n.min(8) as i32, 34, 17),
        64 => (8, 8, 20, 17),
        128 => (16, 8, 16, 17),
        _ => (16, 16, 16, 9),
    }
}

fn swatch_rect(n: usize, i: usize) -> Rect {
    let (_, rows, w, h) = swatch_grid(n);
    let i = i as i32;
    Rect::new(SW_X + (i / rows) * w, SW_Y + (i % rows) * h, w, h)
}

/// The dialog's width for n colors.
fn pal_w(n: usize) -> i32 {
    let (cols, _, w, _) = swatch_grid(n);
    (SW_X + (cols * w).max(136) + 18).max(420)
}

struct Button {
    label: &'static str,
    r: Rect,
}

const RANGE_BUT: usize = 4;
const REV_BUT: usize = 12;
const CANCEL_BUT: usize = 13;
const UNDO_BUT: usize = 14;
const OK_BUT: usize = 15;
const RANGE_LABELS: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "8"];

fn pal_buttons(n: usize) -> Vec<Button> {
    let w = pal_w(n);
    let b = |label, x, y, w| Button {
        label,
        r: Rect::new(x, y, w, 24),
    };
    let mut v = vec![
        b("Spread", 16, 194, 72),
        b("Exchange", 94, 194, 80),
        b("Copy", 180, 194, 60),
        b("Range", 16, 228, 60),
    ];
    for (i, l) in RANGE_LABELS.iter().enumerate() {
        v.push(b(l, 82 + i as i32 * 27, 228, 24));
    }
    v.push(b("Reverse", 262, 258, 70));
    v.push(b("Cancel", w - 268, PAL_H - 38, 80));
    v.push(b("Undo", w - 182, PAL_H - 38, 80));
    v.push(b("OK", w - 96, PAL_H - 38, 80));
    v
}

// The symmetry dialog.
const SYM_W: i32 = 280;
const SYM_H: i32 = 170;
const SYM_CYCLIC: Rect = Rect {
    x: 20,
    y: 48,
    w: 116,
    h: 26,
};
const SYM_MIRROR: Rect = Rect {
    x: 144,
    y: 48,
    w: 116,
    h: 26,
};
const SYM_MINUS: Rect = Rect {
    x: 120,
    y: 88,
    w: 28,
    h: 24,
};
const SYM_PLUS: Rect = Rect {
    x: 196,
    y: 88,
    w: 28,
    h: 24,
};
const SYM_CANCEL: Rect = Rect {
    x: SYM_W - 184,
    y: SYM_H - 38,
    w: 80,
    h: 24,
};
const SYM_OK: Rect = Rect {
    x: SYM_W - 96,
    y: SYM_H - 38,
    w: 80,
    h: 24,
};

impl Requester {
    pub fn palette(dp: &Dp) -> Requester {
        let cur = dp.ps.fg as usize;
        let (x, y) = centered(dp, pal_w(dp.n_colors), PAL_H);
        Requester::Palette(PaletteReq {
            x,
            y,
            cur,
            mode: PalMode::Normal,
            range: dp.cur_range,
            hsv: palette::rgb_to_hsv(dp.colors[cur]),
            undo: dp.colors,
            orig: dp.colors,
            orig_ranges: dp.ranges,
            drag: None,
        })
    }

    pub fn symmetry(dp: &Dp) -> Requester {
        let (x, y) = centered(dp, SYM_W, SYM_H);
        Requester::Symmetry(SymReq {
            x,
            y,
            n: dp.sym.n,
            mirror: dp.sym.mirror,
        })
    }

    pub fn fill(dp: &Dp) -> Requester {
        let (x, y) = centered(dp, FILL_W, FILL_H);
        Requester::Fill(FillReq {
            x,
            y,
            fill: dp.fill_type,
            range: dp.cur_range,
            drag: false,
        })
    }

    pub fn make_stencil(dp: &Dp) -> Requester {
        let (x, y) = centered(dp, st_w(dp.n_colors), stencil_h(dp.n_colors));
        Requester::Stencil(StencilReq {
            x,
            y,
            locked: dp.stencil_colors.as_deref().copied().unwrap_or([false; 256]),
        })
    }

    pub fn message(a: &str, b: &str) -> Requester {
        Requester::Message(a.trim().into(), b.trim().into())
    }
}

/// A dialog's position, centered over the painting area.
pub(crate) fn centered(dp: &Dp, w: i32, h: i32) -> (i32, i32) {
    let mb = dp.main_box();
    (
        (mb.x + (mb.w - w) / 2).max(0),
        (mb.y + (mb.h - h) / 2).max(MBAR_H),
    )
}

fn message_rect(dp: &Dp, a: &str, b: &str) -> Rect {
    let w = (text::width(a).max(text::width(b)) + 48).max(260);
    let (x, y) = centered(dp, w, 120);
    Rect::new(x, y, w, 120)
}

pub(crate) fn button(s: &mut Screen, label: &str, r: Rect, on: bool, default: bool) {
    let (bg, fg) = if on || default {
        (ACCENT, ACCENT_TEXT)
    } else {
        (BUTTON, TEXT)
    };
    s.fill_rect(r, bg);
    s.frame(r, if on || default { ACCENT } else { BORDER });
    s.text_in(label, r, fg);
}

/// A dialog window with its title.
pub(crate) fn window(s: &mut Screen, r: Rect, title: &str) {
    s.begin_layer(Rect::new(r.x, r.y, r.w + 2, r.h + 2));
    s.popup(r, FACE);
    s.fill_rect(Rect::new(r.x + 1, r.y + 1, r.w - 2, TITLE_H - 1), BAR);
    s.fill_rect(Rect::new(r.x + 1, r.y + TITLE_H, r.w - 2, 1), BORDER);
    s.text(title, r.x + 14, r.y + (TITLE_H + text::ASCENT) / 2, TEXT);
}

pub(crate) fn hslider(s: &mut Screen, r: Rect, v: i32, max: i32) {
    s.fill_rect(Rect::new(r.x, r.y + r.h / 2 - 2, r.w, 4), BORDER);
    let fill = (r.w * v / max.max(1)).clamp(0, r.w);
    s.fill_rect(Rect::new(r.x, r.y + r.h / 2 - 2, fill, 4), ACCENT);
    let kx = r.x + fill - 5;
    s.fill_rect(Rect::new(kx, r.y, 10, r.h), WHITE);
    s.frame(Rect::new(kx, r.y, 10, r.h), SHADOW);
}

/// Draws the open requester.
pub fn draw(s: &mut Screen, dp: &Dp) {
    match &dp.requester {
        None => {}
        Some(Requester::Palette(p)) => draw_palette(s, dp, p),
        Some(Requester::Fill(f)) => draw_fill(s, dp, f),
        Some(Requester::Form(f)) => forms::draw(s, f),
        Some(Requester::Stencil(q)) => draw_stencil(s, dp, q),
        Some(Requester::Symmetry(q)) => {
            let r = Rect::new(q.x, q.y, SYM_W, SYM_H);
            window(s, r, "Symmetry");
            let at = |b: Rect| Rect::new(r.x + b.x, r.y + b.y, b.w, b.h);
            button(s, "Cyclic", at(SYM_CYCLIC), !q.mirror, false);
            button(s, "Mirror", at(SYM_MIRROR), q.mirror, false);
            s.text("Order:", r.x + 20, r.y + 104, TEXT);
            button(s, "−", at(SYM_MINUS), false, false);
            let nb = Rect::new(r.x + 152, r.y + 88, 40, 24);
            s.fill_rect(nb, WHITE);
            s.frame(nb, BORDER);
            s.text_in(&q.n.to_string(), nb, TEXT);
            button(s, "+", at(SYM_PLUS), false, false);
            button(s, "Cancel", at(SYM_CANCEL), false, false);
            button(s, "OK", at(SYM_OK), false, true);
        }
        Some(Requester::Confirm(c)) => crate::confirm::draw(s, dp, c),
        Some(Requester::Move(m)) => crate::movereq::draw(s, dp, m),
        Some(Requester::Camera(c)) => crate::camera::draw(s, c),
        Some(Requester::Message(a, b)) => {
            let r = message_rect(dp, a, b);
            window(s, r, "DeluxePaint");
            s.text(a, r.x + 20, r.y + TITLE_H + 26, TEXT);
            s.text(b, r.x + 20, r.y + TITLE_H + 44, TEXT);
            let ok = Rect::new(r.right() - 96, r.bottom() - 36, 80, 24);
            button(s, "OK", ok, false, true);
        }
    }
}

fn draw_palette(s: &mut Screen, dp: &Dp, p: &PaletteReq) {
    let n = dp.n_colors;
    let r = Rect::new(p.x, p.y, pal_w(n), PAL_H);
    window(s, r, "Color Palette");
    let at = |b: Rect| Rect::new(r.x + b.x, r.y + b.y, b.w, b.h);
    let c = dp.colors[p.cur];
    let vals = [
        palette::red(c) as i32,
        palette::green(c) as i32,
        palette::blue(c) as i32,
        p.hsv.h,
        p.hsv.s,
        p.hsv.v,
    ];
    for i in 0..6 {
        let sr = at(slider_rect(i));
        s.text(SLIDER_NAMES[i], r.x + 18, sr.y + 11, TEXT);
        hslider(s, sr, vals[i], SLIDER_MAX[i]);
        s.text(&vals[i].to_string(), sr.right() + 10, sr.y + 11, TEXT);
    }
    // The palette swatches.
    for i in 0..n {
        let sw = at(swatch_rect(n, i));
        s.fill_rect(Rect::new(sw.x + 1, sw.y + 1, sw.w - 2, sw.h - 2), i as u8);
    }
    // The current range, marked beside its colors.
    let rg = dp.ranges[p.range];
    if rg.high > rg.low {
        for i in rg.low as usize..=(rg.high as usize).min(n - 1) {
            let sw = at(swatch_rect(n, i));
            let h = (sw.h - 8).max(3);
            let y = sw.y + (sw.h - h) / 2;
            s.fill_rect(Rect::new(sw.x + 2, y, 3, h), DARK);
            s.fill_rect(Rect::new(sw.x + 3, y + 1, 1, h - 2), WHITE);
        }
    }
    let cur = at(swatch_rect(n, p.cur));
    s.frame(cur, DARK);
    s.frame(Rect::new(cur.x + 1, cur.y + 1, cur.w - 2, cur.h - 2), WHITE);
    // The current color, large, under the swatches.
    let (cols, _, cw, _) = swatch_grid(n);
    let big = Rect::new(r.x + SW_X, r.y + 194, (cols * cw).max(136), 24);
    s.fill_rect(big, p.cur as u8);
    s.frame(big, BORDER);
    for (i, b) in pal_buttons(n).iter().enumerate() {
        let on = match i {
            0 => p.mode == PalMode::Spread,
            1 => p.mode == PalMode::Exchange,
            2 => p.mode == PalMode::Copy,
            3 => p.mode == PalMode::Range,
            RANGE_BUT..REV_BUT => p.range == i - RANGE_BUT,
            REV_BUT => dp.ranges[p.range].reverse,
            _ => false,
        };
        button(s, b.label, at(b.r), on, i == OK_BUT);
    }
    // Cycling speed of the chosen range.
    let sp = at(SPEED);
    s.text("Speed", r.x + 18, sp.y + 11, TEXT);
    hslider(s, sp, speed_index(dp.ranges[p.range].rate), 64);
    if dp.ranges[p.range].rate == 0 {
        s.text("off", sp.right() + 10, sp.y + 11, DISABLED);
    }
    let hint = match p.mode {
        PalMode::Normal => "",
        PalMode::Range => "Click the other end of the range",
        _ => "Click the second color",
    };
    s.text(hint, r.x + 18, r.bottom() - 21, DISABLED);
}

fn set_from_rgb(dp: &mut Dp, p: &mut PaletteReq, c: Rgb) {
    dp.set_color(p.cur, c);
    p.hsv = palette::rgb_to_hsv(c);
}

/// Picks a palette square, finishing Spread, Ex, Copy or Range
/// (`ResetColor`).
fn pick_color(dp: &mut Dp, p: &mut PaletteReq, id: usize) {
    p.undo = dp.colors;
    let prev = p.cur;
    match p.mode {
        PalMode::Normal => {}
        PalMode::Copy => dp.set_color(id, dp.colors[prev]),
        PalMode::Exchange => {
            let (a, b) = (dp.colors[prev], dp.colors[id]);
            dp.set_color(prev, b);
            dp.set_color(id, a);
        }
        PalMode::Spread => {
            let mut first = palette::rgb_to_hsv(dp.colors[prev]);
            let mut last = palette::rgb_to_hsv(dp.colors[id]);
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
            let lim = id as i32 - prev as i32;
            if lim != 0 {
                let di = lim.signum();
                let mut i = 0;
                while i != lim {
                    let h = (first.h + dh * i / lim).rem_euclid(256);
                    let c = palette::hsv_to_rgb(Hsv {
                        h,
                        s: first.s + ds * i / lim,
                        v: first.v + dv * i / lim,
                    });
                    dp.set_color((prev as i32 + i) as usize, c);
                    i += di;
                }
            }
        }
        PalMode::Range => {
            let r = &mut dp.ranges[p.range];
            r.low = prev.min(id) as u8;
            r.high = prev.max(id) as u8;
        }
    }
    p.mode = PalMode::Normal;
    p.cur = id;
    p.hsv = palette::rgb_to_hsv(dp.colors[id]);
    dp.cp_chg_col(id as u8);
}

fn slider_value(i: usize, x: i32) -> i32 {
    let r = slider_rect(i);
    ((x - r.x) * SLIDER_MAX[i] + r.w / 2) / r.w
}

fn set_slider(dp: &mut Dp, p: &mut PaletteReq, i: usize, x: i32) {
    let v = slider_value(i, x).clamp(0, SLIDER_MAX[i]);
    let c = dp.colors[p.cur];
    match i {
        0 => set_from_rgb(
            dp,
            p,
            palette::rgb(v as u8, palette::green(c), palette::blue(c)),
        ),
        1 => set_from_rgb(
            dp,
            p,
            palette::rgb(palette::red(c), v as u8, palette::blue(c)),
        ),
        2 => set_from_rgb(
            dp,
            p,
            palette::rgb(palette::red(c), palette::green(c), v as u8),
        ),
        _ => {
            match i {
                3 => p.hsv.h = v,
                4 => p.hsv.s = v,
                _ => p.hsv.v = v,
            }
            dp.set_color(p.cur, palette::hsv_to_rgb(p.hsv));
        }
    }
}

/// The speed slider: 0 is off, 1..=64 the logarithmic rates.
fn speed_index(rate: i32) -> i32 {
    if rate <= 0 { 0 } else { index_from_rate(rate) + 1 }
}

fn set_speed(dp: &mut Dp, p: &PaletteReq, x: i32) {
    let idx = ((x - SPEED.x) * 64 + SPEED.w / 2) / SPEED.w;
    dp.ranges[p.range].rate = match idx.clamp(0, 64) {
        0 => 0,
        i => rate_from_index(i - 1),
    };
}

fn close_palette(dp: &mut Dp) {
    dp.set_cyc_paint();
    dp.requester = None;
}

/// The mouse while a requester is open.
pub fn mouse(dp: &mut Dp, why: Why, _but: u8, x: i32, y: i32) {
    let Some(req) = dp.requester.take() else {
        return;
    };
    let mut req = req;
    let mut keep = true;
    match &mut req {
        Requester::Palette(p) => {
            let (lx, ly) = (x - p.x, y - p.y);
            match why {
                Why::Down => {
                    for i in 0..6 {
                        let r = slider_rect(i);
                        if Rect::new(r.x - 6, r.y - 4, r.w + 12, r.h + 8).contains(lx, ly) {
                            p.undo = dp.colors;
                            p.drag = Some(i);
                            set_slider(dp, p, i, lx);
                        }
                    }
                    if Rect::new(SPEED.x - 6, SPEED.y - 4, SPEED.w + 12, SPEED.h + 8)
                        .contains(lx, ly)
                    {
                        p.drag = Some(6);
                        set_speed(dp, p, lx);
                    }
                    let n = dp.n_colors;
                    if let Some(id) = (0..n).find(|&i| swatch_rect(n, i).contains(lx, ly)) {
                        pick_color(dp, p, id);
                    }
                }
                Why::Moved | Why::Looped => match p.drag {
                    Some(6) => set_speed(dp, p, lx),
                    Some(i) => set_slider(dp, p, i, lx),
                    None => {}
                },
                Why::Up => {
                    if p.drag.take().is_none() {
                        for (i, b) in pal_buttons(dp.n_colors).iter().enumerate() {
                            if !b.r.contains(lx, ly) {
                                continue;
                            }
                            match i {
                                0 => p.mode = toggle(p.mode, PalMode::Spread),
                                1 => p.mode = toggle(p.mode, PalMode::Exchange),
                                2 => p.mode = toggle(p.mode, PalMode::Copy),
                                3 => p.mode = toggle(p.mode, PalMode::Range),
                                RANGE_BUT..REV_BUT => {
                                    p.range = i - RANGE_BUT;
                                    dp.set_cur_range(p.range);
                                }
                                REV_BUT => {
                                    let r = &mut dp.ranges[p.range];
                                    r.reverse = !r.reverse;
                                }
                                CANCEL_BUT => {
                                    dp.load_colors(&p.orig);
                                    dp.ranges = p.orig_ranges;
                                    keep = false;
                                }
                                UNDO_BUT => undo_palette(dp, p),
                                _ => keep = false,
                            }
                        }
                    }
                }
            }
            if !keep {
                dp.requester = None;
                close_palette(dp);
                return;
            }
        }
        Requester::Stencil(q) => {
            let (lx, ly) = (x - q.x, y - q.y);
            if why == Why::Up {
                let n = dp.n_colors;
                if let Some(i) = (0..n).find(|&i| stencil_swatch(n, i).contains(lx, ly)) {
                    q.locked[i] = !q.locked[i];
                }
                for (k, (_, r)) in stencil_buttons(n).iter().enumerate() {
                    if r.contains(lx, ly) {
                        match k {
                            0 => q.locked = [false; 256],
                            1 => {
                                for l in q.locked.iter_mut().take(n) {
                                    *l = !*l;
                                }
                            }
                            2 => keep = false,
                            _ => {
                                dp.make_stencil(q.locked);
                                keep = false;
                            }
                        }
                    }
                }
            }
        }
        Requester::Form(f) => match forms::mouse(f, why, x, y) {
            Outcome::Open => {}
            Outcome::Cancel => keep = false,
            Outcome::Ok => {
                dp.apply_form(f, None);
                keep = false;
            }
            Outcome::Action(i) => {
                dp.requester = None;
                dp.apply_form(f, Some(i));
                return;
            }
        },
        Requester::Symmetry(q) => {
            if why == Why::Up {
                let (lx, ly) = (x - q.x, y - q.y);
                if SYM_CYCLIC.contains(lx, ly) {
                    q.mirror = false;
                } else if SYM_MIRROR.contains(lx, ly) {
                    q.mirror = true;
                } else if SYM_MINUS.contains(lx, ly) {
                    q.n = (q.n - 1).max(1);
                } else if SYM_PLUS.contains(lx, ly) {
                    q.n = (q.n + 1).min(40);
                } else if SYM_CANCEL.contains(lx, ly) {
                    keep = false;
                } else if SYM_OK.contains(lx, ly) {
                    dp.sym.n = q.n;
                    dp.sym.mirror = q.mirror;
                    keep = false;
                }
            }
        }
        Requester::Fill(f) => {
            let (lx, ly) = (x - f.x, y - f.y);
            let on_random = Rect::new(
                FILL_RANDOM.x - 6,
                FILL_RANDOM.y - 4,
                FILL_RANDOM.w + 12,
                FILL_RANDOM.h + 8,
            )
            .contains(lx, ly);
            match why {
                Why::Down if on_random && f.fill.dither == Dither::Random => {
                    f.drag = true;
                    set_random(f, lx);
                }
                Why::Moved | Why::Looped if f.drag => set_random(f, lx),
                Why::Up if f.drag => f.drag = false,
                Why::Up => {
                    if let Some(i) = (0..4).find(|&i| fill_style_rect(i).contains(lx, ly)) {
                        f.fill.style = FILL_STYLES[i].1;
                    } else if let Some(i) = (0..7).find(|&i| gradient_rect(i).contains(lx, ly)) {
                        f.fill.style = FillStyle::Range(Gradient::ALL[i]);
                    } else if let Some(i) =
                        (0..MAX_CYCLES).find(|&i| fill_range_rect(i).contains(lx, ly))
                    {
                        f.range = i;
                    } else if let Some(i) = (0..4).find(|&i| dither_rect(i).contains(lx, ly)) {
                        f.fill.dither = DITHERS[i].1;
                    } else if FILL_CANCEL.contains(lx, ly) {
                        keep = false;
                    } else if FILL_OK.contains(lx, ly) {
                        apply_fill(dp, f);
                        keep = false;
                    }
                }
                _ => {}
            }
        }
        Requester::Move(m) => keep = crate::movereq::mouse(dp, m, why, x, y),
        Requester::Camera(c) => keep = crate::camera::mouse(dp, c, why, x, y),
        Requester::Confirm(c) => {
            if let Some(choice) = crate::confirm::mouse(dp, c, why, x, y) {
                let after = c.after;
                dp.requester = None;
                dp.confirmed(after, choice);
                return;
            }
        }
        Requester::Message(a, b) => {
            let ok = message_rect(dp, a, b);
            let ok = Rect::new(ok.right() - 96, ok.bottom() - 36, 80, 24);
            if why == Why::Up && ok.contains(x, y) {
                keep = false;
            }
        }
    }
    if keep {
        dp.requester = Some(req);
    }
}

fn toggle(cur: PalMode, m: PalMode) -> PalMode {
    if cur == m { PalMode::Normal } else { m }
}

fn undo_palette(dp: &mut Dp, p: &mut PaletteReq) {
    let now = dp.colors;
    dp.load_colors(&p.undo);
    p.undo = now;
    p.hsv = palette::rgb_to_hsv(dp.colors[p.cur]);
}

/// Keys while a requester is open.
pub fn key(dp: &mut Dp, k: &Key) {
    if let Some(Requester::Move(_)) = &dp.requester {
        let Some(Requester::Move(mut m)) = dp.requester.take() else { return };
        if crate::movereq::key(dp, &mut m, k) {
            dp.requester = Some(Requester::Move(m));
        }
        return;
    }
    if let Some(Requester::Camera(_)) = &dp.requester {
        let Some(Requester::Camera(mut c)) = dp.requester.take() else { return };
        if crate::camera::key(dp, &mut c, k) {
            dp.requester = Some(Requester::Camera(c));
        }
        return;
    }
    let Some(req) = dp.requester.as_mut() else {
        return;
    };
    match req {
        Requester::Palette(p) => match k {
            Key::Char('u') => {
                let mut p2 = std::mem::replace(
                    p,
                    PaletteReq {
                        x: 0,
                        y: 0,
                        cur: 0,
                        mode: PalMode::Normal,
                        range: 0,
                        hsv: Hsv { h: 0, s: 0, v: 0 },
                        undo: [0; MAX_COLORS],
                        orig: [0; MAX_COLORS],
                        orig_ranges: [Range::default(); MAX_CYCLES],
                        drag: None,
                    },
                );
                undo_palette(dp, &mut p2);
                dp.requester = Some(Requester::Palette(p2));
            }
            Key::Return => close_palette(dp),
            Key::Esc => {
                let (o, r) = (p.orig, p.orig_ranges);
                dp.load_colors(&o);
                dp.ranges = r;
                close_palette(dp);
            }
            _ => {}
        },
        Requester::Stencil(q) => match k {
            Key::Return => {
                let l = q.locked;
                dp.requester = None;
                dp.make_stencil(l);
            }
            Key::Esc => dp.requester = None,
            _ => {}
        },
        Requester::Form(f) => match forms::key(f, k) {
            Outcome::Open => {}
            Outcome::Cancel => dp.requester = None,
            Outcome::Ok | Outcome::Action(_) => {
                if let Some(Requester::Form(f)) = dp.requester.take() {
                    dp.apply_form(&f, None);
                }
            }
        },
        Requester::Symmetry(q) => match k {
            Key::Char(c) if c.is_ascii_digit() => {
                let d = c.to_digit(10).unwrap() as i32;
                q.n = if q.n >= 10 { d } else { q.n * 10 + d }.clamp(1, 40);
            }
            Key::Backspace => q.n = (q.n / 10).max(1),
            Key::Return => {
                dp.sym.n = q.n;
                dp.sym.mirror = q.mirror;
                dp.requester = None;
            }
            Key::Esc => dp.requester = None,
            _ => {}
        },
        Requester::Fill(f) => match k {
            Key::Return => {
                let f = *f;
                apply_fill(dp, &f);
                dp.requester = None;
            }
            Key::Esc => dp.requester = None,
            _ => {}
        },
        Requester::Move(_) | Requester::Camera(_) => {}
        Requester::Confirm(c) => {
            if let Some(choice) = crate::confirm::key(c, k) {
                let after = c.after;
                dp.requester = None;
                dp.confirmed(after, choice);
            }
        }
        Requester::Message(..) => {
            if matches!(k, Key::Return | Key::Esc | Key::Char(' ')) {
                dp.requester = None;
            }
        }
    }
}

fn set_random(f: &mut FillReq, lx: i32) {
    let v = 1 + ((lx - FILL_RANDOM.x) * 9 + FILL_RANDOM.w / 2) / FILL_RANDOM.w;
    f.fill.random = v.clamp(1, 10) as u8;
}

fn apply_fill(dp: &mut Dp, f: &FillReq) {
    dp.fill_type = f.fill;
    dp.set_cur_range(f.range);
}

fn draw_fill(s: &mut Screen, dp: &Dp, f: &FillReq) {
    let r = Rect::new(f.x, f.y, FILL_W, FILL_H);
    window(s, r, "Fill Type");
    let at = |b: Rect| Rect::new(r.x + b.x, r.y + b.y, b.w, b.h);
    let label = |s: &mut Screen, t: &str, y: i32| {
        s.text(t, r.x + 18, r.y + y + 16, TEXT);
    };
    label(s, "Fill", 44);
    for (i, (name, st)) in FILL_STYLES.iter().enumerate() {
        button(s, name, at(fill_style_rect(i)), f.fill.style == *st, false);
    }
    label(s, "Gradient", 84);
    for (i, g) in Gradient::ALL.iter().enumerate() {
        let on = f.fill.style == FillStyle::Range(*g);
        button(s, g.name(), at(gradient_rect(i)), on, false);
    }
    label(s, "Range", 156);
    for i in 0..MAX_CYCLES {
        let rr = at(fill_range_rect(i));
        if dp.ranges[i].is_set() || f.range == i {
            button(s, RANGE_LABELS[i], rr, f.range == i, false);
        } else {
            // An empty range: grayed.
            s.fill_rect(rr, BUTTON);
            s.frame(rr, BORDER);
            s.text_in(RANGE_LABELS[i], rr, DISABLED);
        }
    }
    // The chosen range's colors, or every color when it is empty.
    let rg = dp.ranges[f.range];
    let (lo, hi) = if rg.is_set() {
        (rg.low as i32, rg.high as i32)
    } else {
        (0, dp.n_colors as i32 - 1)
    };
    let strip = at(FILL_STRIP);
    let n = hi - lo + 1;
    for x in 0..strip.w {
        let c = lo + x * n / strip.w;
        s.fill_rect(Rect::new(strip.x + x, strip.y, 1, strip.h), c as u16);
    }
    s.frame(Rect::new(strip.x - 1, strip.y - 1, strip.w + 2, strip.h + 2), BORDER);
    label(s, "Dither", 234);
    for (i, (name, d)) in DITHERS.iter().enumerate() {
        button(s, name, at(dither_rect(i)), f.fill.dither == *d, false);
    }
    let rs = at(FILL_RANDOM);
    if f.fill.dither == Dither::Random {
        s.text("Amount", r.x + 18, rs.y + 11, TEXT);
        hslider(s, rs, f.fill.random as i32 - 1, 9);
        s.text(&f.fill.random.to_string(), rs.right() + 12, rs.y + 11, TEXT);
    }
    let hint = match f.fill.style {
        FillStyle::Range(g) if g.needs_direction() => {
            "After drawing the shape, click to set the direction"
        }
        FillStyle::Brush | FillStyle::Wrap | FillStyle::Pattern => "Fills with the current brush",
        _ => "",
    };
    s.text(hint, r.x + 18, r.y + 306, DISABLED);
    button(s, "Cancel", at(FILL_CANCEL), false, false);
    button(s, "OK", at(FILL_OK), false, true);
}

fn draw_stencil(s: &mut Screen, dp: &Dp, q: &StencilReq) {
    let n = dp.n_colors;
    let r = Rect::new(q.x, q.y, st_w(n), stencil_h(n));
    window(s, r, "Make Stencil");
    let at = |b: Rect| Rect::new(r.x + b.x, r.y + b.y, b.w, b.h);
    for i in 0..n {
        let sw = at(stencil_swatch(n, i));
        s.fill_rect(sw, i as u16);
    }
    // Locked colors get a heavy frame.
    for i in (0..n).filter(|&i| q.locked[i]) {
        let sw = at(stencil_swatch(n, i));
        s.frame(sw, STENCIL);
        s.frame(Rect::new(sw.x + 1, sw.y + 1, sw.w - 2, sw.h - 2), STENCIL);
    }
    let (cols, rows, cw, ch) = swatch_grid(n);
    let gx = r.x + ST_GRID.0 + cols * cw + 16;
    let gy = r.y + ST_GRID.1;
    let count = q.locked.iter().take(n).filter(|&&l| l).count();
    s.text("Click the colors to protect.", gx, gy + 12, TEXT);
    s.text(&format!("{count} locked"), gx, gy + 32, DISABLED);
    let _ = rows * ch;
    for (k, (label, b)) in stencil_buttons(n).iter().enumerate() {
        button(s, label, at(*b), false, k == 3);
    }
}
