//! Routes the mouse to whatever is under it: an open requester first, then
//! the menu bar, the tool panel, and the painting views (DeluxePaint's
//! panes, PANE.C). A pressed button belongs to where it went down until it
//! comes up.

use crate::dp::{Capture, Dp, MBAR_H, Why};
use crate::menus;
use crate::menus::title_at;
use crate::panel;
use crate::requesters;
use crate::strip;

pub fn mouse(dp: &mut Dp, why: Why, but: u8, x: i32, y: i32) {
    dp.pointer = (x, y);
    match why {
        Why::Down => dp.tip_press(),
        Why::Moved if but == 0 => dp.tip_hover(x, y),
        _ => {}
    }
    match why {
        Why::Down => down(dp, but, x, y),
        Why::Moved | Why::Looped => moved(dp, but, x, y),
        Why::Up => up(dp, but, x, y),
    }
}

fn track_menu(dp: &mut Dp, x: i32, y: i32) {
    let g = menus::geometry(&dp.menus);
    let w = dp.sw();
    dp.menu.track(&dp.menus, &g, x, y, w);
}

fn menu_covers(dp: &Dp, x: i32, y: i32) -> bool {
    let g = menus::geometry(&dp.menus);
    dp.menu.covers(&dp.menus, &g, x, y, dp.sw())
}

fn down(dp: &mut Dp, but: u8, x: i32, y: i32) {
    if dp.capture.is_some() {
        return; // the other button is already down
    }
    if but == 4 {
        // The middle button drags the view, whatever else is going on.
        match dp.pane_at(x, y) {
            Some(pane) if dp.requester.is_none() && !dp.menu.open => dp.pan_start(pane, x, y),
            _ => dp.capture = Some(Capture::Nothing),
        }
        return;
    }
    if dp.move_showing() {
        // The Move requester's Preview or Adjust.
        dp.capture = Some(Capture::Nothing);
        dp.move_mouse(Why::Down, x, y);
        return;
    }
    if dp.requester.is_some() {
        dp.capture = Some(Capture::Requester);
        requesters::mouse(dp, Why::Down, but, x, y);
        return;
    }
    if dp.menu.open {
        if !menu_covers(dp, x, y) {
            // A click outside closes the menu and does nothing else.
            dp.menu.close();
            dp.capture = Some(Capture::Nothing);
            return;
        }
        let g = menus::geometry(&dp.menus);
        if y < MBAR_H && title_at(&g, x, y) == dp.menu.menu {
            dp.menu.close_on_up = true;
        }
        dp.capture = Some(Capture::Menu);
        track_menu(dp, x, y);
        return;
    }
    if dp.persp_centering && y >= MBAR_H && !on_scrollbar(dp, x, y) {
        // Perspective ▸ Center: this click is the new center.
        if let Some(pane) = dp.pane_at(x, y) {
            let p = dp.to_canvas(pane, x, y);
            dp.set_persp_center(p);
            dp.capture = Some(Capture::Nothing);
            return;
        }
    }
    if dp.pending_fill.is_some() && y >= MBAR_H {
        // The click after a directional gradient's shape sets the
        // direction; the right button or a click elsewhere drops it.
        if but == 1 && dp.pane_at(x, y).is_some() && !on_scrollbar(dp, x, y) {
            dp.pending_move(x, y);
            dp.finish_fill();
            dp.capture = Some(Capture::Nothing);
            return;
        }
        dp.cancel_fill();
        if but != 1 {
            dp.capture = Some(Capture::Nothing);
            return;
        }
    }
    if y < MBAR_H {
        let g = menus::geometry(&dp.menus);
        if but == 1 && title_at(&g, x, y).is_some() {
            if dp.inside {
                dp.leave_w();
            }
            dp.menu.open = true;
            dp.menu.sticky = true;
            dp.capture = Some(Capture::Menu);
            track_menu(dp, x, y);
        } else {
            dp.capture = Some(Capture::Nothing);
        }
        return;
    }
    if dp.mixer_up() && dp.mixer.as_ref().is_some_and(|m| m.rect().contains(x, y)) {
        if dp.inside {
            dp.leave_w();
        }
        dp.capture = Some(Capture::Mixer);
        dp.mixer_mouse(Why::Down, but, x, y);
        return;
    }
    if strip::contains(dp, x, y) {
        if dp.inside {
            dp.leave_w();
        }
        dp.capture = Some(Capture::Strip);
        strip::mouse_down(dp, but, x, y);
        return;
    }
    if dp.playing() && dp.pane_at(x, y).is_some() {
        // A click on the picture stops the animation.
        dp.stop_play();
        dp.capture = Some(Capture::Nothing);
        return;
    }
    if dp.cp_showing {
        let l = panel::layout(dp);
        if panel::part_at(&l, x, y).is_some() {
            dp.capture = Some(Capture::Panel);
            panel::mouse_down(dp, but, x, y);
            return;
        }
    }
    for (i, bar) in dp.scrollbars().iter().enumerate() {
        let Some((track, thumb)) = *bar else { continue };
        if !track.contains(x, y) {
            continue;
        }
        let vertical = i == 1;
        let (p, start, len) = if vertical {
            (y, thumb.y, thumb.h)
        } else {
            (x, thumb.x, thumb.w)
        };
        // On the thumb, hold it where grabbed; elsewhere, jump to center it.
        let grab = if thumb.contains(x, y) {
            p - start
        } else {
            dp.scroll_to(vertical, p - len / 2);
            len / 2
        };
        if dp.inside {
            dp.leave_w();
        }
        dp.capture = Some(Capture::Scroll { vertical, grab });
        return;
    }
    if let Some(pane) = dp.pane_at(x, y)
        && dp.pan_ready()
    {
        dp.pan_start(pane, x, y);
        return;
    }
    if let Some(pane) = dp.pane_at(x, y) {
        dp.capture = Some(Capture::Pane(pane));
        dp.pane_mouse(pane, Why::Down, but, x, y);
        return;
    }
    dp.capture = Some(Capture::Nothing);
}

fn moved(dp: &mut Dp, but: u8, x: i32, y: i32) {
    if dp.move_showing() {
        if dp.capture.is_some() {
            dp.move_mouse(Why::Moved, x, y);
        }
        return;
    }
    match dp.capture {
        Some(Capture::Requester) => requesters::mouse(dp, Why::Moved, but, x, y),
        Some(Capture::Menu) => track_menu(dp, x, y),
        Some(Capture::Pane(p)) => dp.pane_mouse(p, Why::Moved, but, x, y),
        Some(Capture::Scroll { vertical, grab }) => {
            dp.scroll_to(vertical, if vertical { y } else { x } - grab)
        }
        Some(Capture::Strip) => strip::mouse_moved(dp, x),
        Some(Capture::Mixer) => dp.mixer_mouse(Why::Moved, but, x, y),
        Some(Capture::Pan) => dp.pan_move(x, y),
        Some(Capture::Panel) | Some(Capture::Nothing) => {}
        None => {
            let g = menus::geometry(&dp.menus);
            dp.menu.hover = if y < MBAR_H { title_at(&g, x, y) } else { None };
            if dp.menu.open {
                track_menu(dp, x, y);
            } else if dp.pending_fill.is_some() {
                dp.pending_move(x, y);
            } else if let Some(crate::requesters::Requester::Popup(p)) = dp.requester.as_mut() {
                crate::popup::hover(p, x, y);
            } else if dp.requester.is_some() {
            } else if on_scrollbar(dp, x, y)
                || dp.mixer_up() && dp.mixer.as_ref().is_some_and(|m| m.rect().contains(x, y))
            {
                if dp.inside {
                    dp.leave_w();
                }
            } else if dp.pan_ready() {
                // The Hand: no brush shown.
                if dp.inside {
                    dp.leave_w();
                }
            } else if let Some(p) = dp.pane_at(x, y) {
                dp.pane_mouse(p, Why::Moved, 0, x, y);
            } else if dp.inside {
                dp.leave_w();
            }
        }
    }
}

fn up(dp: &mut Dp, but: u8, x: i32, y: i32) {
    let Some(cap) = dp.capture.take() else { return };
    if dp.move_showing() {
        dp.move_mouse(Why::Up, x, y);
        return;
    }
    match cap {
        Capture::Requester => requesters::mouse(dp, Why::Up, but, x, y),
        Capture::Menu => {
            track_menu(dp, x, y);
            if let Some(cmd) = dp.menu.chosen(&dp.menus) {
                dp.menu.close();
                dp.command(cmd);
            } else if dp.menu.close_on_up || !menu_covers(dp, x, y) {
                dp.menu.close();
            }
        }
        Capture::Panel => panel::mouse_up(dp),
        Capture::Strip => strip::mouse_up(dp, x, y),
        Capture::Mixer => dp.mixer_mouse(Why::Up, but, x, y),
        Capture::Pane(p) => dp.pane_mouse(p, Why::Up, but, x, y),
        Capture::Pan => dp.pan_end(),
        Capture::Scroll { .. } | Capture::Nothing => {}
    }
}

pub fn on_scrollbar(dp: &Dp, x: i32, y: i32) -> bool {
    dp.scrollbars()
        .iter()
        .flatten()
        .any(|(track, _)| track.contains(x, y))
}
