//! Fill types (DeluxePaint V's Fill Type requester): what the Fill tool and
//! the filled shapes paint inside a shape. A shape arrives as its spans,
//! (x, y, width) runs, and is filled solid, with the brush, or with a
//! gradient through a color range, dithered.

use crate::bitmap::{Bitmap, Pixel, Rect};
use crate::brush::Brush;

/// The gradient styles of the requester's range section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gradient {
    /// Left to right across the whole shape.
    Horizontal,
    /// Top to bottom across the whole shape.
    Vertical,
    /// Left to right across each line of the shape.
    HLine,
    /// Along a direction the user gives with the directional line.
    Line,
    /// Circles around a point.
    Circular,
    /// Rings that follow the shape's outline in to a point.
    Contours,
    /// A sphere lit at a point: the top of the range there, the bottom
    /// at the outline.
    Highlight,
}

impl Gradient {
    pub const ALL: [Gradient; 7] = [
        Gradient::Horizontal,
        Gradient::Vertical,
        Gradient::HLine,
        Gradient::Line,
        Gradient::Circular,
        Gradient::Contours,
        Gradient::Highlight,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Gradient::Horizontal => "Horiz",
            Gradient::Vertical => "Vert",
            Gradient::HLine => "H Line",
            Gradient::Line => "Line",
            Gradient::Circular => "Circular",
            Gradient::Contours => "Contours",
            Gradient::Highlight => "Highlight",
        }
    }

    /// Whether the user sets a direction or a point after drawing the
    /// shape.
    pub fn needs_direction(self) -> bool {
        matches!(
            self,
            Gradient::Line | Gradient::Circular | Gradient::Contours | Gradient::Highlight
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillStyle {
    /// The foreground color.
    Solid,
    /// The brush stretched over the shape.
    Brush,
    /// The brush stretched across each line of the shape.
    Wrap,
    /// The brush tiled from the picture's corner.
    Pattern,
    /// A gradient through the current range.
    Range(Gradient),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dither {
    /// Even bands of color.
    None,
    /// Random noise, `FillType::random` strong.
    Random,
    /// A fixed ordered pattern.
    Pattern,
    /// Floyd-Steinberg error diffusion.
    Smooth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FillType {
    pub style: FillStyle,
    pub dither: Dither,
    /// The strength of random dither, 1 to 10.
    pub random: u8,
}

impl Default for FillType {
    fn default() -> Self {
        Self {
            style: FillStyle::Solid,
            dither: Dither::Pattern,
            random: 4,
        }
    }
}

impl FillType {
    pub fn is_solid(&self) -> bool {
        self.style == FillStyle::Solid
    }

    pub fn needs_direction(&self) -> bool {
        matches!(self.style, FillStyle::Range(g) if g.needs_direction())
    }
}

/// What a fill paints from.
pub struct FillSource<'a> {
    pub fill: FillType,
    /// The range a gradient runs through, low to high.
    pub low: Pixel,
    pub high: Pixel,
    /// An RGB picture's gradient: its colors, first to last, in place of
    /// the range's palette indexes.
    pub ramp: Option<Vec<Pixel>>,
    pub brush: Option<&'a Brush>,
    /// For the directional gradients: the line from its start (the shape's
    /// center) to the point the user chose.
    pub dir: Option<((i32, i32), (i32, i32))>,
    pub seed: u32,
}

/// A run of pixels in a shape: x, y, width.
pub type Span = (i32, i32, i32);

/// The box around the spans.
pub fn spans_bounds(spans: &[Span]) -> Option<Rect> {
    let mut it = spans.iter().filter(|s| s.2 > 0);
    let &(x, y, w) = it.next()?;
    let (mut x0, mut y0, mut x1, mut y1) = (x, y, x + w, y + 1);
    for &(x, y, w) in it {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x + w);
        y1 = y1.max(y + 1);
    }
    Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
}

/// The middle of the spans' box: where the directional line starts.
pub fn spans_center(spans: &[Span]) -> (i32, i32) {
    spans_bounds(spans).map_or((0, 0), |b| (b.x + b.w / 2, b.y + b.h / 2))
}

/// A mask of the shape over its box.
struct Mask {
    b: Rect,
    m: Vec<bool>,
}

impl Mask {
    fn new(b: Rect, spans: &[Span]) -> Self {
        let mut m = vec![false; (b.w * b.h) as usize];
        for &(x, y, w) in spans {
            let i = ((y - b.y) * b.w + (x - b.x)) as usize;
            m[i..i + w.max(0) as usize].fill(true);
        }
        Self { b, m }
    }
    fn get(&self, x: i32, y: i32) -> bool {
        let (x, y) = (x - self.b.x, y - self.b.y);
        x >= 0 && y >= 0 && x < self.b.w && y < self.b.h && self.m[(y * self.b.w + x) as usize]
    }

    /// Each pixel's distance to the nearest pixel outside the shape, by a
    /// two-pass chamfer transform (3 straight, 4 diagonal), in thirds.
    fn edge_distance(&self) -> Vec<i32> {
        let (w, h) = (self.b.w, self.b.h);
        let big = i32::MAX / 2;
        let mut d: Vec<i32> = self.m.iter().map(|&m| if m { big } else { 0 }).collect();
        let at = |d: &Vec<i32>, x: i32, y: i32| -> i32 {
            if x < 0 || y < 0 || x >= w || y >= h { 0 } else { d[(y * w + x) as usize] }
        };
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                if d[i] == 0 {
                    continue;
                }
                let v = (at(&d, x - 1, y) + 3)
                    .min(at(&d, x, y - 1) + 3)
                    .min(at(&d, x - 1, y - 1) + 4)
                    .min(at(&d, x + 1, y - 1) + 4);
                d[i] = d[i].min(v);
            }
        }
        for y in (0..h).rev() {
            for x in (0..w).rev() {
                let i = (y * w + x) as usize;
                if d[i] == 0 {
                    continue;
                }
                let v = (at(&d, x + 1, y) + 3)
                    .min(at(&d, x, y + 1) + 3)
                    .min(at(&d, x + 1, y + 1) + 4)
                    .min(at(&d, x - 1, y + 1) + 4);
                d[i] = d[i].min(v);
            }
        }
        d
    }
}

/// The 4x4 ordered-dither thresholds, in sixteenths.
const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// Where each pixel of the box falls along the gradient, 0 to 1, or a
/// negative number outside the shape.
fn gradient_field(g: Gradient, mask: &Mask, spans: &[Span], dir: Option<((i32, i32), (i32, i32))>) -> Vec<f32> {
    let b = mask.b;
    let mut t = vec![-1.0f32; (b.w * b.h) as usize];
    let norm = |v: i32, len: i32| if len <= 1 { 0.0 } else { v as f32 / (len - 1) as f32 };
    let center = (b.x + b.w / 2, b.y + b.h / 2);
    let (from, to) = dir.unwrap_or((center, (center.0 + 1, center.1)));
    let set = |t: &mut Vec<f32>, x: i32, y: i32, v: f32| {
        t[((y - b.y) * b.w + (x - b.x)) as usize] = v.clamp(0.0, 1.0);
    };
    match g {
        Gradient::Horizontal | Gradient::Vertical | Gradient::HLine => {
            for &(x, y, w) in spans {
                for xx in x..x + w {
                    let v = match g {
                        Gradient::Horizontal => norm(xx - b.x, b.w),
                        Gradient::Vertical => norm(y - b.y, b.h),
                        _ => norm(xx - x, w),
                    };
                    set(&mut t, xx, y, v);
                }
            }
        }
        Gradient::Line => {
            // Project onto the direction; the shape's extent along it maps
            // to the whole range.
            let (dx, dy) = ((to.0 - from.0) as f32, (to.1 - from.1) as f32);
            let len = (dx * dx + dy * dy).sqrt();
            let (ux, uy) = if len < 0.5 { (1.0, 0.0) } else { (dx / len, dy / len) };
            let proj = |x: i32, y: i32| x as f32 * ux + y as f32 * uy;
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for &(x, y, w) in spans {
                for p in [proj(x, y), proj(x + w - 1, y)] {
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
            let span = (hi - lo).max(1.0);
            for &(x, y, w) in spans {
                for xx in x..x + w {
                    set(&mut t, xx, y, (proj(xx, y) - lo) / span);
                }
            }
        }
        Gradient::Circular => {
            let d = |x: i32, y: i32| (((x - to.0) as f32).powi(2) + ((y - to.1) as f32).powi(2)).sqrt();
            let mut far = 1.0f32;
            for &(x, y, w) in spans {
                far = far.max(d(x, y)).max(d(x + w - 1, y));
            }
            for &(x, y, w) in spans {
                for xx in x..x + w {
                    set(&mut t, xx, y, d(xx, y) / far);
                }
            }
        }
        Gradient::Contours | Gradient::Highlight => {
            // The distance from the point against the distance to the
            // edge: 0 at the point, 1 all around the outline.
            let edge = mask.edge_distance();
            for &(x, y, w) in spans {
                for xx in x..x + w {
                    // Pixels on the outline are 0 from the edge.
                    let e = (edge[((y - b.y) * b.w + (xx - b.x)) as usize] as f32 / 3.0 - 1.0).max(0.0);
                    let p = (((xx - to.0) as f32).powi(2) + ((y - to.1) as f32).powi(2)).sqrt();
                    let mut v = if p + e <= 0.0 { 0.0 } else { p / (p + e) };
                    if g == Gradient::Highlight {
                        // A sphere's shading: the range's top at the
                        // point, falling off toward the rim.
                        v = (1.0 - v * v).max(0.0).sqrt();
                    }
                    set(&mut t, xx, y, v);
                }
            }
        }
    }
    t
}

fn xorshift(s: &mut u32) -> u32 {
    let mut x = *s;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *s = x;
    x
}

/// Fills the shape the spans make, writing only inside `clip`.
pub fn fill_spans(bm: &mut Bitmap, clip: &Rect, spans: &[Span], src: &FillSource) {
    fill_spans_with(bm, clip, spans, src, |bm, x, y, c| bm.set(x, y, c));
}

/// `fill_spans`, writing each pixel through `write` (the paint state's
/// effects).
pub fn fill_spans_with(
    bm: &mut Bitmap,
    clip: &Rect,
    spans: &[Span],
    src: &FillSource,
    write: impl Fn(&mut Bitmap, i32, i32, Pixel),
) {
    let Some(clip) = clip.intersect(&bm.bounds()) else {
        return;
    };
    let Some(b) = spans_bounds(spans) else {
        return;
    };
    let put = |bm: &mut Bitmap, x: i32, y: i32, c: Pixel| {
        if clip.contains(x, y) {
            write(bm, x, y, c);
        }
    };
    match src.fill.style {
        FillStyle::Solid => {
            let c = src.low;
            for &(x, y, w) in spans {
                for xx in x..x + w {
                    put(bm, xx, y, c);
                }
            }
        }
        FillStyle::Brush | FillStyle::Wrap | FillStyle::Pattern => {
            let Some(br) = src.brush else {
                return;
            };
            let (bw, bh) = (br.w().max(1), br.h().max(1));
            for &(x, y, w) in spans {
                for xx in x..x + w {
                    let (sx, sy) = match src.fill.style {
                        FillStyle::Brush => ((xx - b.x) * bw / b.w, (y - b.y) * bh / b.h),
                        FillStyle::Wrap => ((xx - x) * bw / w, (y - b.y) * bh / b.h),
                        _ => (xx.rem_euclid(bw), y.rem_euclid(bh)),
                    };
                    let i = (sy * bw + sx) as usize;
                    if br.mask.get(i).copied().unwrap_or(false) {
                        put(bm, xx, y, br.pict.get(sx, sy));
                    }
                }
            }
        }
        FillStyle::Range(g) => {
            let mask = Mask::new(b, spans);
            let t = gradient_field(g, &mask, spans, src.dir);
            let (lo, hi) = (src.low.min(src.high), src.low.max(src.high));
            let top = match &src.ramp {
                Some(r) => r.len().max(1) as i32 - 1,
                None => (hi - lo) as i32,
            };
            let n = top as f32 + 1.0;
            let color = |k: i32| match &src.ramp {
                Some(r) => r.get(k as usize).copied().unwrap_or(0),
                None => lo + k as Pixel,
            };
            let mut seed = src.seed | 1;
            // Error carried to this row and the next, for Smooth.
            let w = b.w as usize;
            let (mut err, mut next) = (vec![0.0f32; w + 2], vec![0.0f32; w + 2]);
            for y in b.y..b.bottom() {
                for xx in b.x..b.right() {
                    let i = ((y - b.y) * b.w + (xx - b.x)) as usize;
                    let v = t[i];
                    if v < 0.0 || !mask.get(xx, y) {
                        continue;
                    }
                    let k = match src.fill.dither {
                        // n even bands.
                        Dither::None => (v * n).floor() as i32,
                        Dither::Pattern => {
                            let th = BAYER[(y & 3) as usize][(xx & 3) as usize] as f32 / 16.0;
                            (v * top as f32 + th + 1.0 / 32.0).floor() as i32
                        }
                        Dither::Random => {
                            let r = (xorshift(&mut seed) & 0xffff) as f32 / 65536.0 - 0.5;
                            let amount = src.fill.random.clamp(1, 10) as f32 / 4.0;
                            (v * top as f32 + 0.5 + r * amount).floor() as i32
                        }
                        Dither::Smooth => {
                            let j = (xx - b.x) as usize + 1;
                            let want = v * top as f32 + err[j];
                            let k = want.round().clamp(0.0, top as f32);
                            let e = want - k;
                            err[j + 1] += e * 7.0 / 16.0;
                            next[j - 1] += e * 3.0 / 16.0;
                            next[j] += e * 5.0 / 16.0;
                            next[j + 1] += e / 16.0;
                            k as i32
                        }
                    };
                    put(bm, xx, y, color(k.clamp(0, top)));
                }
                if src.fill.dither == Dither::Smooth {
                    std::mem::swap(&mut err, &mut next);
                    next.fill(0.0);
                }
            }
        }
    }
}
