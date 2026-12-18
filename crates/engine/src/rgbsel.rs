//! Choosing colors in an RGB picture, which has no palette numbers to
//! choose by: DeluxePaint V's tolerance for its 24-bit Make Stencil, also
//! used here by flood fill and the magic wand.

use std::collections::HashMap;

use crate::bitmap::{Bitmap, Pixel};
use crate::palette::Rgb;

/// The highest tolerance: every color is similar to every other.
pub const MAX_TOLERANCE: u8 = 48;

/// The tolerance a new Make Stencil starts with (DeluxePaint V's).
pub const STENCIL_TOLERANCE: u8 = 4;

/// Whether colors a and b are within `tol` of each other. DeluxePaint V
/// measured in the RGB cube on the Amiga's 16 levels a gun, each step of
/// tolerance one level on any of red, green or blue (48 takes in every
/// color); here a level is 17 of 255.
pub fn similar(a: Rgb, b: Rgb, tol: u8) -> bool {
    let d = |s: u32| ((a >> s & 255) as i32 - (b >> s & 255) as i32).unsigned_abs();
    d(16) + d(8) + d(0) <= tol as u32 * 17
}

/// A click in the RGB Make Stencil requester: lock (or unlock) `color`,
/// and with the tolerance the colors similar to it unless `exact` (Fine
/// Tune).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StencilOp {
    pub color: Rgb,
    pub lock: bool,
    pub exact: bool,
}

/// An RGB stencil: the clicks in order, the tolerance and Invert.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RgbStencil {
    pub ops: Vec<StencilOp>,
    pub tolerance: u8,
    pub invert: bool,
}

impl RgbStencil {
    /// Whether color `c` is locked: the last click that takes it in says.
    pub fn locks(&self, c: Rgb) -> bool {
        let mut on = false;
        for op in &self.ops {
            let hit = if op.exact { op.color == c } else { similar(op.color, c, self.tolerance) };
            if hit {
                on = op.lock;
            }
        }
        on != self.invert
    }

    /// The stencil for `bm` (RGB pixels): 1 where a pixel is locked.
    pub fn mask(&self, bm: &Bitmap) -> Bitmap {
        let mut seen: HashMap<Pixel, bool> = HashMap::new();
        let pixels = bm
            .pixels
            .iter()
            .map(|&p| *seen.entry(p).or_insert_with(|| self.locks(p & 0xffffff)) as Pixel)
            .collect();
        Bitmap { w: bm.w, h: bm.h, pixels }
    }
}
