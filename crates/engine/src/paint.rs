//! The paint modes (PGRAPH.C, BMOB.C, SHADE.C, BLEND.C, CCYCLE.C, and
//! DeluxePaint V's Smooth, Mix and Rubthru): how a dot, a span or the brush
//! combines with the picture.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::bitmap::{Bitmap, Pixel, Rect};
use crate::brush::Brush;
use crate::palette::{self, Rgb};

/// DeluxePaint's paint modes, in the order of the Mode menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaintMode {
    /// "Matte" ("Object" in DeluxePaint I): the brush's own colors.
    Mask = 0,
    /// The brush's shape in the foreground color.
    Color = 1,
    /// The whole brush rectangle, background included.
    Replace = 2,
    Smear = 3,
    Shade = 4,
    Blend = 5,
    /// Color, but the foreground color steps through its cycle range.
    Cycle = 6,
    Xor = 7,
    /// Softens edges: each pixel becomes the palette color nearest the
    /// weighted average of it and its neighbors.
    Smooth = 8,
    /// The foreground color mixes half and half with the picture.
    Mix = 9,
    /// Copies the spare page through the brush.
    Rubthru = 10,
}

impl PaintMode {
    /// DeluxePaint V's Mode menu, in order (F1 to F8, then Mix and
    /// Rubthru).
    pub const MENU: [PaintMode; 10] = [
        PaintMode::Mask,
        PaintMode::Color,
        PaintMode::Replace,
        PaintMode::Smear,
        PaintMode::Shade,
        PaintMode::Blend,
        PaintMode::Cycle,
        PaintMode::Smooth,
        PaintMode::Mix,
        PaintMode::Rubthru,
    ];

    /// The name the title bar shows (DISPNUM.C `modeNames`).
    pub fn name(self) -> &'static str {
        match self {
            PaintMode::Mask => "Matte",
            PaintMode::Color => "Color",
            PaintMode::Replace => "Replace",
            PaintMode::Smear => "Smear",
            PaintMode::Shade => "Shade",
            PaintMode::Blend => "Blend",
            PaintMode::Cycle => "Cycle",
            PaintMode::Xor => "Xor",
            PaintMode::Smooth => "Smooth",
            PaintMode::Mix => "Mix",
            PaintMode::Rubthru => "Rubthru",
        }
    }

    /// Modes that work on the colors already in the picture, painting as
    /// they drag.
    pub fn reworks_picture(self) -> bool {
        matches!(
            self,
            PaintMode::Smear | PaintMode::Shade | PaintMode::Blend | PaintMode::Smooth
        )
    }

    pub fn from_index(i: usize) -> PaintMode {
        *PaintMode::MENU.get(i).unwrap_or(&PaintMode::Color)
    }
}

/// Everything that decides how paint goes down, and the state the smearing
/// and blending modes carry from one dab to the next.
#[derive(Clone, Debug)]
pub struct PaintState {
    pub mode: PaintMode,
    pub fg: Pixel,
    /// The background color, which is also the transparent color.
    pub bg: Pixel,
    /// Painting with the right button: background color instead.
    pub erasing: bool,
    /// True while paint really goes into the picture; feedback only when
    /// false (Smear and Blend then act as Color).
    pub painting: bool,
    /// The shade range (cycle range 0): low..=high.
    pub shade_low: Pixel,
    pub shade_high: Pixel,
    pub n_colors: u16,
    /// An RGB picture: pixels, `fg` and `bg` are colors (0xRRGGBB), not
    /// palette indexes, and the modes that mix colors keep the mix.
    pub rgb: bool,
    /// An RGB picture's Shade range (`set_shade_ramp`) and what Shade
    /// made of each color.
    shade_ramp: Option<Vec<Rgb>>,
    shade_cache: RefCell<HashMap<(Pixel, bool), Option<Pixel>>>,
    /// The first dab of a stroke (smear and blend need a previous one).
    pub first_down: bool,
    smear_save: Option<Bitmap>,
    sm_last: Pixel,
    /// The picture's colors, for the modes that mix them.
    palette: Vec<Rgb>,
    nearest: RefCell<HashMap<Rgb, Pixel>>,
    /// The spare page, for Rubthru.
    pub rub: Option<Arc<Bitmap>>,
    /// The Effect menu's settings.
    pub fx: Effects,
    /// The pixels painted since the last anti-alias pass.
    dirty: RefCell<Vec<(i32, i32)>>,
}

/// How the Process effect changes what paint lands on (DeluxePaint V's
/// Effect ▸ Process).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Process {
    /// The picture's lightness in the paint's hue and saturation.
    Tint,
    /// Only the hue changes to the paint's.
    Hue,
    /// Only the lightness changes to the paint's.
    Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AntiAlias {
    #[default]
    None,
    Low,
    High,
}

/// A background texture (DeluxePaint V's Effect ▸ Texture): a picture
/// tiled over the canvas whose levels say how much paint each pixel takes,
/// 0 none to 255 all of it.
#[derive(Clone, Debug)]
pub struct Texture {
    pub w: i32,
    pub h: i32,
    pub level: Vec<u8>,
}

impl Texture {
    /// From a picture's pixel values, its palette ignored (as DeluxePaint V
    /// read textures): value 0 takes no paint, the highest value all of it.
    pub fn from_indexes(bm: &Bitmap, depth: u8) -> Texture {
        let top = ((1u32 << depth.clamp(1, 8)) - 1).max(1);
        let level = bm.pixels.iter().map(|&p| (p.min(top) * 255 / top) as u8).collect();
        Texture { w: bm.w.max(1), h: bm.h.max(1), level }
    }

    /// Effect ▸ Texture ▸ Invert.
    pub fn invert(&mut self) {
        for l in &mut self.level {
            *l = 255 - *l;
        }
    }

    /// The level at a canvas pixel, the texture repeating from the corner.
    pub fn at(&self, x: i32, y: i32) -> u8 {
        self.level[(y.rem_euclid(self.h) * self.w + x.rem_euclid(self.w)) as usize]
    }
}

/// The Effect menu: what happens to every pixel the paint modes lay down.
#[derive(Clone, Debug, Default)]
pub struct Effects {
    /// Protected pixels (non-zero), picture-sized.
    pub stencil: Option<Arc<Bitmap>>,
    /// The fixed background: painting with the background color (and
    /// erasing) brings it back.
    pub fixed: Option<Arc<Bitmap>>,
    pub process: Option<Process>,
    /// How much of the picture shows through new paint, 0 to 100 percent.
    pub translucency: u8,
    pub aa: AntiAlias,
    /// The background texture, when on.
    pub texture: Option<Arc<Texture>>,
    /// The paint medium (Effect ▸ Media), which works with a texture.
    pub media: Option<crate::media::Media>,
    /// The picture as the stroke began: Process and Translucency blend
    /// with this, so a stroke doesn't build up over itself.
    pub base: Option<Arc<Bitmap>>,
}

impl Effects {
    /// Whether any effect changes what a pixel write does.
    pub fn any(&self) -> bool {
        self.stencil.is_some()
            || self.fixed.is_some()
            || self.process.is_some()
            || self.translucency > 0
            || self.aa != AntiAlias::None
            || self.texture.is_some()
    }

    /// Whether Process, Translucency or a texture blend paint with the
    /// picture.
    pub fn blends(&self) -> bool {
        self.process.is_some() || self.translucency > 0 || self.texture.is_some()
    }
}

impl PaintState {
    pub fn new(n_colors: u16) -> Self {
        Self {
            mode: PaintMode::Color,
            fg: 1,
            bg: 0,
            erasing: false,
            painting: true,
            shade_low: 20.min(n_colors.saturating_sub(1) as Pixel),
            shade_high: (n_colors - 1) as Pixel,
            n_colors,
            rgb: false,
            shade_ramp: None,
            shade_cache: RefCell::new(HashMap::new()),
            first_down: true,
            smear_save: None,
            sm_last: 0,
            palette: palette::default_palette(5)[..n_colors.min(256) as usize].to_vec(),
            nearest: RefCell::new(HashMap::new()),
            fx: Effects::default(),
            dirty: RefCell::new(Vec::new()),
            rub: None,
        }
    }

    /// Tells the modes that mix colors what the palette is.
    pub fn set_palette(&mut self, colors: &[Rgb]) {
        if self.palette != colors {
            self.palette = colors.to_vec();
            self.nearest.borrow_mut().clear();
        }
    }

    /// The palette color nearest `c` (remembered, as a stroke asks for the
    /// same few colors many times).
    fn nearest(&self, c: Rgb) -> Pixel {
        if self.rgb {
            return c;
        }
        if let Some(&i) = self.nearest.borrow().get(&c) {
            return i;
        }
        let i = palette::nearest(&self.palette, self.palette.len(), c) as Pixel;
        self.nearest.borrow_mut().insert(c, i);
        i
    }

    fn rgb_of(&self, i: Pixel) -> Rgb {
        if self.rgb {
            return i & 0xffffff;
        }
        self.palette.get(i as usize).copied().unwrap_or(0)
    }

    /// The palette color nearest the average of colors a and b (`Blend`,
    /// `Mix`).
    fn mix(&self, a: Pixel, b: Pixel) -> Pixel {
        if a == b {
            return a;
        }
        let (ca, cb) = (self.rgb_of(a), self.rgb_of(b));
        let avg = |s: u32| ((((ca >> s) & 255) + ((cb >> s) & 255)) / 2) << s;
        self.nearest(avg(16) | avg(8) | avg(0))
    }

    /// The smoothed color at (x, y) of `src` (a copy of the picture): a
    /// weighted average of the pixel (twice) and its eight neighbors.
    fn smooth_at(&self, src: &Bitmap, x: i32, y: i32) -> Pixel {
        let center = src.get(x, y);
        let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
        let mut all_same = true;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (xx, yy) = (x + dx, y + dy);
                if !src.in_bounds(xx, yy) {
                    continue;
                }
                let i = src.get(xx, yy);
                all_same &= i == center;
                let c = self.rgb_of(i);
                let w = if dx == 0 && dy == 0 { 2 } else { 1 };
                r += ((c >> 16) & 255) * w;
                g += ((c >> 8) & 255) * w;
                b += (c & 255) * w;
                n += w;
            }
        }
        if all_same {
            return center;
        }
        self.nearest(((r / n) << 16) | ((g / n) << 8) | (b / n))
    }

    /// The pixel a mode that reads the picture puts at (x, y); `src` is a
    /// copy of the picture from before this dab.
    fn rework_pixel(&mut self, src: &Bitmap, x: i32, y: i32) -> Option<Pixel> {
        match self.mode {
            PaintMode::Smooth => Some(self.smooth_at(src, x, y)),
            PaintMode::Mix => {
                let fg = self.fg;
                Some(self.mix(fg, src.get(x, y)))
            }
            PaintMode::Rubthru => self
                .rub
                .as_ref()
                .filter(|r| r.in_bounds(x, y))
                .map(|r| r.get(x, y)),
            _ => None,
        }
    }

    /// Whether the mode reads the picture around a pixel (and so works
    /// from a copy).
    fn reads_neighbors(&self) -> bool {
        self.mode == PaintMode::Smooth
    }

    /// Every pixel the modes paint goes through here, for the Effect menu:
    /// the stencil protects pixels, erasing brings back a fixed background,
    /// and Process and Translucency blend the paint with the picture.
    #[inline]
    pub fn put(&self, canvas: &mut Bitmap, x: i32, y: i32, c: Pixel) {
        if !self.painting || !self.fx.any() {
            canvas.set(x, y, c);
            return;
        }
        if !canvas.in_bounds(x, y) || self.protected(x, y) {
            return;
        }
        let c = if self.erasing && c == self.bg {
            match &self.fx.fixed {
                Some(f) if f.in_bounds(x, y) => f.get(x, y),
                _ => c,
            }
        } else if self.fx.blends() {
            let old = match &self.fx.base {
                Some(b) if b.in_bounds(x, y) => b.get(x, y),
                _ => canvas.get(x, y),
            };
            let level = self.fx.texture.as_ref().map_or(255, |t| t.at(x, y));
            self.blend_textured(old, c, level)
        } else {
            c
        };
        canvas.set(x, y, c);
        if self.fx.aa != AntiAlias::None {
            self.dirty.borrow_mut().push((x, y));
        }
    }

    fn put_rect(&self, canvas: &mut Bitmap, r: Rect, c: Pixel) {
        if !self.painting || !self.fx.any() {
            canvas.fill_rect(r, c);
            return;
        }
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                self.put(canvas, x, y, c);
            }
        }
    }

    /// Whether the stencil protects (x, y).
    pub fn protected(&self, x: i32, y: i32) -> bool {
        self.fx.stencil.as_ref().is_some_and(|s| s.get(x, y) != 0)
    }

    /// Paint color `c` landing on color `old`, through Process and then
    /// Translucency.
    pub fn blend_paint(&self, old: Pixel, c: Pixel) -> Pixel {
        self.blend_textured(old, c, 255)
    }

    /// As `blend_paint`, the paint thinned to `level` / 255 by a texture.
    pub fn blend_textured(&self, old: Pixel, c: Pixel, level: u8) -> Pixel {
        let (o, mut n) = (self.rgb_of(old), self.rgb_of(c));
        if let Some(p) = self.fx.process {
            let (ho, hn) = (palette::rgb_to_hsv(o), palette::rgb_to_hsv(n));
            let hsv = match p {
                Process::Tint => palette::Hsv {
                    h: hn.h,
                    s: hn.s,
                    v: ho.v,
                },
                Process::Hue => palette::Hsv { h: hn.h, ..ho },
                Process::Value => palette::Hsv { v: hn.v, ..ho },
            };
            n = palette::hsv_to_rgb(hsv);
        }
        // How much of the paint goes on, out of 100 × 255: what
        // Translucency lets through, times the texture's level.
        let t = self.fx.translucency.min(100) as u32;
        let on = (100 - t) * level as u32;
        if let Some(m) = self.fx.media.filter(|_| self.fx.texture.is_some()) {
            // A medium decides how the paint lands, given the level.
            n = m.apply(o, n, (on / 100) as u8);
        } else if on < 100 * 255 {
            n = lerp_rgb(n, o, 100 * 255 - on, 100 * 255);
        }
        if n == self.rgb_of(c) {
            c
        } else {
            self.nearest(n)
        }
    }

    /// Smooths the edges of what was painted since the last call (Effect ▸
    /// Anti-alias): pixels just outside take on some of the paint, by how
    /// much of them it surrounds; High also softens the pixels just inside.
    pub fn antialias(&self, canvas: &mut Bitmap) {
        let dirty = std::mem::take(&mut *self.dirty.borrow_mut());
        if dirty.is_empty() || self.fx.aa == AntiAlias::None {
            return;
        }
        let set: HashSet<(i32, i32)> = dirty.iter().copied().collect();
        const N8: [(i32, i32); 8] = [
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ];
        let avg = |cols: &[Rgb]| -> Rgb {
            let n = cols.len().max(1) as u32;
            let sum = |s: u32| cols.iter().map(|c| (c >> s) & 255).sum::<u32>() / n;
            (sum(16) << 16) | (sum(8) << 8) | sum(0)
        };
        let mut changes = Vec::new();
        let mut outside: HashSet<(i32, i32)> = HashSet::new();
        for &(x, y) in &set {
            for (dx, dy) in N8 {
                let p = (x + dx, y + dy);
                if !set.contains(&p) && canvas.in_bounds(p.0, p.1) {
                    outside.insert(p);
                }
            }
        }
        let (out_w, in_w) = match self.fx.aa {
            AntiAlias::Low => (40, 0),
            _ => (55, 25),
        };
        for &(x, y) in &outside {
            if self.protected(x, y) {
                continue;
            }
            let painted: Vec<Rgb> = N8
                .iter()
                .map(|(dx, dy)| (x + dx, y + dy))
                .filter(|p| set.contains(p))
                .map(|(px, py)| self.rgb_of(canvas.get(px, py)))
                .collect();
            if painted.len() < 2 {
                continue;
            }
            let w = out_w * painted.len() as u32 / 8;
            let old = self.rgb_of(canvas.get(x, y));
            changes.push((x, y, self.nearest(lerp_rgb(old, avg(&painted), w, 100))));
        }
        if in_w > 0 {
            for &(x, y) in &set {
                let around: Vec<Rgb> = N8
                    .iter()
                    .map(|(dx, dy)| (x + dx, y + dy))
                    .filter(|p| outside.contains(p))
                    .map(|(px, py)| self.rgb_of(canvas.get(px, py)))
                    .collect();
                if around.len() < 3 {
                    continue;
                }
                let w = in_w * around.len() as u32 / 8;
                let here = self.rgb_of(canvas.get(x, y));
                changes.push((x, y, self.nearest(lerp_rgb(here, avg(&around), w, 100))));
            }
        }
        for (x, y, c) in changes {
            canvas.set(x, y, c);
        }
    }

    /// Starts a new stroke.
    pub fn begin_stroke(&mut self) {
        self.first_down = true;
        self.smear_save = None;
    }

    /// What Shade turns color `c` into: the next color of the range up
    /// (down when erasing), or nothing outside the range or at its end.
    /// In an RGB picture the range's colors are a path through the color
    /// cube: a color near it moves a quarter of a palette step along it.
    fn shade_step(&self, c: Pixel) -> Option<Pixel> {
        if let Some(ramp) = self.shade_ramp.as_deref() {
            let key = (c, self.erasing);
            if let Some(&r) = self.shade_cache.borrow().get(&key) {
                return r;
            }
            let r = shade_rgb(ramp, c, if self.erasing { -0.25 } else { 0.25 });
            self.shade_cache.borrow_mut().insert(key, r);
            return r;
        }
        if self.erasing {
            (c > self.shade_low && c <= self.shade_high).then(|| c - 1)
        } else {
            (c >= self.shade_low && c < self.shade_high).then(|| c + 1)
        }
    }

    /// An RGB picture's Shade range: its colors, low to high (None:
    /// Shade works on palette indexes).
    pub fn set_shade_ramp(&mut self, ramp: Option<Vec<Rgb>>) {
        if self.shade_ramp != ramp {
            self.shade_ramp = ramp;
            self.shade_cache.borrow_mut().clear();
        }
    }

    fn complement(&self, c: Pixel) -> Pixel {
        if self.rgb { c ^ 0xffffff } else { c ^ ((self.n_colors - 1) as Pixel) }
    }

    /// The color solid drawing uses: background when erasing.
    pub fn solid_color(&self) -> Pixel {
        if self.erasing { self.bg } else { self.fg }
    }

    /// A solid dot, as RastPort drawing does: complement in Xor mode,
    /// otherwise the foreground (or background when erasing).
    #[inline]
    pub fn solid_pixel(&self, canvas: &mut Bitmap, clip: &Rect, x: i32, y: i32) {
        if !clip.contains(x, y) || !canvas.in_bounds(x, y) {
            return;
        }
        if self.mode == PaintMode::Xor && !self.erasing {
            let c = self.complement(canvas.get(x, y));
            self.put(canvas, x, y, c);
        } else {
            self.put(canvas, x, y, self.solid_color());
        }
    }

    /// A solid horizontal span (`PatHLine`, `PFillBox`).
    pub fn hline(&self, canvas: &mut Bitmap, clip: &Rect, x: i32, y: i32, w: i32) {
        let Some(r) = Rect::new(x, y, w, 1).intersect(clip) else {
            return;
        };
        let Some(r) = r.intersect(&canvas.bounds()) else {
            return;
        };
        if self.mode == PaintMode::Xor && !self.erasing {
            for xx in r.x..r.right() {
                let c = self.complement(canvas.get(xx, y));
                self.put(canvas, xx, y, c);
            }
        } else {
            self.put_rect(canvas, r, self.solid_color());
        }
    }

    /// A span in the current mode, for the filled shapes: Smooth, Mix and
    /// Rubthru rework the picture; everything else is solid (`hline`).
    pub fn mode_hline(&mut self, canvas: &mut Bitmap, clip: &Rect, x: i32, y: i32, w: i32) {
        if self.erasing || !self.painting || !matches!(self.mode, PaintMode::Smooth | PaintMode::Mix | PaintMode::Rubthru) {
            self.hline(canvas, clip, x, y, w);
            return;
        }
        let Some(r) = Rect::new(x, y, w, 1)
            .intersect(clip)
            .and_then(|r| r.intersect(&canvas.bounds()))
        else {
            return;
        };
        let src = if self.reads_neighbors() {
            canvas.extract(Rect::new(r.x - 1, y - 1, r.w + 2, 3), 0)
        } else {
            canvas.extract(r, 0)
        };
        let (ox, oy) = if self.reads_neighbors() { (r.x - 1, y - 1) } else { (r.x, y) };
        for xx in r.x..r.right() {
            if let Some(c) = self.rework_at(&src, ox, oy, xx, y) {
                self.put(canvas, xx, y, c);
            }
        }
    }

    /// `rework_pixel` on a copy `src` of the picture whose corner is at
    /// (ox, oy).
    fn rework_at(&mut self, src: &Bitmap, ox: i32, oy: i32, x: i32, y: i32) -> Option<Pixel> {
        match self.mode {
            PaintMode::Rubthru => self.rework_pixel(src, x, y),
            _ => self.rework_pixel(src, x - ox, y - oy),
        }
    }

    pub fn fill_rect(&self, canvas: &mut Bitmap, clip: &Rect, r: Rect) {
        for y in r.y..r.bottom() {
            self.hline(canvas, clip, r.x, y, r.w);
        }
    }

    /// A one-pixel dot in the current mode (`CurPWritePix`): the mode's
    /// own pixel function for Shade, Smear and Blend.
    pub fn write_pixel(&mut self, canvas: &mut Bitmap, clip: &Rect, x: i32, y: i32) {
        if !clip.contains(x, y) || !canvas.in_bounds(x, y) {
            return;
        }
        match self.mode {
            PaintMode::Shade => {
                if let Some(c) = self.shade_step(canvas.get(x, y)) {
                    self.put(canvas, x, y, c);
                }
            }
            PaintMode::Smear if self.painting && !self.erasing => {
                let sv = canvas.get(x, y);
                if !self.first_down {
                    self.put(canvas, x, y, self.sm_last);
                } else {
                    self.first_down = false;
                }
                self.sm_last = sv;
            }
            PaintMode::Blend if self.painting && !self.erasing => {
                let sv = canvas.get(x, y);
                if !self.first_down {
                    let c = self.mix(sv, self.sm_last);
                    self.put(canvas, x, y, c);
                } else {
                    self.first_down = false;
                }
                self.sm_last = sv;
            }
            PaintMode::Smooth | PaintMode::Mix | PaintMode::Rubthru
                if self.painting && !self.erasing =>
            {
                let src = canvas.extract(Rect::new(x - 1, y - 1, 3, 3), 0);
                let c = if self.mode == PaintMode::Rubthru {
                    self.rework_pixel(&src, x, y)
                } else {
                    self.rework_pixel(&src, 1, 1)
                };
                if let Some(c) = c {
                    self.put(canvas, x, y, c);
                }
            }
            _ => self.solid_pixel(canvas, clip, x, y),
        }
    }

    /// Paints the brush with its handle at (x, y) (`PaintOb`).
    pub fn paint_brush(&mut self, canvas: &mut Bitmap, clip: &Rect, brush: &Brush, x: i32, y: i32) {
        let rect = brush.rect_at(x, y);
        let Some(area) = rect
            .intersect(clip)
            .and_then(|r| r.intersect(&canvas.bounds()))
        else {
            // Smear and blend still need to know a stroke left the page.
            return;
        };
        let mut mode = self.mode;
        if mode == PaintMode::Cycle {
            mode = PaintMode::Color;
        }
        if brush.is_pen {
            mode = match mode {
                PaintMode::Mask | PaintMode::Replace => PaintMode::Color,
                m => m,
            };
        }
        if matches!(
            mode,
            PaintMode::Smear
                | PaintMode::Blend
                | PaintMode::Smooth
                | PaintMode::Mix
                | PaintMode::Rubthru
        ) && (self.erasing || !self.painting)
        {
            mode = PaintMode::Color;
        }
        let bw = brush.w();
        let opaque = |xx: i32, yy: i32| brush.mask[((yy - rect.y) * bw + (xx - rect.x)) as usize];
        if self.erasing {
            match mode {
                PaintMode::Replace => {
                    self.put_rect(canvas, area, self.bg);
                    return;
                }
                PaintMode::Shade => {}
                _ => {
                    for yy in area.y..area.bottom() {
                        for xx in area.x..area.right() {
                            if opaque(xx, yy) {
                                self.put(canvas, xx, yy, self.bg);
                            }
                        }
                    }
                    return;
                }
            }
        }
        match mode {
            PaintMode::Mask => {
                for yy in area.y..area.bottom() {
                    for xx in area.x..area.right() {
                        if opaque(xx, yy) {
                            self.put(canvas, xx, yy, brush.pict.get(xx - rect.x, yy - rect.y));
                        }
                    }
                }
            }
            PaintMode::Color | PaintMode::Cycle => {
                for yy in area.y..area.bottom() {
                    for xx in area.x..area.right() {
                        if opaque(xx, yy) {
                            self.put(canvas, xx, yy, self.fg);
                        }
                    }
                }
            }
            PaintMode::Replace => {
                for yy in area.y..area.bottom() {
                    for xx in area.x..area.right() {
                        self.put(canvas, xx, yy, brush.pict.get(xx - rect.x, yy - rect.y));
                    }
                }
            }
            PaintMode::Xor => {
                for yy in area.y..area.bottom() {
                    for xx in area.x..area.right() {
                        if opaque(xx, yy) {
                            let c = self.complement(canvas.get(xx, yy));
                            self.put(canvas, xx, yy, c);
                        }
                    }
                }
            }
            PaintMode::Shade => {
                for yy in area.y..area.bottom() {
                    for xx in area.x..area.right() {
                        if !opaque(xx, yy) {
                            continue;
                        }
                        if let Some(c) = self.shade_step(canvas.get(xx, yy)) {
                            self.put(canvas, xx, yy, c);
                        }
                    }
                }
            }
            PaintMode::Smear => {
                let temp = canvas.extract(rect, self.bg);
                if !self.first_down {
                    if let Some(save) = &self.smear_save
                        && save.w == temp.w && save.h == temp.h {
                            for yy in area.y..area.bottom() {
                                for xx in area.x..area.right() {
                                    if opaque(xx, yy) {
                                        self.put(canvas, xx, yy, save.get(xx - rect.x, yy - rect.y));
                                    }
                                }
                            }
                        }
                } else {
                    self.first_down = false;
                }
                self.smear_save = Some(temp);
            }
            PaintMode::Blend => {
                // DeluxePaint V: the color nearest the average of what is
                // under the brush now and what was under it at the last dab.
                let temp = canvas.extract(rect, self.bg);
                if !self.first_down {
                    if let Some(save) = self.smear_save.take()
                        && save.w == temp.w && save.h == temp.h {
                            for yy in area.y..area.bottom() {
                                for xx in area.x..area.right() {
                                    let i = ((yy - rect.y) * bw + (xx - rect.x)) as usize;
                                    if opaque(xx, yy) {
                                        let c = self.mix(temp.pixels[i], save.pixels[i]);
                                        self.put(canvas, xx, yy, c);
                                    }
                                }
                            }
                        }
                } else {
                    self.first_down = false;
                }
                self.smear_save = Some(temp);
            }
            PaintMode::Smooth | PaintMode::Mix | PaintMode::Rubthru => {
                let reads = self.reads_neighbors();
                let src_rect = if reads {
                    Rect::new(area.x - 1, area.y - 1, area.w + 2, area.h + 2)
                } else {
                    area
                };
                let src = canvas.extract(src_rect, 0);
                for yy in area.y..area.bottom() {
                    for xx in area.x..area.right() {
                        if opaque(xx, yy)
                            && let Some(c) = self.rework_at(&src, src_rect.x, src_rect.y, xx, yy)
                        {
                            self.put(canvas, xx, yy, c);
                        }
                    }
                }
            }
        }
    }
}

/// a blended toward b by `w` parts of `of`, per gun.
fn lerp_rgb(a: Rgb, b: Rgb, w: u32, of: u32) -> Rgb {
    let g = |s: u32| {
        let (x, y) = ((a >> s) & 255, (b >> s) & 255);
        ((x * (of - w) + y * w + of / 2) / of) << s
    };
    g(16) | g(8) | g(0)
}

/// How far a color may be from a Shade range's path and still be on it
/// (the squared distance in the RGB cube).
const SHADE_NEAR: f32 = 24.0 * 24.0;

/// RGB Shade: color `c` moved `by` palette steps along the path through
/// `ramp`'s colors, if it is near the path and not already at the end
/// it moves toward.
pub fn shade_rgb(ramp: &[Rgb], c: Pixel, by: f32) -> Option<Pixel> {
    let ch = |v: u32| [(v >> 16 & 255) as f32, (v >> 8 & 255) as f32, (v & 255) as f32];
    let p = ch(c);
    let pts: Vec<[f32; 3]> = ramp.iter().map(|&v| ch(v)).collect();
    if pts.len() < 2 {
        return None;
    }
    // The nearest point of the path: segment j, fraction t.
    let mut best = (f32::MAX, 0.0f32);
    for j in 0..pts.len() - 1 {
        let (a, b) = (pts[j], pts[j + 1]);
        let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let len2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
        let t = if len2 > 0.0 {
            (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1] + (p[2] - a[2]) * ab[2]) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = [a[0] + ab[0] * t, a[1] + ab[1] * t, a[2] + ab[2] * t];
        let d = (0..3).map(|i| (p[i] - q[i]) * (p[i] - q[i])).sum::<f32>();
        if d < best.0 {
            best = (d, j as f32 + t);
        }
    }
    let top = (pts.len() - 1) as f32;
    let (d, s) = best;
    if d > SHADE_NEAR || (by > 0.0 && s >= top - 1e-3) || (by < 0.0 && s <= 1e-3) {
        return None;
    }
    let s = (s + by).clamp(0.0, top);
    let j = (s.floor() as usize).min(pts.len() - 2);
    let t = s - j as f32;
    let v = |i: usize| (pts[j][i] + (pts[j + 1][i] - pts[j][i]) * t).round().clamp(0.0, 255.0) as u32;
    Some(v(0) << 16 | v(1) << 8 | v(2))
}
