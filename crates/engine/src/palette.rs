//! The color palette: 24-bit colors (0xRRGGBB, eight bits a gun) as on the
//! AGA Amigas DeluxePaint V ran on, up to 256 of them; the default palettes
//! of PRISM.C; HSV conversion for the palette requester; and the color
//! distance REMAP.C uses.

/// A 24-bit color, 0x00RRGGBB.
pub type Rgb = u32;

pub const MAX_COLORS: usize = 256;

/// A 12-bit Amiga color (0x0RGB) as 24 bits, each gun doubled.
pub const fn from_rgb12(c: u16) -> Rgb {
    let r = ((c >> 8) & 15) as u32 * 17;
    let g = ((c >> 4) & 15) as u32 * 17;
    let b = (c & 15) as u32 * 17;
    (r << 16) | (g << 8) | b
}

const fn expand<const N: usize>(src: [u16; N]) -> [Rgb; N] {
    let mut out = [0; N];
    let mut i = 0;
    while i < N {
        out[i] = from_rgb12(src[i]);
        i += 1;
    }
    out
}

pub const DEFAULT5: [Rgb; 32] = expand([
    0x000, 0xfff, 0xe00, 0xa00, 0xd80, 0xfe0, 0x8f0, 0x080, 0x0b6, 0x0dd, 0x0af, 0x07c, 0x00f,
    0x70f, 0xc0e, 0xc08, 0x620, 0xe52, 0xa52, 0xfca, 0x333, 0x444, 0x555, 0x666, 0x777, 0x888,
    0x999, 0xaaa, 0xbbb, 0xccc, 0xddd, 0xeee,
]);
pub const DEFAULT4: [Rgb; 16] = expand([
    0x000, 0xfff, 0xc00, 0xf60, 0x090, 0x3f1, 0x00f, 0x2cd, 0xf0c, 0xa0f, 0x950, 0xfca, 0xfe0,
    0xccc, 0x888, 0x444,
]);
pub const DEFAULT3: [Rgb; 8] = expand([0x000, 0xfff, 0xb00, 0x080, 0x24c, 0xeb0, 0xb52, 0x0cc]);
pub const DEFAULT2: [Rgb; 4] = expand([0x000, 0xfff, 0x55f, 0xf80]);
pub const DEFAULT1: [Rgb; 2] = expand([0x000, 0xfff]);

/// The default palette for a picture `depth` planes deep. Past 32 colors
/// the classic 32 come first, then ramps: eight hues from dark to light
/// in 16 steps each, then a 64-step gray ramp. Unused entries are black.
pub fn default_palette(depth: u32) -> [Rgb; MAX_COLORS] {
    let src: &[Rgb] = match depth {
        1 => &DEFAULT1,
        2 => &DEFAULT2,
        3 => &DEFAULT3,
        4 => &DEFAULT4,
        _ => &DEFAULT5,
    };
    let mut out = [0; MAX_COLORS];
    out[..src.len()].copy_from_slice(src);
    let n = 1usize << depth.clamp(1, 8);
    if n > 32 {
        let mut i = 32;
        // Hues: red, orange, yellow, green, cyan, blue, violet, magenta.
        for h in [0, 21, 42, 85, 128, 170, 192, 213] {
            for k in 0..16i32 {
                if i >= n {
                    break;
                }
                // Dark and saturated to light and pale.
                let v = 40 + k * 215 / 15;
                let s = if k < 10 { 255 } else { 255 - (k - 9) * 30 };
                out[i] = hsv_to_rgb(Hsv { h, s, v });
                i += 1;
            }
        }
        let grays = n - i;
        for k in 0..grays {
            let v = (k * 255 / (grays - 1).max(1)) as u32;
            out[i] = (v << 16) | (v << 8) | v;
            i += 1;
        }
    }
    out
}

pub fn red(c: Rgb) -> u8 {
    (c >> 16) as u8
}
pub fn green(c: Rgb) -> u8 {
    (c >> 8) as u8
}
pub fn blue(c: Rgb) -> u8 {
    c as u8
}

pub fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

/// Sum of squared gun differences (REMAP.C `cdist`).
pub fn color_distance(a: Rgb, b: Rgb) -> i32 {
    let d = |x: u8, y: u8| {
        let t = x as i32 - y as i32;
        t * t
    };
    d(red(a), red(b)) + d(green(a), green(b)) + d(blue(a), blue(b))
}

/// The palette entry among the first `n` nearest to `c`.
pub fn nearest(palette: &[Rgb], n: usize, c: Rgb) -> u8 {
    (0..n.min(palette.len()))
        .min_by_key(|&i| color_distance(palette[i], c))
        .unwrap_or(0) as u8
}

/// Hue, saturation and value, each 0..=255 (HSV.C's scale). Hue is
/// meaningless for grays; this returns 0 for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hsv {
    pub h: i32,
    pub s: i32,
    pub v: i32,
}

pub fn rgb_to_hsv(c: Rgb) -> Hsv {
    let (r, g, b) = (
        red(c) as f32 / 255.0,
        green(c) as f32 / 255.0,
        blue(c) as f32 / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let v = max;
    let s = if max > 0.0 { delta / max } else { 0.0 };
    let h = if delta == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    Hsv {
        h: (h / 6.0 * 255.0).round() as i32 % 256,
        s: (s * 255.0).round() as i32,
        v: (v * 255.0).round() as i32,
    }
}

pub fn hsv_to_rgb(hsv: Hsv) -> Rgb {
    let h = (hsv.h.clamp(0, 255) as f32 / 255.0) * 6.0;
    let s = hsv.s.clamp(0, 255) as f32 / 255.0;
    let v = hsv.v.clamp(0, 255) as f32 / 255.0;
    let i = h.floor();
    let f = h - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match i as i32 % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    let q = |x: f32| (x * 255.0).round() as u8;
    rgb(q(r), q(g), q(b))
}
