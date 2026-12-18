//! DeluxePaint V's paint media (Effect ▸ Media): Chalk, Felt Tip, Oil and
//! Watercolour. On the CD each is a small Amiga library (`DPaintMedia`)
//! whose one working function takes the colour already on the canvas, the
//! paint colour and the texture's level there (0 to 255), and gives the
//! colour to put down. These are ports of those functions, read from the
//! libraries' 68000 code, with their fixed-point arithmetic.

use crate::palette::Rgb;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    Chalk,
    FeltTip,
    Oil,
    Watercolor,
}

impl Media {
    pub const ALL: [Media; 4] = [Media::Chalk, Media::FeltTip, Media::Oil, Media::Watercolor];

    pub fn name(self) -> &'static str {
        match self {
            Media::Chalk => "Chalk",
            Media::FeltTip => "Felt Tip",
            Media::Oil => "Oil",
            Media::Watercolor => "Watercolour",
        }
    }

    /// The colour `paint` makes landing on `old` where the texture's level
    /// is `level`.
    pub fn apply(self, old: Rgb, paint: Rgb, level: u8) -> Rgb {
        match self {
            Media::Chalk => mix(old, paint, level),
            Media::FeltTip => felt_tip(old, paint, level),
            Media::Oil => oil(old, paint, level),
            Media::Watercolor => watercolor(old, paint, level),
        }
    }
}

/// The libraries' shared blend: each channel moves from a toward b by
/// (level + 1) / 256, the product shifted down (so rounding toward minus
/// infinity); level 0 is a and 255 is b.
pub fn mix(a: Rgb, b: Rgb, level: u8) -> Rgb {
    match level {
        0 => a,
        255 => b,
        _ => {
            let l = level as i32 + 1;
            let ch = |s: u32| {
                let (x, y) = (((a >> s) & 255) as i32, ((b >> s) & 255) as i32);
                (((x + (((y - x) * l) >> 8)) & 255) as u32) << s
            };
            ch(16) | ch(8) | ch(0)
        }
    }
}

/// Felt Tip: toward a burn of the two colours, max(0, old + paint − 255) in
/// each channel, so strokes over colour darken quickly, as a dirty felt
/// pen does.
fn felt_tip(old: Rgb, paint: Rgb, level: u8) -> Rgb {
    if level == 0 {
        return old;
    }
    let ch = |s: u32| {
        let (o, p) = (((old >> s) & 255) as i32, ((paint >> s) & 255) as i32);
        let v = (0x1fe - o - p).clamp(0, 255);
        ((255 - v) as u32) << s
    };
    mix(old, ch(16) | ch(8) | ch(0), level)
}

/// Oil: the old colour's hue, saturation and value each move toward the
/// paint's by the level, the hue the short way round. A grey paint takes
/// the hue under it, a black one its saturation.
fn oil(old: Rgb, paint: Rgb, level: u8) -> Rgb {
    if level == 0 {
        return old;
    }
    let mut p = to_hsv(paint);
    let mut o = to_hsv(old);
    if p.1 == 0 {
        p.0 = o.0;
    }
    if o.1 == 0 {
        o.0 = p.0;
    }
    if p.2 == 0 {
        p.1 = o.1;
    }
    if o.2 == 0 {
        o.1 = p.1;
    }
    // The library wraps the hue only past 0x95 (of 256), not half way
    // round, so a difference between 128 and 149 goes the long way; kept
    // as it is.
    let mut dh = p.0 - o.0;
    if dh > 0x95 {
        dh -= 0x100;
    }
    if dh < -0x95 {
        dh += 0x100;
    }
    let (ds, dv) = (p.1 - o.1, p.2 - o.2);
    let sign = |d: i32| if d > 0 { 1 } else { -1 };
    let l = level as i32;
    // Truncating division, as the library's.
    let step = |d: i32| (d * l + sign(d)) / 255;
    let h = (o.0 + step(dh)) & 0xff;
    let s = o.1 + step(ds);
    let v = o.2 + step(dv);
    from_hsv((h, s, v))
}

/// Watercolour: a tint, the paint's hue and saturation at the old colour's
/// value, laid on by the level and then only half of that.
fn watercolor(old: Rgb, paint: Rgb, level: u8) -> Rgb {
    if level == 0 {
        return old;
    }
    let (o, mut p) = (to_hsv(old), to_hsv(paint));
    p.2 = o.2;
    let tint = from_hsv(p);
    let r = mix(old, tint, level);
    mix(old, r, 0x7f)
}

/// The libraries' RGB to HSV: hue 0 to 254 round the circle, saturation
/// and value 0 to 255, worked in 8.8 fixed point. Values under 3 count as
/// 0.
fn to_hsv(c: Rgb) -> (i32, i32, i32) {
    // Channels scaled to 0..=256.
    let up = |v: u32| ((v as i32) << 8) / 255;
    let (r, g, b) = (up((c >> 16) & 255), up((c >> 8) & 255), up(c & 255));
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let down = |x: i32| ((x * 255 + 128) >> 8).min(255);
    let s = if max != 0 && max != min { down(((max - min) << 8) / max) } else { 0 };
    let mut h = 0;
    if s != 0 {
        let recip = 0x10000 / (max - min);
        let rc = ((max - r) * recip) >> 8;
        let gc = ((max - g) * recip) >> 8;
        let bc = ((max - b) * recip) >> 8;
        let sextant = if r == max {
            bc - gc
        } else if g == max {
            rc - bc + 0x200
        } else {
            gc - rc + 0x400
        };
        h = sextant / 6;
        if h < 0 {
            h += 255;
        }
        if h >= 255 {
            h = 0;
        }
    }
    let v = down(max);
    let z = |x: i32| if x < 3 { 0 } else { x };
    (z(h), z(s), z(v))
}

/// The libraries' HSV to RGB.
fn from_hsv((h, s, v): (i32, i32, i32)) -> Rgb {
    let h = if h >= 255 { 0 } else { h.max(0) };
    let up = |x: i32| (x.clamp(0, 255) << 8) / 255;
    let (s, v) = (up(s), up(v));
    let (r, g, b) = if s == 0 {
        (v, v, v)
    } else {
        let h6 = h * 6;
        let (i, f) = (h6 >> 8, h6 & 0xff);
        let p = (v * (256 - s)) >> 8;
        let q = (v * (256 - ((s * f) >> 8))) >> 8;
        let t = (v * (256 - (((256 - f) * s) >> 8))) >> 8;
        match i {
            0 => (v, t, p),
            1 => (q, v, p),
            2 => (p, v, t),
            3 => (p, q, v),
            4 => (t, p, v),
            _ => (v, p, q),
        }
    };
    let down = |x: i32| (((x * 255 + 128) >> 8).clamp(0, 255)) as u32;
    down(r) << 16 | down(g) << 8 | down(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trips_closely() {
        for c in [0xff0000, 0x00ff00, 0x0000ff, 0x808080, 0xffcc44, 0x123456, 0xffffff] {
            let back = from_hsv(to_hsv(c));
            for s in [16, 8, 0] {
                let (a, b) = ((c >> s) & 255, (back >> s) & 255);
                assert!(a.abs_diff(b) <= 4, "{c:06x} came back {back:06x}");
            }
        }
    }

    #[test]
    fn level_zero_leaves_the_canvas() {
        for m in Media::ALL {
            assert_eq!(m.apply(0x336699, 0xff0000, 0), 0x336699);
        }
    }

    #[test]
    fn each_medium_behaves_as_the_manual_says() {
        // Chalk at full level is the paint.
        assert_eq!(Media::Chalk.apply(0x000000, 0xffffff, 255), 0xffffff);
        // Felt Tip over a colour darkens: red over green is black.
        assert_eq!(Media::FeltTip.apply(0x00ff00, 0xff0000, 255), 0x000000);
        // Oil at full level is (nearly) the paint.
        let o = Media::Oil.apply(0x0000ff, 0xff0000, 255);
        assert!((o >> 16) & 255 > 240 && o & 255 < 16, "{o:06x}");
        // Watercolour tints softly: half way to red at the old brightness.
        let w = Media::Watercolor.apply(0x808080, 0xff0000, 255);
        let (r, g) = ((w >> 16) & 255, (w >> 8) & 255);
        assert!(r > g && r <= 0x80 && g >= 0x30, "{w:06x}");
    }
}
