//! The animation control strip under the picture (DeluxePaint V's
//! Animation Control Panel): frame buttons, play, the LightTable switch,
//! and a slider across the frames.

use dpaint_engine::Rect;

use crate::anim::STRIP_H;
use crate::dp::Dp;
use crate::forms::FormKind;
use crate::icons;
use crate::requesters::hslider;
use crate::screen::{ACCENT, ACCENT_TEXT, BAR, BORDER, BUTTON, DARK, PRESSED, Screen, TEXT, hex};

/// The strip's buttons, left to right.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Btn {
    First,
    Prev,
    Play,
    PingPong,
    Next,
    Last,
    Add,
    Delete,
    LightTable,
}

const BTNS: [Btn; 9] = [
    Btn::First,
    Btn::Prev,
    Btn::Play,
    Btn::PingPong,
    Btn::Next,
    Btn::Last,
    Btn::Add,
    Btn::Delete,
    Btn::LightTable,
];

const B: i32 = 26;

pub fn area(dp: &Dp) -> Option<Rect> {
    if !dp.anim.panel {
        return None;
    }
    let mb = dp.main_box();
    Some(Rect::new(mb.x, mb.bottom(), mb.w, STRIP_H))
}

fn button_rect(a: Rect, i: usize) -> Rect {
    // Gaps between the groups: frames, add and delete, the LightTable.
    let gap = match i {
        0..=5 => 0,
        6..=7 => 12,
        _ => 24,
    };
    Rect::new(a.x + 8 + i as i32 * (B + 2) + gap, a.y + (STRIP_H - B) / 2, B, B)
}

fn slider_rect(a: Rect) -> Rect {
    let x = button_rect(a, BTNS.len() - 1).right() + 18;
    Rect::new(x, a.y + 10, (a.right() - 190 - x).max(40), 14)
}

fn btn_at(a: Rect, x: i32, y: i32) -> Option<Btn> {
    (0..BTNS.len())
        .find(|&i| button_rect(a, i).contains(x, y))
        .map(|i| BTNS[i])
}

/// The button under a point, and its rect (tooltips).
pub fn btn_tip(dp: &Dp, x: i32, y: i32) -> Option<(Btn, Rect)> {
    let a = area(dp)?;
    let i = (0..BTNS.len()).find(|&i| button_rect(a, i).contains(x, y))?;
    Some((BTNS[i], button_rect(a, i)))
}

pub fn contains(dp: &Dp, x: i32, y: i32) -> bool {
    area(dp).is_some_and(|a| a.contains(x, y))
}

fn slide(dp: &mut Dp, a: Rect, x: i32) {
    let r = slider_rect(a);
    let n = dp.n_frames() as i32;
    if n < 2 {
        return;
    }
    let i = ((x - r.x) * (n - 1) + r.w / 2) / r.w.max(1);
    dp.go_frame(i.clamp(0, n - 1) as usize);
}

pub fn mouse_down(dp: &mut Dp, but: u8, x: i32, y: i32) {
    let Some(a) = area(dp) else { return };
    let r = slider_rect(a);
    if Rect::new(r.x - 6, a.y, r.w + 12, a.h).contains(x, y) {
        dp.stop_play();
        dp.anim.strip_down = Some((None, but));
        slide(dp, a, x);
        return;
    }
    dp.anim.strip_down = btn_at(a, x, y).map(|b| (Some(b), but));
}

pub fn mouse_moved(dp: &mut Dp, x: i32) {
    if let (Some(a), Some((None, _))) = (area(dp), dp.anim.strip_down) {
        slide(dp, a, x);
    }
}

pub fn mouse_up(dp: &mut Dp, x: i32, y: i32) {
    let Some(a) = area(dp) else { return };
    let Some((Some(b), but)) = dp.anim.strip_down.take() else {
        dp.anim.strip_down = None;
        return;
    };
    if btn_at(a, x, y) != Some(b) {
        return;
    }
    let right = but == 2;
    if !matches!(b, Btn::Play | Btn::PingPong) {
        dp.stop_play();
    }
    let n = dp.n_frames();
    match b {
        Btn::First => dp.go_frame(0),
        Btn::Prev => dp.prev_frame(),
        Btn::Next => dp.next_frame(),
        Btn::Last => dp.go_frame(n - 1),
        // Play round and round; the right button plays once.
        Btn::Play => dp.play(1, right, false),
        Btn::PingPong => dp.play(1, false, true),
        Btn::Add if right || dp.ctrl => dp.show_anim_form(FormKind::AddFrames),
        Btn::Add => dp.add_frames(1),
        Btn::Delete => dp.show_anim_form(FormKind::DeleteFrames),
        Btn::LightTable if right || dp.ctrl => dp.show_anim_form(FormKind::LightTable),
        Btn::LightTable => dp.anim.lt.on = !dp.anim.lt.on,
    }
    dp.sync_menus();
}

pub fn draw(s: &mut Screen, dp: &Dp) {
    let Some(a) = area(dp) else { return };
    s.fill_rect(a, BAR);
    s.fill_rect(Rect::new(a.x, a.y, a.w, 1), BORDER);
    let playing = dp.playing();
    for (i, &b) in BTNS.iter().enumerate() {
        let r = button_rect(a, i);
        let lit = match b {
            Btn::Play => playing && !dp.anim.play.is_some_and(|p| p.pingpong),
            Btn::PingPong => dp.anim.play.is_some_and(|p| p.pingpong),
            Btn::LightTable => dp.anim.lt.on,
            _ => false,
        };
        let pressed = matches!(dp.anim.strip_down, Some((Some(d), _)) if d == b);
        let bg = if pressed {
            PRESSED
        } else if lit {
            ACCENT
        } else {
            BUTTON
        };
        s.fill_rect(r, bg);
        s.frame(r, BORDER);
        let fg = hex(if lit && !pressed { ACCENT_TEXT } else { DARK });
        let name = match b {
            Btn::First => "first",
            Btn::Prev => "prev",
            Btn::Play if playing && lit => "stop",
            Btn::Play => "play",
            Btn::PingPong if lit => "stop",
            Btn::PingPong => "pingpong",
            Btn::Next => "next",
            Btn::Last => "last",
            Btn::Add => "plus",
            Btn::Delete => "minus",
            Btn::LightTable => "bulb",
        };
        s.icon(Rect::new(r.x + 3, r.y + 3, r.w - 6, r.h - 6), icons::anim(name, &fg));
    }
    let n = dp.n_frames() as i32;
    hslider(s, slider_rect(a), dp.anim.cur as i32, (n - 1).max(1));
    let base = a.y + (STRIP_H + crate::text::ASCENT) / 2 - 1;
    let t = format!("{} / {}", dp.anim.cur + 1, n);
    let tx = slider_rect(a).right() + 18;
    s.text(&t, tx, base, TEXT);
    s.text(&format!("{} fps", dp.anim.fps), tx + 90, base, TEXT);
}
