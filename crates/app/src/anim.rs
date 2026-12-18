//! Animation (DeluxePaint V's Anim menu): frames, playing them, painting
//! across them (animpainting), the LightTable's onion skins, and
//! AnimBrushes, brushes of several cels.

use std::path::PathBuf;

use dpaint_engine::palette::{MAX_COLORS, Rgb};
use dpaint_engine::{Bitmap, Brush, Rect};

use crate::dp::{Dp, Pickup};
use crate::forms::{Ctl, FormKind, FormReq};
use crate::modes::IMode;

/// How an AnimBrush steps through its cels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CelDir {
    Forward,
    Backward,
    PingPong,
}

/// A transform done to an AnimBrush, to be done to every cel.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CelOp {
    FlipX,
    FlipY,
    Rot90,
    Stretch(i32, i32),
}

pub struct AnimBrush {
    pub cels: Vec<Brush>,
    pub cur: usize,
    pub dir: CelDir,
    /// Stamps to go through all the cels.
    pub duration: usize,
    stamps: usize,
    pp: i32,
    pub ops: Vec<CelOp>,
}

impl AnimBrush {
    pub fn new(cels: Vec<Brush>) -> Self {
        let n = cels.len();
        Self {
            cels,
            cur: 0,
            dir: CelDir::Forward,
            duration: n,
            stamps: 0,
            pp: 1,
            ops: Vec::new(),
        }
    }

    /// Cel i with the transforms done since it was picked up.
    pub fn cel(&self, i: usize) -> Brush {
        let mut b = self.cels[i].clone();
        for op in &self.ops {
            b = match *op {
                CelOp::FlipX => b.flip_x(),
                CelOp::FlipY => b.flip_y(),
                CelOp::Rot90 => b.rot90(),
                CelOp::Stretch(w, h) => b.stretch(w, h),
            };
        }
        b
    }

    /// After a stamp: on to the next cel when its share of the duration
    /// is used up. Returns whether the cel changed.
    fn stamped(&mut self) -> bool {
        let n = self.cels.len();
        self.stamps += 1;
        if self.stamps * n < self.duration.max(1) {
            return false;
        }
        self.stamps = 0;
        let d = match self.dir {
            CelDir::Forward => 1,
            CelDir::Backward => -1,
            CelDir::PingPong => {
                let at_end = (self.pp > 0 && self.cur + 1 >= n) || (self.pp < 0 && self.cur == 0);
                if at_end {
                    self.pp = -self.pp;
                }
                self.pp
            }
        };
        self.step(d);
        true
    }

    fn step(&mut self, d: i32) {
        let n = self.cels.len() as i32;
        self.cur = (self.cur as i32 + d).rem_euclid(n) as usize;
    }
}

/// One of the LightTable's four layers: a frame relative to the current
/// one (0 = the spare page), and how much darker (or, below 0, lighter)
/// it shows.
#[derive(Clone, Copy)]
pub struct Layer {
    pub on: bool,
    pub offset: i32,
    pub dim: i32,
}

pub struct LightTable {
    pub on: bool,
    pub dim: bool,
    pub layers: [Layer; 4],
}

impl Default for LightTable {
    fn default() -> Self {
        let l = |on, offset, dim| Layer { on, offset, dim };
        Self {
            on: false,
            dim: true,
            layers: [l(true, -1, 140), l(false, 1, 140), l(false, -2, 190), l(false, 0, 140)],
        }
    }
}

/// Playing: which way, and once or round and round.
#[derive(Clone, Copy)]
pub struct Play {
    pub dir: i32,
    pub once: bool,
    pub pingpong: bool,
    ticks: u32,
}

pub struct AnimState {
    /// Every frame; the current one's slot is empty while the picture
    /// holds it.
    pub frames: Vec<Bitmap>,
    pub cur: usize,
    pub fps: u32,
    /// The frames Play Once and Ping-Pong play (`Set Range`).
    pub range: (usize, usize),
    pub goto: usize,
    pub play: Option<Play>,
    /// The Alt key was down with the button: a frame per stamp.
    pub animpaint: bool,
    /// The animation control strip under the picture.
    pub panel: bool,
    pub lt: LightTable,
    pub brush: Option<AnimBrush>,
    /// The AnimBrush is the brush in use.
    pub brush_on: bool,
    /// An AnimBrush pick-up in progress: its cel count, and the pick-up
    /// shape to go back to.
    pub pick: Option<(usize, Pickup)>,
    pub path: Option<PathBuf>,
    pub brush_path: Option<PathBuf>,
    /// The strip's button (or, None, its slider) held down, and the
    /// mouse button.
    pub strip_down: Option<(Option<crate::strip::Btn>, u8)>,
    /// Anim ▸ Move.
    pub mv: crate::movereq::MoveState,
    /// Anim ▸ Camera Move.
    pub cam: crate::camera::CamState,
    /// Each frame's palette number (DeluxePaint V's multiple-palette
    /// animations), an index into `palettes`. The current frame's palette
    /// is `Dp::colors`; its slot here is brought up to date when the
    /// frame is left.
    pub frame_pal: Vec<usize>,
    pub palettes: Vec<[Rgb; MAX_COLORS]>,
}

impl Default for AnimState {
    fn default() -> Self {
        Self {
            frames: vec![Bitmap::new(0, 0, 0)],
            cur: 0,
            fps: 15,
            range: (0, 0),
            goto: 0,
            play: None,
            animpaint: false,
            panel: false,
            lt: LightTable::default(),
            brush: None,
            brush_on: false,
            pick: None,
            path: None,
            brush_path: None,
            strip_down: None,
            mv: Default::default(),
            cam: Default::default(),
            frame_pal: vec![0],
            palettes: vec![[0; MAX_COLORS]],
        }
    }
}

/// The height of the animation strip.
pub const STRIP_H: i32 = 34;

/// A LightTable layer's color: faded toward the background color by dim
/// (0 to 255), or with dim below 0 away from it, toward black or white,
/// whichever is farther. On a black background this is DeluxePaint V's
/// "amount of black to add".
pub fn dim_rgb(c: u32, dim: i32, bg: u32) -> u32 {
    let ch = |v: u32, s: u32| (v >> s & 255) as i32;
    let lum = |v: u32| (ch(v, 16) * 3 + ch(v, 8) * 6 + ch(v, 0)) / 10;
    let target = if dim >= 0 {
        bg
    } else if lum(bg) < 128 {
        0xffffff
    } else {
        0
    };
    let w = dim.abs().min(255);
    let mix = |s: u32| ((ch(c, s) * (255 - w) + ch(target, s) * w) / 255) as u32;
    mix(16) << 16 | mix(8) << 8 | mix(0)
}

impl Dp {
    pub fn n_frames(&self) -> usize {
        self.anim.frames.len()
    }

    /// Frame i, the current one being the picture.
    pub fn frame(&self, i: usize) -> &Bitmap {
        if i == self.anim.cur {
            &self.canvas
        } else {
            &self.anim.frames[i]
        }
    }

    /// Back to one frame: a new or loaded picture.
    pub fn reset_frames(&mut self) {
        self.anim.play = None;
        self.anim.frames = vec![Bitmap::new(0, 0, 0)];
        self.one_palette();
        self.anim.cur = 0;
        self.anim.range = (0, 0);
        self.anim.goto = 0;
    }

    /// Puts frames in place: the first becomes the picture.
    pub fn set_frames(&mut self, mut frames: Vec<Bitmap>) {
        if frames.is_empty() {
            return;
        }
        self.canvas = std::mem::replace(&mut frames[0], Bitmap::new(0, 0, 0));
        self.undo = self.canvas.clone();
        self.anim.cur = 0;
        self.history_clear();
        let n = frames.len();
        self.anim.frames = frames;
        self.one_palette();
        self.anim.frame_pal = vec![0; n];
        self.anim.cur = 0;
        self.anim.range = (0, n - 1);
        if n > 1 {
            self.anim.panel = true;
        }
        self.fix_mag();
    }

    /// Makes frame i current (`GoToFrame`).
    pub fn go_frame(&mut self, i: usize) {
        let n = self.n_frames();
        let i = i.min(n - 1);
        if i == self.anim.cur {
            return;
        }
        // What changed in this frame is a step of its own.
        self.checkpoint();
        let cur = self.anim.cur;
        let next = std::mem::replace(&mut self.anim.frames[i], Bitmap::new(0, 0, 0));
        self.anim.frames[cur] = std::mem::replace(&mut self.canvas, next);
        self.anim.cur = i;
        // A frame with a palette of its own brings it in.
        let (from, to) = (self.frame_palette(cur), self.frame_palette(i));
        if from != to {
            self.anim.palettes[from] = self.colors;
            let cols = self.anim.palettes[to];
            self.load_colors(&cols);
        }
        self.undo_reset();
        if self.ps.fx.base.is_some() {
            self.ps.fx.base = Some(std::sync::Arc::new(self.canvas.clone()));
        }
    }

    pub fn next_frame(&mut self) {
        let n = self.n_frames();
        self.go_frame((self.anim.cur + 1) % n);
    }

    pub fn prev_frame(&mut self) {
        let n = self.n_frames();
        self.go_frame((self.anim.cur + n - 1) % n);
    }

    /// Frames ▸ Set #: more frames (copies of the current one, after it)
    /// or fewer (from the current one on).
    pub fn set_frame_count(&mut self, count: usize) {
        let n = self.n_frames();
        let count = count.clamp(1, 9999);
        if count > n {
            self.insert_copies(count - n);
        } else if count < n {
            let k = n - count;
            let from = self.anim.cur.min(n - k);
            self.delete_frames(from, from + k - 1);
        }
    }

    fn insert_copies(&mut self, k: usize) {
        let at = self.anim.cur + 1;
        let p = self.frame_palette(self.anim.cur);
        for _ in 0..k {
            self.anim.frames.insert(at, self.canvas.clone());
            self.anim.frame_pal.insert(at.min(self.anim.frame_pal.len()), p);
        }
        let n = self.n_frames();
        self.anim.range = (0, n - 1);
        self.anim.panel = true;
    }

    /// New frames put in at index `at` (0 to the frame count); the first
    /// of them becomes current.
    pub fn insert_frames(&mut self, at: usize, frames: Vec<Bitmap>) {
        if frames.is_empty() {
            return;
        }
        let at = at.min(self.n_frames());
        let k = frames.len();
        // New frames take the current frame's palette.
        let p = self.frame_palette(self.anim.cur);
        if at <= self.anim.cur {
            self.anim.cur += k;
        }
        for (i, f) in frames.into_iter().enumerate() {
            self.anim.frames.insert(at + i, f);
            self.anim.frame_pal.insert((at + i).min(self.anim.frame_pal.len()), p);
        }
        let n = self.n_frames();
        self.anim.range = (0, n - 1);
        self.anim.panel = true;
        self.fix_mag();
        self.go_frame(at);
    }

    /// Frames ▸ Add: k copies of the current frame after it; the last
    /// becomes current.
    pub fn add_frames(&mut self, k: usize) {
        if k == 0 {
            return;
        }
        self.insert_copies(k);
        let last = self.anim.cur + k;
        self.go_frame(last);
    }

    /// Frames ▸ Delete: frames from..=to (counted from 0). One always
    /// stays.
    pub fn delete_frames(&mut self, from: usize, to: usize) {
        let n = self.n_frames();
        let (from, to) = (from.min(n - 1), to.min(n - 1));
        if from > to {
            return;
        }
        self.anim.play = None;
        // The picture back in its slot, then out with the range.
        let cur = self.anim.cur;
        let was = self.frame_palette(cur);
        self.anim.palettes[was] = self.colors;
        self.anim.frames[cur] = std::mem::replace(&mut self.canvas, Bitmap::new(0, 0, 0));
        if to - from + 1 >= n {
            let bg = self.ps.bg;
            let mut f = self.anim.frames.swap_remove(0);
            f.fill(bg);
            self.anim.frames = vec![f];
            self.anim.frame_pal = vec![was];
        } else {
            self.anim.frames.drain(from..=to);
            let fp = &mut self.anim.frame_pal;
            fp.drain(from.min(fp.len())..=to.min(fp.len().saturating_sub(1)));
        }
        let n = self.n_frames();
        let cur = if cur > to { cur - (to - from + 1) } else { cur.min(from) }.min(n - 1);
        let now = self.frame_palette(cur);
        if now != was {
            let cols = self.anim.palettes[now];
            self.load_colors(&cols);
        }
        self.canvas = std::mem::replace(&mut self.anim.frames[cur], Bitmap::new(0, 0, 0));
        self.anim.cur = cur;
        self.anim.range = (0, n - 1);
        self.anim.goto = self.anim.goto.min(n - 1);
        self.undo_save();
    }

    /// Frames ▸ Copy: the current frame into frames from..=to.
    pub fn copy_frames(&mut self, from: usize, to: usize) {
        let n = self.n_frames();
        for i in from..=to.min(n - 1) {
            if i != self.anim.cur {
                self.anim.frames[i] = self.canvas.clone();
            }
        }
    }

    /// Clears frames from..=to to the background color.
    pub fn clear_frames(&mut self, from: usize, to: usize) {
        let n = self.n_frames();
        let bg = self.ps.bg;
        for i in from..=to.min(n - 1) {
            if i == self.anim.cur {
                self.clear_to_bg();
            } else {
                self.anim.frames[i].fill(bg);
            }
        }
    }

    // ---- Playing ----

    pub fn playing(&self) -> bool {
        self.anim.play.is_some()
    }

    /// Play (4), Play Once (5) or Ping-Pong (6); playing again stops.
    pub fn play(&mut self, dir: i32, once: bool, pingpong: bool) {
        if self.n_frames() < 2 {
            return;
        }
        if self.playing() {
            self.stop_play();
            return;
        }
        if self.inside {
            self.leave_w();
        }
        if once {
            // From the start of the range.
            let (a, b) = self.anim.range;
            self.go_frame(if dir > 0 { a } else { b });
        }
        self.anim.play = Some(Play {
            dir,
            once,
            pingpong,
            ticks: 0,
        });
    }

    pub fn stop_play(&mut self) {
        self.anim.play = None;
    }

    /// One 60 Hz tick while playing.
    pub fn play_tick(&mut self) {
        let Some(mut p) = self.anim.play else { return };
        p.ticks += self.anim.fps.clamp(1, 60);
        if p.ticks < 60 {
            self.anim.play = Some(p);
            return;
        }
        p.ticks -= 60;
        let n = self.n_frames();
        let (a, b) = if p.once || p.pingpong {
            (self.anim.range.0.min(n - 1), self.anim.range.1.min(n - 1))
        } else {
            (0, n - 1)
        };
        let cur = self.anim.cur;
        let mut next = cur as i32 + p.dir;
        if next > b as i32 || next < a as i32 {
            if p.once {
                self.anim.play = None;
                return;
            }
            if p.pingpong {
                p.dir = -p.dir;
                next = cur as i32 + p.dir;
            } else {
                next = if p.dir > 0 { a as i32 } else { b as i32 };
            }
        }
        self.anim.play = Some(p);
        self.go_frame(next.clamp(0, n as i32 - 1) as usize);
    }

    /// `r` while playing: the other way.
    pub fn reverse_play(&mut self) {
        if let Some(p) = self.anim.play.as_mut() {
            p.dir = -p.dir;
        }
    }

    // ---- Animpainting and the AnimBrush ----

    /// After each stamp: with Alt held at the button press, on to the
    /// next frame; an AnimBrush on to its next cel.
    /// An AnimBrush on to its next cel when a stamp has used this one.
    pub fn step_anim_brush(&mut self) {
        if self.anim.brush_on && self.pen == dpaint_engine::brush::USER_BRUSH {
            let changed = self.anim.brush.as_mut().is_some_and(|a| a.stamped());
            if changed {
                self.load_cel();
            }
        }
    }

    pub fn after_stamp(&mut self) {
        self.step_anim_brush();
        if self.anim.animpaint && self.down && self.n_frames() > 1 {
            self.next_frame();
        }
    }

    /// The AnimBrush's current cel as the brush.
    pub fn load_cel(&mut self) {
        if let Some(a) = &self.anim.brush {
            let b = a.cel(a.cur);
            self.brush = Some(b);
            self.clear_br_xform();
        }
    }

    /// 7 and 8 (Shift: first and last): the AnimBrush's cels.
    pub fn step_cel(&mut self, d: i32) {
        let Some(a) = self.anim.brush.as_mut().filter(|_| self.anim.brush_on) else {
            return;
        };
        match d {
            i32::MIN => a.cur = 0,
            i32::MAX => a.cur = a.cels.len() - 1,
            d => a.step(d),
        }
        self.load_cel();
    }

    /// A transform done to the brush: done to every cel.
    pub fn cel_op(&mut self, op: CelOp) {
        if !self.anim.brush_on {
            return;
        }
        if let Some(a) = self.anim.brush.as_mut() {
            if matches!(op, CelOp::Stretch(..))
                && matches!(a.ops.last(), Some(CelOp::Stretch(..)))
            {
                a.ops.pop();
            }
            a.ops.push(op);
        }
    }

    /// Undoes a stretch in progress on the cels (`RestoreBrush`).
    pub fn cel_unstretch(&mut self) {
        if let Some(a) = self.anim.brush.as_mut()
            && matches!(a.ops.last(), Some(CelOp::Stretch(..)))
        {
            a.ops.pop();
        }
    }

    /// AnimBrush ▸ Use.
    pub fn use_anim_brush(&mut self) {
        if self.anim.brush.is_none() {
            return;
        }
        self.anim.brush_on = true;
        self.load_cel();
        self.pen = dpaint_engine::brush::USER_BRUSH;
        self.user_br();
    }

    /// Brush ▸ Spare ▸ Brush→Spare (Alt+N): the brush, or the AnimBrush's
    /// current cel, kept as the spare brush.
    pub fn brush_to_spare(&mut self) {
        if let Some(b) = &self.brush {
            self.spare_brush = Some(b.clone());
            self.sync_menus();
        }
    }

    /// Brush ▸ Spare ▸ Brush⇄Spare (Alt+B).
    pub fn swap_spare_brush(&mut self) {
        let Some(spare) = self.spare_brush.take() else { return };
        self.spare_brush = self.brush.take();
        if self.anim.brush_on {
            self.anim.brush_on = false;
        }
        self.brush = Some(spare);
        self.clear_br_xform();
        self.pen = dpaint_engine::brush::USER_BRUSH;
        self.user_br();
        self.sync_menus();
    }

    /// Brush ▸ Spare ▸ Morph→Spare (Alt+M): asks how many cels.
    pub fn show_morph(&mut self) {
        if self.brush.is_some() && self.spare_brush.is_some() {
            self.show_anim_form(FormKind::Morph);
        }
    }

    /// An AnimBrush changing the brush into the spare brush (DeluxePaint
    /// V's metamorphosis; `dpaint_engine::morph`).
    pub fn morph_to_spare(&mut self, cels: usize) {
        let (Some(from), Some(to)) = (self.brush.clone(), self.spare_brush.clone()) else {
            return;
        };
        let cels = dpaint_engine::morph::morph(&from, &to, (!self.rgb).then_some(&self.colors[..self.n_colors]), cels);
        self.set_anim_brush(cels);
    }

    pub fn free_anim_brush(&mut self) {
        self.anim.brush = None;
        self.anim.brush_on = false;
    }

    /// Makes cels the AnimBrush and the brush in use.
    pub fn set_anim_brush(&mut self, cels: Vec<Brush>) {
        if cels.is_empty() {
            return;
        }
        self.anim.brush = Some(AnimBrush::new(cels));
        self.load_br_colors = self.colors;
        self.use_anim_brush();
    }

    /// AnimBrush ▸ Pick Up: a box picked up from `cels` frames, starting
    /// with the current one.
    pub fn start_anim_pickup(&mut self, cels: usize) {
        let prev = self.pickup;
        self.pickup = Pickup::Rect;
        self.anim.pick = Some((cels.clamp(2, self.n_frames().max(2)), prev));
        self.new_imode(IMode::SelBrush);
    }

    /// The box picked up for an AnimBrush: a cel from each frame.
    pub fn anim_pickup(&mut self, bx: Rect, xoff: i32, yoff: i32) -> bool {
        let Some((count, prev)) = self.anim.pick.take() else {
            return false;
        };
        self.pickup = prev;
        let n = self.n_frames();
        let bg = self.ps.bg;
        let cels: Vec<Brush> = (0..count.min(n))
            .map(|k| {
                let f = self.frame((self.anim.cur + k) % n);
                let mut b = Brush::from_bitmap(f, bx, bg, 0, 0);
                b.xoffs = xoff;
                b.yoffs = yoff;
                b
            })
            .collect();
        self.set_anim_brush(cels);
        true
    }

    // ---- The LightTable ----

    /// The frame a layer shows (`None`: the spare page, or a frame out of
    /// range).
    pub fn layer_frame(&self, l: &Layer) -> Option<&Bitmap> {
        if l.offset == 0 {
            return self
                .spare
                .as_ref()
                .filter(|s| s.w == self.canvas.w && s.h == self.canvas.h);
        }
        let n = self.n_frames() as i32;
        if n < 2 {
            return None;
        }
        let i = (self.anim.cur as i32 + l.offset).rem_euclid(n) as usize;
        (i != self.anim.cur).then(|| self.frame(i))
    }

    /// LightTable ▸ Merge: what the layers show goes into the picture's
    /// background, and the LightTable goes off.
    pub fn merge_lighttable(&mut self) {
        self.undo_save();
        let bg = self.ps.bg;
        let (w, h) = (self.canvas.w, self.canvas.h);
        let layers = self.anim.lt.layers;
        let mut out = self.canvas.clone();
        for l in layers.iter().filter(|l| l.on) {
            let Some(src) = self.layer_frame(l) else { continue };
            if src.w != w || src.h != h {
                continue;
            }
            for (i, p) in out.pixels.iter_mut().enumerate() {
                if *p == bg && src.pixels[i] != bg {
                    *p = src.pixels[i];
                }
            }
        }
        self.canvas = out;
        self.anim.lt.on = false;
    }

    // ---- Requesters ----

    fn frame_num(label: &'static str, value: usize, n: usize) -> Ctl {
        Ctl::Number {
            label,
            value: value as i32 + 1,
            min: 1,
            max: n as i32,
            slider: false,
        }
    }

    pub fn show_anim_form(&mut self, kind: FormKind) {
        let n = self.n_frames();
        let cur = self.anim.cur;
        let ctls = match kind {
            FormKind::FrameCount => vec![Ctl::Number {
                label: "Frames",
                value: n as i32,
                min: 1,
                max: 9999,
                slider: false,
            }],
            FormKind::AddFrames => vec![Ctl::Number {
                label: "Add",
                value: 1,
                min: 1,
                max: 9999,
                slider: false,
            }],
            FormKind::CopyFrames => vec![
                Self::frame_num("From", 0, n),
                Self::frame_num("To", n - 1, n),
            ],
            FormKind::DeleteFrames | FormKind::ClearFrames => vec![
                Ctl::Choice {
                    label: "Frames",
                    options: &["Current", "Range", "All"],
                    value: 0,
                },
                Self::frame_num("From", cur, n),
                Self::frame_num("To", cur, n),
            ],
            FormKind::GoTo => vec![Self::frame_num("Frame", self.anim.goto, n)],
            FormKind::PlayRange => vec![
                Self::frame_num("From", self.anim.range.0, n),
                Self::frame_num("To", self.anim.range.1, n),
            ],
            FormKind::FrameRate => vec![Ctl::Number {
                label: "Frames/s",
                value: self.anim.fps as i32,
                min: 1,
                max: 60,
                slider: true,
            }],
            FormKind::Morph => vec![Ctl::Number {
                label: "Cels",
                value: 11,
                min: 2,
                max: 200,
                slider: false,
            }],
            FormKind::AnimBrushPickup => vec![Ctl::Number {
                label: "Cels",
                value: (n - cur).max(2) as i32,
                min: 2,
                max: n.max(2) as i32,
                slider: false,
            }],
            FormKind::AnimBrushSettings => {
                let Some(a) = &self.anim.brush else { return };
                vec![
                    Ctl::Choice {
                        label: "Direction",
                        options: &["Forward", "Backward", "Ping-Pong"],
                        value: a.dir as usize,
                    },
                    Ctl::Number {
                        label: "Duration",
                        value: a.duration as i32,
                        min: 1,
                        max: 999,
                        slider: false,
                    },
                    Ctl::Number {
                        label: "Current",
                        value: a.cur as i32 + 1,
                        min: 1,
                        max: a.cels.len() as i32,
                        slider: false,
                    },
                ]
            }
            FormKind::FramePalette => {
                let n = self.n_frames() as i32;
                vec![
                    Ctl::Number {
                        label: "Palette",
                        value: self.frame_palette(cur) as i32 + 1,
                        min: 1,
                        max: self.anim.palettes.len() as i32,
                        slider: false,
                    },
                    Ctl::Choice {
                        label: "Use",
                        options: &["That One", "A New One"],
                        value: 0,
                    },
                    Ctl::Choice {
                        label: "Frames",
                        options: &["Current", "Range", "All"],
                        value: 0,
                    },
                    Ctl::Number {
                        label: "From",
                        value: cur as i32 + 1,
                        min: 1,
                        max: n,
                        slider: false,
                    },
                    Ctl::Number {
                        label: "To",
                        value: n,
                        min: 1,
                        max: n,
                        slider: false,
                    },
                ]
            }
            FormKind::LightTable => {
                let lt = &self.anim.lt;
                let mut v = vec![Ctl::Choice {
                    label: "Dim",
                    options: &["Off", "On"],
                    value: lt.dim as usize,
                }];
                const NAMES: [&str; 4] = ["Layer 1", "Layer 2", "Layer 3", "Layer 4"];
                for (i, l) in lt.layers.iter().enumerate() {
                    v.push(Ctl::Choice {
                        label: NAMES[i],
                        options: &["Off", "On"],
                        value: l.on as usize,
                    });
                    v.push(Ctl::Number {
                        label: "  Frame",
                        value: l.offset,
                        min: -99,
                        max: 99,
                        slider: false,
                    });
                    v.push(Ctl::Number {
                        label: "  Dim",
                        value: l.dim,
                        min: -255,
                        max: 255,
                        slider: true,
                    });
                }
                v
            }
            _ => return,
        };
        self.show_form(kind, ctls);
    }

    /// The OK of an animation requester.
    pub fn apply_anim_form(&mut self, f: &FormReq) {
        let n = self.n_frames();
        let frame = |i: usize| (f.number(i).max(1) as usize - 1).min(n - 1);
        // A Current / Range / All choice and its From and To.
        let span = || match f.choice(0) {
            0 => (self.anim.cur, self.anim.cur),
            1 => (frame(1).min(frame(2)), frame(1).max(frame(2))),
            _ => (0, n - 1),
        };
        match f.kind {
            FormKind::FrameCount => self.set_frame_count(f.number(0) as usize),
            FormKind::AddFrames => self.add_frames(f.number(0) as usize),
            FormKind::CopyFrames => self.copy_frames(frame(0), frame(1)),
            FormKind::DeleteFrames => {
                let (a, b) = span();
                self.delete_frames(a, b);
            }
            FormKind::ClearFrames => {
                let (a, b) = span();
                self.clear_frames(a, b);
            }
            FormKind::GoTo => {
                self.anim.goto = frame(0);
                self.go_frame(frame(0));
            }
            FormKind::PlayRange => self.anim.range = (frame(0).min(frame(1)), frame(0).max(frame(1))),
            FormKind::FrameRate => self.anim.fps = f.number(0) as u32,
            FormKind::AnimBrushPickup => self.start_anim_pickup(f.number(0) as usize),
            FormKind::Morph => self.morph_to_spare(f.number(0) as usize),
            FormKind::AnimBrushSettings => {
                if let Some(a) = self.anim.brush.as_mut() {
                    a.dir = [CelDir::Forward, CelDir::Backward, CelDir::PingPong][f.choice(0)];
                    a.duration = f.number(1) as usize;
                    a.cur = (f.number(2).max(1) as usize - 1).min(a.cels.len() - 1);
                    a.stamps = 0;
                }
                if self.anim.brush_on {
                    self.load_cel();
                }
            }
            FormKind::FramePalette => {
                let n = self.n_frames();
                let (a, b) = match f.choice(2) {
                    0 => (self.anim.cur, self.anim.cur),
                    1 => {
                        let (a, b) = (f.number(3).max(1) as usize - 1, f.number(4).max(1) as usize - 1);
                        (a.min(b).min(n - 1), a.max(b).min(n - 1))
                    }
                    _ => (0, n - 1),
                };
                let p = if f.choice(1) == 1 {
                    // A new palette, a copy of the one the range starts with.
                    self.store_palette();
                    let copy = self.anim.palettes[self.frame_palette(a)];
                    self.anim.palettes.push(copy);
                    self.anim.palettes.len() - 1
                } else {
                    (f.number(0).max(1) as usize - 1).min(self.anim.palettes.len() - 1)
                };
                self.assign_palette(a, b, p);
            }
            FormKind::LightTable => {
                let lt = &mut self.anim.lt;
                lt.dim = f.choice(0) == 1;
                for (i, layer) in lt.layers.iter_mut().enumerate() {
                    let r = 1 + i * 3;
                    *layer = Layer {
                        on: f.choice(r) == 1,
                        offset: f.number(r + 1),
                        dim: f.number(r + 2),
                    };
                }
                lt.on = true;
            }
            _ => {}
        }
    }

    // ---- Frame palettes (DeluxePaint V's Set Frame Palette) ----

    /// Frame i's palette number.
    pub fn frame_palette(&self, i: usize) -> usize {
        self.anim
            .frame_pal
            .get(i)
            .copied()
            .unwrap_or(0)
            .min(self.anim.palettes.len() - 1)
    }

    /// Whether frames have palettes of their own.
    pub fn multi_palette(&self) -> bool {
        self.anim.palettes.len() > 1
    }

    /// Every frame back on one palette, the one in use.
    pub fn one_palette(&mut self) {
        self.anim.palettes = vec![self.colors];
        self.anim.frame_pal = vec![0; self.anim.frames.len()];
    }

    /// The current frame's palette slot brought up to date.
    pub fn store_palette(&mut self) {
        let p = self.frame_palette(self.anim.cur);
        self.anim.palettes[p] = self.colors;
    }

    /// Frames a..=b take palette p; the current frame's colours change if
    /// it is one of them.
    fn assign_palette(&mut self, a: usize, b: usize, p: usize) {
        self.store_palette();
        let n = self.n_frames();
        self.anim.frame_pal.resize(n, 0);
        for fp in &mut self.anim.frame_pal[a..=b.min(n - 1)] {
            *fp = p;
        }
        let cols = self.anim.palettes[self.frame_palette(self.anim.cur)];
        self.load_colors(&cols);
        self.drop_unused_palettes();
    }

    /// Palettes no frame uses go, and the rest are numbered in order.
    fn drop_unused_palettes(&mut self) {
        let used: Vec<usize> = (0..self.anim.palettes.len())
            .filter(|p| self.anim.frame_pal.contains(p))
            .collect();
        if used.len() == self.anim.palettes.len() {
            return;
        }
        let pals = used.iter().map(|&p| self.anim.palettes[p]).collect();
        for fp in self.anim.frame_pal.iter_mut() {
            *fp = used.iter().position(|&p| p == *fp).unwrap_or(0);
        }
        self.anim.palettes = pals;
    }

    /// Each frame's palette, for saving.
    pub fn frame_palettes(&self) -> Vec<Vec<Rgb>> {
        let n = self.n_colors;
        (0..self.n_frames())
            .map(|i| {
                let p = self.frame_palette(i);
                if p == self.frame_palette(self.anim.cur) {
                    self.colors[..n].to_vec()
                } else {
                    self.anim.palettes[p][..n].to_vec()
                }
            })
            .collect()
    }

    /// Frames given their palettes, as a file had them: None keeps the
    /// frame before's.
    pub fn set_frame_palettes(&mut self, cmaps: &[Option<Vec<Rgb>>]) {
        if cmaps.iter().all(Option::is_none) {
            return;
        }
        let mut pals: Vec<[Rgb; MAX_COLORS]> = vec![self.colors];
        let mut fp = Vec::with_capacity(cmaps.len());
        for c in cmaps {
            if let Some(c) = c {
                let mut p = pals[*fp.last().unwrap_or(&0)];
                for (d, &s) in p.iter_mut().zip(c) {
                    *d = s;
                }
                // The same palette as one already met counts as that one.
                let k = pals.iter().position(|q| *q == p).unwrap_or_else(|| {
                    pals.push(p);
                    pals.len() - 1
                });
                fp.push(k);
            } else {
                fp.push(*fp.last().unwrap_or(&0));
            }
        }
        fp.resize(self.n_frames(), *fp.last().unwrap_or(&0));
        self.anim.palettes = pals;
        self.anim.frame_pal = fp;
        let cols = self.anim.palettes[self.frame_palette(self.anim.cur)];
        self.load_colors(&cols);
    }

    /// Anim ▸ Frames ▸ Frame Palette Info: which frames use which palette;
    /// Free gives the current palette's frames the one before.
    pub fn show_frame_palette_info(&mut self) {
        use crate::confirm::{After, Choice, ConfirmReq};
        let mut lines = Vec::new();
        for p in 0..self.anim.palettes.len() {
            let frames: Vec<usize> = (0..self.n_frames()).filter(|&i| self.frame_palette(i) == p).collect();
            let mut runs: Vec<String> = Vec::new();
            let mut i = 0;
            while i < frames.len() {
                let s = frames[i];
                while i + 1 < frames.len() && frames[i + 1] == frames[i] + 1 {
                    i += 1;
                }
                let e = frames[i];
                runs.push(if s == e { format!("{}", s + 1) } else { format!("{}–{}", s + 1, e + 1) });
                i += 1;
            }
            let mark = if p == self.frame_palette(self.anim.cur) { "  (this frame's)" } else { "" };
            lines.push(format!("Palette {}: frames {}{mark}", p + 1, runs.join(", ")));
        }
        let buttons = if self.multi_palette() {
            vec![("Free This Palette", Choice::Go), ("Close", Choice::Cancel)]
        } else {
            vec![("Close", Choice::Cancel)]
        };
        self.requester = Some(crate::requesters::Requester::Confirm(ConfirmReq {
            after: After::FreeFramePalette,
            title: "Frame Palette Info".into(),
            lines,
            buttons,
            down: None,
        }));
    }

    /// Frame Palette Info ▸ Free: the current palette's frames take the
    /// palette of the frame before its first, or after it at the start.
    pub fn free_frame_palette(&mut self) {
        if !self.multi_palette() {
            return;
        }
        self.store_palette();
        let p = self.frame_palette(self.anim.cur);
        let n = self.n_frames();
        let first = (0..n).find(|&i| self.frame_palette(i) == p).unwrap_or(0);
        let other = if first > 0 {
            self.frame_palette(first - 1)
        } else {
            (0..n).map(|i| self.frame_palette(i)).find(|&q| q != p).unwrap_or(0)
        };
        for i in 0..n {
            if self.frame_palette(i) == p {
                self.anim.frame_pal[i] = other;
            }
        }
        let cols = self.anim.palettes[self.frame_palette(self.anim.cur)];
        self.load_colors(&cols);
        self.drop_unused_palettes();
    }
}
