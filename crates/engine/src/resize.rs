//! Changing a picture's size (not in DeluxePaint I): its canvas, cropped
//! or extended, or the picture itself scaled, sharp or smooth.

use std::collections::HashMap;

use crate::bitmap::Bitmap;
use crate::palette::{self, Rgb};

/// The picture on a w by h canvas, its old pixel (x, y) now at
/// (x + ox, y + oy); new area in `fill`.
pub fn canvas_size(bm: &Bitmap, w: i32, h: i32, ox: i32, oy: i32, fill: crate::bitmap::Pixel) -> Bitmap {
    let mut out = Bitmap::new(w, h, fill);
    for y in 0..h {
        let sy = y - oy;
        if sy < 0 || sy >= bm.h {
            continue;
        }
        for x in 0..w {
            let sx = x - ox;
            if sx >= 0 && sx < bm.w {
                out.set(x, y, bm.get(sx, sy));
            }
        }
    }
    out
}

/// Where a new picture's edge goes along one axis: 0 start, 1 middle, 2
/// end. Returns the old picture's offset in the new one.
pub fn anchor_offset(old: i32, new: i32, anchor: usize) -> i32 {
    match anchor {
        0 => 0,
        1 => (new - old) / 2,
        _ => new - old,
    }
}

/// Scaled to w by h, each new pixel the old one under its center: hard
/// edges, no new colors.
pub fn scale_sharp(bm: &Bitmap, w: i32, h: i32) -> Bitmap {
    let mut out = Bitmap::new(w, h, 0);
    if bm.w == 0 || bm.h == 0 {
        return out;
    }
    for y in 0..h {
        let sy = (((2 * y + 1) as i64 * bm.h as i64) / (2 * h as i64)) as i32;
        for x in 0..w {
            let sx = (((2 * x + 1) as i64 * bm.w as i64) / (2 * w as i64)) as i32;
            out.set(x, y, bm.get(sx, sy));
        }
    }
    out
}

/// Scaled to w by h smoothly: colors blended (bilinear when growing,
/// averaged when shrinking), then the nearest of the palette's colors;
/// with no palette (an RGB picture) the blended colors themselves.
pub fn scale_smooth(bm: &Bitmap, w: i32, h: i32, pal: Option<&[Rgb]>) -> Bitmap {
    let mut out = Bitmap::new(w, h, 0);
    if bm.w == 0 || bm.h == 0 {
        return out;
    }
    let (fx, fy) = (bm.w as f32 / w as f32, bm.h as f32 / h as f32);
    // Samples a side within each new pixel: enough to cover the old ones.
    let (kx, ky) = (fx.ceil().max(1.0) as i32, fy.ceil().max(1.0) as i32);
    let rgb = |x: i32, y: i32| {
        let p = bm.get(x.clamp(0, bm.w - 1), y.clamp(0, bm.h - 1));
        let c = match pal {
            Some(pal) => pal.get(p as usize).copied().unwrap_or(0),
            None => p & 0xffffff,
        };
        [(c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32]
    };
    // A bilinear sample at old-picture coordinates (pixel centers at .5).
    let sample = |px: f32, py: f32| {
        let (x, y) = (px - 0.5, py - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (tx, ty) = (x - x0, y - y0);
        let (x0, y0) = (x0 as i32, y0 as i32);
        let (a, b, c, d) = (rgb(x0, y0), rgb(x0 + 1, y0), rgb(x0, y0 + 1), rgb(x0 + 1, y0 + 1));
        let mut o = [0.0; 3];
        for i in 0..3 {
            let top = a[i] + (b[i] - a[i]) * tx;
            let bot = c[i] + (d[i] - c[i]) * tx;
            o[i] = top + (bot - top) * ty;
        }
        o
    };
    let mut cache: HashMap<Rgb, u8> = HashMap::new();
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0f32; 3];
            for j in 0..ky {
                for i in 0..kx {
                    let px = (x as f32 + (i as f32 + 0.5) / kx as f32) * fx;
                    let py = (y as f32 + (j as f32 + 0.5) / ky as f32) * fy;
                    let s = sample(px, py);
                    for k in 0..3 {
                        acc[k] += s[k];
                    }
                }
            }
            let m = (kx * ky) as f32;
            let c = palette::rgb(
                (acc[0] / m).round() as u8,
                (acc[1] / m).round() as u8,
                (acc[2] / m).round() as u8,
            );
            let px = match pal {
                Some(pal) => *cache.entry(c).or_insert_with(|| palette::nearest(pal, pal.len(), c)) as crate::bitmap::Pixel,
                None => c,
            };
            out.set(x, y, px);
        }
    }
    out
}
