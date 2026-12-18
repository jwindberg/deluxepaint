//! Full-colour pictures into palette pictures: the exact palette when a
//! picture has few enough colours, otherwise the best palette by median
//! cut, with Floyd–Steinberg dithering if wanted.

use std::collections::HashMap;

use crate::palette::Rgb;

/// Alpha in `frames_indexed`'s pixels: opaque.
pub const OPAQUE_BIT: u32 = 0xff00_0000;

fn r(c: Rgb) -> i32 {
    (c >> 16 & 255) as i32
}
fn g(c: Rgb) -> i32 {
    (c >> 8 & 255) as i32
}
fn b(c: Rgb) -> i32 {
    (c & 255) as i32
}

/// The picture's colours in the order they first appear, if there are
/// at most `max`.
pub fn exact_palette(px: &[Rgb], max: usize) -> Option<Vec<Rgb>> {
    let mut seen: HashMap<Rgb, ()> = HashMap::new();
    let mut out = Vec::new();
    for &c in px {
        if seen.insert(c & 0xffffff, ()).is_none() {
            out.push(c & 0xffffff);
            if out.len() > max {
                return None;
            }
        }
    }
    Some(out)
}

/// A palette of at most n colours for the pixels (median cut over their
/// histogram: the box with the widest spread of the most pixels is split
/// at its median along its longest side).
pub fn median_cut(px: &[Rgb], n: usize) -> Vec<Rgb> {
    let mut hist: HashMap<Rgb, u32> = HashMap::new();
    for &c in px {
        *hist.entry(c & 0xffffff).or_insert(0) += 1;
    }
    let colors: Vec<(Rgb, u32)> = hist.into_iter().collect();
    if colors.len() <= n {
        let mut v: Vec<Rgb> = colors.into_iter().map(|c| c.0).collect();
        v.sort_unstable();
        return v;
    }
    struct Box_ {
        cols: Vec<(Rgb, u32)>,
        count: u64,
    }
    let spread = |c: &[(Rgb, u32)]| {
        let mut lo = [255; 3];
        let mut hi = [0; 3];
        for &(x, _) in c {
            for (k, v) in [r(x), g(x), b(x)].into_iter().enumerate() {
                lo[k] = lo[k].min(v);
                hi[k] = hi[k].max(v);
            }
        }
        let d = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
        // Green counts most to the eye, blue least.
        let w = [d[0] * 3, d[1] * 4, d[2] * 2];
        let axis = (0..3).max_by_key(|&k| w[k]).unwrap();
        (axis, w[axis])
    };
    let total = |c: &[(Rgb, u32)]| c.iter().map(|x| x.1 as u64).sum::<u64>();
    let mut boxes = vec![Box_ { count: total(&colors), cols: colors }];
    while boxes.len() < n {
        // The box to split: widest spread weighted by its pixels.
        let pick = (0..boxes.len())
            .filter(|&i| boxes[i].cols.len() > 1)
            .max_by_key(|&i| {
                let (_, s) = spread(&boxes[i].cols);
                s as u64 * (boxes[i].count as f64).sqrt() as u64
            });
        let Some(i) = pick else { break };
        let mut bx = boxes.swap_remove(i);
        let (axis, _) = spread(&bx.cols);
        let key = |c: Rgb| match axis {
            0 => r(c),
            1 => g(c),
            _ => b(c),
        };
        bx.cols.sort_unstable_by_key(|x| key(x.0));
        let half = bx.count / 2;
        let mut acc = 0u64;
        let mut cut = 1;
        for (k, x) in bx.cols.iter().enumerate() {
            acc += x.1 as u64;
            if acc >= half {
                cut = (k + 1).clamp(1, bx.cols.len() - 1);
                break;
            }
        }
        let right = bx.cols.split_off(cut);
        boxes.push(Box_ { count: total(&bx.cols), cols: bx.cols });
        boxes.push(Box_ { count: total(&right), cols: right });
    }
    let mut pal: Vec<Rgb> = boxes
        .iter()
        .map(|bx| {
            let (mut sr, mut sg, mut sb, mut sn) = (0u64, 0u64, 0u64, 0u64);
            for &(c, k) in &bx.cols {
                sr += r(c) as u64 * k as u64;
                sg += g(c) as u64 * k as u64;
                sb += b(c) as u64 * k as u64;
                sn += k as u64;
            }
            let sn = sn.max(1);
            ((sr / sn) as u32) << 16 | ((sg / sn) as u32) << 8 | (sb / sn) as u32
        })
        .collect();
    // Dark to light, a friendlier order for a palette.
    pal.sort_by_key(|&c| r(c) * 3 + g(c) * 6 + b(c));
    pal.dedup();
    pal
}

/// The nearest palette colour, remembered for each 6-bit-per-gun cell.
struct Nearest<'a> {
    pal: &'a [Rgb],
    cache: Vec<i16>,
}

impl<'a> Nearest<'a> {
    fn new(pal: &'a [Rgb]) -> Self {
        Self { pal, cache: vec![-1; 1 << 18] }
    }

    fn get(&mut self, rr: i32, gg: i32, bb: i32) -> u8 {
        let (rr, gg, bb) = (rr.clamp(0, 255), gg.clamp(0, 255), bb.clamp(0, 255));
        let key = ((rr >> 2) << 12 | (gg >> 2) << 6 | (bb >> 2)) as usize;
        if self.cache[key] >= 0 {
            return self.cache[key] as u8;
        }
        let i = (0..self.pal.len())
            .min_by_key(|&i| {
                let c = self.pal[i];
                let (dr, dg, db) = (r(c) - rr, g(c) - gg, b(c) - bb);
                dr * dr * 3 + dg * dg * 4 + db * db * 2
            })
            .unwrap_or(0);
        self.cache[key] = i as i16;
        i as u8
    }
}

/// Each pixel as a palette index: the nearest colour, or with Floyd–
/// Steinberg dithering, which spreads each pixel's error to the pixels
/// still to come.
pub fn remap(px: &[Rgb], w: usize, h: usize, pal: &[Rgb], dither: bool) -> Vec<u8> {
    let mut near = Nearest::new(pal);
    let mut out = vec![0u8; w * h];
    if !dither {
        for (o, &c) in out.iter_mut().zip(px) {
            *o = near.get(r(c), g(c), b(c));
        }
        return out;
    }
    // Errors for this row and the next, with a pixel's margin each side.
    let mut cur = vec![[0f32; 3]; w + 2];
    let mut next = vec![[0f32; 3]; w + 2];
    for y in 0..h {
        for e in next.iter_mut() {
            *e = [0.0; 3];
        }
        for x in 0..w {
            let c = px[y * w + x];
            let e = cur[x + 1];
            let want = [r(c) as f32 + e[0], g(c) as f32 + e[1], b(c) as f32 + e[2]];
            let i = near.get(want[0].round() as i32, want[1].round() as i32, want[2].round() as i32);
            out[y * w + x] = i;
            let p = pal[i as usize];
            let got = [r(p) as f32, g(p) as f32, b(p) as f32];
            for k in 0..3 {
                let err = (want[k] - got[k]).clamp(-64.0, 64.0);
                cur[x + 2][k] += err * 7.0 / 16.0;
                next[x][k] += err * 3.0 / 16.0;
                next[x + 1][k] += err * 5.0 / 16.0;
                next[x + 2][k] += err / 16.0;
            }
        }
        std::mem::swap(&mut cur, &mut next);
    }
    out
}

/// Full-colour frames (alpha in the top byte: 0x80 and up is opaque) as
/// palette pictures sharing one palette. `source` is the file's own
/// palette and transparent index, if it has them: when every colour is in
/// it, it is kept as it is, order and all. Otherwise the colours are the
/// picture's own when there are few enough, else the best by median cut
/// (dithered if asked). Transparent pixels get an index of their own,
/// returned with the palette.
pub fn frames_indexed(
    frames: &[Vec<u32>],
    w: usize,
    h: usize,
    source: Option<(&[Rgb], Option<u8>)>,
    dither: bool,
) -> (Vec<Rgb>, Vec<Vec<u8>>, Option<u8>) {
    let opaque = |v: u32| v >> 24 >= 0x80;
    let any_clear = frames.iter().flatten().any(|&v| !opaque(v));
    let colors: Vec<Rgb> = frames.iter().flatten().filter(|&&v| opaque(v)).map(|&v| v & 0xffffff).collect();
    // The file's own palette, when it holds every colour.
    if let Some((pal, xpc)) = source.filter(|(p, _)| !p.is_empty() && p.len() <= 256) {
        let mut index: HashMap<Rgb, u8> = HashMap::new();
        for (i, &c) in pal.iter().enumerate().rev() {
            if Some(i as u8) != xpc || pal.iter().filter(|&&d| d == c).count() == 1 {
                index.insert(c & 0xffffff, i as u8);
            }
        }
        let clear = if any_clear {
            xpc.or_else(|| (pal.len() < 256).then_some(pal.len() as u8))
        } else {
            None
        };
        if colors.iter().all(|c| index.contains_key(c)) && (!any_clear || clear.is_some()) {
            let mut pal = pal.to_vec();
            if let Some(t) = clear
                && t as usize == pal.len()
            {
                pal.push(0);
            }
            let out = frames
                .iter()
                .map(|f| {
                    f.iter()
                        .map(|&v| if opaque(v) { index[&(v & 0xffffff)] } else { clear.unwrap() })
                        .collect()
                })
                .collect();
            return (pal, out, clear);
        }
    }
    let max = if any_clear { 255 } else { 256 };
    let pal = match exact_palette(&colors, max) {
        Some(p) => p,
        None => {
            // A large picture's palette comes from a sample of its pixels.
            let step = (colors.len() / 2_000_000).max(1);
            let sample: Vec<Rgb> = colors.iter().step_by(step).copied().collect();
            median_cut(&sample, max)
        }
    };
    let exact = {
        let set: std::collections::HashSet<Rgb> = pal.iter().copied().collect();
        colors.iter().all(|c| set.contains(c))
    };
    let index: HashMap<Rgb, u8> = pal.iter().enumerate().map(|(i, &c)| (c, i as u8)).collect();
    let clear = any_clear.then_some(pal.len() as u8);
    let out = frames
        .iter()
        .map(|f| {
            let rgb: Vec<Rgb> = f.iter().map(|&v| v & 0xffffff).collect();
            let mut o = if exact {
                rgb.iter().map(|c| index.get(c).copied().unwrap_or(0)).collect()
            } else {
                remap(&rgb, w, h, &pal, dither)
            };
            if let Some(t) = clear {
                for (p, &v) in o.iter_mut().zip(f) {
                    if !opaque(v) {
                        *p = t;
                    }
                }
            }
            o
        })
        .collect();
    let mut pal = pal;
    if clear.is_some() {
        pal.push(0);
    }
    (pal, out, clear)
}

/// The number of bitplanes a palette of n colours needs.
pub fn depth_for(n: usize) -> u32 {
    let mut d = 1;
    while (1usize << d) < n {
        d += 1;
    }
    d.min(8)
}
