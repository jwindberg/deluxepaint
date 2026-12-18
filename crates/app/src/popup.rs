//! A small menu at the pointer: the Brush Selector's right-click menu.

use dpaint_engine::Rect;

use crate::dp::{Dp, Pickup, Why};
use crate::screen::{ACCENT, ACCENT_TEXT, BORDER, DISABLED, FACE, Screen, TEXT};
use crate::text;

/// What an item does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Pickup(Pickup),
    LastBrush,
}

pub struct Popup {
    r: Rect,
    items: Vec<(&'static str, &'static str, Act, bool)>,
    hover: Option<usize>,
}

const ROW: i32 = 24;

impl Popup {
    /// The Brush Selector's menu beside the control at `at`, its pickup
    /// shape ticked.
    pub fn brush_selector(dp: &Dp, at: Rect) -> Popup {
        let items = vec![
            ("Rectangle", "", Act::Pickup(Pickup::Rect), dp.pickup == Pickup::Rect),
            ("Lasso", "", Act::Pickup(Pickup::Lasso), dp.pickup == Pickup::Lasso),
            ("Magic Wand", "", Act::Pickup(Pickup::Wand), dp.pickup == Pickup::Wand),
            ("Last Brush", "Shift+B", Act::LastBrush, false),
        ];
        let w = items
            .iter()
            .map(|(l, k, _, _)| text::width(l) + if k.is_empty() { 0 } else { text::width(k) + 24 })
            .max()
            .unwrap_or(0)
            + 48;
        let h = items.len() as i32 * ROW + 8;
        let x = (at.x - w - 4).max(2);
        let y = at.y.min(dp.sh() - h - 2).max(2);
        Popup { r: Rect::new(x, y, w, h), items, hover: None }
    }

    fn item_at(&self, x: i32, y: i32) -> Option<usize> {
        if !self.r.contains(x, y) {
            return None;
        }
        let i = (y - self.r.y - 4) / ROW;
        (0..self.items.len() as i32).contains(&i).then_some(i as usize)
    }
}

/// The mouse while the menu is open: whether it stays open.
pub fn mouse(dp: &mut Dp, p: &mut Popup, why: Why, x: i32, y: i32) -> bool {
    p.hover = p.item_at(x, y);
    match why {
        Why::Up => {
            if let Some(i) = p.hover {
                match p.items[i].2 {
                    Act::Pickup(k) => {
                        dp.pickup = k;
                        dp.new_imode(crate::modes::IMode::SelBrush);
                    }
                    Act::LastBrush => dp.user_br(),
                }
            }
            false
        }
        _ => true,
    }
}

/// The pointer moved over the open menu.
pub fn hover(p: &mut Popup, x: i32, y: i32) {
    p.hover = p.item_at(x, y);
}

pub fn draw(s: &mut Screen, p: &Popup) {
    let r = p.r;
    s.begin_layer(Rect::new(r.x, r.y, r.w + 2, r.h + 2));
    s.popup(r, FACE);
    s.frame(r, BORDER);
    for (i, (label, keys, _, ticked)) in p.items.iter().enumerate() {
        let row = Rect::new(r.x + 4, r.y + 4 + i as i32 * ROW, r.w - 8, ROW);
        let lit = p.hover == Some(i);
        if lit {
            s.fill_rect(row, ACCENT);
        }
        let (fg, dim) = if lit { (ACCENT_TEXT, ACCENT_TEXT) } else { (TEXT, DISABLED) };
        let base = row.y + (ROW + text::ASCENT) / 2 - 1;
        if *ticked {
            crate::menus::check_mark(s, row.x + 9, row.y + 7, fg);
        }
        s.text(label, row.x + 26, base, fg);
        if !keys.is_empty() {
            s.text(keys, row.right() - 10 - text::width(keys), base, dim);
        }
    }
}
