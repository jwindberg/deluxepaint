//! Brushes (BMOB.C, CURBRUSH.C, BRXFORM.C, STRETCH.C, ROT90.C, ROTATE.C,
//! SHEAR.C, BEND.C, REMAP.C): the built-in pens, brushes cut from the
//! picture, and the transformations of the Brush menu.

use crate::art;
use crate::bitmap::{Bitmap, Pixel, Rect};
use crate::geom;
use crate::palette::{Rgb, color_distance};

/// The pen number of the current brush rather than a built-in pen.
pub const USER_BRUSH: i32 = -1;
pub const ROUND_B: i32 = 1;
pub const SQUARE_B: i32 = 2;
pub const DOT_B: i32 = 3;

pub const fn round_b(n: i32) -> i32 {
    (ROUND_B << 12) | n
}
pub const fn square_b(n: i32) -> i32 {
    (SQUARE_B << 12) | n
}
pub const fn dot_b(n: i32) -> i32 {
    (DOT_B << 12) | n
}
pub fn pen_type(pen: i32) -> i32 {
    (pen >> 12) & 15
}
pub fn pen_size(pen: i32) -> i32 {
    pen & 0xfff
}

/// A masked bitmap object: the picture, the mask of its opaque pixels, and
/// the handle the cursor holds it by.
#[derive(Clone, Debug, PartialEq)]
pub struct Brush {
    pub pict: Bitmap,
    pub mask: Vec<bool>,
    pub xoffs: i32,
    pub yoffs: i32,
    /// The transparent color the mask was made from.
    pub xpcolor: Pixel,
    /// Built-in pens have a mask but no picture of their own.
    pub is_pen: bool,
}

impl Brush {
    pub fn w(&self) -> i32 {
        self.pict.w
    }
    pub fn h(&self) -> i32 {
        self.pict.h
    }

    #[inline]
    pub fn opaque(&self, x: i32, y: i32) -> bool {
        self.pict.in_bounds(x, y) && self.mask[(y * self.pict.w + x) as usize]
    }

    /// The box the brush covers when its handle is at (x, y).
    pub fn rect_at(&self, x: i32, y: i32) -> Rect {
        Rect::new(x - self.xoffs, y - self.yoffs, self.w(), self.h())
    }

    /// A pen from a mask, with its handle in the middle (`FixUpPen`).
    pub fn pen_from_mask(w: i32, h: i32, mask: Vec<bool>) -> Self {
        Self {
            pict: Bitmap::new(w, h, 1),
            mask,
            xoffs: w / 2,
            yoffs: h / 2,
            xpcolor: 0,
            is_pen: true,
        }
    }

    /// The one-pixel pen (`OneBitPen`).
    pub fn one_bit() -> Self {
        Self::pen_from_mask(1, 1, vec![true])
    }

    /// A round pen with radii rx, ry in screen pixels (`RoundPen`).
    pub fn round(rx: i32, ry: i32) -> Self {
        let (rx, ry) = (rx.max(0), ry.max(1));
        let (w, h) = (2 * rx + 1, 2 * ry + 1);
        let mut mask = vec![false; (w * h) as usize];
        geom::fill_ellipse(rx, ry, rx, ry, |x, y, n| {
            for xx in x..x + n {
                if xx >= 0 && xx < w && y >= 0 && y < h {
                    mask[(y * w + xx) as usize] = true;
                }
            }
        });
        Self::pen_from_mask(w, h, mask)
    }

    /// A square pen (`SquarePen`).
    pub fn square(w: i32, h: i32) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        Self::pen_from_mask(w, h, vec![true; (w * h) as usize])
    }

    /// One of the six dotted pens, s = 1..=6 (`DotsPen`).
    pub fn dots(s: i32) -> Self {
        let s = s.clamp(1, 6);
        let size = 4 * s + 1;
        let words: &[u16] = match s {
            1 => &art::DOTS10,
            2 => &art::DOTS20,
            3 => &art::DOTS30,
            4 => &art::DOTS40,
            5 => &art::DOTS50,
            _ => &art::DOTS60,
        };
        let per_row = ((size + 15) / 16) as usize;
        let mut mask = vec![false; (size * size) as usize];
        for y in 0..size {
            for x in 0..size {
                let w = words[y as usize * per_row + (x / 16) as usize];
                mask[(y * size + x) as usize] = w & (0x8000 >> (x % 16)) != 0;
            }
        }
        Self::pen_from_mask(size, size, mask)
    }

    /// Cuts a brush out of `src` (`ExtractBMOB`): pixels of the transparent
    /// color `xpc` are left out of the mask.
    pub fn from_bitmap(src: &Bitmap, r: Rect, xpc: Pixel, xoffs: i32, yoffs: i32) -> Self {
        let pict = src.extract(r, xpc);
        let mut b = Self {
            mask: Vec::new(),
            pict,
            xoffs,
            yoffs,
            xpcolor: xpc,
            is_pen: false,
        };
        b.remask();
        b
    }

    /// A brush of the pixels the spans cover; everything else in their
    /// box is transparent (`xpc`). The handle is in the middle. None when
    /// the spans are empty.
    pub fn from_spans(src: &Bitmap, spans: &[(i32, i32, i32)], xpc: Pixel) -> Option<Self> {
        let b = crate::filltype::spans_bounds(spans)?.intersect(&src.bounds())?;
        let mut pict = Bitmap::new(b.w, b.h, xpc);
        for &(x, y, w) in spans {
            for xx in x.max(b.x)..(x + w).min(b.right()) {
                if b.contains(xx, y) {
                    pict.set(xx - b.x, y - b.y, src.get(xx, y));
                }
            }
        }
        let mut br = Self::from_pict(pict, xpc);
        br.xoffs = b.w / 2;
        br.yoffs = b.h / 2;
        Some(br)
    }

    /// A brush from a picture with the given transparent color.
    pub fn from_pict(pict: Bitmap, xpc: Pixel) -> Self {
        let (xoffs, yoffs) = (pict.w / 2, pict.h / 2);
        let mut b = Self {
            mask: Vec::new(),
            pict,
            xoffs,
            yoffs,
            xpcolor: xpc,
            is_pen: false,
        };
        b.remask();
        b
    }

    /// Rebuilds the mask from the transparent color (`BMOBMask`).
    pub fn remask(&mut self) {
        let xpc = self.xpcolor;
        self.mask = self.pict.pixels.iter().map(|&p| p != xpc).collect();
    }

    // ---------------- Transformations ----------------

    /// Mirror left to right (`BrFlipX`).
    pub fn flip_x(&self) -> Self {
        let mut out = self.clone();
        let (w, h) = (self.w(), self.h());
        for y in 0..h {
            for x in 0..w {
                let s = (y * w + (w - 1 - x)) as usize;
                let d = (y * w + x) as usize;
                out.pict.pixels[d] = self.pict.pixels[s];
                out.mask[d] = self.mask[s];
            }
        }
        out.xoffs = w - 1 - self.xoffs;
        out
    }

    /// Mirror top to bottom (`BrFlipY`).
    pub fn flip_y(&self) -> Self {
        let mut out = self.clone();
        let (w, h) = (self.w(), self.h());
        for y in 0..h {
            let s = ((h - 1 - y) * w) as usize;
            let d = (y * w) as usize;
            out.pict.pixels[d..d + w as usize]
                .copy_from_slice(&self.pict.pixels[s..s + w as usize]);
            out.mask[d..d + w as usize].copy_from_slice(&self.mask[s..s + w as usize]);
        }
        out.yoffs = h - 1 - self.yoffs;
        out
    }

    /// A quarter turn clockwise (`BMRot90`).
    pub fn rot90(&self) -> Self {
        let (sw, sh) = (self.w(), self.h());
        let (w, h) = (sh, sw);
        let mut pict = Bitmap::new(w, h, self.xpcolor);
        let mut mask = vec![false; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let s = ((sh - 1 - x) * sw + y) as usize;
                let d = (y * w + x) as usize;
                pict.pixels[d] = self.pict.pixels[s];
                mask[d] = self.mask[s];
            }
        }
        Self {
            pict,
            mask,
            xoffs: sh - 1 - self.yoffs,
            yoffs: self.xoffs,
            ..self.clone()
        }
    }

    /// Scaled to w by h by nearest pixel (`StrBMOB`), handle scaled too.
    pub fn stretch(&self, w: i32, h: i32) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        let (sw, sh) = (self.w(), self.h());
        let mut pict = Bitmap::new(w, h, self.xpcolor);
        let mut mask = vec![false; (w * h) as usize];
        for y in 0..h {
            let sy = (y as i64 * sh as i64 / h as i64) as i32;
            for x in 0..w {
                let sx = (x as i64 * sw as i64 / w as i64) as i32;
                let s = (sy * sw + sx) as usize;
                let d = (y * w + x) as usize;
                pict.pixels[d] = self.pict.pixels[s];
                mask[d] = self.mask[s];
            }
        }
        Self {
            pict,
            mask,
            xoffs: (self.xoffs as i64 * w as i64 / sw.max(1) as i64) as i32,
            yoffs: (self.yoffs as i64 * h as i64 / sh.max(1) as i64) as i32,
            ..self.clone()
        }
    }

    /// Rotated by the angle whose sine and cosine are given (`BMRot`):
    /// the result is big enough to hold the whole turned brush.
    pub fn rotate(&self, sin: f64, cos: f64) -> Self {
        let (w, h) = (self.w() as f64, self.h() as f64);
        let neww = (w * cos.abs() + h * sin.abs()).round().max(1.0) as i32;
        let newh = (h * cos.abs() + w * sin.abs()).round().max(1.0) as i32;
        let mut pict = Bitmap::new(neww, newh, self.xpcolor);
        // Map each destination pixel's center back into the source.
        let (cx, cy) = (neww as f64 / 2.0, newh as f64 / 2.0);
        let (scx, scy) = (w / 2.0, h / 2.0);
        for yn in 0..newh {
            for xn in 0..neww {
                let dx = xn as f64 + 0.5 - cx;
                let dy = yn as f64 + 0.5 - cy;
                let sx = (dx * cos + dy * sin + scx).floor() as i32;
                let sy = (-dx * sin + dy * cos + scy).floor() as i32;
                if self.opaque(sx, sy) {
                    pict.set(xn, yn, self.pict.get(sx, sy));
                }
            }
        }
        let mut out = Self {
            pict,
            mask: Vec::new(),
            xoffs: neww / 2,
            yoffs: newh / 2,
            ..self.clone()
        };
        out.remask_keep_pen();
        out
    }

    /// Slanted sideways: the bottom row moves dx pixels relative to the top
    /// (`BMShearX`).
    pub fn shear_x(&self, dx: i32) -> Self {
        if dx == 0 {
            return self.clone();
        }
        let (w, h) = (self.w(), self.h());
        let nw = w + dx.abs();
        let mut pict = Bitmap::new(nw, h, self.xpcolor);
        let mut mask = vec![false; (nw * h) as usize];
        let (xinc, mut x) = if dx < 0 { (-1, dx.abs()) } else { (1, 0) };
        let mut sum = h / 2;
        for y in 0..h {
            for sx in 0..w {
                let s = (y * w + sx) as usize;
                let d = (y * nw + x + sx) as usize;
                pict.pixels[d] = self.pict.pixels[s];
                mask[d] = self.mask[s];
            }
            sum += dx.abs();
            while sum > h {
                x += xinc;
                sum -= h;
            }
        }
        Self {
            pict,
            mask,
            ..self.clone()
        }
    }

    /// Bent along a curve (`BMBendH`): each row slides sideways by the
    /// curve's offset at that row; `bulge` is how far the middle row moves.
    pub fn bend_h(&self, bulge: i32) -> Self {
        let (w, h) = (self.w(), self.h());
        let offs = bend_offsets(h, bulge);
        let min = *offs.iter().min().unwrap_or(&0);
        let max = *offs.iter().max().unwrap_or(&0);
        let nw = w + (max - min);
        let mut pict = Bitmap::new(nw, h, self.xpcolor);
        let mut mask = vec![false; (nw * h) as usize];
        for y in 0..h {
            let x0 = offs[y as usize] - min;
            for sx in 0..w {
                let s = (y * w + sx) as usize;
                let d = (y * nw + x0 + sx) as usize;
                pict.pixels[d] = self.pict.pixels[s];
                mask[d] = self.mask[s];
            }
        }
        Self {
            pict,
            mask,
            xoffs: nw / 2,
            ..self.clone()
        }
    }

    /// Bent up or down (`BMBendV`): each column slides by the curve.
    pub fn bend_v(&self, bulge: i32) -> Self {
        let (w, h) = (self.w(), self.h());
        let offs = bend_offsets(w, bulge);
        let min = *offs.iter().min().unwrap_or(&0);
        let max = *offs.iter().max().unwrap_or(&0);
        let nh = h + (max - min);
        let mut pict = Bitmap::new(w, nh, self.xpcolor);
        let mut mask = vec![false; (w * nh) as usize];
        for x in 0..w {
            let y0 = offs[x as usize] - min;
            for sy in 0..h {
                let s = (sy * w + x) as usize;
                let d = ((y0 + sy) * w + x) as usize;
                pict.pixels[d] = self.pict.pixels[s];
                mask[d] = self.mask[s];
            }
        }
        Self {
            pict,
            mask,
            yoffs: nh / 2,
            ..self.clone()
        }
    }

    /// Every pixel of color `from` becomes `to`, and the mask is remade
    /// (`BrBgToFg`, with from = background and to = foreground).
    pub fn map_color(&self, from: Pixel, to: Pixel) -> Self {
        let mut out = self.clone();
        for p in out.pict.pixels.iter_mut() {
            if *p == from {
                *p = to;
            }
        }
        out.remask();
        out
    }

    /// Remaps the brush's colors from the palette it was made with to the
    /// best fit in the current one (`BMRemapCols`): the most common colors
    /// are matched first, each taking a palette entry of its own until they
    /// run out. Returns the brush; its transparent color is remapped too.
    pub fn remap(&self, old_pal: &[Rgb], new_pal: &[Rgb], n_colors: usize) -> Self {
        let mut counts = [0usize; 256];
        for &p in &self.pict.pixels {
            counts[p as usize] += 1;
        }
        let mut order: Vec<usize> = (0..256).filter(|&c| counts[c] > 0).collect();
        order.sort_by(|a, b| counts[*b].cmp(&counts[*a]));
        let mut map = [0 as Pixel; 256];
        let mut used = vec![false; n_colors];
        for &c in &order {
            let col = old_pal.get(c).copied().unwrap_or(0);
            let free = used.iter().any(|u| !u);
            let best = (0..n_colors)
                .filter(|&i| !free || !used[i])
                .min_by_key(|&i| color_distance(new_pal[i], col))
                .unwrap_or(0);
            used[best] = true;
            map[c] = best as Pixel;
        }
        let mut out = self.clone();
        for p in out.pict.pixels.iter_mut() {
            *p = map[*p as usize];
        }
        out.xpcolor = map[self.xpcolor as usize];
        out.remask();
        out
    }

    fn remask_keep_pen(&mut self) {
        self.remask();
    }
}

/// The sideways offset of each of `n` rows along a parabola through the
/// ends (offset 0) and the middle (offset `bulge`).
fn bend_offsets(n: i32, bulge: i32) -> Vec<i32> {
    let last = (n - 1).max(1) as f64;
    (0..n)
        .map(|i| {
            let t = i as f64 / last;
            (4.0 * bulge as f64 * t * (1.0 - t)).round() as i32
        })
        .collect()
}
