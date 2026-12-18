//! Anim ▸ Move (DeluxePaint V's Move requester): the brush moved and
//! turned through 3D over a number of frames. The engine works out the
//! poses (`movement.rs`); this is the dialog, the wire-frame Preview, the
//! Adjust mode for the start and end key frames, and painting the move.

use dpaint_engine::movement::{self, MoveSpec, Pose};
use dpaint_engine::perspective::Persp;
use dpaint_engine::{Bitmap, Rect};

use crate::dp::{Dp, Key, Request, Why};
use crate::draw::{self, M, Op};
use crate::requesters::{Requester, button, centered, window};
use crate::screen::{BORDER, DISABLED, Screen, TEXT, WHITE};
use crate::text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Record {
    Forward,
    InPlace,
    Backward,
}

/// The requester's settings, kept between uses.
#[derive(Clone, Debug)]
pub struct MoveSettings {
    pub spec: MoveSpec,
    /// Come To: the move ends where the brush was stamped.
    pub come_to: bool,
    pub record: Record,
    /// Translucency at the start and the end (0 opaque, 255 gone).
    pub fade: [u8; 2],
    /// The key frame that Fade and Adjust work on: 0 Start, 1 End.
    pub key: usize,
    /// Start set with Adjust: the move starts here instead of where the
    /// brush was stamped.
    pub start_key: Option<Pose>,
    pub end_key: Option<Pose>,
}

impl Default for MoveSettings {
    fn default() -> Self {
        Self {
            spec: MoveSpec::default(),
            come_to: false,
            record: Record::Forward,
            fade: [0, 0],
            key: 0,
            start_key: None,
            end_key: None,
        }
    }
}

/// The move's state in the program.
#[derive(Default)]
pub struct MoveState {
    pub settings: MoveSettings,
    /// Where the brush was last stamped by hand (Go Back returns here).
    pub stamp: Option<Pose>,
    /// Where the next move starts: the last stamp, or the end of the last
    /// move.
    pub cur: Option<Pose>,
    /// Painting a move: stamps don't count as stamped by hand.
    pub running: bool,
    pub show: Option<Show>,
}

/// The requester stepped aside for the picture.
pub enum Show {
    Preview {
        poses: Vec<Pose>,
        i: usize,
        ticks: u32,
        req: Box<MoveReq>,
    },
    Adjust {
        pose: Pose,
        drag: Option<((i32, i32), Pose)>,
        req: Box<MoveReq>,
    },
}

// ---------------------------------------------------------------------
// The dialog

/// Its numbers, by field index: 0–2 the distances, 3–5 the angles, then
/// these.
const F_COUNT: usize = 6;
const F_SLOW_OUT: usize = 7;
const F_SLOW_IN: usize = 8;
const F_FADE: usize = 9;
const N_FIELDS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Btn {
    DistBrush,
    AngleBrush,
    Cyclic,
    GoFrom,
    ComeTo,
    Rec(Record),
    Start,
    End,
    Adjust,
    Zero,
    GoBack,
    Load,
    Save,
    Preview,
    Trails,
    Fill,
    Draw,
    Cancel,
    Exit,
}

pub struct MoveReq {
    x: i32,
    y: i32,
    pub s: MoveSettings,
    /// The settings as they were, for Cancel.
    orig: MoveSettings,
    focus: Option<usize>,
    /// The text being typed into the focused field.
    typed: Option<String>,
    down: Option<Btn>,
    fade_drag: bool,
}

const W: i32 = 620;
const H: i32 = 476;
const COL: [i32; 3] = [130, 214, 298];
const FW: i32 = 74;

fn field_rect(i: usize) -> Rect {
    let (x, y) = match i {
        0..=2 => (COL[i], 72),
        3..=5 => (COL[i - 3], 106),
        F_COUNT => (COL[0], 146),
        F_SLOW_OUT => (COL[0], 180),
        F_SLOW_IN => (COL[2], 180),
        _ => (COL[0], 326),
    };
    Rect::new(x, y, FW, 26)
}

fn fade_slider() -> Rect {
    Rect::new(COL[1], 326, W - COL[1] - 24, 26)
}

fn buttons() -> Vec<(Btn, &'static str, Rect)> {
    let r = Rect::new;
    let mut v = vec![
        (Btn::DistBrush, "Brush axes", r(388, 72, 130, 26)),
        (Btn::AngleBrush, "Brush axes", r(388, 106, 130, 26)),
        (Btn::Cyclic, "Cyclic", r(388, 146, 130, 26)),
        (Btn::GoFrom, "Go from", r(COL[0], 220, 110, 26)),
        (Btn::ComeTo, "Come to", r(COL[0] + 116, 220, 110, 26)),
        (Btn::Rec(Record::Forward), "Forward", r(COL[0], 254, 110, 26)),
        (Btn::Rec(Record::InPlace), "In place", r(COL[0] + 116, 254, 110, 26)),
        (Btn::Rec(Record::Backward), "Backward", r(COL[0] + 232, 254, 110, 26)),
        (Btn::Start, "Start", r(COL[0], 292, 110, 26)),
        (Btn::End, "End", r(COL[0] + 116, 292, 110, 26)),
        (Btn::Adjust, "Adjust…", r(COL[0] + 232, 292, 110, 26)),
    ];
    let row1 = 378;
    let mut x = 20;
    for (b, l) in [(Btn::Zero, "Zero"), (Btn::GoBack, "Go Back"), (Btn::Load, "Load…"), (Btn::Save, "Save…")] {
        v.push((b, l, r(x, row1, 96, 28)));
        x += 102;
    }
    let row2 = H - 44;
    v.push((Btn::Cancel, "Cancel", r(20, row2, 90, 28)));
    v.push((Btn::Exit, "Exit", r(116, row2, 90, 28)));
    let mut x = W - 20;
    for (b, l) in [(Btn::Draw, "Draw"), (Btn::Fill, "Fill"), (Btn::Trails, "Trails"), (Btn::Preview, "Preview")]
    {
        x -= 92;
        v.push((b, l, r(x, row2, 92, 28)));
        x -= 6;
    }
    v
}

impl MoveReq {
    fn value(&self, i: usize) -> i32 {
        let s = &self.s;
        match i {
            0..=2 => s.spec.dist[i].round() as i32,
            3..=5 => s.spec.angle[i - 3].round() as i32,
            F_COUNT => s.spec.count as i32,
            F_SLOW_OUT => s.spec.slow_out as i32,
            F_SLOW_IN => s.spec.slow_in as i32,
            _ => s.fade[s.key] as i32,
        }
    }

    fn set(&mut self, i: usize, v: i32) {
        let s = &mut self.s;
        match i {
            0..=2 => s.spec.dist[i] = v.clamp(-32000, 32000) as f32,
            3..=5 => s.spec.angle[i - 3] = v.clamp(-32000, 32000) as f32,
            F_COUNT => s.spec.count = v.clamp(1, 9999) as usize,
            F_SLOW_OUT => s.spec.slow_out = v.clamp(0, 9999) as usize,
            F_SLOW_IN => s.spec.slow_in = v.clamp(0, 9999) as usize,
            _ => s.fade[s.key] = v.clamp(0, 255) as u8,
        }
    }

    /// Ends typing into the focused field, keeping what was typed.
    fn commit(&mut self) {
        if let (Some(i), Some(t)) = (self.focus, self.typed.take()) {
            if let Ok(v) = t.parse::<i32>() {
                self.set(i, v);
            }
        }
    }

    fn lit(&self, b: Btn) -> bool {
        let s = &self.s;
        match b {
            Btn::DistBrush => s.spec.dist_brush,
            Btn::AngleBrush => s.spec.angle_brush,
            Btn::Cyclic => s.spec.cyclic,
            Btn::GoFrom => !s.come_to,
            Btn::ComeTo => s.come_to,
            Btn::Rec(r) => s.record == r,
            Btn::Start => s.key == 0,
            Btn::End => s.key == 1,
            _ => false,
        }
    }
}

fn rect(m: &MoveReq) -> Rect {
    Rect::new(m.x, m.y, W, H)
}

pub fn draw(s: &mut Screen, dp: &Dp, m: &MoveReq) {
    let r = rect(m);
    window(s, r, "Move");
    let at = |b: Rect| Rect::new(r.x + b.x, r.y + b.y, b.w, b.h);
    let base = |y: i32| r.y + y + (26 + text::ASCENT) / 2 - 1;
    for (k, l) in ["X", "Y", "Z"].iter().enumerate() {
        let w = text::width(l);
        s.text(l, r.x + COL[k] + (FW - w) / 2, r.y + 54, TEXT);
    }
    for (y, l) in [
        (72, "Distance"),
        (106, "Angle"),
        (146, "Count"),
        (180, "Slow out"),
        (220, "Direction"),
        (254, "Record"),
        (292, "Key frame"),
        (326, "Fade"),
    ] {
        s.text(l, r.x + 20, base(y), TEXT);
    }
    s.text("Slow in", r.x + COL[1] + 6, base(180), TEXT);
    s.fill_rect(Rect::new(r.x + 16, r.y + 364, W - 32, 1), BORDER);
    for i in 0..N_FIELDS {
        let fr = at(field_rect(i));
        let focused = m.focus == Some(i);
        s.fill_rect(fr, WHITE);
        s.frame(fr, if focused { crate::screen::ACCENT } else { BORDER });
        let t = match (&m.typed, focused) {
            (Some(t), true) => format!("{t}|"),
            _ => m.value(i).to_string(),
        };
        let w = text::width(&t);
        s.text(&t, fr.right() - 8 - w, fr.y + (fr.h + text::ASCENT) / 2 - 1, TEXT);
    }
    // Fade's slider.
    let sr = at(fade_slider());
    crate::requesters::hslider(s, Rect::new(sr.x, sr.y + 6, sr.w, 14), m.value(F_FADE), 255);
    let multi = dp.n_frames() > 1;
    for (b, l, br) in buttons() {
        let br = at(br);
        let off = matches!(b, Btn::Trails) && !multi;
        if off {
            s.fill_rect(br, crate::screen::BUTTON);
            s.frame(br, BORDER);
            s.text_in(l, br, DISABLED);
            continue;
        }
        let pressed = m.down == Some(b);
        button(s, l, br, m.lit(b) || pressed, b == Btn::Draw);
    }
}

fn btn_at(r: Rect, x: i32, y: i32) -> Option<Btn> {
    buttons()
        .into_iter()
        .find(|(_, _, b)| Rect::new(r.x + b.x, r.y + b.y, b.w, b.h).contains(x, y))
        .map(|(b, _, _)| b)
}

/// The dialog's mouse; returns whether it stays open.
pub fn mouse(dp: &mut Dp, m: &mut MoveReq, why: Why, x: i32, y: i32) -> bool {
    let r = rect(m);
    let (lx, ly) = (x - r.x, y - r.y);
    let sl = fade_slider();
    let set_fade = |m: &mut MoveReq| {
        let v = ((lx - sl.x) * 255 + sl.w / 2) / sl.w.max(1);
        m.set(F_FADE, v);
    };
    match why {
        Why::Down => {
            m.commit();
            m.focus = (0..N_FIELDS).find(|&i| field_rect(i).contains(lx, ly));
            if m.focus.is_some() {
                m.typed = Some(String::new());
                return true;
            }
            if sl.contains(lx, ly) {
                m.fade_drag = true;
                set_fade(m);
                return true;
            }
            m.down = btn_at(r, x, y);
        }
        Why::Moved | Why::Looped => {
            if m.fade_drag {
                set_fade(m);
            }
        }
        Why::Up => {
            m.fade_drag = false;
            if let Some(d) = m.down.take()
                && Some(d) == btn_at(r, x, y)
            {
                return press(dp, m, d);
            }
        }
    }
    true
}

pub fn key(dp: &mut Dp, m: &mut MoveReq, k: &Key) -> bool {
    match k {
        Key::Esc if m.focus.is_some() => {
            m.focus = None;
            m.typed = None;
        }
        Key::Esc => return press(dp, m, Btn::Cancel),
        Key::Return => {
            m.commit();
            m.focus = None;
            return press(dp, m, Btn::Draw);
        }
        Key::Tab => {
            m.commit();
            let next = m.focus.map_or(0, |i| (i + if dp.shift { N_FIELDS - 1 } else { 1 }) % N_FIELDS);
            m.focus = Some(next);
            m.typed = Some(String::new());
        }
        Key::Backspace => {
            if let Some(t) = &mut m.typed {
                t.pop();
            }
        }
        Key::Char(c) if m.focus.is_some() && (c.is_ascii_digit() || *c == '-') => {
            let t = m.typed.get_or_insert_with(String::new);
            if *c == '-' {
                if t.starts_with('-') {
                    t.remove(0);
                } else {
                    t.insert(0, '-');
                }
            } else if t.len() < 6 {
                t.push(*c);
            }
        }
        Key::Up | Key::Down if m.focus.is_some() => {
            m.commit();
            let i = m.focus.unwrap();
            let v = m.value(i) + if *k == Key::Up { 1 } else { -1 };
            m.set(i, v);
            m.typed = Some(String::new());
        }
        _ => {}
    }
    true
}

/// A button: returns whether the dialog stays open.
fn press(dp: &mut Dp, m: &mut MoveReq, b: Btn) -> bool {
    m.commit();
    m.focus = None;
    let s = &mut m.s;
    match b {
        Btn::DistBrush => s.spec.dist_brush = !s.spec.dist_brush,
        Btn::AngleBrush => s.spec.angle_brush = !s.spec.angle_brush,
        Btn::Cyclic => s.spec.cyclic = !s.spec.cyclic,
        Btn::GoFrom => s.come_to = false,
        Btn::ComeTo => s.come_to = true,
        Btn::Rec(r) => s.record = r,
        Btn::Start => s.key = 0,
        Btn::End => s.key = 1,
        Btn::Zero => {
            s.spec.dist = [0.0; 3];
            s.spec.angle = [0.0; 3];
            s.start_key = None;
            s.end_key = None;
            s.fade = [0, 0];
        }
        Btn::GoBack => dp.anim.mv.cur = dp.anim.mv.stamp,
        Btn::Load => dp.requests.push(Request::LoadMove),
        Btn::Save => {
            dp.anim.mv.settings = m.s.clone();
            dp.requests.push(Request::SaveMove);
        }
        Btn::Adjust => {
            let pose = adjust_start(dp, &m.s);
            let req = std::mem::replace(m, placeholder());
            dp.anim.mv.show = Some(Show::Adjust { pose, drag: None, req: Box::new(req) });
            return false;
        }
        Btn::Preview => {
            let poses = path(dp, &m.s).0;
            let req = std::mem::replace(m, placeholder());
            dp.anim.mv.show = Some(Show::Preview { poses, i: 0, ticks: 0, req: Box::new(req) });
            return false;
        }
        Btn::Cancel => {
            dp.anim.mv.settings = m.orig.clone();
            return false;
        }
        Btn::Exit => {
            dp.anim.mv.settings = m.s.clone();
            return false;
        }
        Btn::Draw | Btn::Fill | Btn::Trails => {
            if b == Btn::Trails && dp.n_frames() < 2 {
                return true;
            }
            dp.anim.mv.settings = m.s.clone();
            let kind = match b {
                Btn::Fill => Paint::Fill,
                Btn::Trails => Paint::Trails,
                _ => Paint::Draw,
            };
            dp.run_move(kind);
            return false;
        }
    }
    true
}

fn placeholder() -> MoveReq {
    MoveReq {
        x: 0,
        y: 0,
        s: MoveSettings::default(),
        orig: MoveSettings::default(),
        focus: None,
        typed: None,
        down: None,
        fade_drag: false,
    }
}

// ---------------------------------------------------------------------
// The move

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    Draw,
    Trails,
    Fill,
}

/// The perspective settings moves are seen through: Perspective's eye,
/// centered on the picture unless a center has been set in it.
fn base(dp: &Dp) -> Persp {
    let mut p = dp.persp;
    let (w, h) = (dp.canvas.w as f32, dp.canvas.h as f32);
    let (cx, cy) = p.center;
    if cx <= 0.0 || cy <= 0.0 || cx >= w || cy >= h {
        p.center = (w / 2.0, h / 2.0);
    }
    p
}

/// Where the move starts: the Start key frame, or where the brush was
/// stamped (or the last move ended), or the middle of the picture.
fn start_pose(dp: &Dp, s: &MoveSettings) -> Pose {
    let b = base(dp);
    s.start_key.or(dp.anim.mv.cur).unwrap_or_else(|| {
        let flat = Persp { rx: 0.0, ry: 0.0, rz: 0.0, z: 0.0, ..b };
        Pose::stamped(&flat, b.center)
    })
}

/// The stamps of the move and where it ends.
fn path(dp: &Dp, s: &MoveSettings) -> (Vec<Pose>, Pose) {
    movement::stamps(&s.spec, start_pose(dp, s), s.come_to)
}

/// The pose Adjust starts from for the selected key frame.
fn adjust_start(dp: &Dp, s: &MoveSettings) -> Pose {
    if s.key == 0 {
        start_pose(dp, s)
    } else {
        s.end_key.unwrap_or_else(|| path(dp, s).1)
    }
}

fn wrap(a: f32) -> f32 {
    (a + 180.0).rem_euclid(360.0) - 180.0
}

/// The distances and angles that take the move from Start to End.
fn fit_to_keys(dp: &Dp, s: &mut MoveSettings) {
    let Some(end) = s.end_key else { return };
    let start = start_pose(dp, s);
    s.spec.dist = [end.h[0] - start.h[0], start.h[1] - end.h[1], end.h[2] - start.h[2]];
    s.spec.dist_brush = false;
    let (a, b) = (movement::to_euler(&start.r), movement::to_euler(&end.r));
    s.spec.angle = [wrap(b.0 - a.0), wrap(b.1 - a.1), wrap(b.2 - a.2)];
    s.spec.angle_brush = false;
}

impl Dp {
    /// Anim ▸ Move…
    pub fn show_move(&mut self) {
        let mut s = self.anim.mv.settings.clone();
        if s.spec.count <= 1 {
            s.spec.count = self.n_frames();
        }
        let (x, y) = centered(self, W, H);
        self.requester = Some(Requester::Move(Box::new(MoveReq {
            x,
            y,
            orig: s.clone(),
            s,
            focus: None,
            typed: None,
            down: None,
            fade_drag: false,
        })));
    }

    /// A Move file's settings, into the open dialog (or kept for the next).
    pub fn load_move(&mut self, spec: MoveSpec) {
        match &mut self.requester {
            Some(Requester::Move(m)) => m.s.spec = spec,
            _ => self.anim.mv.settings.spec = spec,
        }
    }

    /// A stamp painted by hand: where the next move starts.
    pub fn note_stamp(&mut self, at: (i32, i32)) {
        if self.anim.mv.running {
            return;
        }
        let mut b = base(self);
        if !self.persp_on {
            b = Persp { rx: 0.0, ry: 0.0, rz: 0.0, z: 0.0, ..b };
        }
        let pose = Pose::stamped(&b, (at.0 as f32, at.1 as f32));
        self.anim.mv.stamp = Some(pose);
        self.anim.mv.cur = Some(pose);
    }

    /// Paints the brush once, turned and placed as `pose`.
    fn stamp_pose(&mut self, pose: &Pose, fill: bool) {
        let b = base(self);
        let Some((p, at)) = pose.persp(&b) else { return };
        let at = (at.0.round() as i32, at.1.round() as i32);
        let (old, old_on, old_pts) = (self.persp, self.persp_on, self.pnts);
        self.persp = p;
        self.persp_on = true;
        self.pnts[M] = at;
        if fill {
            self.persp_fill_screen();
        } else {
            let pts = self.pnts;
            self.paint_op(Op::Splat, &pts);
        }
        self.persp = old;
        self.persp_on = old_on;
        self.pnts = old_pts;
    }

    /// Draw, Trails or Fill: paints the move into the frames.
    pub fn run_move(&mut self, kind: Paint) {
        if !self.brush_defined() && kind == Paint::Fill {
            return;
        }
        let s = self.anim.mv.settings.clone();
        let (poses, end) = path(self, &s);
        let n = poses.len();
        let nf = self.n_frames();
        let cur = self.anim.cur;
        let in_place = s.record == Record::InPlace || nf < 2;
        let frame_of = |i: usize| {
            if in_place {
                cur
            } else if s.come_to {
                (cur + nf * n - (n - 1) + i) % nf
            } else {
                (cur + i) % nf
            }
        };
        let mut order: Vec<usize> = (0..n).collect();
        if s.record == Record::Backward {
            order.reverse();
        }
        let (tr_on, tr) = (self.translucent_on, self.translucency);
        self.anim.mv.running = true;
        let mut prev: Option<usize> = None;
        for &i in &order {
            let f = frame_of(i);
            if f != self.anim.cur {
                self.go_frame(f);
            } else {
                self.undo_save();
            }
            // Trails: each frame carries on from the one before.
            if kind == Paint::Trails
                && !in_place
                && let Some(pf) = prev
                && pf != f
            {
                let src = self.frame(pf).clone();
                self.canvas.pixels.copy_from_slice(&src.pixels);
            }
            // A stencil is remade for each frame.
            self.remake_stencil();
            let t = if n > 1 { i as f32 / (n - 1) as f32 } else { 0.0 };
            let fade = s.fade[0] as f32 + (s.fade[1] as f32 - s.fade[0] as f32) * t;
            if fade > 0.0 {
                // Fade's 0–255 as the translucency percent.
                self.translucent_on = true;
                self.translucency = (fade * 100.0 / 255.0).round() as u8;
            } else {
                self.translucent_on = tr_on;
                self.translucency = tr;
            }
            self.stamp_pose(&poses[i], kind == Paint::Fill);
            self.step_anim_brush();
            prev = Some(f);
        }
        self.translucent_on = tr_on;
        self.translucency = tr;
        self.anim.mv.running = false;
        let last = if in_place || s.come_to {
            cur
        } else if s.spec.cyclic {
            (cur + n) % nf
        } else {
            (cur + n - 1) % nf
        };
        self.go_frame(last);
        self.remake_stencil();
        self.anim.mv.cur = Some(end);
        self.anim.mv.settings.start_key = None;
    }

    // ---- Preview and Adjust ----

    pub fn move_tick(&mut self) {
        if self.anim.cam.show.is_some() {
            return self.cam_tick();
        }
        let fps = self.anim.fps.max(1);
        let back = if let Some(Show::Preview { poses, i, ticks, .. }) = &mut self.anim.mv.show {
            *ticks += 1;
            if *ticks * fps >= 60 {
                *ticks = 0;
                *i += 1;
            }
            // Holds the last position a moment, then back to the dialog.
            *i >= poses.len() + fps as usize / 2
        } else {
            false
        };
        if back {
            self.end_show(false);
        }
    }

    /// Move's or Camera Move's Preview or Adjust is up.
    pub fn move_showing(&self) -> bool {
        self.anim.mv.show.is_some() || self.anim.cam.show.is_some()
    }

    /// Back to the dialog from Preview or Adjust; `accept` keeps an
    /// adjusted pose.
    fn end_show(&mut self, accept: bool) {
        let Some(show) = self.anim.mv.show.take() else { return };
        let mut req = match show {
            Show::Preview { req, .. } => req,
            Show::Adjust { pose, req, .. } => {
                let mut req = req;
                if accept {
                    if req.s.key == 0 {
                        req.s.start_key = Some(pose);
                    } else {
                        req.s.end_key = Some(pose);
                    }
                    let mut s = req.s.clone();
                    fit_to_keys(self, &mut s);
                    req.s = s;
                }
                req
            }
        };
        req.down = None;
        self.requester = Some(Requester::Move(req));
    }

    /// The mouse while previewing or adjusting.
    pub fn move_mouse(&mut self, why: Why, x: i32, y: i32) {
        if self.anim.cam.show.is_some() {
            return self.cam_mouse(why, x, y);
        }
        let Some(pane) = self.pane_at(x, y).or(Some(self.cur_pane)) else { return };
        let p = self.to_canvas(pane, x, y);
        let ctrl = self.ctrl;
        let b = base(self);
        match &mut self.anim.mv.show {
            Some(Show::Preview { .. }) => {
                if why == Why::Down {
                    self.end_show(false);
                }
            }
            Some(Show::Adjust { pose, drag, .. }) => match why {
                Why::Down => *drag = Some((p, *pose)),
                Why::Moved | Why::Looped => {
                    if let Some((p0, pose0)) = *drag {
                        let (dx, dy) = ((p.0 - p0.0) as f32, (p.1 - p0.1) as f32);
                        let mut q = pose0;
                        if ctrl {
                            // Ctrl and drag: nearer (up) or farther (down),
                            // staying at the same place on the screen.
                            let z = (pose0.h[2] + dy * 4.0).max(-b.dist + 20.0);
                            let k = (b.dist + z) / (b.dist + pose0.h[2]);
                            q.h = [pose0.h[0] * k, pose0.h[1] * k, z];
                        } else {
                            let k = (b.dist + pose0.h[2]) / b.dist;
                            q.h[0] += dx * k;
                            q.h[1] += dy * k;
                        }
                        *pose = q;
                    }
                }
                Why::Up => *drag = None,
            },
            None => {}
        }
    }

    /// Keys while previewing or adjusting: Return accepts, Escape cancels,
    /// the keypad turns the brush as in Perspective.
    pub fn move_key(&mut self, k: Key) {
        if self.anim.cam.show.is_some() {
            return self.cam_key(k);
        }
        if matches!(self.anim.mv.show, Some(Show::Preview { .. })) {
            if matches!(k, Key::Esc | Key::Char(' ') | Key::Return | Key::Pad('\n')) {
                self.end_show(false);
            }
            return;
        }
        let step = if self.shift { self.persp_step } else { 5.0 };
        let b = base(self);
        let Some(Show::Adjust { pose, .. }) = &mut self.anim.mv.show else { return };
        let c = match k {
            Key::Return | Key::Pad('\n') => return self.end_show(true),
            Key::Esc => return self.end_show(false),
            Key::Pad(c) => c,
            Key::Char(c) => match "!@#$%^&*()".find(c) {
                Some(i) => b"1234567890"[i] as char,
                None => c,
            },
            _ => return,
        };
        let (mut rx, mut ry, mut rz) = movement::to_euler(&pose.r);
        match c {
            '7' => rx = wrap(rx - step),
            '8' => rx = wrap(rx + step),
            '4' => ry = wrap(ry - step),
            '5' => ry = wrap(ry + step),
            '1' => rz = wrap(rz - step),
            '2' => rz = wrap(rz + step),
            '9' => rx = 0.0,
            '6' => ry = 0.0,
            '3' => rz = 0.0,
            '0' => {
                // Back to the screen's own size.
                let k = b.dist / (b.dist + pose.h[2]);
                pose.h = [pose.h[0] * k, pose.h[1] * k, 0.0];
            }
            _ => return,
        }
        pose.r = movement::from_euler(rx, ry, rz);
    }

    /// The status bar's words while previewing or adjusting.
    pub fn move_hint(&self) -> Option<&'static str> {
        if self.anim.cam.show.is_some() {
            return self.cam_hint();
        }
        match &self.anim.mv.show {
            Some(Show::Preview { .. }) => Some("Preview: click or press Space to stop"),
            Some(Show::Adjust { req, .. }) => Some(if req.s.key == 0 {
                "Adjust Start: drag to move, Ctrl+drag for depth, keypad to turn; Return to set, Esc to cancel"
            } else {
                "Adjust End: drag to move, Ctrl+drag for depth, keypad to turn; Return to set, Esc to cancel"
            }),
            None => None,
        }
    }
}

/// The wire frame of the brush at a pose, drawn into the picture's
/// display copy.
fn wire(dp: &Dp, bm: &mut Bitmap, pose: &Pose) {
    let b = base(dp);
    let Some((p, at)) = pose.persp(&b) else { return };
    let at = (at.0.round() as i32, at.1.round() as i32);
    let brush = dp.cur_brush();
    let clip = bm.bounds();
    let n = dp.n_colors;
    let r = |p: (f32, f32)| (p.0.round() as i32, p.1.round() as i32);
    if let Some(c) = p.corners(brush, at) {
        for i in 0..4 {
            draw::xor_line(bm, &clip, n, r(c[i]), r(c[(i + 1) % 4]));
        }
    }
    if let Some(a) = p.axis_lines(brush, at) {
        draw::xor_line(bm, &clip, n, r(a[0]), r(a[1]));
        draw::xor_line(bm, &clip, n, r(a[2]), r(a[3]));
    }
    // The handle.
    for d in -3..=3 {
        draw::xor_pixel(bm, &clip, n, at.0 + d, at.1 + 4);
    }
}

/// Preview's and Adjust's wire frames over the picture.
pub fn overlay(dp: &Dp, bm: &mut Bitmap) {
    match &dp.anim.mv.show {
        Some(Show::Preview { poses, i, .. }) => {
            if let Some(p) = poses.get((*i).min(poses.len().saturating_sub(1))) {
                wire(dp, bm, p);
            }
        }
        Some(Show::Adjust { pose, req, .. }) => {
            // The other key frame, for reference, then this one.
            let other = if req.s.key == 0 { req.s.end_key } else { req.s.start_key };
            if let Some(o) = other {
                wire(dp, bm, &o);
            }
            wire(dp, bm, pose);
        }
        None => {}
    }
}
