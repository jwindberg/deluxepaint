//! Indexed-color bitmaps and boxes: the Amiga's planar BitMap, flattened to
//! one byte per pixel.

/// A rectangle: DeluxePaint's `Box`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    /// The box with two corners at the given points, both included
    /// (`BoxTwoPts`).
    pub fn from_points(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        let (l, r) = (x0.min(x1), x0.max(x1));
        let (t, b) = (y0.min(y1), y0.max(y1));
        Self::new(l, t, r - l + 1, b - t + 1)
    }

    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    /// The intersection, or `None` (`BoxAnd`).
    pub fn intersect(&self, other: &Rect) -> Option<Rect> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let r = self.right().min(other.right());
        let b = self.bottom().min(other.bottom());
        (r > x && b > y).then(|| Rect::new(x, y, r - x, b - y))
    }

    /// The smallest box holding both (`EncloseBox`).
    pub fn union(&self, other: &Rect) -> Rect {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let r = self.right().max(other.right());
        let b = self.bottom().max(other.bottom());
        Rect::new(x, y, r - x, b - y)
    }
}

/// A pixel: a palette index (0 to 255) in an indexed picture, or a colour
/// (0xRRGGBB) in an RGB one.
pub type Pixel = u32;

/// An image, one `Pixel` per pixel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub w: i32,
    pub h: i32,
    pub pixels: Vec<Pixel>,
}

impl Bitmap {
    pub fn new(w: i32, h: i32, fill: Pixel) -> Self {
        let (w, h) = (w.max(0), h.max(0));
        Self {
            w,
            h,
            pixels: vec![fill; (w * h) as usize],
        }
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }

    #[inline]
    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h
    }

    /// The pixel, or 0 outside the bitmap.
    #[inline]
    pub fn get(&self, x: i32, y: i32) -> Pixel {
        if self.in_bounds(x, y) {
            self.pixels[(y * self.w + x) as usize]
        } else {
            0
        }
    }

    #[inline]
    pub fn set(&mut self, x: i32, y: i32, c: Pixel) {
        if self.in_bounds(x, y) {
            self.pixels[(y * self.w + x) as usize] = c;
        }
    }

    pub fn fill(&mut self, c: Pixel) {
        self.pixels.fill(c);
    }

    pub fn fill_rect(&mut self, r: Rect, c: Pixel) {
        if let Some(r) = r.intersect(&self.bounds()) {
            for y in r.y..r.bottom() {
                let row = (y * self.w) as usize;
                self.pixels[row + r.x as usize..row + r.right() as usize].fill(c);
            }
        }
    }

    /// A copy of the rectangle `r`; pixels outside this bitmap become
    /// `outside`.
    pub fn extract(&self, r: Rect, outside: Pixel) -> Bitmap {
        let mut out = Bitmap::new(r.w, r.h, outside);
        if let Some(c) = r.intersect(&self.bounds()) {
            for y in c.y..c.bottom() {
                let src = (y * self.w + c.x) as usize;
                let dst = ((y - r.y) * out.w + (c.x - r.x)) as usize;
                out.pixels[dst..dst + c.w as usize]
                    .copy_from_slice(&self.pixels[src..src + c.w as usize]);
            }
        }
        out
    }

    /// Copies all of `src` with its top left at (x, y), clipped to `clip`.
    pub fn blit(&mut self, src: &Bitmap, x: i32, y: i32, clip: Rect) {
        let dst = Rect::new(x, y, src.w, src.h);
        let Some(c) = dst
            .intersect(&clip)
            .and_then(|c| c.intersect(&self.bounds()))
        else {
            return;
        };
        for yy in c.y..c.bottom() {
            let s = ((yy - y) * src.w + (c.x - x)) as usize;
            let d = (yy * self.w + c.x) as usize;
            self.pixels[d..d + c.w as usize].copy_from_slice(&src.pixels[s..s + c.w as usize]);
        }
    }

    /// Copies the rectangle `r` (same coordinates in both) from `src`.
    pub fn copy_rect_from(&mut self, src: &Bitmap, r: Rect) {
        let Some(c) = r
            .intersect(&self.bounds())
            .and_then(|c| c.intersect(&src.bounds()))
        else {
            return;
        };
        for y in c.y..c.bottom() {
            let s = (y * src.w + c.x) as usize;
            let d = (y * self.w + c.x) as usize;
            self.pixels[d..d + c.w as usize].copy_from_slice(&src.pixels[s..s + c.w as usize]);
        }
    }

    /// Exchanges the rectangle `r` with the same rectangle of `other`.
    pub fn swap_rect(&mut self, other: &mut Bitmap, r: Rect) {
        let Some(c) = r
            .intersect(&self.bounds())
            .and_then(|c| c.intersect(&other.bounds()))
        else {
            return;
        };
        for y in c.y..c.bottom() {
            let a = (y * self.w + c.x) as usize;
            let b = (y * other.w + c.x) as usize;
            self.pixels[a..a + c.w as usize]
                .swap_with_slice(&mut other.pixels[b..b + c.w as usize]);
        }
    }

    /// The bounding box of pixels that differ from `other` (same size).
    pub fn diff_box(&self, other: &Bitmap) -> Option<Rect> {
        if self.w != other.w || self.h != other.h {
            return Some(self.bounds());
        }
        let mut found: Option<Rect> = None;
        for y in 0..self.h {
            let row = (y * self.w) as usize..((y + 1) * self.w) as usize;
            let (a, b) = (&self.pixels[row.clone()], &other.pixels[row]);
            if a == b {
                continue;
            }
            let l = a.iter().zip(b).position(|(p, q)| p != q).unwrap() as i32;
            let r = a.iter().zip(b).rposition(|(p, q)| p != q).unwrap() as i32;
            let line = Rect::new(l, y, r - l + 1, 1);
            found = Some(found.map_or(line, |f| f.union(&line)));
        }
        found
    }
}
