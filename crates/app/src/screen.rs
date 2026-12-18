//! The window's contents as one indexed buffer in logical pixels. Indices
//! below 256 are the picture's palette; the interface draws in its own
//! fixed colors above that, so changing the palette never recolors the
//! menus.
//! Text is kept aside and drawn smooth at full resolution when the buffer
//! is shown.

use dpaint_engine::palette::{MAX_COLORS, Rgb};
use dpaint_engine::{Bitmap, Rect};

use crate::text;

/// Interface colors.
pub const BAR: u16 = 256;
pub const FACE: u16 = 257;
pub const TEXT: u16 = 258;
pub const DISABLED: u16 = 259;
pub const BORDER: u16 = 260;
pub const SHADOW: u16 = 261;
pub const WHITE: u16 = 262;
pub const ACCENT: u16 = 263;
pub const ACCENT_TEXT: u16 = 264;
pub const WORKSPACE: u16 = 265;
pub const BUTTON: u16 = 266;
pub const PRESSED: u16 = 267;
pub const DARK: u16 = 268;
pub const HOVER: u16 = 269;
/// The stencil's half-tone overlay.
pub const STENCIL: u16 = 270;
/// The pixel grid at high zoom.
pub const PIXGRID: u16 = 271;

const UI_RGB: [u32; 16] = [
    0xf3f3f3, // BAR
    0xe6e6e6, // FACE
    0x1f1f1f, // TEXT
    0x9a9a9a, // DISABLED
    0xbdbdbd, // BORDER
    0xb0b0b0, // SHADOW
    0xffffff, // WHITE
    0x2f6fd6, // ACCENT
    0xffffff, // ACCENT_TEXT
    0x4a4a4e, // WORKSPACE
    0xfbfbfb, // BUTTON
    0xc9d9f2, // PRESSED
    0x2b2b2b, // DARK
    0xdde7f7, // HOVER
    0xff5fa0, // STENCIL
    0x8a8a8a, // PIXGRID
];

/// The 8x8 glyph for a character: row bytes, least significant bit
/// leftmost. The text tool paints with it.
pub fn glyph(c: char) -> [u8; 8] {
    let i = c as usize;
    if i < 128 {
        font8x8::legacy::BASIC_LEGACY[i]
    } else if (0xa0..0x100).contains(&i) {
        font8x8::legacy::LATIN_LEGACY[i - 0xa0]
    } else {
        font8x8::legacy::BASIC_LEGACY['?' as usize]
    }
}

/// A buffer of colors: palette indices and interface colors.
pub struct Buf {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u16>,
}

impl Buf {
    fn new(w: i32, h: i32, c: u16) -> Self {
        Self {
            w,
            h,
            px: vec![c; (w.max(0) * h.max(0)) as usize],
        }
    }
    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }
    pub fn set(&mut self, x: i32, y: i32, c: u16) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = c;
        }
    }
    fn fill(&mut self, c: u16) {
        self.px.fill(c);
    }
    fn fill_rect(&mut self, r: Rect, c: u16) {
        if let Some(r) = r.intersect(&self.bounds()) {
            for y in r.y..r.bottom() {
                let i = (y * self.w + r.x) as usize;
                self.px[i..i + r.w as usize].fill(c);
            }
        }
    }
}

struct TextOp {
    s: String,
    x: i32,
    baseline: i32,
    color: u16,
    layer: u32,
    clip: Option<Rect>,
}

/// A vector icon (an SVG document), drawn at the display's resolution.
struct IconOp {
    svg: String,
    r: Rect,
    layer: u32,
}

/// A true-color image over the buffer (the picture zoomed out, averaged).
struct PicOp {
    r: Rect,
    px: Vec<u32>,
    layer: u32,
}

pub struct Screen {
    pub bm: Buf,
    pics: Vec<PicOp>,
    texts: Vec<TextOp>,
    icons: Vec<IconOp>,
    /// Popups (menus, requesters) in front: text from below is hidden
    /// under them.
    layers: Vec<Rect>,
    clip: Option<Rect>,
}

impl Screen {
    pub fn new(w: i32, h: i32) -> Self {
        Self {
            bm: Buf::new(w, h, FACE),
            texts: Vec::new(),
            pics: Vec::new(),
            icons: Vec::new(),
            layers: Vec::new(),
            clip: None,
        }
    }

    pub fn w(&self) -> i32 {
        self.bm.w
    }

    pub fn resize(&mut self, w: i32, h: i32) {
        if self.bm.w != w || self.bm.h != h {
            self.bm = Buf::new(w, h, FACE);
        }
    }

    pub fn clear(&mut self) {
        self.bm.fill(FACE);
        self.texts.clear();
        self.icons.clear();
        self.pics.clear();
        self.layers.clear();
        self.clip = None;
    }

    /// A true-color image (r.w x r.h, rows of 0xRRGGBB) at r, over the
    /// buffer.
    pub fn picture(&mut self, r: Rect, px: Vec<u32>) {
        self.pics.push(PicOp {
            r,
            px,
            layer: self.layers.len() as u32,
        });
    }

    /// An SVG icon filling r, drawn smooth at the display's resolution
    /// over what the buffer holds there.
    pub fn icon(&mut self, r: Rect, svg: String) {
        self.icons.push(IconOp {
            svg,
            r,
            layer: self.layers.len() as u32,
        });
    }

    /// Starts a popup covering r: what is drawn from now on is in front.
    pub fn begin_layer(&mut self, r: Rect) {
        self.layers.push(r);
    }

    pub fn fill_rect(&mut self, r: Rect, c: impl Into<u16>) {
        self.bm.fill_rect(r, c.into());
    }


    /// A one-pixel frame.
    pub fn frame(&mut self, r: Rect, c: impl Into<u16> + Copy) {
        if r.is_empty() {
            return;
        }
        self.fill_rect(Rect::new(r.x, r.y, r.w, 1), c);
        self.fill_rect(Rect::new(r.x, r.bottom() - 1, r.w, 1), c);
        self.fill_rect(Rect::new(r.x, r.y, 1, r.h), c);
        self.fill_rect(Rect::new(r.right() - 1, r.y, 1, r.h), c);
    }

    /// A popup's box: a border and a soft shadow, filled with bg.
    pub fn popup(&mut self, r: Rect, bg: u16) {
        self.fill_rect(Rect::new(r.x + 3, r.bottom(), r.w - 1, 2), SHADOW);
        self.fill_rect(Rect::new(r.right(), r.y + 3, 2, r.h + 1), SHADOW);
        self.fill_rect(r, bg);
        self.frame(r, BORDER);
    }

    /// Text with its baseline at y, in interface color fg. Returns its
    /// width.
    pub fn text(&mut self, s: &str, x: i32, y: i32, fg: u16) -> i32 {
        self.texts.push(TextOp {
            s: s.to_string(),
            x,
            baseline: y,
            color: fg,
            layer: self.layers.len() as u32,
            clip: self.clip,
        });
        text::width(s)
    }

    /// Text centered in r.
    pub fn text_in(&mut self, s: &str, r: Rect, fg: u16) {
        let x = r.x + (r.w - text::width(s)) / 2;
        let y = r.y + (r.h + text::ASCENT - 1) / 2;
        self.text(s, x, y, fg);
    }

    /// Copies part of a bitmap, magnified, into `dst`; outside the bitmap
    /// shows `outside`.
    #[allow(clippy::too_many_arguments)]
    pub fn magnify(
        &mut self,
        src: &Bitmap,
        sx: i32,
        sy: i32,
        dst: Rect,
        mx: i32,
        my: i32,
        outside: u16,
    ) {
        for y in dst.y..dst.bottom() {
            let py = sy + (y - dst.y).div_euclid(my);
            for x in dst.x..dst.right() {
                let px = sx + (x - dst.x).div_euclid(mx);
                let c = if src.in_bounds(px, py) {
                    src.get(px, py) as u16
                } else {
                    outside
                };
                self.bm.set(x, y, c);
            }
        }
    }

    /// `magnify` for an RGB bitmap (pixels 0xRRGGBB), as a true-color
    /// image.
    #[allow(clippy::too_many_arguments)]
    pub fn magnify_rgb(
        &mut self,
        src: &Bitmap,
        sx: i32,
        sy: i32,
        dst: Rect,
        mx: i32,
        my: i32,
        outside: u16,
    ) {
        let out = ui_rgb(outside);
        let mut px = Vec::with_capacity((dst.w.max(0) * dst.h.max(0)) as usize);
        for y in 0..dst.h {
            let py = sy + y.div_euclid(my);
            for x in 0..dst.w {
                let pxx = sx + x.div_euclid(mx);
                px.push(if src.in_bounds(pxx, py) { src.get(pxx, py) & 0xffffff } else { out });
            }
        }
        self.picture(dst, px);
    }

    /// Shows the buffer: `buf` is `pw` x `ph` physical pixels, `scale` to
    /// a logical one, the palette giving the picture's colors.
    pub fn present(
        &self,
        colors: &[Rgb; MAX_COLORS],
        buf: &mut [u32],
        pw: usize,
        ph: usize,
        scale: u32,
    ) {
        let mut lut = [0u32; MAX_COLORS + UI_RGB.len()];
        lut[..MAX_COLORS].copy_from_slice(colors);
        lut[MAX_COLORS..].copy_from_slice(&UI_RGB);
        let s = scale as usize;
        let bm = &self.bm;
        let ww = (bm.w as usize * s).min(pw);
        for y in 0..bm.h as usize {
            let py = y * s;
            if py >= ph {
                break;
            }
            let row = &bm.px[y * bm.w as usize..(y + 1) * bm.w as usize];
            {
                let line = &mut buf[py * pw..py * pw + pw];
                for (x, px) in line.iter_mut().take(ww).enumerate() {
                    *px = lut[row[x / s] as usize];
                }
            }
            for k in 1..s {
                if py + k < ph {
                    buf.copy_within(py * pw..py * pw + pw, (py + k) * pw);
                }
            }
        }
        for op in &self.pics {
            let above = &self.layers[op.layer as usize..];
            for y in 0..op.r.h {
                let ly = op.r.y + y;
                for x in 0..op.r.w {
                    let lx = op.r.x + x;
                    if lx < 0 || ly < 0 || above.iter().any(|r| r.contains(lx, ly)) {
                        continue;
                    }
                    let c = op.px[(y * op.r.w + x) as usize];
                    for ky in 0..s {
                        let py = ly as usize * s + ky;
                        if py >= ph {
                            break;
                        }
                        for kx in 0..s {
                            let px = lx as usize * s + kx;
                            if px < pw {
                                buf[py * pw + px] = c;
                            }
                        }
                    }
                }
            }
        }
        for op in &self.icons {
            let above = &self.layers[op.layer as usize..];
            crate::icons::composite(&op.svg, op.r, buf, pw, ph, scale, &|x, y| {
                !above.iter().any(|r| r.contains(x, y))
            });
        }
        text::with_font(|f| {
            for t in &self.texts {
                let above = &self.layers[t.layer as usize..];
                let clip = t.clip;
                let visible = |x: i32, y: i32| {
                    clip.is_none_or(|c| c.contains(x, y)) && !above.iter().any(|r| r.contains(x, y))
                };
                f.draw(
                    buf,
                    pw,
                    ph,
                    scale,
                    t.x,
                    t.baseline,
                    &t.s,
                    lut[t.color as usize],
                    &visible,
                );
            }
        });
    }
}

/// An interface color as SVG wants it.
pub fn hex(c: u16) -> String {
    format!("#{:06x}", UI_RGB[(c as usize).saturating_sub(MAX_COLORS).min(UI_RGB.len() - 1)])
}

/// The color of interface color `c` (256 and up).
pub fn ui_rgb(c: u16) -> u32 {
    UI_RGB.get((c as usize).wrapping_sub(MAX_COLORS)).copied().unwrap_or(0)
}
