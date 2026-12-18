//! "Are you sure?" dialogs: before unsaved changes are lost (quitting,
//! New, Open) and before the picture is cleared or its colors cut.

use std::hash::{Hash, Hasher};

use dpaint_engine::Rect;

use crate::dp::{Dp, Key, Request, Why};
use crate::requesters::{Requester, button, centered, window};
use crate::screen::{Screen, TEXT};
use crate::text;

/// What the dialog stands in front of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    Quit,
    New(usize),
    /// File ▸ New…'s picture.
    NewPicture,
    OpenPicture,
    OpenAnim,
    /// File ▸ Open Recent's file.
    OpenRecent(usize),
    Clear,
    Depth(u32),
    /// Picture ▸ Mode ▸ Indexed.
    Indexed,
    /// Camera Move ▸ New: its frames replace the animation.
    CameraNew,
    /// A save to a format that loses something (`files::PendingSave`).
    LossySave,
    /// A colour font was chosen: take its colours (`fontreq.rs`).
    FontColors,
    /// A pattern was loaded: take its colours (`files::load_pattern`).
    PatternColors,
    /// Frame Palette Info ▸ Free.
    FreeFramePalette,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Cancel,
    /// Save first; go on if the save worked.
    Save,
    /// Go on: without saving, or because the user is sure.
    Go,
}

pub struct ConfirmReq {
    pub after: After,
    pub title: String,
    pub lines: Vec<String>,
    /// Buttons left to right. The last is the default (Return); Escape is
    /// Cancel.
    pub buttons: Vec<(&'static str, Choice)>,
    /// A button held down.
    pub down: Option<usize>,
}

const W: i32 = 440;
const BTN_H: i32 = 28;

fn rect(dp: &Dp, c: &ConfirmReq) -> Rect {
    let w = c
        .lines
        .iter()
        .map(|l| text::width(l) + 48)
        .max()
        .unwrap_or(0)
        .max(W);
    let h = 30 + 24 + c.lines.len() as i32 * 20 + 20 + BTN_H + 16;
    let (x, y) = centered(dp, w, h);
    Rect::new(x, y, w, h)
}

fn button_rects(r: Rect, c: &ConfirmReq) -> Vec<Rect> {
    let y = r.bottom() - 16 - BTN_H;
    let widths: Vec<i32> = c.buttons.iter().map(|(l, _)| (text::width(l) + 32).max(92)).collect();
    let mut out = vec![Rect::new(0, 0, 0, 0); widths.len()];
    // "Don't Save" sits apart on the left, the rest on the right.
    let mut x = r.right() - 16;
    for i in (0..widths.len()).rev() {
        if i == 0 && c.buttons[0].1 == Choice::Go && c.buttons.len() == 3 {
            out[0] = Rect::new(r.x + 16, y, widths[0], BTN_H);
            break;
        }
        x -= widths[i];
        out[i] = Rect::new(x, y, widths[i], BTN_H);
        x -= 10;
    }
    out
}

pub fn draw(s: &mut Screen, dp: &Dp, c: &ConfirmReq) {
    let r = rect(dp, c);
    window(s, r, &c.title);
    let mut y = r.y + 30 + 24 + text::ASCENT / 2;
    for l in &c.lines {
        s.text(l, r.x + 24, y, TEXT);
        y += 20;
    }
    let n = c.buttons.len();
    for (i, (b, (label, _))) in button_rects(r, c).into_iter().zip(&c.buttons).enumerate() {
        button(s, label, b, c.down == Some(i), i == n - 1);
    }
}

pub fn mouse(dp: &mut Dp, c: &mut ConfirmReq, why: Why, x: i32, y: i32) -> Option<Choice> {
    let r = rect(dp, c);
    let at = button_rects(r, c).iter().position(|b| b.contains(x, y));
    match why {
        Why::Down => c.down = at,
        Why::Up => {
            if let Some(d) = c.down.take()
                && Some(d) == at
            {
                return Some(c.buttons[d].1);
            }
        }
        _ => {}
    }
    None
}

pub fn key(c: &ConfirmReq, k: &Key) -> Option<Choice> {
    match k {
        Key::Esc => Some(Choice::Cancel),
        Key::Return => c.buttons.last().map(|b| b.1),
        _ => None,
    }
}

impl Dp {
    /// A fingerprint of everything a save keeps: the frames, the palette
    /// and the size. The document is modified when it differs from the
    /// one taken at the last save, open or New, so undoing back to the
    /// saved picture counts as unmodified.
    pub fn doc_hash(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.canvas.w, self.canvas.h, self.n_colors).hash(&mut h);
        self.colors[..self.n_colors].hash(&mut h);
        for i in 0..self.n_frames() {
            self.frame(i).pixels.hash(&mut h);
        }
        h.finish()
    }

    pub fn mark_saved(&mut self) {
        self.saved_hash = self.doc_hash();
    }

    pub fn modified(&self) -> bool {
        self.doc_hash() != self.saved_hash
    }

    /// The open file's name: the animation's when there are frames.
    pub fn doc_name(&self) -> String {
        let p = if self.n_frames() > 1 { self.anim.path.as_ref() } else { self.pic_path.as_ref() };
        p.and_then(|p| p.file_name())
            .map_or_else(|| "Untitled".into(), |n| n.to_string_lossy().into_owned())
    }

    /// Does `after`, first asking when it would lose something.
    pub fn guarded(&mut self, after: After) {
        let req = match after {
            After::Quit | After::New(_) | After::NewPicture | After::OpenPicture | After::OpenAnim | After::OpenRecent(_) => {
                if !self.modified() {
                    return self.proceed(after);
                }
                let what = if self.n_frames() > 1 { "animation" } else { "picture" };
                let verb = match after {
                    After::Quit => "quitting",
                    _ => "closing it",
                };
                ConfirmReq {
                    after,
                    title: "Unsaved Changes".into(),
                    lines: vec![
                        format!("Save the changes to “{}” before {verb}?", self.doc_name()),
                        format!("If you don't save, the changes to the {what} are lost."),
                    ],
                    buttons: vec![
                        ("Don't Save", Choice::Go),
                        ("Cancel", Choice::Cancel),
                        ("Save…", Choice::Save),
                    ],
                    down: None,
                }
            }
            After::LossySave | After::FontColors | After::PatternColors | After::FreeFramePalette => return,
            After::CameraNew => {
                if !self.modified() {
                    return self.proceed(after);
                }
                let n = self.n_frames();
                ConfirmReq {
                    after,
                    title: "Replace Animation".into(),
                    lines: vec![
                        format!(
                            "Are you sure you want to replace the {}?",
                            if n > 1 { format!("{n} frames") } else { "picture".into() }
                        ),
                        "The camera move's frames take their place,".into(),
                        "and Undo can't bring them back.".into(),
                    ],
                    buttons: vec![("Cancel", Choice::Cancel), ("Replace", Choice::Go)],
                    down: None,
                }
            }
            After::Clear => {
                let bg = self.ps.bg;
                if self.canvas.pixels.iter().all(|&p| p == bg) {
                    return;
                }
                let frame = if self.n_frames() > 1 {
                    format!(" (frame {})", self.anim.cur + 1)
                } else {
                    String::new()
                };
                ConfirmReq {
                    after,
                    title: "Clear Picture".into(),
                    lines: vec![
                        format!("Are you sure you want to clear the picture{frame}?"),
                        "Undo brings it back.".into(),
                    ],
                    buttons: vec![("Cancel", Choice::Cancel), ("Clear", Choice::Go)],
                    down: None,
                }
            }
            After::Indexed => {
                let n = self.n_colors;
                let used = self.rgb_colors(n).len();
                if used <= n {
                    return self.proceed(after);
                }
                ConfirmReq {
                    after,
                    title: "Indexed Colors".into(),
                    lines: vec![
                        format!("The picture has more than {n} colors."),
                        format!("They become the best {n}, and Undo can't"),
                        "bring them back.".into(),
                    ],
                    buttons: vec![("Cancel", Choice::Cancel), ("Change", Choice::Go)],
                    down: None,
                }
            }
            After::Depth(d) => {
                let n = 1usize << d;
                let lost = (0..self.n_frames())
                    .any(|i| self.frame(i).pixels.iter().any(|&p| p as usize >= n));
                if d >= self.fmt.depth || !lost || self.rgb {
                    return self.proceed(after);
                }
                ConfirmReq {
                    after,
                    title: "Fewer Colors".into(),
                    lines: vec![
                        format!("Are you sure you want to go down to {n} colors?"),
                        format!("Pixels in colors {n} and up change color,"),
                        "and Undo can't bring them back.".into(),
                    ],
                    buttons: vec![("Cancel", Choice::Cancel), ("Change", Choice::Go)],
                    down: None,
                }
            }
        };
        self.requester = Some(Requester::Confirm(req));
    }

    /// Does `after`, without asking.
    pub fn proceed(&mut self, after: After) {
        match after {
            After::Quit => self.requests.push(Request::Quit),
            After::New(i) => self.new_sized(i),
            After::NewPicture => self.new_from_settings(),
            After::OpenPicture => self.requests.push(Request::LoadPicture),
            After::OpenAnim => self.requests.push(Request::LoadAnim),
            After::Clear => self.clear_to_bg(),
            After::Depth(d) => self.set_depth(d),
            After::Indexed => self.make_indexed(),
            After::CameraNew => self.camera_make(crate::camera::Make::New),
            After::OpenRecent(i) => self.open_recent(i),
            After::LossySave => {}
            After::FontColors => self.use_font_colors(),
            After::FreeFramePalette => self.free_frame_palette(),
            After::PatternColors => {
                for (i, c) in self.pattern_colors.take().unwrap_or_default().into_iter().enumerate() {
                    self.set_color(i, c);
                }
            }
        }
    }

    /// A button of the dialog was chosen.
    pub fn confirmed(&mut self, after: After, c: Choice) {
        match c {
            Choice::Cancel if after == After::LossySave => self.pending_save = None,
            Choice::Cancel => {}
            Choice::Go if after == After::LossySave => self.requests.push(Request::SavePending),
            Choice::Save if after == After::LossySave => self.requests.push(Request::SavePendingAsIff),
            Choice::Go => self.proceed(after),
            Choice::Save => self.requests.push(Request::SaveThen(after)),
        }
    }
}
