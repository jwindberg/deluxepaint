//! DeluxePaint's painting engine, with no GUI: indexed bitmaps, brushes and
//! their transformations, the paint modes, shapes, flood fill, symmetry,
//! fill types and gradients, color cycling, resizing and IFF ILBM files. The app
//! crate turns events into calls here.

pub mod amigafont;
pub mod anim;
pub mod bitmap;
pub mod brush;
pub mod cycle;
pub mod fill;
pub mod filltype;
pub mod geom;
pub mod iff;
pub mod media;
pub mod paint;
pub mod pcx;
pub mod palette;
pub mod morph;
pub mod movement;
pub mod perspective;
pub mod quantize;
pub mod resize;
pub mod rgbsel;
pub mod symmetry;

#[rustfmt::skip]
pub mod art;

pub use bitmap::{Bitmap, Pixel, Rect};
pub use brush::Brush;
pub use paint::{PaintMode, PaintState};
