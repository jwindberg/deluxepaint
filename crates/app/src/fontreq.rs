//! The Choose Font dialog (DeluxePaint V's Choose Font requester, which
//! was the Amiga's ASL font requester): the fonts found (`fonts.rs`) in a
//! list with a search field, the family's styles and sizes, Bold, Italic,
//! Underline and Smooth Edges, and a preview. Font ▸ Choose Font…, or the
//! right button on the Text tool.

use dpaint_engine::Rect;

use crate::confirm::{After, Choice, ConfirmReq};
use crate::dp::{Dp, Key, Request, Why};
use crate::fonts::{Family, FontChoice, Ink, Kind, PaintFont};
use crate::requesters::{Requester, button, centered, window};
use crate::screen::{ACCENT, ACCENT_TEXT, BORDER, DISABLED, Screen, TEXT, WHITE};
use crate::text;

const W: i32 = 680;
const H: i32 = 516;
const ROW: i32 = 22;

const SEARCH: Rect = Rect { x: 16, y: 40, w: 290, h: 26 };
const FAMILIES: Rect = Rect { x: 16, y: 74, w: 290, h: 12 * ROW };
const STYLES: Rect = Rect { x: 322, y: 74, w: 170, h: 12 * ROW };
const SIZE_FIELD: Rect = Rect { x: 508, y: 74, w: 92, h: 26 };
const SIZE_MINUS: Rect = Rect { x: 604, y: 74, w: 28, h: 26 };
const SIZE_PLUS: Rect = Rect { x: 636, y: 74, w: 28, h: 26 };
const SIZES: Rect = Rect { x: 508, y: 108, w: 156, h: 10 * ROW + 10 };
const CHECKS_Y: i32 = 354;
const PREVIEW: Rect = Rect { x: 16, y: 384, w: 648, h: 80 };
const FOLDER: Rect = Rect { x: 16, y: 476, w: 150, h: 28 };
const CANCEL: Rect = Rect { x: 480, y: 476, w: 88, h: 28 };
const OK: Rect = Rect { x: 576, y: 476, w: 88, h: 28 };

const CHECKS: [&str; 4] = ["Bold", "Italic", "Underline", "Smooth edges"];
const SAMPLE: &str = "AaBbCc 0123 The quick brown fox";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Btn {
    Minus,
    Plus,
    Folder,
    Cancel,
    Ok,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    Search,
    Size,
}

pub struct FontReq {
    x: i32,
    y: i32,
    /// The fonts, once found; and those the search shows (indexes).
    families: Option<Vec<Family>>,
    shown: Vec<usize>,
    search: String,
    focus: Focus,
    size_typed: Option<String>,
    /// The chosen family (an index into `families`), style and size.
    fam: Option<usize>,
    style: String,
    size: i32,
    checks: [bool; 4],
    /// The first row each list shows: families, styles, sizes.
    scroll: [i32; 3],
    /// A scroll bar's thumb being dragged: its list, and where in the
    /// thumb it was taken.
    drag: Option<(usize, i32)>,
    down: Option<Btn>,
    /// The font as chosen now, for the preview, or why it won't open.
    preview: Option<Result<PaintFont, String>>,
    /// What the dialog opened with, chosen again once the fonts are found.
    start: FontChoice,
}

fn rect(f: &FontReq) -> Rect {
    Rect::new(f.x, f.y, W, H)
}

fn at(f: &FontReq, r: Rect) -> Rect {
    Rect::new(f.x + r.x, f.y + r.y, r.w, r.h)
}

fn check_rect(i: usize) -> Rect {
    let xs = [16, 100, 186, 300];
    Rect::new(xs[i], CHECKS_Y - 2, 16 + 8 + text::width(CHECKS[i]), 20)
}

fn lists() -> [Rect; 3] {
    [FAMILIES, STYLES, SIZES]
}

impl FontReq {
    fn family(&self) -> Option<&Family> {
        self.families.as_ref()?.get(self.fam?)
    }

    fn styles(&self) -> Vec<String> {
        self.family().map(Family::styles).unwrap_or_default()
    }

    fn sizes(&self) -> Vec<i32> {
        self.family().map(Family::sizes).unwrap_or_default()
    }

    fn rows(&self, list: usize) -> usize {
        match list {
            0 => self.shown.len(),
            1 => self.styles().len(),
            _ => self.sizes().len(),
        }
    }

    fn visible(list: usize) -> i32 {
        lists()[list].h / ROW
    }

    fn clamp_scroll(&mut self) {
        for l in 0..3 {
            let max = (self.rows(l) as i32 - Self::visible(l)).max(0);
            self.scroll[l] = self.scroll[l].clamp(0, max);
        }
    }

    /// Scrolls a list to show its row `i`.
    fn reveal(&mut self, list: usize, i: i32) {
        let v = Self::visible(list);
        if i < self.scroll[list] {
            self.scroll[list] = i;
        } else if i >= self.scroll[list] + v {
            self.scroll[list] = i - v + 1;
        }
        self.clamp_scroll();
    }

    fn refilter(&mut self) {
        let Some(fams) = &self.families else { return };
        let q = self.search.to_lowercase();
        self.shown = (0..fams.len()).filter(|&i| fams[i].name.to_lowercase().contains(&q)).collect();
        self.scroll[0] = 0;
        if let Some(i) = self.fam.and_then(|f| self.shown.iter().position(|&s| s == f)) {
            self.reveal(0, i as i32);
        }
        self.clamp_scroll();
    }

    /// Takes the fonts once found, choosing the font the dialog opened
    /// with.
    fn take_families(&mut self, fams: Vec<Family>) {
        let c = &self.start;
        self.fam = fams.iter().position(|f| f.kind == c.kind && f.name == c.family).or(Some(0));
        self.families = Some(fams);
        self.refilter();
        self.pick_family(self.fam.unwrap_or(0), Some(self.start.style.clone()), Some(self.start.size));
    }

    /// Chooses a family, keeping the style and size where it has them.
    fn pick_family(&mut self, i: usize, style: Option<String>, size: Option<i32>) {
        self.fam = Some(i);
        let styles = self.styles();
        let want = style.unwrap_or_else(|| self.style.clone());
        self.style = if styles.contains(&want) { want } else { styles.first().cloned().unwrap_or_default() };
        let sizes = self.sizes();
        let want = size.unwrap_or(self.size);
        self.size = if self.family().is_some_and(|f| f.kind == Kind::Amiga) {
            // The nearest size the font has.
            sizes.iter().copied().min_by_key(|s| (s - want).abs()).unwrap_or(want)
        } else {
            want
        };
        self.scroll[1] = 0;
        let si = styles.iter().position(|s| *s == self.style).unwrap_or(0) as i32;
        self.reveal(1, si);
        if let Some(z) = sizes.iter().position(|&s| s == self.size) {
            self.reveal(2, z as i32);
        } else {
            self.scroll[2] = 0;
        }
        self.update_preview();
    }

    fn choice(&self) -> Option<FontChoice> {
        let fam = self.family()?;
        let face = match fam.kind {
            Kind::Amiga => fam.faces.iter().find(|f| f.size == self.size).or(fam.faces.first())?,
            _ => fam.faces.iter().find(|f| f.style == self.style).or(fam.faces.first())?,
        };
        Some(FontChoice {
            family: fam.name.clone(),
            kind: fam.kind,
            path: face.path.clone(),
            index: face.index,
            style: face.style.clone(),
            size: if fam.kind == Kind::Amiga { face.size } else { self.size.clamp(4, 400) },
            bold: self.checks[0],
            italic: self.checks[1],
            underline: self.checks[2],
            smooth: self.checks[3] && fam.kind == Kind::Vector,
        })
    }

    fn update_preview(&mut self) {
        self.preview = self.choice().map(|c| PaintFont::open(&c));
    }

    fn commit_size(&mut self) {
        if let Some(t) = self.size_typed.take()
            && let Ok(v) = t.parse::<i32>()
        {
            self.set_size(v);
        }
    }

    fn set_size(&mut self, v: i32) {
        let sizes = self.sizes();
        self.size = match self.family().map(|f| f.kind) {
            Some(Kind::Amiga) => sizes.iter().copied().min_by_key(|s| (s - v).abs()).unwrap_or(v),
            Some(Kind::Builtin) => (v.clamp(8, 64) / 8) * 8,
            _ => v.clamp(4, 400),
        };
        if let Some(z) = sizes.iter().position(|&s| s == self.size) {
            self.reveal(2, z as i32);
        }
        self.update_preview();
    }

    /// The next size up or down the list.
    fn step_size(&mut self, d: i32) {
        let sizes = self.sizes();
        let next = if d > 0 {
            sizes.iter().copied().find(|&s| s > self.size).unwrap_or(self.size + 1)
        } else {
            sizes.iter().rev().copied().find(|&s| s < self.size).unwrap_or(self.size - 1)
        };
        self.set_size(next);
    }
}

// ---------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------

fn field(s: &mut Screen, r: Rect, t: &str, focused: bool, placeholder: &str) {
    s.fill_rect(r, WHITE);
    s.frame(r, if focused { ACCENT } else { BORDER });
    let base = r.y + (r.h + text::ASCENT) / 2 - 1;
    if t.is_empty() {
        s.text(placeholder, r.x + 8, base, DISABLED);
        if focused {
            s.fill_rect(Rect::new(r.x + 8, r.y + 5, 1, r.h - 10), TEXT);
        }
    } else {
        let w = s.text(t, r.x + 8, base, TEXT);
        if focused {
            s.fill_rect(Rect::new(r.x + 9 + w, r.y + 5, 1, r.h - 10), TEXT);
        }
    }
}

/// A list's box, its rows and its scroll bar.
fn list(s: &mut Screen, r: Rect, rows: &[(String, String)], chosen: Option<usize>, first: i32) {
    s.fill_rect(r, WHITE);
    s.frame(r, BORDER);
    let vis = r.h / ROW;
    let bar = rows.len() as i32 > vis;
    let inner_w = r.w - if bar { 12 } else { 0 };
    for (i, (l, note)) in rows.iter().enumerate().skip(first as usize).take(vis as usize) {
        let y = r.y + (i as i32 - first) * ROW;
        let on = chosen == Some(i);
        let row = Rect::new(r.x + 1, y + 1, inner_w - 2, ROW - (i32::from(i as i32 - first == vis - 1)));
        if on {
            s.fill_rect(row, ACCENT);
        }
        let base = y + (ROW + text::ASCENT) / 2;
        let fg = if on { ACCENT_TEXT } else { TEXT };
        let mut label = l.clone();
        let room = inner_w - 16 - if note.is_empty() { 0 } else { text::width(note) + 10 };
        if text::width(&label) > room {
            while !label.is_empty() && text::width(&format!("{label}…")) > room {
                label.pop();
            }
            label.push('…');
        }
        s.text(&label, r.x + 8, base, fg);
        if !note.is_empty() {
            let w = text::width(note);
            s.text(note, r.x + inner_w - 8 - w, base, if on { ACCENT_TEXT } else { DISABLED });
        }
    }
    if bar {
        let track = Rect::new(r.right() - 11, r.y + 1, 10, r.h - 2);
        s.fill_rect(track, crate::screen::FACE);
        let (t, h) = thumb(track, rows.len() as i32, vis, first);
        s.fill_rect(Rect::new(track.x + 2, t, 6, h), BORDER);
    }
}

/// A scroll bar's thumb: its top and height.
fn thumb(track: Rect, rows: i32, vis: i32, first: i32) -> (i32, i32) {
    let h = (track.h * vis / rows.max(1)).max(20).min(track.h);
    let span = (rows - vis).max(1);
    (track.y + (track.h - h) * first / span, h)
}

pub fn draw(s: &mut Screen, dp: &Dp, f: &FontReq) {
    let r = rect(f);
    window(s, r, "Choose Font");
    field(s, at(f, SEARCH), &f.search, f.focus == Focus::Search, "Search fonts");
    s.text("Style", f.x + STYLES.x, f.y + 58, TEXT);
    s.text("Size", f.x + SIZE_FIELD.x, f.y + 58, TEXT);
    let size_text = f.size_typed.clone().unwrap_or_else(|| f.size.to_string());
    field(s, at(f, SIZE_FIELD), &size_text, f.focus == Focus::Size, "");
    button(s, "−", at(f, SIZE_MINUS), f.down == Some(Btn::Minus), false);
    button(s, "+", at(f, SIZE_PLUS), f.down == Some(Btn::Plus), false);

    match &f.families {
        None => {
            let fr = at(f, FAMILIES);
            list(s, fr, &[], None, 0);
            s.text_in("Finding fonts…", fr, DISABLED);
            list(s, at(f, STYLES), &[], None, 0);
            list(s, at(f, SIZES), &[], None, 0);
        }
        Some(fams) => {
            let rows: Vec<(String, String)> = f
                .shown
                .iter()
                .map(|&i| {
                    let fam = &fams[i];
                    let note = match fam.kind {
                        Kind::Amiga if fam.faces.iter().any(|x| x.color) => "Amiga colour",
                        Kind::Amiga => "Amiga",
                        Kind::Builtin => "built in",
                        Kind::Vector => "",
                    };
                    (fam.name.clone(), note.to_string())
                })
                .collect();
            let chosen = f.fam.and_then(|c| f.shown.iter().position(|&i| i == c));
            list(s, at(f, FAMILIES), &rows, chosen, f.scroll[0]);
            if rows.is_empty() {
                s.text_in("No fonts match", at(f, FAMILIES), DISABLED);
            }
            let styles = f.styles();
            let srows: Vec<(String, String)> = styles.iter().map(|x| (x.clone(), String::new())).collect();
            list(s, at(f, STYLES), &srows, styles.iter().position(|x| *x == f.style), f.scroll[1]);
            let sizes = f.sizes();
            let zrows: Vec<(String, String)> = sizes.iter().map(|z| (z.to_string(), String::new())).collect();
            list(s, at(f, SIZES), &zrows, sizes.iter().position(|&z| z == f.size), f.scroll[2]);
        }
    }

    let vector = f.family().is_some_and(|x| x.kind == Kind::Vector);
    for (i, label) in CHECKS.iter().enumerate() {
        let cr = at(f, check_rect(i));
        let enabled = i != 3 || vector;
        let b = Rect::new(cr.x, cr.y + 2, 16, 16);
        let on = f.checks[i] && enabled;
        s.fill_rect(b, if on { ACCENT } else { WHITE });
        s.frame(b, if on { ACCENT } else { BORDER });
        if on {
            crate::menus::check_mark(s, b.x + 4, b.y + 4, ACCENT_TEXT);
        }
        s.text(label, b.right() + 8, cr.y + 15, if enabled { TEXT } else { DISABLED });
    }

    let pr = at(f, PREVIEW);
    s.fill_rect(pr, WHITE);
    s.frame(pr, BORDER);
    match &f.preview {
        Some(Ok(font)) => {
            let (w, h, px) = preview(dp, font, Rect::new(0, 0, pr.w - 2, pr.h - 2));
            if w > 0 {
                s.picture(Rect::new(pr.x + 1, pr.y + 1, w, h), px);
            }
        }
        Some(Err(e)) => s.text_in(&format!("This font won't open: {e}"), pr, DISABLED),
        None => {}
    }

    button(s, "Add Font Folder…", at(f, FOLDER), f.down == Some(Btn::Folder), false);
    button(s, "Cancel", at(f, CANCEL), f.down == Some(Btn::Cancel), false);
    button(s, "OK", at(f, OK), f.down == Some(Btn::Ok), true);
}

/// The sample in the font, black on white (a colour font in its own
/// colours), made smaller if it won't fit `r`.
fn preview(_dp: &Dp, font: &PaintFont, r: Rect) -> (i32, i32, Vec<u32>) {
    let asc = font.ascent();
    let lh = font.line_height().max(1);
    let pad = 8;
    // The text's own picture at its size.
    let glyphs: Vec<_> = SAMPLE.chars().map(|c| (c, font.glyph(c))).collect();
    let mut tw = 0;
    let mut prev = None;
    for (c, g) in &glyphs {
        if let Some(p) = prev {
            tw += font.kern(p, *c);
        }
        tw += g.advance;
        prev = Some(*c);
    }
    let (bw, bh) = (tw + 2 * pad, lh + 8);
    let mut buf = vec![0xffffffu32; (bw * bh).max(1) as usize];
    let colors = font.colors();
    let mut pen = pad;
    let base = 4 + asc;
    prev = None;
    for (c, g) in &glyphs {
        if let Some(p) = prev {
            pen += font.kern(p, *c);
        }
        prev = Some(*c);
        for y in 0..g.h {
            for x in 0..g.w {
                let v = g.px[(y * g.w + x) as usize];
                let (bx, by) = (pen + g.left + x, base + g.top + y);
                if v == 0 || bx < 0 || by < 0 || bx >= bw || by >= bh {
                    continue;
                }
                let p = &mut buf[(by * bw + bx) as usize];
                *p = match (font.ink(), colors) {
                    (Ink::Index, Some(cols)) => cols.get(v as usize).copied().unwrap_or(0),
                    _ if font.choice.smooth => {
                        let k = 255 - v as u32;
                        k << 16 | k << 8 | k
                    }
                    _ if v >= 128 => 0,
                    _ => continue,
                };
            }
        }
        pen += g.advance;
    }
    // Fit: by whole steps down, so pixel fonts stay crisp where they can.
    let scale = |n: i32, room: i32| room as f32 / n as f32;
    let k = scale(bh, r.h).min(1.0);
    let (w, h) = (((bw as f32 * k) as i32).min(r.w), ((bh as f32 * k) as i32).min(r.h));
    let mut out = vec![0xffffffu32; (w * h).max(0) as usize];
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = (((x as f32 / k) as i32).min(bw - 1), ((y as f32 / k) as i32).min(bh - 1));
            out[(y * w + x) as usize] = buf[(sy * bw + sx) as usize];
        }
    }
    (w, h, out)
}

// ---------------------------------------------------------------------
// Mouse and keys
// ---------------------------------------------------------------------

fn btn_at(f: &FontReq, x: i32, y: i32) -> Option<Btn> {
    [
        (Btn::Minus, SIZE_MINUS),
        (Btn::Plus, SIZE_PLUS),
        (Btn::Folder, FOLDER),
        (Btn::Cancel, CANCEL),
        (Btn::Ok, OK),
    ]
    .into_iter()
    .find(|(_, r)| at(f, *r).contains(x, y))
    .map(|(b, _)| b)
}

/// The dialog's mouse; returns whether it stays open.
pub fn mouse(dp: &mut Dp, f: &mut FontReq, why: Why, x: i32, y: i32) -> bool {
    match why {
        Why::Down => {
            f.commit_size();
            if at(f, SEARCH).contains(x, y) {
                f.focus = Focus::Search;
                return true;
            }
            if at(f, SIZE_FIELD).contains(x, y) {
                f.focus = Focus::Size;
                f.size_typed = Some(String::new());
                return true;
            }
            for (l, lr) in lists().into_iter().enumerate() {
                let lr = at(f, lr);
                if !lr.contains(x, y) {
                    continue;
                }
                let rows = f.rows(l) as i32;
                let vis = FontReq::visible(l);
                if rows > vis && x >= lr.right() - 12 {
                    // The scroll bar: take the thumb, or jump to the click.
                    let track = Rect::new(lr.right() - 11, lr.y + 1, 10, lr.h - 2);
                    let (t, h) = thumb(track, rows, vis, f.scroll[l]);
                    let grab = if (t..t + h).contains(&y) { y - t } else { h / 2 };
                    f.drag = Some((l, grab));
                    drag_to(f, l, grab, y);
                    return true;
                }
                let i = f.scroll[l] + (y - lr.y) / ROW;
                if i < rows {
                    pick_row(f, l, i as usize);
                }
                return true;
            }
            for i in 0..4 {
                if at(f, check_rect(i)).contains(x, y) {
                    f.checks[i] = !f.checks[i];
                    f.update_preview();
                    return true;
                }
            }
            f.down = btn_at(f, x, y);
        }
        Why::Moved | Why::Looped => {
            if let Some((l, grab)) = f.drag {
                drag_to(f, l, grab, y);
            }
        }
        Why::Up => {
            f.drag = None;
            if let Some(d) = f.down.take()
                && Some(d) == btn_at(f, x, y)
            {
                return press(dp, f, d);
            }
        }
    }
    true
}

fn drag_to(f: &mut FontReq, l: usize, grab: i32, y: i32) {
    let lr = at(f, lists()[l]);
    let track = Rect::new(lr.right() - 11, lr.y + 1, 10, lr.h - 2);
    let (rows, vis) = (f.rows(l) as i32, FontReq::visible(l));
    let (_, h) = thumb(track, rows, vis, 0);
    let room = (track.h - h).max(1);
    f.scroll[l] = ((y - grab - track.y) * (rows - vis) + room / 2) / room;
    f.clamp_scroll();
}

fn pick_row(f: &mut FontReq, l: usize, i: usize) {
    match l {
        0 => {
            if let Some(&fam) = f.shown.get(i) {
                f.pick_family(fam, None, None);
            }
        }
        1 => {
            if let Some(st) = f.styles().get(i) {
                f.style = st.clone();
                f.update_preview();
            }
        }
        _ => {
            if let Some(&z) = f.sizes().get(i) {
                f.set_size(z);
            }
        }
    }
}

/// The wheel over the dialog: scrolls the list under the pointer.
pub fn wheel(f: &mut FontReq, x: i32, y: i32, dy: i32) {
    for (l, lr) in lists().into_iter().enumerate() {
        if at(f, lr).contains(x, y) {
            f.scroll[l] -= dy.signum() * 3;
            f.clamp_scroll();
        }
    }
}

pub fn key(dp: &mut Dp, f: &mut FontReq, k: &Key) -> bool {
    match k {
        Key::Esc if f.focus == Focus::Size => {
            f.size_typed = None;
            f.focus = Focus::Search;
        }
        Key::Esc => return false,
        Key::Return => {
            f.commit_size();
            if f.focus == Focus::Size {
                f.focus = Focus::Search;
                return true;
            }
            return press(dp, f, Btn::Ok);
        }
        Key::Tab => {
            f.commit_size();
            f.focus = if f.focus == Focus::Search { Focus::Size } else { Focus::Search };
            if f.focus == Focus::Size {
                f.size_typed = Some(String::new());
            }
        }
        Key::Up | Key::Down => {
            let d = if *k == Key::Up { -1 } else { 1 };
            if f.focus == Focus::Size {
                f.size_typed = None;
                f.step_size(-d);
            } else {
                let cur = f.fam.and_then(|c| f.shown.iter().position(|&i| i == c));
                let next = match cur {
                    Some(c) => (c as i32 + d).clamp(0, f.shown.len() as i32 - 1),
                    None => 0,
                };
                if next >= 0 && (next as usize) < f.shown.len() {
                    pick_row(f, 0, next as usize);
                    f.reveal(0, next);
                }
            }
        }
        Key::Backspace => {
            if f.focus == Focus::Size {
                let t = f.size_typed.get_or_insert_with(|| f.size.to_string());
                t.pop();
            } else {
                f.search.pop();
                f.refilter();
            }
        }
        Key::Char(c) | Key::Pad(c) if !c.is_control() => {
            if f.focus == Focus::Size {
                if c.is_ascii_digit() {
                    let t = f.size_typed.get_or_insert_with(String::new);
                    if t.len() < 3 {
                        t.push(*c);
                    }
                }
            } else {
                f.search.push(*c);
                f.refilter();
                // The first match, when the chosen font no longer shows.
                if !f.fam.is_some_and(|c| f.shown.contains(&c))
                    && let Some(&first) = f.shown.first()
                {
                    f.pick_family(first, None, None);
                }
            }
        }
        _ => {}
    }
    true
}

fn press(dp: &mut Dp, f: &mut FontReq, b: Btn) -> bool {
    match b {
        Btn::Minus => f.step_size(-1),
        Btn::Plus => f.step_size(1),
        Btn::Folder => dp.requests.push(Request::AddFontFolder),
        Btn::Cancel => return false,
        Btn::Ok => {
            f.commit_size();
            if let Some(c) = f.choice() {
                dp.set_font(c);
            }
            return false;
        }
    }
    true
}

impl Dp {
    /// Font ▸ Choose Font…, or the right button on the Text tool.
    pub fn show_font_chooser(&mut self) {
        let c = self.font.choice.clone();
        let (x, y) = centered(self, W, H);
        let mut f = FontReq {
            x,
            y,
            families: None,
            shown: Vec::new(),
            search: String::new(),
            focus: Focus::Search,
            size_typed: None,
            fam: None,
            style: c.style.clone(),
            size: c.size,
            checks: [c.bold, c.italic, c.underline, c.smooth],
            scroll: [0; 3],
            drag: None,
            down: None,
            preview: None,
            start: c,
        };
        if let Some(fams) = self.font_catalog.families() {
            f.take_families(fams);
        }
        self.requester = Some(Requester::Font(Box::new(f)));
    }

    /// The dialog takes the fonts once they're found (from `tick`).
    pub fn font_req_poll(&mut self) {
        if let Some(Requester::Font(f)) = &mut self.requester
            && f.families.is_none()
            && let Some(fams) = self.font_catalog.families()
        {
            f.take_families(fams);
        }
    }

    /// Whether the dialog waits for the fonts (it's redrawn meanwhile).
    pub fn font_req_waiting(&self) -> bool {
        matches!(&self.requester, Some(Requester::Font(f)) if f.families.is_none())
    }

    /// Finds the fonts again: the system's and the font folders'.
    pub fn find_fonts(&mut self) {
        self.font_catalog = crate::fonts::Catalog::find(self.font_dirs.clone(), true);
        if let Some(Requester::Font(f)) = &mut self.requester {
            if let Some(c) = f.choice() {
                f.start = c;
            }
            f.families = None;
        }
    }

    /// The Text tool's font from now on. A colour font asks whether the
    /// picture should take its colours (DeluxePaint V).
    pub fn set_font(&mut self, c: FontChoice) {
        match PaintFont::open(&c) {
            Ok(font) => {
                let colors = font.colors().map(<[u32]>::to_vec);
                self.font = font;
                self.sync_menus();
                self.save_prefs(None);
                if let Some(cols) = colors {
                    let n = cols.len().min(self.n_colors);
                    if cols[..n] != self.colors[..n] {
                        self.requester = Some(Requester::Confirm(ConfirmReq {
                            after: After::FontColors,
                            title: "Colour Font".into(),
                            lines: vec![
                                format!("{} has its own {} colours.", c.family, cols.len()),
                                format!("Use them for the picture's first {n} colours?"),
                            ],
                            buttons: vec![("Keep Colours", Choice::Cancel), ("Use Its Colours", Choice::Go)],
                            down: None,
                        }));
                    }
                }
            }
            Err(e) => self.message(" Couldn't open the font:", &e),
        }
    }

    /// The colour font's palette into the picture's.
    pub fn use_font_colors(&mut self) {
        let Some(cols) = self.font.colors().map(<[u32]>::to_vec) else { return };
        for (i, &c) in cols.iter().enumerate().take(self.n_colors) {
            self.set_color(i, c);
        }
    }

    /// Font ▸ Bold, Italic, Underline and Smooth Edges.
    pub fn toggle_font_style(&mut self, f: impl FnOnce(&mut FontChoice)) {
        let mut c = self.font.choice.clone();
        f(&mut c);
        if let Ok(font) = PaintFont::open(&c) {
            self.font = font;
        }
        self.sync_menus();
        self.save_prefs(None);
    }
}
