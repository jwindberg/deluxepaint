//! Anim ▸ Camera Move (DeluxePaint V): frames made by a camera moving over
//! the spare page, which can be larger than the picture: scrolling
//! backgrounds and zooms. The camera is the view's center on the spare
//! page and a depth: positive Z zooms in (sees less of the page).

use dpaint_engine::movement;
use dpaint_engine::{Bitmap, Rect};

use crate::dp::{Dp, Key, Request, Why};
use crate::draw;
use crate::requesters::{Requester, button, centered, window};
use crate::screen::{BORDER, Screen, TEXT, WHITE};
use crate::text;

/// The eye's distance that Z is measured against.
const EYE: f32 = 1000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cam {
    /// The view's center on the spare page.
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Cam {
    /// Spare-page pixels per picture pixel.
    fn scale(&self) -> f32 {
        EYE / (EYE + self.z.max(-EYE * 0.95))
    }

    /// The part of the spare page the camera sees, for a w by h picture.
    fn view(&self, w: i32, h: i32) -> (f32, f32, f32, f32) {
        let s = self.scale();
        let (vw, vh) = (w as f32 * s, h as f32 * s);
        (self.x - vw / 2.0, self.y - vh / 2.0, vw, vh)
    }
}

#[derive(Clone, Debug)]
pub struct CamSettings {
    /// X, Y (up) and Z (in).
    pub dist: [f32; 3],
    pub count: usize,
    pub cyclic: bool,
    pub slow_in: usize,
    pub slow_out: usize,
    pub come_to: bool,
    /// The page repeats past its edges.
    pub wrap: bool,
    pub key: usize,
    pub start_key: Option<Cam>,
    pub end_key: Option<Cam>,
}

impl Default for CamSettings {
    fn default() -> Self {
        Self {
            dist: [0.0; 3],
            count: 20,
            cyclic: false,
            slow_in: 0,
            slow_out: 0,
            come_to: false,
            wrap: true,
            key: 0,
            start_key: None,
            end_key: None,
        }
    }
}

#[derive(Default)]
pub struct CamState {
    pub settings: CamSettings,
    /// Where the next camera move starts (the end of the last one).
    pub cur: Option<Cam>,
    pub show: Option<CamShow>,
}

pub enum CamShow {
    Preview {
        cams: Vec<Cam>,
        i: usize,
        ticks: u32,
        req: Box<CamReq>,
    },
    Adjust {
        cam: Cam,
        drag: Option<((i32, i32), Cam)>,
        req: Box<CamReq>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Make {
    New,
    Before,
    After,
}

// ---------------------------------------------------------------------
// The dialog

const N_FIELDS: usize = 6; // 0–2 distance, count, slow out, slow in
const W: i32 = 600;
const H: i32 = 352;
const COL: [i32; 3] = [130, 214, 298];
const FW: i32 = 74;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Btn {
    Cyclic,
    Wrap,
    GoFrom,
    ComeTo,
    Start,
    End,
    Adjust,
    Zero,
    Load,
    Save,
    Cancel,
    Exit,
    Preview,
    Make(Make),
}

pub struct CamReq {
    x: i32,
    y: i32,
    pub s: CamSettings,
    orig: CamSettings,
    focus: Option<usize>,
    typed: Option<String>,
    down: Option<Btn>,
}

fn field_rect(i: usize) -> Rect {
    let (x, y) = match i {
        0..=2 => (COL[i], 72),
        3 => (COL[0], 112),
        4 => (COL[0], 146),
        _ => (COL[2], 146),
    };
    Rect::new(x, y, FW, 26)
}

fn buttons() -> Vec<(Btn, &'static str, Rect)> {
    let r = Rect::new;
    let mut v = vec![
        (Btn::Cyclic, "Cyclic", r(388, 112, 110, 26)),
        (Btn::Wrap, "Wrap", r(388, 146, 110, 26)),
        (Btn::GoFrom, "Go from", r(COL[0], 186, 110, 26)),
        (Btn::ComeTo, "Come to", r(COL[0] + 116, 186, 110, 26)),
        (Btn::Start, "Start", r(COL[0], 220, 110, 26)),
        (Btn::End, "End", r(COL[0] + 116, 220, 110, 26)),
        (Btn::Adjust, "Adjust…", r(COL[0] + 232, 220, 110, 26)),
    ];
    let mut x = 20;
    for (b, l) in [(Btn::Zero, "Zero"), (Btn::Load, "Load…"), (Btn::Save, "Save…")] {
        v.push((b, l, r(x, 266, 96, 28)));
        x += 102;
    }
    let row = H - 44;
    v.push((Btn::Cancel, "Cancel", r(20, row, 86, 28)));
    v.push((Btn::Exit, "Exit", r(112, row, 86, 28)));
    let mut x = W - 20;
    for (b, l) in [
        (Btn::Make(Make::After), "After"),
        (Btn::Make(Make::Before), "Before"),
        (Btn::Make(Make::New), "New"),
        (Btn::Preview, "Preview"),
    ] {
        x -= 88;
        v.push((b, l, r(x, row, 88, 28)));
        x -= 6;
    }
    v
}

impl CamReq {
    fn value(&self, i: usize) -> i32 {
        match i {
            0..=2 => self.s.dist[i].round() as i32,
            3 => self.s.count as i32,
            4 => self.s.slow_out as i32,
            _ => self.s.slow_in as i32,
        }
    }

    fn set(&mut self, i: usize, v: i32) {
        let s = &mut self.s;
        match i {
            0..=2 => s.dist[i] = v.clamp(-32000, 32000) as f32,
            3 => s.count = v.clamp(1, 9999) as usize,
            4 => s.slow_out = v.clamp(0, 9999) as usize,
            _ => s.slow_in = v.clamp(0, 9999) as usize,
        }
    }

    fn commit(&mut self) {
        if let (Some(i), Some(t)) = (self.focus, self.typed.take())
            && let Ok(v) = t.parse::<i32>()
        {
            self.set(i, v);
        }
    }

    fn lit(&self, b: Btn) -> bool {
        let s = &self.s;
        match b {
            Btn::Cyclic => s.cyclic,
            Btn::Wrap => s.wrap,
            Btn::GoFrom => !s.come_to,
            Btn::ComeTo => s.come_to,
            Btn::Start => s.key == 0,
            Btn::End => s.key == 1,
            _ => false,
        }
    }
}

pub fn draw(s: &mut Screen, c: &CamReq) {
    let r = Rect::new(c.x, c.y, W, H);
    window(s, r, "Camera Move");
    let at = |b: Rect| Rect::new(r.x + b.x, r.y + b.y, b.w, b.h);
    let base = |y: i32| r.y + y + (26 + text::ASCENT) / 2 - 1;
    for (k, l) in ["X", "Y", "Z"].iter().enumerate() {
        s.text(l, r.x + COL[k] + (FW - text::width(l)) / 2, r.y + 54, TEXT);
    }
    for (y, l) in [
        (72, "Distance"),
        (112, "Count"),
        (146, "Slow out"),
        (186, "Direction"),
        (220, "Key frame"),
    ] {
        s.text(l, r.x + 20, base(y), TEXT);
    }
    s.text("Slow in", r.x + COL[1] + 6, base(146), TEXT);
    s.fill_rect(Rect::new(r.x + 16, r.y + 254, W - 32, 1), BORDER);
    for i in 0..N_FIELDS {
        let fr = at(field_rect(i));
        let focused = c.focus == Some(i);
        s.fill_rect(fr, WHITE);
        s.frame(fr, if focused { crate::screen::ACCENT } else { BORDER });
        let t = match (&c.typed, focused) {
            (Some(t), true) => format!("{t}|"),
            _ => c.value(i).to_string(),
        };
        let w = text::width(&t);
        s.text(&t, fr.right() - 8 - w, fr.y + (fr.h + text::ASCENT) / 2 - 1, TEXT);
    }
    for (b, l, br) in buttons() {
        button(s, l, at(br), c.lit(b) || c.down == Some(b), b == Btn::Make(Make::After));
    }
}

fn btn_at(r: Rect, x: i32, y: i32) -> Option<Btn> {
    buttons()
        .into_iter()
        .find(|(_, _, b)| Rect::new(r.x + b.x, r.y + b.y, b.w, b.h).contains(x, y))
        .map(|(b, _, _)| b)
}

pub fn mouse(dp: &mut Dp, c: &mut CamReq, why: Why, x: i32, y: i32) -> bool {
    let r = Rect::new(c.x, c.y, W, H);
    let (lx, ly) = (x - r.x, y - r.y);
    match why {
        Why::Down => {
            c.commit();
            c.focus = (0..N_FIELDS).find(|&i| field_rect(i).contains(lx, ly));
            if c.focus.is_some() {
                c.typed = Some(String::new());
                return true;
            }
            c.down = btn_at(r, x, y);
        }
        Why::Up => {
            if let Some(d) = c.down.take()
                && Some(d) == btn_at(r, x, y)
            {
                return press(dp, c, d);
            }
        }
        _ => {}
    }
    true
}

pub fn key(dp: &mut Dp, c: &mut CamReq, k: &Key) -> bool {
    match k {
        Key::Esc if c.focus.is_some() => {
            c.focus = None;
            c.typed = None;
        }
        Key::Esc => return press(dp, c, Btn::Cancel),
        Key::Return => {
            c.commit();
            c.focus = None;
            return press(dp, c, Btn::Make(Make::After));
        }
        Key::Tab => {
            c.commit();
            let next = c.focus.map_or(0, |i| (i + if dp.shift { N_FIELDS - 1 } else { 1 }) % N_FIELDS);
            c.focus = Some(next);
            c.typed = Some(String::new());
        }
        Key::Backspace => {
            if let Some(t) = &mut c.typed {
                t.pop();
            }
        }
        Key::Char(ch) if c.focus.is_some() && (ch.is_ascii_digit() || *ch == '-') => {
            let t = c.typed.get_or_insert_with(String::new);
            if *ch == '-' {
                if t.starts_with('-') {
                    t.remove(0);
                } else {
                    t.insert(0, '-');
                }
            } else if t.len() < 6 {
                t.push(*ch);
            }
        }
        _ => {}
    }
    true
}

fn press(dp: &mut Dp, c: &mut CamReq, b: Btn) -> bool {
    c.commit();
    c.focus = None;
    let s = &mut c.s;
    match b {
        Btn::Cyclic => s.cyclic = !s.cyclic,
        Btn::Wrap => s.wrap = !s.wrap,
        Btn::GoFrom => s.come_to = false,
        Btn::ComeTo => s.come_to = true,
        Btn::Start => s.key = 0,
        Btn::End => s.key = 1,
        Btn::Zero => {
            s.dist = [0.0; 3];
            s.start_key = None;
            s.end_key = None;
        }
        Btn::Load => dp.requests.push(Request::LoadCamera),
        Btn::Save => {
            dp.anim.cam.settings = c.s.clone();
            dp.requests.push(Request::SaveCamera);
        }
        Btn::Cancel => {
            dp.anim.cam.settings = c.orig.clone();
            return false;
        }
        Btn::Exit => {
            dp.anim.cam.settings = c.s.clone();
            return false;
        }
        Btn::Adjust | Btn::Preview => {
            if dp.spare.is_none() {
                dp.message(" Camera Move films the spare page:", "put a picture on it first.");
                return false;
            }
            let req = Box::new(std::mem::replace(c, placeholder()));
            dp.anim.cam.show = Some(if b == Btn::Adjust {
                let cam = adjust_start(dp, &req.s);
                CamShow::Adjust { cam, drag: None, req }
            } else {
                let cams = path(dp, &req.s).0;
                CamShow::Preview { cams, i: 0, ticks: 0, req }
            });
            return false;
        }
        Btn::Make(m) => {
            dp.anim.cam.settings = c.s.clone();
            if dp.spare.is_none() {
                dp.message(" Camera Move films the spare page:", "put a picture on it first.");
                return false;
            }
            if m == Make::New {
                dp.guarded(crate::confirm::After::CameraNew);
            } else {
                dp.camera_make(m);
            }
            return false;
        }
    }
    true
}

fn placeholder() -> CamReq {
    CamReq {
        x: 0,
        y: 0,
        s: CamSettings::default(),
        orig: CamSettings::default(),
        focus: None,
        typed: None,
        down: None,
    }
}

// ---------------------------------------------------------------------
// The camera's path and the frames it makes

fn spare_size(dp: &Dp) -> (i32, i32) {
    dp.spare.as_ref().map_or((dp.canvas.w, dp.canvas.h), |s| (s.w, s.h))
}

/// Where the camera starts: the Start key frame, or where the last move
/// ended, or looking at the middle of the spare page at its own size.
fn start_cam(dp: &Dp, s: &CamSettings) -> Cam {
    let (w, h) = spare_size(dp);
    s.start_key.or(dp.anim.cam.cur).unwrap_or(Cam {
        x: w as f32 / 2.0,
        y: h as f32 / 2.0,
        z: 0.0,
    })
}

/// The camera for each new frame, and where it ends.
fn path(dp: &Dp, s: &CamSettings) -> (Vec<Cam>, Cam) {
    let n = s.count.max(1);
    let steps = if s.cyclic { n } else { n - 1 };
    let t = movement::timing(steps, s.slow_out, s.slow_in);
    let d = [s.dist[0], -s.dist[1], s.dist[2]];
    let start = start_cam(dp, s);
    // Coming to: the move ends where the camera is now.
    let from = if s.come_to {
        Cam { x: start.x - d[0], y: start.y - d[1], z: start.z - d[2] }
    } else {
        start
    };
    let at = |t: f32| Cam { x: from.x + d[0] * t, y: from.y + d[1] * t, z: from.z + d[2] * t };
    let all: Vec<Cam> = t.iter().map(|&t| at(t)).collect();
    let end = at(1.0);
    let cams = if s.come_to {
        all[all.len() - n..].to_vec()
    } else if n == 1 && !s.cyclic {
        vec![end]
    } else {
        all[..n].to_vec()
    };
    (cams, end)
}

fn adjust_start(dp: &Dp, s: &CamSettings) -> Cam {
    if s.key == 0 {
        start_cam(dp, s)
    } else {
        s.end_key.unwrap_or_else(|| path(dp, s).1)
    }
}

/// One frame: what the camera sees of the page.
fn film(page: &Bitmap, cam: &Cam, w: i32, h: i32, wrap: bool, bg: dpaint_engine::Pixel) -> Bitmap {
    let (x0, y0, _, _) = cam.view(w, h);
    let s = cam.scale();
    let mut out = Bitmap::new(w, h, bg);
    for y in 0..h {
        let sy = (y0 + (y as f32 + 0.5) * s).floor() as i32;
        let sy = if wrap { sy.rem_euclid(page.h) } else { sy };
        if sy < 0 || sy >= page.h {
            continue;
        }
        let row = &page.pixels[(sy * page.w) as usize..((sy + 1) * page.w) as usize];
        let o = &mut out.pixels[(y * w) as usize..((y + 1) * w) as usize];
        for (x, px) in o.iter_mut().enumerate() {
            let sx = (x0 + (x as f32 + 0.5) * s).floor() as i32;
            let sx = if wrap { sx.rem_euclid(page.w) } else { sx };
            if (0..page.w).contains(&sx) {
                *px = row[sx as usize];
            }
        }
    }
    out
}

/// Where the spare page sits, shrunk to fit, in the picture's place
/// while adjusting: its scale and offset.
fn fit(dp: &Dp) -> (f32, f32, f32) {
    let (sw, sh) = spare_size(dp);
    let (w, h) = (dp.canvas.w as f32, dp.canvas.h as f32);
    let k = (w / sw as f32).min(h / sh as f32);
    (k, (w - sw as f32 * k) / 2.0, (h - sh as f32 * k) / 2.0)
}

impl Dp {
    /// Anim ▸ Camera Move…
    pub fn show_camera(&mut self) {
        let s = self.anim.cam.settings.clone();
        let (x, y) = centered(self, W, H);
        self.requester = Some(Requester::Camera(Box::new(CamReq {
            x,
            y,
            orig: s.clone(),
            s,
            focus: None,
            typed: None,
            down: None,
        })));
    }

    /// New, Before or After: the camera's frames into the animation.
    pub fn camera_make(&mut self, m: Make) {
        let Some(page) = self.spare.clone() else { return };
        let s = self.anim.cam.settings.clone();
        let (cams, end) = path(self, &s);
        let (w, h, bg) = (self.canvas.w, self.canvas.h, self.ps.bg);
        let frames: Vec<Bitmap> = cams.iter().map(|c| film(&page, c, w, h, s.wrap, bg)).collect();
        match m {
            Make::New => self.set_frames(frames),
            Make::Before => {
                let at = self.anim.cur;
                self.insert_frames(at, frames);
            }
            Make::After => {
                let at = self.anim.cur + 1;
                self.insert_frames(at, frames);
            }
        }
        self.anim.cam.cur = Some(end);
        self.anim.cam.settings.start_key = None;
    }

    pub fn cam_tick(&mut self) {
        let fps = self.anim.fps.max(1);
        let back = if let Some(CamShow::Preview { cams, i, ticks, .. }) = &mut self.anim.cam.show {
            *ticks += 1;
            if *ticks * fps >= 60 {
                *ticks = 0;
                *i += 1;
            }
            *i >= cams.len() + fps as usize / 2
        } else {
            false
        };
        if back {
            self.cam_end_show(false);
        }
    }

    fn cam_end_show(&mut self, accept: bool) {
        let Some(show) = self.anim.cam.show.take() else { return };
        let mut req = match show {
            CamShow::Preview { req, .. } => req,
            CamShow::Adjust { cam, req, .. } => {
                let mut req = req;
                if accept {
                    if req.s.key == 0 {
                        req.s.start_key = Some(cam);
                    } else {
                        req.s.end_key = Some(cam);
                    }
                    // Start and End give the distances.
                    if let Some(e) = req.s.end_key {
                        let st = start_cam(self, &req.s);
                        req.s.dist = [e.x - st.x, st.y - e.y, e.z - st.z];
                    }
                }
                req
            }
        };
        req.down = None;
        self.requester = Some(Requester::Camera(req));
    }

    /// The pointer on the spare page while adjusting.
    fn cam_point(&self, x: i32, y: i32) -> (f32, f32) {
        let pane = self.pane_at(x, y).unwrap_or(self.cur_pane);
        let p = self.to_canvas(pane, x, y);
        let (k, ox, oy) = fit(self);
        ((p.0 as f32 - ox) / k, (p.1 as f32 - oy) / k)
    }

    pub fn cam_mouse(&mut self, why: Why, x: i32, y: i32) {
        let p = self.cam_point(x, y);
        let ctrl = self.ctrl;
        match &mut self.anim.cam.show {
            Some(CamShow::Preview { .. }) => {
                if why == Why::Down {
                    self.cam_end_show(false);
                }
            }
            Some(CamShow::Adjust { cam, drag, .. }) => match why {
                Why::Down => *drag = Some(((p.0 as i32, p.1 as i32), *cam)),
                Why::Moved | Why::Looped => {
                    if let Some((p0, c0)) = *drag {
                        let (dx, dy) = (p.0 - p0.0 as f32, p.1 - p0.1 as f32);
                        let mut c = c0;
                        if ctrl {
                            // Ctrl and drag: down zooms in, up out.
                            c.z = (c0.z + dy * 4.0).max(-EYE * 0.9);
                        } else {
                            c.x += dx;
                            c.y += dy;
                        }
                        *cam = c;
                    }
                }
                Why::Up => *drag = None,
            },
            None => {}
        }
    }

    pub fn cam_key(&mut self, k: Key) {
        if matches!(self.anim.cam.show, Some(CamShow::Preview { .. })) {
            if matches!(k, Key::Esc | Key::Char(' ') | Key::Return | Key::Pad('\n')) {
                self.cam_end_show(false);
            }
            return;
        }
        let p = self.cam_point(self.pointer.0, self.pointer.1);
        let Some(CamShow::Adjust { cam, .. }) = &mut self.anim.cam.show else { return };
        match k {
            Key::Return | Key::Pad('\n') => self.cam_end_show(true),
            Key::Esc => self.cam_end_show(false),
            // The camera centered on the pointer.
            Key::Char('.') | Key::Pad('.') => (cam.x, cam.y) = p,
            // The picture's own size.
            Key::Char('0') | Key::Pad('0') => cam.z = 0.0,
            _ => {}
        }
    }

    pub fn cam_hint(&self) -> Option<&'static str> {
        match &self.anim.cam.show {
            Some(CamShow::Preview { .. }) => Some("Preview: click or press Space to stop"),
            Some(CamShow::Adjust { req, .. }) => Some(if req.s.key == 0 {
                "Camera Start: drag to move, Ctrl+drag to zoom, . to center on the pointer, 0 for full size; Return to set, Esc to cancel"
            } else {
                "Camera End: drag to move, Ctrl+drag to zoom, . to center on the pointer, 0 for full size; Return to set, Esc to cancel"
            }),
            None => None,
        }
    }

    /// While adjusting or previewing: the spare page, shrunk to fit,
    /// with the camera's view on it, in the picture's place.
    pub fn cam_display(&self) -> Option<Bitmap> {
        let show = self.anim.cam.show.as_ref()?;
        let page = self.spare.as_ref()?;
        let (w, h) = (self.canvas.w, self.canvas.h);
        let (k, ox, oy) = fit(self);
        let mut bm = Bitmap::new(w, h, self.ps.bg);
        for y in 0..h {
            let sy = ((y as f32 + 0.5 - oy) / k).floor() as i32;
            if sy < 0 || sy >= page.h {
                continue;
            }
            for x in 0..w {
                let sx = ((x as f32 + 0.5 - ox) / k).floor() as i32;
                if (0..page.w).contains(&sx) {
                    bm.pixels[(y * w + x) as usize] = page.pixels[(sy * page.w + sx) as usize];
                }
            }
        }
        let frame_of = |c: &Cam, bm: &mut Bitmap| {
            let (x0, y0, vw, vh) = c.view(w, h);
            let r = |x: f32, y: f32| ((x * k + ox).round() as i32, (y * k + oy).round() as i32);
            let cs = [r(x0, y0), r(x0 + vw, y0), r(x0 + vw, y0 + vh), r(x0, y0 + vh)];
            let clip = bm.bounds();
            for i in 0..4 {
                draw::xor_line(bm, &clip, self.xor_n(), cs[i], cs[(i + 1) % 4]);
            }
            let (cx, cy) = r(c.x, c.y);
            draw::xor_line(bm, &clip, self.xor_n(), (cx - 5, cy), (cx + 5, cy));
            draw::xor_line(bm, &clip, self.xor_n(), (cx, cy - 5), (cx, cy - 1));
            draw::xor_line(bm, &clip, self.xor_n(), (cx, cy + 1), (cx, cy + 5));
        };
        match show {
            CamShow::Preview { cams, i, .. } => {
                if let Some(c) = cams.get((*i).min(cams.len().saturating_sub(1))) {
                    frame_of(c, &mut bm);
                }
            }
            CamShow::Adjust { cam, req, .. } => {
                let other = if req.s.key == 0 { req.s.end_key } else { req.s.start_key };
                if let Some(o) = other {
                    frame_of(&o, &mut bm);
                }
                frame_of(cam, &mut bm);
            }
        }
        Some(bm)
    }

    /// A camera file's settings, into the open dialog.
    pub fn load_camera(&mut self, s: CamSettings) {
        match &mut self.requester {
            Some(Requester::Camera(c)) => c.s = s,
            _ => self.anim.cam.settings = s,
        }
    }
}

/// Camera Move files. DeluxePaint V's own layout isn't known (its disks
/// have no example), so these are this program's: FORM PRSP with a CAMR
/// chunk of 16-bit numbers: X, Y, Z distance, count, slow in, slow out,
/// and flags (1 cyclic, 2 come to, 4 wrap).
pub fn write_camera(s: &CamSettings) -> Vec<u8> {
    let r = |v: f32| v.round().clamp(-32768.0, 32767.0) as i16;
    let flags = s.cyclic as i16 | (s.come_to as i16) << 1 | (s.wrap as i16) << 2;
    let words = [
        r(s.dist[0]),
        r(s.dist[1]),
        r(s.dist[2]),
        s.count.min(32767) as i16,
        s.slow_in.min(32767) as i16,
        s.slow_out.min(32767) as i16,
        flags,
    ];
    let mut out = Vec::new();
    out.extend_from_slice(b"FORM");
    out.extend_from_slice(&(4u32 + 8 + 14).to_be_bytes());
    out.extend_from_slice(b"PRSPCAMR");
    out.extend_from_slice(&14u32.to_be_bytes());
    for w in words {
        out.extend_from_slice(&w.to_be_bytes());
    }
    out
}

pub fn read_camera(data: &[u8]) -> Option<CamSettings> {
    if data.len() < 34 || &data[0..4] != b"FORM" || &data[8..16] != b"PRSPCAMR" {
        return None;
    }
    let b = &data[20..34];
    let w = |i: usize| i16::from_be_bytes([b[i * 2], b[i * 2 + 1]]);
    let f = w(6);
    Some(CamSettings {
        dist: [w(0) as f32, w(1) as f32, w(2) as f32],
        count: w(3).max(1) as usize,
        slow_in: w(4).max(0) as usize,
        slow_out: w(5).max(0) as usize,
        cyclic: f & 1 != 0,
        come_to: f & 2 != 0,
        wrap: f & 4 != 0,
        ..CamSettings::default()
    })
}
