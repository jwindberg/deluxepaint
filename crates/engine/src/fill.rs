//! Flood fill (FILL.C): the connected area of the seed pixel's color, and
//! the more general connected areas DeluxePaint V's magic-wand pickup
//! takes.

use crate::bitmap::{Bitmap, Pixel, Rect};

/// The spans `(x, y, width)` of the 4-connected area around (sx, sy) that
/// has the seed pixel's color, inside `clip`. Empty if the seed is outside.
pub fn flood_spans(bm: &Bitmap, clip: &Rect, sx: i32, sy: i32) -> Vec<(i32, i32, i32)> {
    if !bm.in_bounds(sx, sy) {
        return Vec::new();
    }
    let into = bm.get(sx, sy);
    region_spans(bm, clip, sx, sy, |c| c == into)
}

/// The spans of the 4-connected area around (sx, sy) whose colors pass
/// `keep`, inside `clip`. Empty if the seed is outside or doesn't pass.
pub fn region_spans(
    bm: &Bitmap,
    clip: &Rect,
    sx: i32,
    sy: i32,
    keep: impl Fn(Pixel) -> bool,
) -> Vec<(i32, i32, i32)> {
    let Some(clip) = clip.intersect(&bm.bounds()) else {
        return Vec::new();
    };
    if !clip.contains(sx, sy) {
        return Vec::new();
    }
    let w = bm.w;
    let mut done = vec![false; (bm.w * bm.h) as usize];
    let inside = |x: i32, y: i32, done: &Vec<bool>| {
        clip.contains(x, y) && keep(bm.get(x, y)) && !done[(y * w + x) as usize]
    };
    let mut spans = Vec::new();
    let mut stack = vec![(sx, sy)];
    while let Some((x, y)) = stack.pop() {
        if !inside(x, y, &done) {
            continue;
        }
        let mut l = x;
        while l > clip.x && inside(l - 1, y, &done) {
            l -= 1;
        }
        let mut r = x;
        while r + 1 < clip.right() && inside(r + 1, y, &done) {
            r += 1;
        }
        for xx in l..=r {
            done[(y * w + xx) as usize] = true;
        }
        spans.push((l, y, r - l + 1));
        for ny in [y - 1, y + 1] {
            if ny < clip.y || ny >= clip.bottom() {
                continue;
            }
            let mut xx = l;
            while xx <= r {
                if inside(xx, ny, &done) {
                    stack.push((xx, ny));
                    while xx <= r && inside(xx, ny, &done) {
                        xx += 1;
                    }
                } else {
                    xx += 1;
                }
            }
        }
    }
    spans
}
