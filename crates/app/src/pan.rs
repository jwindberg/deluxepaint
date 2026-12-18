//! Moving around the picture by dragging it, as in modern paint programs:
//! the Hand tool, Space held down, or the middle button.

use crate::dp::{Capture, Dp, Pane};

/// A drag of the picture under way: where it started, in the window and
/// in the view.
#[derive(Clone, Copy, Debug)]
pub struct PanDrag {
    pane: Pane,
    from: (i32, i32),
    pos: (i32, i32),
}

impl Dp {
    /// Whether a click in a view drags it rather than painting.
    pub fn pan_ready(&self) -> bool {
        self.space_down || self.hand_tool
    }

    /// Something half done that Space or Enter finishes: a polygon,
    /// curve or lasso, or a tool just chosen.
    pub fn half_done(&self) -> bool {
        self.imode != self.last_perm || !self.lasso.is_empty()
    }

    /// Space went down: finishes what is half done (DeluxePaint's use),
    /// else holds the Hand until it comes up.
    pub fn space_pressed(&mut self) {
        if self.half_done() {
            self.abort_imode();
            return;
        }
        if !self.space_down {
            self.space_down = true;
            if self.inside && self.capture.is_none() {
                self.leave_w();
            }
        }
    }

    pub fn space_released(&mut self) {
        self.space_down = false;
    }

    /// Starts dragging the view under (x, y).
    pub fn pan_start(&mut self, pane: Pane, x: i32, y: i32) {
        if self.inside {
            self.leave_w();
        }
        let pos = match pane {
            Pane::Main => self.src_pos,
            Pane::Mag => self.mag_pos,
        };
        self.pan = Some(PanDrag { pane, from: (x, y), pos });
        self.capture = Some(Capture::Pan);
    }

    /// The pointer moved while dragging: the picture follows it.
    pub fn pan_move(&mut self, x: i32, y: i32) {
        let Some(p) = self.pan else { return };
        let (dx, dy) = (x - p.from.0, y - p.from.1);
        match p.pane {
            Pane::Main => {
                let (up, down) = self.zoom_ratio();
                self.src_pos = (p.pos.0 - (dx * down).div_euclid(up), p.pos.1 - (dy * down).div_euclid(up));
            }
            Pane::Mag => {
                let n = self.mag_n.max(1);
                self.mag_pos = (p.pos.0 - dx.div_euclid(n), p.pos.1 - dy.div_euclid(n));
            }
        }
        self.fix_mag();
    }

    pub fn pan_end(&mut self) {
        self.pan = None;
    }

    /// The Hand tool, chosen in the tool panel.
    pub fn choose_hand(&mut self) {
        self.abort_imode();
        self.hand_tool = true;
        self.eraser = false;
    }

    /// The Eraser: freehand painting in the background color (the right
    /// button paints the foreground), with the current brush.
    pub fn choose_eraser(&mut self) {
        self.new_imode(crate::modes::IMode::Draw);
        self.hand_tool = false;
        self.eraser = true;
    }
}
