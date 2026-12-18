//! Undo and redo, many steps deep. DeluxePaint kept one undo copy, the
//! picture before the current change (`Dp::undo`), which painting still
//! reads; each time that copy is renewed (`undo_save`), what changed
//! since the last time becomes a step here: the changed rectangle's old
//! pixels, or after a resize the whole old picture.

use dpaint_engine::{Bitmap, Rect};

use crate::dp::{Dp, ResizeUndo};
use crate::draw::PE;
use crate::modes::IMode;

/// Steps kept, and the memory they may take.
const MAX_STEPS: usize = 200;
const MAX_BYTES: usize = 256 << 20;

pub enum Step {
    /// A rectangle of a frame, as it was.
    Patch { frame: usize, rect: Rect, px: Vec<dpaint_engine::Pixel> },
    /// A frame of another size, and what else a resize changed.
    Whole { frame: usize, bm: Bitmap, extra: Option<Box<ResizeUndo>> },
}

pub struct Entry {
    step: Step,
    /// The frame count it belongs to: frames added or deleted since make
    /// it unusable.
    frames: usize,
}

impl Entry {
    fn bytes(&self) -> usize {
        match &self.step {
            Step::Patch { px, .. } => px.len() + 64,
            Step::Whole { bm, extra, .. } => {
                bm.pixels.len()
                    + extra.as_ref().map_or(0, |x| x.frames.iter().map(|f| f.pixels.len()).sum())
                    + 64
            }
        }
    }

    fn frame(&self) -> usize {
        match self.step {
            Step::Patch { frame, .. } | Step::Whole { frame, .. } => frame,
        }
    }
}

#[derive(Default)]
pub struct History {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    bytes: usize,
}

impl History {
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn push_undo(&mut self, e: Entry) {
        self.bytes += e.bytes();
        self.undo.push(e);
        while self.undo.len() > MAX_STEPS || self.bytes > MAX_BYTES && self.undo.len() > 1 {
            let old = self.undo.remove(0);
            self.bytes -= old.bytes();
        }
    }

    fn pop_undo(&mut self) -> Option<Entry> {
        let e = self.undo.pop()?;
        self.bytes -= e.bytes();
        Some(e)
    }

    fn clear_redo(&mut self) {
        self.redo.clear();
    }
}

/// The smallest rectangle holding every pixel where two same-sized
/// bitmaps differ.
pub fn diff_rect(a: &Bitmap, b: &Bitmap) -> Option<Rect> {
    let w = a.w as usize;
    let rows_differ = |y: usize| a.pixels[y * w..(y + 1) * w] != b.pixels[y * w..(y + 1) * w];
    let top = (0..a.h as usize).find(|&y| rows_differ(y))?;
    let bottom = (top..a.h as usize).rev().find(|&y| rows_differ(y))?;
    let (mut left, mut right) = (w, 0);
    for y in top..=bottom {
        let (ra, rb) = (&a.pixels[y * w..(y + 1) * w], &b.pixels[y * w..(y + 1) * w]);
        if let Some(l) = (0..left).find(|&x| ra[x] != rb[x]) {
            left = l;
        }
        if let Some(r) = (right..w).rev().find(|&x| ra[x] != rb[x]) {
            right = r;
        }
    }
    Some(Rect::new(left as i32, top as i32, (right - left + 1) as i32, (bottom - top + 1) as i32))
}

fn read_rect(bm: &Bitmap, r: Rect) -> Vec<dpaint_engine::Pixel> {
    let mut out = Vec::with_capacity((r.w * r.h) as usize);
    for y in r.y..r.bottom() {
        let i = (y * bm.w + r.x) as usize;
        out.extend_from_slice(&bm.pixels[i..i + r.w as usize]);
    }
    out
}

fn write_rect(bm: &mut Bitmap, r: Rect, px: &[dpaint_engine::Pixel]) {
    for (k, y) in (r.y..r.bottom()).enumerate() {
        let i = (y * bm.w + r.x) as usize;
        bm.pixels[i..i + r.w as usize].copy_from_slice(&px[k * r.w as usize..(k + 1) * r.w as usize]);
    }
}

impl Dp {
    /// What changed since the undo copy was made becomes an undo step;
    /// a new change ends what Redo could bring back.
    pub fn checkpoint(&mut self) {
        if self.undo_frame != self.anim.cur {
            return;
        }
        let frame = self.anim.cur;
        let step = if self.undo.w == self.canvas.w && self.undo.h == self.canvas.h {
            let Some(rect) = diff_rect(&self.undo, &self.canvas) else { return };
            Step::Patch { frame, rect, px: read_rect(&self.undo, rect) }
        } else if self.undo.w > 0 {
            Step::Whole { frame, bm: self.undo.clone(), extra: self.undo_extra.take() }
        } else {
            return;
        };
        let frames = self.n_frames();
        self.history.push_undo(Entry { step, frames });
        self.history.clear_redo();
    }

    /// The undo copy made anew from the picture, recording nothing (after
    /// changing frames, opening, undoing).
    pub fn undo_reset(&mut self) {
        if self.undo.w == self.canvas.w && self.undo.h == self.canvas.h {
            self.undo.pixels.copy_from_slice(&self.canvas.pixels);
        } else {
            self.undo = self.canvas.clone();
        }
        self.undo_frame = self.anim.cur;
        self.undo_extra = None;
    }

    /// Forgets every step: the picture was replaced.
    pub fn history_clear(&mut self) {
        self.history = History::default();
        self.undo_frame = self.anim.cur;
    }

    /// Applies a step, returning the one that reverses it.
    fn apply_step(&mut self, e: Entry) -> Option<Entry> {
        if e.frames != self.n_frames() {
            // Frames were added or deleted since: the steps don't fit.
            self.history_clear();
            return None;
        }
        if e.frame() != self.anim.cur {
            self.go_frame(e.frame());
        }
        let step = match e.step {
            Step::Patch { frame, rect, px } => {
                if rect.right() > self.canvas.w || rect.bottom() > self.canvas.h {
                    self.history_clear();
                    return None;
                }
                let now = read_rect(&self.canvas, rect);
                write_rect(&mut self.canvas, rect, &px);
                Step::Patch { frame, rect, px: now }
            }
            Step::Whole { frame, mut bm, mut extra } => {
                std::mem::swap(&mut self.canvas, &mut bm);
                if let Some(x) = extra.as_mut() {
                    self.swap_resize(x);
                }
                Step::Whole { frame, bm, extra }
            }
        };
        self.undo_reset();
        if matches!(self.imode, IMode::Poly2) {
            self.pnts[PE] = self.prevp;
        }
        Some(Entry { step, frames: e.frames })
    }

    /// Edit ▸ Undo: back one step.
    pub fn undo(&mut self) {
        self.checkpoint();
        let Some(e) = self.history.pop_undo() else { return };
        if let Some(r) = self.apply_step(e) {
            self.history.redo.push(r);
        }
    }

    /// Edit ▸ Redo: forward again, until something new is painted.
    pub fn redo(&mut self) {
        self.checkpoint();
        let Some(e) = self.history.redo.pop() else { return };
        if let Some(r) = self.apply_step(e) {
            self.history.push_undo(r);
        }
    }
}
