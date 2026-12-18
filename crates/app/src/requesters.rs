//! Dialogs: the symmetry requester (SYMREQ.C), DeluxePaint V's Fill Type
//! requester, the Make Stencil requester and messages. The palette tool
//! is the Color Mixer (`mixer.rs`).

use dpaint_engine::Bitmap;
use dpaint_engine::palette::Rgb;
use dpaint_engine::rgbsel::{MAX_TOLERANCE, RgbStencil, STENCIL_TOLERANCE, StencilOp};
use dpaint_engine::Rect;
use dpaint_engine::cycle::MAX_CYCLES;
use dpaint_engine::filltype::{Dither, FillStyle, FillType, Gradient};

use crate::dp::{Dp, Key, MBAR_H, Why};
use crate::forms::{self, FormReq, Outcome};
use crate::screen::{
    STENCIL, ACCENT, ACCENT_TEXT, BAR, BORDER, BUTTON, DISABLED, FACE, SHADOW, Screen, TEXT, WHITE,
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

#[derive(Clone, Copy)]
pub struct FillReq {
    x: i32,
    y: i32,
    fill: FillType,
    range: usize,
    drag: bool,
    /// An RGB picture's flood fill tolerance, and its slider held.
    tol: u8,
    tol_drag: bool,
}

impl FillReq {
    pub fn set_style(&mut self, style: FillStyle) {
        self.fill.style = style;
    }
}

pub struct SymReq {
    x: i32,
    y: i32,
    n: i32,
    mirror: bool,
}

pub enum Requester {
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
    /// Font ▸ Choose Font… (`fontreq.rs`).
    Font(Box<crate::fontreq::FontReq>),
    /// File ▸ New… (`newreq.rs`).
    New(Box<crate::newreq::NewReq>),
    /// A small menu at the pointer (`popup.rs`).
    Popup(Box<crate::popup::Popup>),
}

/// The Make Stencil requester: the colors to protect.
pub struct StencilReq {
    x: i32,
    y: i32,
    locked: [bool; 256],
    /// In an RGB picture: DeluxePaint V's 24-bit requester instead.
    rgb: Option<Box<RgbStencilReq>>,
}

/// The RGB Make Stencil requester: colors clicked in the picture.
pub struct RgbStencilReq {
    st: RgbStencil,
    /// Fine Tune: a click takes in only the color clicked.
    fine: bool,
    /// Show: the stencil so far over the picture.
    show: bool,
    /// The last color clicked, and whether it locked.
    last: Option<(Rgb, bool)>,
    tol_drag: bool,
    preview: Option<Bitmap>,
}

impl StencilReq {
    /// The stencil so far, while Show is on.
    pub fn preview(&self) -> Option<&Bitmap> {
        self.rgb.as_ref().filter(|r| r.show).and_then(|r| r.preview.as_ref())
    }
}

impl RgbStencilReq {
    fn update(&mut self, canvas: &Bitmap) {
        self.preview = self.show.then(|| self.st.mask(canvas));
    }
}

// The RGB Make Stencil requester's layout.
const RST_W: i32 = 420;
const RST_H: i32 = 250;
const RST_SWATCH: Rect = Rect { x: 18, y: 96, w: 44, h: 30 };
const RST_TOL: Rect = Rect { x: 110, y: 150, w: 220, h: 14 };
const RST_FINE: Rect = Rect { x: 18, y: 180, w: 96, h: 24 };
const RST_SHOW: Rect = Rect { x: 120, y: 180, w: 96, h: 24 };
const RST_BUTTONS: [(&str, Rect); 4] = [
    ("Clear", Rect { x: 18, y: RST_H - 38, w: 70, h: 24 }),
    ("Invert", Rect { x: 94, y: RST_H - 38, w: 70, h: 24 }),
    ("Cancel", Rect { x: RST_W - 184, y: RST_H - 38, w: 80, h: 24 }),
    ("Make", Rect { x: RST_W - 96, y: RST_H - 38, w: 80, h: 24 }),
];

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
const FILL_W: i32 = 600;
/// The pattern's sample and its From Brush button.
const FILL_PAT: Rect = Rect { x: 458, y: 70, w: 124, h: 110 };
const FILL_FROM: Rect = Rect { x: 458, y: 186, w: 124, h: 24 };
const FILL_LOADPAT: Rect = Rect { x: 458, y: 216, w: 124, h: 24 };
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
/// An RGB picture's tolerance slider, under Load Pattern.
const FILL_TOL: Rect = Rect { x: 458, y: 274, w: 100, h: 14 };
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

pub(crate) const TITLE_H: i32 = 30;

/// The swatch grid for n colors: columns, rows and cell size. Colors run
/// down the columns, as in DeluxePaint's panel.
fn swatch_grid(n: usize) -> (i32, i32, i32, i32) {
    match n {
        0..=32 => (n.div_ceil(8) as i32, n.min(8) as i32, 34, 17),
        64 => (8, 8, 20, 17),
        128 => (16, 8, 16, 17),
        _ => (16, 16, 16, 9),
    }
}
const RANGE_LABELS: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "8"];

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
            tol: dp.fill_tol,
            tol_drag: false,
        })
    }

    pub fn make_stencil(dp: &Dp) -> Requester {
        if dp.rgb {
            // Beside the picture where there is room, else in the painting
            // area's lower right: the picture must stay free for clicking.
            let mb = dp.main_box();
            let (x, y) = rgb_stencil_place(mb, dp.pic_screen_rect());
            let st = dp.stencil_rgb.clone().unwrap_or(RgbStencil {
                tolerance: STENCIL_TOLERANCE,
                ..Default::default()
            });
            let mut r = RgbStencilReq { st, fine: false, show: false, last: None, tol_drag: false, preview: None };
            r.update(&dp.canvas);
            return Requester::Stencil(StencilReq {
                x,
                y,
                locked: [false; 256],
                rgb: Some(Box::new(r)),
            });
        }
        let (x, y) = centered(dp, st_w(dp.n_colors), stencil_h(dp.n_colors));
        Requester::Stencil(StencilReq {
            x,
            y,
            locked: dp.stencil_colors.as_deref().copied().unwrap_or([false; 256]),
            rgb: None,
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
        Some(Requester::Font(f)) => crate::fontreq::draw(s, dp, f),
        Some(Requester::New(q)) => crate::newreq::draw(s, q),
        Some(Requester::Popup(p)) => crate::popup::draw(s, p),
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

/// The mouse while a requester is open.
pub fn mouse(dp: &mut Dp, why: Why, but: u8, x: i32, y: i32) {
    let Some(req) = dp.requester.take() else {
        return;
    };
    let mut req = req;
    let mut keep = true;
    match &mut req {
        Requester::Stencil(q) if q.rgb.is_some() => {
            keep = rgb_stencil_mouse(dp, q, why, but, x, y);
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
            let on_tol = Rect::new(FILL_TOL.x - 6, FILL_TOL.y - 4, FILL_TOL.w + 12, FILL_TOL.h + 8).contains(lx, ly);
            let set_tol = |f: &mut FillReq, lx: i32| {
                let v = ((lx - FILL_TOL.x) * MAX_TOLERANCE as i32 + FILL_TOL.w / 2) / FILL_TOL.w;
                f.tol = v.clamp(0, MAX_TOLERANCE as i32) as u8;
            };
            match why {
                Why::Down if on_random && f.fill.dither == Dither::Random => {
                    f.drag = true;
                    set_random(f, lx);
                }
                Why::Down if on_tol && dp.rgb => {
                    f.tol_drag = true;
                    set_tol(f, lx);
                }
                Why::Moved | Why::Looped if f.drag => set_random(f, lx),
                Why::Moved | Why::Looped if f.tol_drag => set_tol(f, lx),
                Why::Up if f.drag => f.drag = false,
                Why::Up if f.tol_drag => f.tol_drag = false,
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
                    } else if FILL_FROM.contains(lx, ly) {
                        if let Some(b) = &dp.brush {
                            dp.fill_pattern = Some(b.clone());
                            f.fill.style = FillStyle::Pattern;
                        }
                    } else if FILL_LOADPAT.contains(lx, ly) {
                        dp.requests.push(crate::dp::Request::LoadPattern);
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
        Requester::Font(f) => keep = crate::fontreq::mouse(dp, f, why, x, y),
        Requester::Popup(p) => keep = crate::popup::mouse(dp, p, why, x, y),
        Requester::New(q) => match crate::newreq::mouse(q, why, x, y) {
            crate::newreq::Outcome::Open => {}
            crate::newreq::Outcome::Cancel => keep = false,
            crate::newreq::Outcome::Create(s) => {
                dp.requester = None;
                dp.new_settings = s;
                dp.guarded(crate::confirm::After::NewPicture);
                return;
            }
        },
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

/// Keys while a requester is open.
pub fn key(dp: &mut Dp, k: &Key) {
    if let Some(Requester::Move(_)) = &dp.requester {
        let Some(Requester::Move(mut m)) = dp.requester.take() else { return };
        if crate::movereq::key(dp, &mut m, k) {
            dp.requester = Some(Requester::Move(m));
        }
        return;
    }
    if let Some(Requester::Font(_)) = &dp.requester {
        let Some(Requester::Font(mut f)) = dp.requester.take() else { return };
        if crate::fontreq::key(dp, &mut f, k) && dp.requester.is_none() {
            dp.requester = Some(Requester::Font(f));
        }
        return;
    }
    if let Some(Requester::New(q)) = dp.requester.as_mut() {
        match crate::newreq::key(q, k) {
            crate::newreq::Outcome::Open => {}
            crate::newreq::Outcome::Cancel => dp.requester = None,
            crate::newreq::Outcome::Create(s) => {
                dp.requester = None;
                dp.new_settings = s;
                dp.guarded(crate::confirm::After::NewPicture);
            }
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
        Requester::Stencil(q) => match k {
            Key::Return => {
                let l = q.locked;
                let rgb = q.rgb.take();
                dp.requester = None;
                match rgb {
                    Some(r) => dp.make_stencil_rgb(r.st),
                    None => dp.make_stencil(l),
                }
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
        Requester::Popup(_) => {
            if *k == Key::Esc {
                dp.requester = None;
            }
        }
        Requester::Move(_) | Requester::Camera(_) | Requester::Font(_) | Requester::New(_) => {}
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

/// Takes the open Fill Type dialog's choices, if it is open.
pub fn apply_open_fill(dp: &mut Dp) {
    if let Some(Requester::Fill(f)) = &dp.requester {
        let f = *f;
        apply_fill(dp, &f);
    }
}

fn apply_fill(dp: &mut Dp, f: &FillReq) {
    dp.fill_type = f.fill;
    dp.fill_tol = f.tol;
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
    if dp.rgb {
        // An RGB picture's gradients are smooth.
        let ramp = dp.ramp_between(lo as usize, hi as usize);
        let k = ramp.len().max(1) as i32;
        let row: Vec<u32> = (0..strip.w).map(|x| ramp[(x * k / strip.w.max(1)).min(k - 1) as usize]).collect();
        let px = (0..strip.h).flat_map(|_| row.iter().copied()).collect();
        s.picture(strip, px);
    } else {
        for x in 0..strip.w {
            let c = lo + x * n / strip.w;
            s.fill_rect(Rect::new(strip.x + x, strip.y, 1, strip.h), c as u16);
        }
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
        FillStyle::Brush | FillStyle::Wrap => "Fills with the current brush",
        FillStyle::Pattern if dp.fill_pattern.is_none() => "Pick up a brush and click From Brush",
        FillStyle::Pattern => "Fills with the pattern, tiled",
        _ => "",
    };
    s.text(hint, r.x + 18, r.y + 306, DISABLED);
    if dp.rgb {
        // How alike colors must be for flood fill and the magic wand.
        let tr = at(FILL_TOL);
        s.text("Tolerance", tr.x, tr.y - 8, TEXT);
        hslider(s, tr, f.tol as i32, MAX_TOLERANCE as i32);
        s.text(&f.tol.to_string(), tr.right() + 10, tr.y + 11, TEXT);
    }
    // The pattern: a sample of it tiled, and From Brush.
    s.text("Pattern", r.x + FILL_PAT.x, r.y + 60, TEXT);
    let pr = at(FILL_PAT);
    s.fill_rect(pr, WHITE);
    match &dp.fill_pattern {
        Some(p) => {
            let (bw, bh) = (p.w().max(1), p.h().max(1));
            let inner = Rect::new(pr.x + 1, pr.y + 1, pr.w - 2, pr.h - 2);
            let px = (0..inner.h)
                .flat_map(|y| {
                    (0..inner.w).map(move |x| {
                        let (sx, sy) = (x % bw, y % bh);
                        if p.mask.get((sy * bw + sx) as usize).copied().unwrap_or(false) {
                            dp.pixel_rgb(p.pict.get(sx, sy))
                        } else if (x / 6 + y / 6) % 2 == 0 {
                            0xffffff
                        } else {
                            0xdddddd
                        }
                    })
                })
                .collect();
            s.picture(inner, px);
        }
        None => s.text_in("No pattern", pr, DISABLED),
    }
    s.frame(pr, BORDER);
    if dp.brush.is_some() {
        button(s, "From Brush", at(FILL_FROM), false, false);
    } else {
        let fr = at(FILL_FROM);
        s.fill_rect(fr, BUTTON);
        s.frame(fr, BORDER);
        s.text_in("From Brush", fr, DISABLED);
    }
    button(s, "Load Pattern…", at(FILL_LOADPAT), false, false);
    button(s, "Cancel", at(FILL_CANCEL), false, false);
    button(s, "OK", at(FILL_OK), false, true);
}

/// Where the RGB Make Stencil requester goes: right of, below, left of
/// or above the picture `pic` (on screen), kept in the painting area
/// `mb`, wherever it covers the least of the picture; the area's lower
/// right without one.
fn rgb_stencil_place(mb: Rect, pic: Option<Rect>) -> (i32, i32) {
    const GAP: i32 = 16;
    let fit = |x: i32, y: i32| {
        (
            x.clamp(mb.x + GAP, (mb.right() - RST_W - GAP).max(mb.x)),
            y.clamp(mb.y + GAP, (mb.bottom() - RST_H - GAP).max(mb.y)),
        )
    };
    let corner = fit(mb.right(), mb.bottom());
    let Some(p) = pic else { return corner };
    let (mid_x, mid_y) = (p.x + (p.w - RST_W) / 2, p.y + (p.h - RST_H) / 2);
    let tries = [
        fit(p.right() + GAP, mid_y),
        fit(mid_x, p.bottom() + GAP),
        fit(p.x - GAP - RST_W, mid_y),
        fit(mid_x, p.y - GAP - RST_H),
        corner,
    ];
    let covered = |&(x, y): &(i32, i32)| {
        Rect::new(x, y, RST_W, RST_H).intersect(&p).map_or(0, |r| r.w as i64 * r.h as i64)
    };
    // The first of the least covering, in that order.
    let least = tries.iter().map(covered).min().unwrap_or(0);
    tries.into_iter().find(|t| covered(t) == least).unwrap_or(corner)
}

/// The mouse in the RGB Make Stencil requester (DeluxePaint V's 24-bit
/// one): a click in the picture locks its color (the right button
/// unlocks it), with the similar ones unless Fine Tune is on. Whether the
/// requester stays open.
fn rgb_stencil_mouse(dp: &mut Dp, q: &mut StencilReq, why: Why, but: u8, x: i32, y: i32) -> bool {
    let Some(r) = q.rgb.as_mut() else { return false };
    let (lx, ly) = (x - q.x, y - q.y);
    let inside = Rect::new(0, 0, RST_W, RST_H).contains(lx, ly);
    let set_tol = |r: &mut RgbStencilReq, lx: i32| {
        let v = ((lx - RST_TOL.x) * MAX_TOLERANCE as i32 + RST_TOL.w / 2) / RST_TOL.w;
        r.st.tolerance = v.clamp(0, MAX_TOLERANCE as i32) as u8;
    };
    let on_tol = Rect::new(RST_TOL.x - 6, RST_TOL.y - 4, RST_TOL.w + 12, RST_TOL.h + 8).contains(lx, ly);
    match why {
        Why::Down if !inside => {
            if let Some(pane) = dp.pane_at(x, y) {
                let (cx, cy) = dp.to_canvas(pane, x, y);
                if dp.canvas.in_bounds(cx, cy) {
                    let color = dp.canvas.get(cx, cy) & 0xffffff;
                    let lock = but != 2;
                    r.st.ops.push(StencilOp { color, lock, exact: r.fine });
                    r.last = Some((color, lock));
                    r.update(&dp.canvas);
                }
            }
        }
        Why::Down if on_tol => {
            r.tol_drag = true;
            set_tol(r, lx);
        }
        Why::Moved | Why::Looped if r.tol_drag => set_tol(r, lx),
        Why::Up if r.tol_drag => {
            r.tol_drag = false;
            r.update(&dp.canvas);
        }
        Why::Up if inside => {
            if RST_FINE.contains(lx, ly) {
                r.fine = !r.fine;
            } else if RST_SHOW.contains(lx, ly) {
                r.show = !r.show;
                r.update(&dp.canvas);
            }
            for (k, (_, b)) in RST_BUTTONS.iter().enumerate() {
                if b.contains(lx, ly) {
                    match k {
                        0 => {
                            r.st.ops.clear();
                            r.st.invert = false;
                            r.last = None;
                            r.update(&dp.canvas);
                        }
                        1 => {
                            r.st.invert = !r.st.invert;
                            r.update(&dp.canvas);
                        }
                        2 => return false,
                        _ => {
                            let st = std::mem::take(&mut r.st);
                            dp.make_stencil_rgb(st);
                            return false;
                        }
                    }
                }
            }
        }
        _ => {}
    }
    true
}

fn draw_rgb_stencil(s: &mut Screen, q: &StencilReq, r: &RgbStencilReq) {
    let w = Rect::new(q.x, q.y, RST_W, RST_H);
    window(s, w, "Make Stencil");
    let at = |b: Rect| Rect::new(w.x + b.x, w.y + b.y, b.w, b.h);
    s.text("Click colors in the picture to protect them.", w.x + 18, w.y + 52, TEXT);
    s.text("The right button unprotects a color.", w.x + 18, w.y + 70, DISABLED);
    // The last color clicked, bracketed when it locked.
    let sw = at(RST_SWATCH);
    match r.last {
        Some((c, lock)) => {
            s.picture(Rect::new(sw.x + 1, sw.y + 1, sw.w - 2, sw.h - 2), vec![c; ((sw.w - 2) * (sw.h - 2)) as usize]);
            s.frame(sw, BORDER);
            if lock {
                s.frame(Rect::new(sw.x - 3, sw.y - 3, sw.w + 6, sw.h + 6), STENCIL);
                s.frame(Rect::new(sw.x - 2, sw.y - 2, sw.w + 4, sw.h + 4), STENCIL);
            }
            let what = if lock { "locked" } else { "unlocked" };
            let hex = format!("#{c:06x} {what}");
            s.text(&hex, sw.right() + 14, sw.y + 19, TEXT);
        }
        None => {
            s.frame(sw, BORDER);
            s.text("No colors yet", sw.right() + 14, sw.y + 19, DISABLED);
        }
    }
    let n = r.st.ops.len();
    if n > 0 {
        let clicks = if n == 1 { "1 click".to_string() } else { format!("{n} clicks") };
        s.text(&clicks, w.x + RST_W - 18 - crate::text::width(&clicks), sw.y + 19, DISABLED);
    }
    let tr = at(RST_TOL);
    s.text("Tolerance", w.x + 18, tr.y + 11, TEXT);
    hslider(s, tr, r.st.tolerance as i32, MAX_TOLERANCE as i32);
    s.text(&r.st.tolerance.to_string(), tr.right() + 12, tr.y + 11, TEXT);
    button(s, "Fine Tune", at(RST_FINE), r.fine, false);
    button(s, "Show", at(RST_SHOW), r.show, false);
    for (k, (label, b)) in RST_BUTTONS.iter().enumerate() {
        let on = k == 1 && r.st.invert;
        button(s, label, at(*b), on, k == 3);
    }
}

fn draw_stencil(s: &mut Screen, dp: &Dp, q: &StencilReq) {
    if let Some(r) = &q.rgb {
        draw_rgb_stencil(s, q, r);
        return;
    }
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
