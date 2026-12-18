//! Metamorphosis (DeluxePaint V's Brush ▸ Spare ▸ Morph→Spare): an
//! AnimBrush whose cels change one brush's shape and colours into
//! another's.
//!
//! DeluxePaint V's own method isn't documented, so this one is ours. Each
//! cel is sized between the two brushes. Its shape comes from blending the
//! two shapes' signed distance fields (each brush stretched to the cel), so
//! outlines flow from one to the other rather than dissolving; its colours
//! are the two brushes' colours mixed in RGB and matched to the palette.

use crate::Bitmap;
use crate::brush::Brush;
use crate::palette::Rgb;

/// `cels` cels from `from` to `to`, both included, in the colours of
/// `pal`; with no palette (an RGB picture) pixels are colours and the
/// mixes are kept.
pub fn morph(from: &Brush, to: &Brush, pal: Option<&[Rgb]>, cels: usize) -> Vec<Brush> {
    let cels = cels.max(2);
    let (fa, fb) = (Field::of(from), Field::of(to));
    let palette = pal.unwrap_or(&[]);
    let n = palette.len().max(1);
    let color = |p: crate::bitmap::Pixel| match pal {
        Some(pal) => pal.get(p as usize).copied().unwrap_or(0),
        None => p & 0xffffff,
    };
    let xpc = from.xpcolor;
    // The nearest colour that isn't the transparent one, remembered.
    let mut cache = std::collections::HashMap::new();
    let mut nearest = |c: Rgb| -> crate::bitmap::Pixel {
        if pal.is_none() {
            return c;
        }
        *cache.entry(c).or_insert_with(|| {
            let mut best = (u32::MAX, if xpc == 0 { 1 } else { 0 });
            for (i, &p) in palette.iter().enumerate().take(n) {
                if i as crate::bitmap::Pixel == xpc {
                    continue;
                }
                let d = dist2(p, c);
                if d < best.0 {
                    best = (d, i as crate::bitmap::Pixel);
                }
            }
            best.1
        })
    };
    let lerp = |a: i32, b: i32, t: f32| (a as f32 + (b - a) as f32 * t).round() as i32;
    (0..cels)
        .map(|i| {
            let t = i as f32 / (cels - 1) as f32;
            let (w, h) = (lerp(from.w(), to.w(), t).max(1), lerp(from.h(), to.h(), t).max(1));
            let mut pict = Bitmap::new(w, h, xpc);
            for y in 0..h {
                for x in 0..w {
                    // Where (x, y) falls in each brush, by proportion.
                    let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
                    let (da, ca) = fa.at(u, v);
                    let (db, cb) = fb.at(u, v);
                    if da * (1.0 - t) + db * t > 0.0 {
                        continue;
                    }
                    let c = match (ca, cb) {
                        (Some(a), Some(b)) => mix(color(a), color(b), t),
                        (Some(a), None) => color(a),
                        (None, Some(b)) => color(b),
                        (None, None) => continue,
                    };
                    pict.set(x, y, nearest(c));
                }
            }
            let mut b = Brush::from_pict(pict, xpc);
            b.xoffs = lerp(from.xoffs, to.xoffs, t).clamp(0, w - 1);
            b.yoffs = lerp(from.yoffs, to.yoffs, t).clamp(0, h - 1);
            b
        })
        .collect()
}

/// How far the distances reach, as a fraction of a brush's size.
const BAND: f32 = 0.15;

/// A brush's shape as a signed distance (negative inside, in fractions of
/// the brush's size), with the colour of the nearest opaque pixel.
struct Field {
    w: i32,
    h: i32,
    dist: Vec<f32>,
    color: Vec<Option<crate::bitmap::Pixel>>,
}

impl Field {
    fn of(b: &Brush) -> Field {
        let (w, h) = (b.w().max(1), b.h().max(1));
        let inside = |x: i32, y: i32| b.opaque(x, y);
        // Distance to the nearest pixel of the other kind, and the
        // nearest opaque pixel, by a two-pass chamfer transform.
        let out = chamfer(w, h, inside);
        let inn = chamfer(w, h, |x, y| !inside(x, y));
        let scale = w.max(h) as f32;
        let mut dist = vec![0.0; (w * h) as usize];
        let mut color = vec![None; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                // Capped, so a distant part of one shape doesn't outweigh
                // a thin part of the other (a head or a leg) until the end.
                let d = if inside(x, y) { -inn[i].0 } else { out[i].0 } / scale;
                dist[i] = d.clamp(-BAND, BAND);
                color[i] = out[i].1.map(|(sx, sy)| b.pict.get(sx, sy));
            }
        }
        Field { w, h, dist, color }
    }

    /// The distance and colour at a proportional position.
    fn at(&self, u: f32, v: f32) -> (f32, Option<crate::bitmap::Pixel>) {
        let x = ((u * self.w as f32) as i32).clamp(0, self.w - 1);
        let y = ((v * self.h as f32) as i32).clamp(0, self.h - 1);
        let i = (y * self.w + x) as usize;
        (self.dist[i], self.color[i])
    }
}

/// For each pixel, the distance to the nearest pixel where `seed` holds
/// (0 on such pixels) and that pixel; outside the box counts as not seed.
#[allow(clippy::type_complexity)]
fn chamfer(w: i32, h: i32, seed: impl Fn(i32, i32) -> bool) -> Vec<(f32, Option<(i32, i32)>)> {
    const FAR: f32 = 1e9;
    let mut d: Vec<(f32, Option<(i32, i32)>)> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| if seed(x, y) { (0.0, Some((x, y))) } else { (FAR, None) })
        .collect();
    let idx = |x: i32, y: i32| (y * w + x) as usize;
    let relax = |d: &mut Vec<(f32, Option<(i32, i32)>)>, x: i32, y: i32, dx: i32, dy: i32| {
        let (nx, ny) = (x + dx, y + dy);
        if nx < 0 || ny < 0 || nx >= w || ny >= h {
            return;
        }
        if let (_, Some((sx, sy))) = d[idx(nx, ny)] {
            let e = (((x - sx).pow(2) + (y - sy).pow(2)) as f32).sqrt();
            if e < d[idx(x, y)].0 {
                d[idx(x, y)] = (e, Some((sx, sy)));
            }
        }
    };
    for y in 0..h {
        for x in 0..w {
            for (dx, dy) in [(-1, 0), (0, -1), (-1, -1), (1, -1)] {
                relax(&mut d, x, y, dx, dy);
            }
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            for (dx, dy) in [(1, 0), (0, 1), (1, 1), (-1, 1)] {
                relax(&mut d, x, y, dx, dy);
            }
        }
    }
    // Pixels with no seed at all: measure from beyond the box.
    for v in d.iter_mut() {
        if v.1.is_none() {
            v.0 = (w.max(h)) as f32;
        }
    }
    d
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

fn dist2(a: Rgb, b: Rgb) -> u32 {
    let d = |s: u32| {
        let (x, y) = (((a >> s) & 255) as i32, ((b >> s) & 255) as i32);
        ((x - y) * (x - y)) as u32
    };
    d(16) * 3 + d(8) * 4 + d(0) * 2
}
