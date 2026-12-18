//! DeluxePaint's icon: a rounded tile with a brush stroke across it, the
//! stroke in bands of color like a color-cycling range, ending at a
//! brush. Drawn from shapes at any size, smoothed by sampling each pixel
//! 4 × 4 times. The window uses it, and `examples/make_icons.rs` writes it
//! out as PNGs and a Windows icon for packaging.

type Pt = (f32, f32);

/// The stroke's bands, from its outer edge to its inner one.
const BANDS: [[f32; 3]; 6] = [
    [0.95, 0.26, 0.33],
    [0.98, 0.56, 0.22],
    [0.99, 0.82, 0.26],
    [0.36, 0.80, 0.42],
    [0.22, 0.60, 0.95],
    [0.56, 0.38, 0.90],
];
const HALF_WIDTH: f32 = 0.115;

fn bezier(a: Pt, b: Pt, c: Pt, t: f32) -> Pt {
    let u = 1.0 - t;
    (u * u * a.0 + 2.0 * u * t * b.0 + t * t * c.0, u * u * a.1 + 2.0 * u * t * b.1 + t * t * c.1)
}

/// The stroke's centre line, as points.
fn stroke() -> Vec<Pt> {
    (0..=48).map(|i| bezier((0.02, 0.98), (0.30, 0.08), (0.64, 0.42), i as f32 / 48.0)).collect()
}

/// Signed distance from `p` to the polyline (positive on its left), and
/// whether the nearest point is past an end.
fn line_dist(line: &[Pt], p: Pt) -> (f32, bool) {
    let mut best = (f32::MAX, 0.0f32, false);
    for (i, w) in line.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len2 = dx * dx + dy * dy;
        let t = ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2;
        let past = (i == 0 && t < 0.0) || (i == line.len() - 2 && t > 1.0);
        let tc = t.clamp(0.0, 1.0);
        let (qx, qy) = (a.0 + tc * dx, a.1 + tc * dy);
        let d = ((p.0 - qx).powi(2) + (p.1 - qy).powi(2)).sqrt();
        if d < best.0 {
            let side = (dx * (p.1 - a.1) - dy * (p.0 - a.0)).signum();
            best = (d, side, past);
        }
    }
    (best.0 * best.1, best.2)
}

fn rounded_rect(p: Pt, lo: f32, hi: f32, r: f32) -> bool {
    let cx = p.0.clamp(lo + r, hi - r);
    let cy = p.1.clamp(lo + r, hi - r);
    (p.0 - cx).powi(2) + (p.1 - cy).powi(2) <= r * r && p.0 >= lo && p.0 <= hi && p.1 >= lo && p.1 <= hi
}

/// Distance from `p` to the segment a–b.
fn seg_dist(p: Pt, a: Pt, b: Pt) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

/// The color at a point in the unit square, with its coverage.
fn sample(line: &[Pt], p: Pt) -> Option<[f32; 3]> {
    // The brush, past the stroke's end: a silver ferrule, then the handle.
    // It lies along the stroke's direction at its end.
    let end = *line.last().unwrap();
    let before = line[line.len() - 2];
    let (dx, dy) = (end.0 - before.0, end.1 - before.1);
    let len = (dx * dx + dy * dy).sqrt();
    let dir = (dx / len, dy / len);
    let at = |t: f32| (end.0 + dir.0 * t, end.1 + dir.1 * t);
    if seg_dist(p, at(0.15), at(0.40)) < 0.045 {
        return Some([0.62, 0.36, 0.20]);
    }
    if seg_dist(p, at(0.02), at(0.15)) < 0.07 {
        return Some([0.80, 0.82, 0.86]);
    }
    if !rounded_rect(p, 0.04, 0.96, 0.2) {
        return None;
    }
    let (d, past) = line_dist(line, p);
    if !past && d.abs() < HALF_WIDTH {
        let band = (((d + HALF_WIDTH) / (2.0 * HALF_WIDTH)) * BANDS.len() as f32) as usize;
        return Some(BANDS[band.min(BANDS.len() - 1)]);
    }
    // The tile: a deep blue, lighter at the top.
    let g = 1.0 - p.1;
    Some([0.08 + 0.10 * g, 0.11 + 0.14 * g, 0.22 + 0.22 * g])
}

/// The icon as RGBA, `size` pixels square, transparent outside the tile
/// and brush.
pub fn rgba(size: usize) -> Vec<u8> {
    const N: usize = 4;
    let line = stroke();
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let (mut acc, mut cover) = ([0.0f32; 3], 0.0f32);
            for sy in 0..N {
                for sx in 0..N {
                    let p = (
                        (x as f32 + (sx as f32 + 0.5) / N as f32) / size as f32,
                        (y as f32 + (sy as f32 + 0.5) / N as f32) / size as f32,
                    );
                    if let Some(c) = sample(&line, p) {
                        for i in 0..3 {
                            acc[i] += c[i];
                        }
                        cover += 1.0;
                    }
                }
            }
            if cover == 0.0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                let a = cover / (N * N) as f32;
                let px = acc.map(|c| (c / cover * 255.0).round() as u8);
                out.extend_from_slice(&[px[0], px[1], px[2], (a * 255.0).round() as u8]);
            }
        }
    }
    out
}
