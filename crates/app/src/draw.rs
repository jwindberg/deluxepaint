//! The painting operations a mode applies at its points (MODES.C's `doit`
//! procedures, MAGOPS.C's `m*` calls): each draws into a bitmap through a
//! clip box with the brush (or a single dot) in the current paint mode.

use dpaint_engine::fill::flood_spans;
use dpaint_engine::filltype::{self, FillSource, Span};
use dpaint_engine::geom;
use dpaint_engine::{Bitmap, Brush, PaintMode, PaintState, Rect};

/// Indices into the point record (PNTS.H).
pub const M: usize = 0;
pub const L: usize = 1;
pub const S: usize = 2;
pub const E: usize = 3;
pub const PS: usize = 4;
pub const PE: usize = 5;

pub type Pts = [(i32, i32); 6];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// The brush at m (`obsplat`).
    Splat,
    /// A line from l to m (`incline`).
    Incline,
    /// A line from s to m (`vec`).
    Vec,
    /// A line from the previous end to m (`chvec`).
    ChVec,
    /// The curve from ps through m to pe (`crv`).
    Crv,
    Cir,
    FCir,
    Oval,
    FOval,
    /// The rectangle s..m drawn with the brush (`frbox`).
    FrBox,
    /// The filled rectangle s..m (`filbox`).
    FilBox,
    Fill,
}

/// How far apart a line's or outline's dabs are (DeluxePaint V's Spacing
/// requester). Freehand drawing is always continuous.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spacing {
    Continuous,
    /// This many dabs, spread evenly along the path.
    NTotal(i32),
    /// A dab every n pixels.
    EveryNth(i32),
    /// This many airbrush dots around each pixel of the path, within the
    /// radius.
    Airbrush(i32, i32),
}

/// What an operation needs besides the bitmap and paint state.
pub struct Ctx<'a> {
    pub clip: Rect,
    pub brush: &'a Brush,
    /// Draw single dots instead of the brush (`usePen == 0`).
    pub pen0: bool,
    pub xshft: i32,
    pub yshft: i32,
    pub was_shift: bool,
    /// How filled shapes are filled: solid when None.
    pub fill: Option<&'a FillSource<'a>>,
    pub spacing: Spacing,
    /// Seeds the airbrush spacing's scatter.
    pub seed: u32,
    /// An RGB picture's flood fill tolerance (`rgbsel::similar`); None
    /// fills only the seed's exact color.
    pub tolerance: Option<u8>,
}

impl Ctx<'_> {
    fn px(&self, v: i32) -> i32 {
        v >> self.xshft
    }
    fn py(&self, v: i32) -> i32 {
        v >> self.yshft
    }
    fn vx(&self, p: i32) -> i32 {
        p << self.xshft
    }
    fn vy(&self, p: i32) -> i32 {
        p << self.yshft
    }

    /// The radius from s to m, measured on the 640x400 virtual screen so it
    /// is round (`RadSM`).
    pub fn rad_sm(&self, p: &Pts) -> i32 {
        let (s, m) = (p[S], p[M]);
        self.px(geom::distance(self.vx(m.0 - s.0), self.vy(m.1 - s.1)))
    }

    /// The box from s to m, made square on screen when shift was down
    /// (`ConstBoxFromSM`).
    pub fn const_box(&self, p: &Pts) -> Rect {
        let mut b = Rect::from_points(p[S].0, p[S].1, p[M].0, p[M].1);
        if self.was_shift {
            let s = self.vx(b.w).max(self.vy(b.h));
            b.w = self.px(s);
            b.h = self.py(s);
        }
        b
    }
}

/// A dot or the brush at (x, y) (`SplatOp`).
pub fn splat(bm: &mut Bitmap, ps: &mut PaintState, c: &Ctx, x: i32, y: i32) {
    if c.pen0 {
        ps.write_pixel(bm, &c.clip, x, y);
    } else {
        ps.paint_brush(bm, &c.clip, c.brush, x, y);
    }
}

/// Dabs along a path's points as the spacing says.
fn stamp_path(bm: &mut Bitmap, ps: &mut PaintState, c: &Ctx, pts: &[(i32, i32)]) {
    ps.first_down = true;
    if pts.is_empty() {
        return;
    }
    match c.spacing {
        Spacing::Continuous => {
            for &(x, y) in pts {
                splat(bm, ps, c, x, y);
            }
        }
        Spacing::NTotal(n) => {
            let (n, len) = (n.max(1) as usize, pts.len());
            for i in 0..n {
                let k = if n == 1 { 0 } else { i * (len - 1) / (n - 1) };
                splat(bm, ps, c, pts[k].0, pts[k].1);
            }
        }
        Spacing::EveryNth(n) => {
            for &(x, y) in pts.iter().step_by(n.max(1) as usize) {
                splat(bm, ps, c, x, y);
            }
        }
        Spacing::Airbrush(k, r) => {
            let mut s = c.seed | 1;
            let mut rnd = |m: i32| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                (s % (m.max(1) as u32)) as i32
            };
            let r = r.max(1);
            for &(x, y) in pts {
                for _ in 0..k.max(1) {
                    let (dx, dy) = loop {
                        let (dx, dy) = (rnd(2 * r + 1) - r, rnd(2 * r + 1) - r);
                        if dx * dx + dy * dy <= r * r {
                            break (dx, dy);
                        }
                    };
                    splat(bm, ps, c, x + dx, y + dy);
                }
            }
        }
    }
}

/// The pixels of a line from a to b, in order.
fn line_points(a: (i32, i32), b: (i32, i32), out: &mut Vec<(i32, i32)>) {
    geom::line(a.0, a.1, b.0, b.1, |x, y| {
        if out.last() != Some(&(x, y)) {
            out.push((x, y))
        }
    });
}

/// A line drawn with the brush, or a solid one-pixel line (`mLine`).
pub fn line(bm: &mut Bitmap, ps: &mut PaintState, c: &Ctx, a: (i32, i32), b: (i32, i32)) {
    if c.spacing != Spacing::Continuous {
        let mut pts = Vec::new();
        line_points(a, b, &mut pts);
        stamp_path(bm, ps, c, &pts);
        return;
    }
    ps.first_down = true;
    if c.pen0 {
        geom::line(a.0, a.1, b.0, b.1, |x, y| ps.solid_pixel(bm, &c.clip, x, y));
    } else {
        geom::line(a.0, a.1, b.0, b.1, |x, y| {
            ps.paint_brush(bm, &c.clip, c.brush, x, y)
        });
    }
}

/// The outline of an ellipse (or a circle on square pixels) with the brush.
fn ellipse_with(bm: &mut Bitmap, ps: &mut PaintState, c: &Ctx, xc: i32, yc: i32, a: i32, b: i32) {
    if c.spacing != Spacing::Continuous {
        // The outline in order around the center, for even spacing.
        let mut pts = Vec::new();
        geom::ellipse(xc, yc, a, b, |x, y| pts.push((x, y)));
        pts.sort_by(|p, q| {
            let ang = |p: &(i32, i32)| ((p.1 - yc) as f32).atan2((p.0 - xc) as f32);
            ang(p).total_cmp(&ang(q))
        });
        pts.dedup();
        stamp_path(bm, ps, c, &pts);
        return;
    }
    ps.first_down = true;
    geom::ellipse(xc, yc, a, b, |x, y| splat(bm, ps, c, x, y));
}

fn ellipse_spans(xc: i32, yc: i32, a: i32, b: i32) -> Vec<Span> {
    let mut v = Vec::new();
    geom::fill_ellipse(xc, yc, a, b, |x, y, w| v.push((x, y, w)));
    v
}

/// Whether a fill paints its fill type rather than solid color.
fn uses_fill_type(ps: &PaintState, c: &Ctx) -> bool {
    c.fill.is_some_and(|f| !f.fill.is_solid()) && !ps.erasing && ps.mode != PaintMode::Xor
}

/// Fills spans: with the fill type, or solid in the paint mode.
pub fn fill_spans(bm: &mut Bitmap, ps: &mut PaintState, c: &Ctx, spans: &[Span]) {
    match c.fill {
        Some(f) if uses_fill_type(ps, c) => filltype::fill_spans(bm, &c.clip, spans, f),
        _ => {
            for &(x, y, w) in spans {
                ps.mode_hline(bm, &c.clip, x, y, w);
            }
        }
    }
}

/// The spans a filled operation covers, or None for the others.
pub fn filled_spans(bm: &Bitmap, ps: &PaintState, c: &Ctx, op: Op, p: &Pts) -> Option<Vec<Span>> {
    Some(match op {
        Op::FCir => {
            let r = c.rad_sm(p);
            ellipse_spans(p[S].0, p[S].1, r, circle_b(c, r))
        }
        Op::FOval => {
            let (a, b) = ((p[M].0 - p[S].0).abs(), (p[M].1 - p[S].1).abs());
            ellipse_spans(p[S].0, p[S].1, a, b)
        }
        Op::FilBox => {
            let b = c.const_box(p);
            (b.y..b.bottom()).map(|y| (b.x, y, b.w)).collect()
        }
        Op::Fill => {
            // Filling with the color already there does nothing (FillArea),
            // unless the fill paints something other than that color.
            let (x, y) = p[M];
            if !c.clip.contains(x, y) {
                return Some(Vec::new());
            }
            let into = bm.get(x, y);
            if ps.mode != PaintMode::Xor && into == ps.solid_color() && !uses_fill_type(ps, c) {
                return Some(Vec::new());
            }
            match c.tolerance {
                Some(t) => dpaint_engine::fill::region_spans(bm, &c.clip, x, y, |p| {
                    dpaint_engine::rgbsel::similar(p & 0xffffff, into & 0xffffff, t)
                }),
                None => flood_spans(bm, &c.clip, x, y),
            }
        }
        _ => return None,
    })
}

/// The spans of a filled polygon.
pub fn polygon_spans(pts: &[(i32, i32)]) -> Vec<Span> {
    let mut v = Vec::new();
    geom::fill_polygon(pts, |x, y, w| v.push((x, y, w)));
    v
}

/// The vertical radius that makes a circle of horizontal radius `r` round on
/// screen.
fn circle_b(c: &Ctx, r: i32) -> i32 {
    c.py(c.vx(r))
}

pub fn apply(bm: &mut Bitmap, ps: &mut PaintState, c: &Ctx, op: Op, p: &Pts) {
    match op {
        Op::Splat => splat(bm, ps, c, p[M].0, p[M].1),
        // Freehand ignores the spacing.
        Op::Incline => {
            let c = Ctx {
                spacing: Spacing::Continuous,
                ..*c
            };
            line(bm, ps, &c, p[L], p[M])
        }
        Op::Vec => line(bm, ps, c, p[S], p[M]),
        Op::ChVec => line(bm, ps, c, p[PE], p[M]),
        Op::Crv if c.spacing != Spacing::Continuous => {
            let (a, m, b) = (p[PS], p[M], p[PE]);
            let mut pts: Vec<(i32, i32)> = Vec::new();
            geom::curve(a.0, a.1, m.0, m.1, b.0, b.1, |x, y| {
                if pts.last() != Some(&(x, y)) {
                    pts.push((x, y))
                }
            });
            stamp_path(bm, ps, c, &pts);
        }
        Op::Crv => {
            ps.first_down = true;
            let (a, m, b) = (p[PS], p[M], p[PE]);
            if c.pen0 {
                geom::curve(a.0, a.1, m.0, m.1, b.0, b.1, |x, y| {
                    ps.solid_pixel(bm, &c.clip, x, y)
                });
            } else {
                geom::curve(a.0, a.1, m.0, m.1, b.0, b.1, |x, y| {
                    ps.paint_brush(bm, &c.clip, c.brush, x, y)
                });
            }
        }
        Op::Cir => {
            let r = c.rad_sm(p);
            ellipse_with(bm, ps, c, p[S].0, p[S].1, r, circle_b(c, r));
        }
        Op::FCir | Op::FOval | Op::FilBox | Op::Fill => {
            if let Some(spans) = filled_spans(bm, ps, c, op, p) {
                fill_spans(bm, ps, c, &spans);
            }
        }
        Op::Oval => {
            let (a, b) = ((p[M].0 - p[S].0).abs(), (p[M].1 - p[S].1).abs());
            ellipse_with(bm, ps, c, p[S].0, p[S].1, a, b);
        }
        Op::FrBox if c.spacing != Spacing::Continuous => {
            // The four sides as one path, so N Total counts the whole box.
            let b = c.const_box(p);
            let (xm, ym) = (b.right() - 1, b.bottom() - 1);
            let mut pts = Vec::new();
            for (a, e) in [
                ((b.x, b.y), (xm, b.y)),
                ((xm, b.y), (xm, ym)),
                ((xm, ym), (b.x, ym)),
                ((b.x, ym), (b.x, b.y)),
            ] {
                line_points(a, e, &mut pts);
            }
            if pts.len() > 1 && pts.first() == pts.last() {
                pts.pop();
            }
            stamp_path(bm, ps, c, &pts);
        }
        Op::FrBox => {
            let b = c.const_box(p);
            let (xm, ym) = (b.right() - 1, b.bottom() - 1);
            line(bm, ps, c, (b.x, b.y), (xm, b.y));
            line(bm, ps, c, (xm, b.y), (xm, ym));
            line(bm, ps, c, (xm, ym), (b.x, ym));
            line(bm, ps, c, (b.x, ym), (b.x, b.y));
        }
    }
}

/// Fills a polygon in the solid color (`mFillPoly`).
pub fn fill_polygon(bm: &mut Bitmap, ps: &mut PaintState, clip: &Rect, pts: &[(i32, i32)]) {
    if ps.mode == PaintMode::Xor && !ps.erasing {
        // Complement each pixel once, though the spans overlap.
        let mut mark = Bitmap::new(bm.w, bm.h, 0);
        geom::fill_polygon(pts, |x, y, w| mark.fill_rect(Rect::new(x, y, w, 1), 1));
        for y in 0..bm.h {
            for x in 0..bm.w {
                if mark.get(x, y) == 1 {
                    ps.solid_pixel(bm, clip, x, y);
                }
            }
        }
    } else {
        for (x, y, w) in polygon_spans(pts) {
            ps.mode_hline(bm, clip, x, y, w);
        }
    }
}

/// XOR drawing for feedback (`TempXOR`): complements every plane.
pub fn xor_pixel(bm: &mut Bitmap, clip: &Rect, n_colors: usize, x: i32, y: i32) {
    if clip.contains(x, y) && bm.in_bounds(x, y) {
        let c = bm.get(x, y) ^ ((n_colors - 1) as dpaint_engine::Pixel);
        bm.set(x, y, c);
    }
}

pub fn xor_line(bm: &mut Bitmap, clip: &Rect, n: usize, a: (i32, i32), b: (i32, i32)) {
    geom::line(a.0, a.1, b.0, b.1, |x, y| xor_pixel(bm, clip, n, x, y));
}

/// A thin XOR frame (`PThinFrame` in XOR mode), corners drawn once.
pub fn xor_frame(bm: &mut Bitmap, clip: &Rect, n: usize, r: Rect) {
    if r.w <= 0 || r.h <= 0 {
        return;
    }
    for x in r.x..r.right() {
        xor_pixel(bm, clip, n, x, r.y);
        if r.h > 1 {
            xor_pixel(bm, clip, n, x, r.bottom() - 1);
        }
    }
    for y in r.y + 1..r.bottom() - 1 {
        xor_pixel(bm, clip, n, r.x, y);
        if r.w > 1 {
            xor_pixel(bm, clip, n, r.right() - 1, y);
        }
    }
}

pub fn xor_curve(
    bm: &mut Bitmap,
    clip: &Rect,
    n: usize,
    a: (i32, i32),
    m: (i32, i32),
    b: (i32, i32),
) {
    geom::curve(a.0, a.1, m.0, m.1, b.0, b.1, |x, y| {
        xor_pixel(bm, clip, n, x, y)
    });
}
