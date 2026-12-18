//! RGB (true-color) pictures, DeluxePaint V's 24-bit backing store:
//! switching a picture between indexed and RGB (Picture ▸ Mode), and
//! opening full-color files as RGB pictures. In an RGB picture every
//! pixel is a color (0xRRGGBB) and the palette is only colors to pick
//! from.

use std::collections::HashSet;
use std::sync::Arc;

use dpaint_engine::palette::{self, MAX_COLORS, Rgb};
use dpaint_engine::{Bitmap, Brush, Pixel, quantize};

use crate::dp::Dp;

fn map_bitmap(bm: &mut Bitmap, f: &impl Fn(Pixel) -> Pixel) {
    for p in bm.pixels.iter_mut() {
        *p = f(*p);
    }
}

/// The brush's pixels through `f`; which pixels are clear stays as it was.
fn map_brush(b: &mut Brush, f: &impl Fn(Pixel) -> Pixel) {
    map_bitmap(&mut b.pict, f);
    b.xpcolor = f(b.xpcolor);
}

impl Dp {
    /// Everything but the frames that holds pixels, through `f`: the
    /// spare page, the brushes, the fixed background, the colors in use.
    fn map_pixels(&mut self, f: &impl Fn(Pixel) -> Pixel) {
        if let Some(sp) = self.spare.as_mut() {
            map_bitmap(sp, f);
        }
        if let Some(fb) = self.fixed_bg.as_mut() {
            map_bitmap(Arc::make_mut(fb), f);
        }
        for b in [&mut self.brush, &mut self.orig_brush, &mut self.spare_brush, &mut self.fill_pattern]
            .into_iter()
            .flatten()
        {
            map_brush(b, f);
        }
        if let Some(ab) = self.anim.brush.as_mut() {
            for c in ab.cels.iter_mut() {
                map_brush(c, f);
            }
        }
        self.ps.fg = f(self.ps.fg);
        self.ps.bg = f(self.ps.bg);
        self.spare_xpc = f(self.spare_xpc);
    }

    fn set_rgb(&mut self, rgb: bool) {
        self.rgb = rgb;
        self.ps.rgb = rgb;
        // A stencil by color meant the old pixels' colors.
        if self.stencil_colors.is_some() || self.stencil_rgb.is_some() {
            self.stencil = None;
            self.stencil_colors = None;
            self.stencil_rgb = None;
            self.stencil_on = false;
            self.stencil_show = false;
        }
        self.history_clear();
        self.undo = self.canvas.clone();
        self.set_cyc_paint();
    }

    /// Picture ▸ Mode ▸ RGB: each pixel becomes its color (each frame's
    /// through its own palette). Nothing is lost.
    pub fn make_rgb(&mut self) {
        if self.rgb {
            return;
        }
        self.abort_imode();
        self.kill_ccyc();
        self.store_palette();
        let cur = self.anim.cur;
        for i in 0..self.n_frames() {
            let pal = self.anim.palettes[self.frame_palette(i)];
            let f = |p: Pixel| pal[(p as usize).min(MAX_COLORS - 1)];
            if i == cur {
                map_bitmap(&mut self.canvas, &f);
            } else {
                map_bitmap(&mut self.anim.frames[i], &f);
            }
        }
        let pal = self.colors;
        self.map_pixels(&|p: Pixel| pal[(p as usize).min(MAX_COLORS - 1)]);
        self.one_palette();
        self.set_rgb(true);
    }

    /// The RGB picture's distinct colors, up to `max` + 1 of them.
    pub fn rgb_colors(&self, max: usize) -> Vec<Rgb> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        'all: for i in 0..self.n_frames() {
            for &p in &self.frame(i).pixels {
                if seen.insert(p) {
                    out.push(p);
                    if out.len() > max {
                        break 'all;
                    }
                }
            }
        }
        out
    }

    /// Picture ▸ Mode ▸ Indexed: the picture in the palette when every
    /// color is in it, else in its own colors when there are few enough,
    /// else in the best palette of as many colors (`Recompute`), dithered
    /// if File ▸ Preferences says so.
    pub fn make_indexed(&mut self) {
        if !self.rgb {
            return;
        }
        self.abort_imode();
        let n = self.n_colors;
        let used = self.rgb_colors(n);
        let mut cols = self.colors;
        let in_palette = used.iter().all(|c| cols[..n].contains(c));
        if !in_palette {
            let pal = if used.len() <= n {
                used.clone()
            } else {
                let all: Vec<Rgb> = (0..self.n_frames()).flat_map(|i| self.frame(i).pixels.clone()).collect();
                quantize::median_cut(&all, n)
            };
            cols[..pal.len()].copy_from_slice(&pal);
        }
        let pal = cols[..n].to_vec();
        let dither = self.dither && used.len() > n;
        let (w, h) = (self.canvas.w as usize, self.canvas.h as usize);
        let cur = self.anim.cur;
        for i in 0..self.n_frames() {
            let bm = if i == cur { &mut self.canvas } else { &mut self.anim.frames[i] };
            if bm.w as usize != w || bm.h as usize != h {
                continue;
            }
            let idx = quantize::remap(&bm.pixels, w, h, &pal, dither);
            for (d, s) in bm.pixels.iter_mut().zip(idx) {
                *d = s as Pixel;
            }
        }
        self.map_pixels(&|p: Pixel| palette::nearest(&pal, n, p) as Pixel);
        self.set_rgb(false);
        self.load_colors(&cols);
        self.one_palette();
    }

    /// Puts frames of an opened full-color picture in place (all of
    /// them, or the current frame's alone), the picture becoming RGB.
    pub fn take_full_color(&mut self, full: Vec<Bitmap>) {
        if !self.rgb {
            self.make_rgb();
        }
        let cur = self.anim.cur;
        if full.len() == self.n_frames() {
            for (i, f) in full.into_iter().enumerate() {
                if i == cur {
                    self.canvas = f;
                } else {
                    self.anim.frames[i] = f;
                }
            }
        } else if let Some(f) = full.into_iter().next() {
            self.canvas = f;
        }
        self.set_rgb(true);
    }

    /// An indexed picture was opened over an RGB one: the picture is
    /// indexed again, the brushes and colors in use going to the nearest
    /// of its palette.
    pub fn take_indexed(&mut self) {
        if !self.rgb {
            return;
        }
        let n = self.n_colors;
        let pal = self.colors[..n].to_vec();
        self.map_pixels(&|p: Pixel| palette::nearest(&pal, n, p) as Pixel);
        self.set_rgb(false);
    }

    /// The current frame (just put in place from a file, in the palette)
    /// in true color, for an RGB animation.
    pub fn frame_to_rgb(&mut self) {
        let pal = self.colors;
        map_bitmap(&mut self.canvas, &|p: Pixel| pal[(p as usize).min(MAX_COLORS - 1)]);
        self.set_rgb(true);
    }
}
