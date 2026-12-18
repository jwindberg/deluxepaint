//! The system clipboard: Edit ▸ Copy puts the brush (or, with no brush,
//! the picture) there as an image; Edit ▸ Paste makes the clipboard's
//! image the brush, its colors matched to the palette.

use dpaint_engine::quantize;
use dpaint_engine::{Bitmap, Brush};

use crate::dp::Dp;

impl Dp {
    fn clipboard(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.clip.is_none() {
            self.clip = arboard::Clipboard::new().ok();
        }
        self.clip.as_mut()
    }

    /// Edit ▸ Copy.
    pub fn copy_to_clipboard(&mut self) {
        let colors = self.display_colors();
        let (bm, clear) = match &self.brush {
            Some(b) => (b.pict.clone(), Some(b.xpcolor)),
            None => (self.canvas.clone(), None),
        };
        let mut bytes = Vec::with_capacity(bm.pixels.len() * 4);
        for &p in &bm.pixels {
            let c = if self.rgb { p & 0xffffff } else { colors[p as usize] };
            let a = if Some(p) == clear { 0 } else { 255 };
            bytes.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, a]);
        }
        let img = arboard::ImageData {
            width: bm.w as usize,
            height: bm.h as usize,
            bytes: bytes.into(),
        };
        let ok = self.clipboard().is_some_and(|c| c.set_image(img).is_ok());
        if !ok {
            self.message(" Couldn't copy to the clipboard.", "");
        }
    }

    /// Edit ▸ Paste: the clipboard's image as the brush. Clear pixels are
    /// its transparent color; the rest take the nearest palette colors
    /// (dithered, if full-color pictures are).
    pub fn paste_from_clipboard(&mut self) {
        let Some(img) = self.clipboard().and_then(|c| c.get_image().ok()) else {
            self.message(" The clipboard holds no picture.", "");
            return;
        };
        let (w, h) = (img.width, img.height);
        if w == 0 || h == 0 || img.bytes.len() < w * h * 4 {
            return;
        }
        let n = self.n_colors;
        let pal = &self.colors[..n];
        let rgb: Vec<u32> = img
            .bytes
            .as_chunks::<4>().0.iter()
            .map(|c| (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32)
            .collect();
        let mut px: Vec<dpaint_engine::Pixel> = if self.rgb {
            rgb
        } else {
            quantize::remap(&rgb, w, h, pal, self.dither).into_iter().map(Into::into).collect()
        };
        // The transparent color: the background, as for a brush picked up.
        let clear = self.ps.bg;
        let any_clear = img.bytes.as_chunks::<4>().0.iter().any(|c| c[3] < 128);
        if any_clear {
            for (p, c) in px.iter_mut().zip(img.bytes.as_chunks::<4>().0) {
                if c[3] < 128 {
                    *p = clear;
                }
            }
        }
        let bm = Bitmap { w: w as i32, h: h as i32, pixels: px };
        let colors = self.colors;
        self.set_brush_pixels(Brush::from_pict(bm, clear), &colors);
    }
}
