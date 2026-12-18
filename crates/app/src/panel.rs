//! The control panel at the right of the screen (CTRPAN.C, DPINIT2.C
//! `CPInit`): the pen menu, the tool buttons, the current colors and the
//! color palette.

use dpaint_engine::Rect;
use dpaint_engine::brush::{USER_BRUSH, dot_b, pen_size, pen_type, round_b, square_b};

use crate::icons;

use crate::dp::Dp;
use crate::modes::*;
use crate::screen::{
    ACCENT, ACCENT_TEXT, BORDER, BUTTON, DARK, DISABLED, FACE, PRESSED, Screen, WHITE, hex,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Pens,
    Tools,
    ColorDisplay,
    Colors,
}

/// The pen menu's boxes, on the 640x400 virtual screen (`penBoxes`).
/// The pen menu's grid: the one-pixel pen and three round brushes, four
/// square brushes, then two sprays a double cell wide (col, row, cells).
const PEN_CELLS: [(i32, i32, i32); 10] = [
    (0, 0, 1),
    (1, 0, 1),
    (2, 0, 1),
    (3, 0, 1),
    (0, 1, 1),
    (1, 1, 1),
    (2, 1, 1),
    (3, 1, 1),
    (0, 2, 2),
    (2, 2, 2),
];
const PEN_CELL_W: i32 = 12;
const PEN_CELL_H: i32 = 13;

const PEN_NUMS: [i32; 10] = [
    0,
    round_b(1),
    round_b(2),
    round_b(3),
    square_b(5),
    square_b(4),
    square_b(3),
    square_b(2),
    dot_b(1),
    dot_b(2),
];

/// The panel's width, with its margins.
pub const WIDTH: i32 = 60;
/// The width of its contents.
const INNER: i32 = 50;

const N_ACT_BUTS: i32 = 20;
const ACT_NPL: i32 = 2;

/// The panel's layout for the current format and title bar.
pub struct Layout {
    pub width: i32,
    pub nxmag: i32,
    pub nymag: i32,
    pub pens: Rect,
    pub tools: Rect,
    pub cdisp: Rect,
    pub colors: Rect,
    pub act_uw: i32,
    pub act_uh: i32,
    pub col_rows: i32,
    pub col_cols: i32,
    pub col_uw: i32,
    pub col_uh: i32,
}

pub fn layout(dp: &Dp) -> Layout {
    let f = dp.fmt;
    let (nxmag, nymag) = (2, 2);
    let width = INNER;
    let x = dp.sw() - WIDTH + (WIDTH - INNER) / 2;
    let mb = dp.main_box();
    let top = mb.y + 6;
    let pen_h = f.py(40);
    let act_h = f.py(240);
    let cdsp_h = f.py(24);
    let depth = f.depth as usize;
    let col_rows = [1, 2, 4, 4, 8, 8, 16, 16, 32][depth];
    let col_cols = [1, 1, 1, 2, 2, 4, 4, 8, 8][depth];
    let ctop = top + pen_h + act_h + cdsp_h + 18;
    let col_uh = ((mb.bottom() - 6 - ctop) / col_rows).clamp(1, 20);
    Layout {
        width,
        nxmag,
        nymag,
        pens: Rect::new(x, top, width, pen_h),
        tools: Rect::new(x, top + pen_h + 6, width, act_h),
        cdisp: Rect::new(x, top + pen_h + act_h + 14, width, cdsp_h),
        colors: Rect::new(x, ctop, width, col_rows * col_uh + 1),
        act_uw: (width - 1) / 2,
        act_uh: f.py(24),
        col_rows,
        col_cols,
        col_uw: (width - 1) / col_cols,
        col_uh,
    }
}

impl Layout {
    fn pen_box(&self, n: usize) -> Rect {
        let (c, r, span) = PEN_CELLS[n];
        Rect::new(
            self.pens.x + 1 + c * PEN_CELL_W,
            self.pens.y + 1 + r * PEN_CELL_H,
            PEN_CELL_W * span,
            PEN_CELL_H,
        )
    }

    /// The pen box under a point relative to the pen menu (`GetPenBox`).
    fn pen_at(&self, x: i32, y: i32) -> Option<usize> {
        (0..PEN_CELLS.len()).find(|&n| {
            self.pen_box(n)
                .contains(x + self.pens.x, y + self.pens.y)
        })
    }

    fn act_x(&self, n: i32) -> i32 {
        self.tools.x + self.nxmag + self.act_uw * (n % ACT_NPL)
    }
    fn act_y(&self, n: i32) -> i32 {
        self.tools.y + self.nymag + self.act_uh * (n / ACT_NPL)
    }

    fn act_box(&self, n: i32) -> Rect {
        Rect::new(
            self.act_x(n),
            self.act_y(n),
            self.act_uw - self.nxmag,
            self.act_uh - self.nymag,
        )
    }

    /// The tool button under a point relative to the tool area
    /// (`actBoxForXY`).
    fn act_at(&self, x: i32, y: i32) -> i32 {
        (x.min(self.width - 2) / self.act_uw + ((y - 1) / self.act_uh) * ACT_NPL)
            .clamp(0, N_ACT_BUTS - 1)
    }

    /// The color under a point relative to the color area (`colForXY`).
    fn col_at(&self, x: i32, y: i32) -> i32 {
        y.min(self.col_uh * self.col_rows - 1) / self.col_uh
            + (x.min(self.width - 2) / self.col_uw) * self.col_rows
    }
}

/// The pen box under a point, and its rect (tooltips).
pub fn pen_tip(l: &Layout, x: i32, y: i32) -> Option<(usize, Rect)> {
    let n = l.pen_at(x - l.pens.x, y - l.pens.y)?;
    Some((n, l.pen_box(n)))
}

/// The tool button under a point: its number, whether the hollow half
/// of a shape button, and its rect (tooltips).
pub fn tool_tip(dp: &Dp, l: &Layout, x: i32, y: i32) -> (i32, bool, Rect) {
    let (rx, ry) = (x - l.tools.x, y - l.tools.y);
    let n = l.act_at(rx, ry);
    let hollow = dp.fmt.vx(rx) % 24 + dp.fmt.vy(ry - l.nymag).rem_euclid(24) < 24;
    (n, hollow, l.act_box(n))
}

/// The palette cell under a point, and its rect (tooltips).
pub fn color_tip(dp: &Dp, l: &Layout, x: i32, y: i32) -> (usize, Rect) {
    let c = l.col_at(x - l.colors.x, y - l.colors.y).clamp(0, dp.n_colors as i32 - 1);
    let (row, col) = (c % l.col_rows, c / l.col_rows);
    let at = Rect::new(l.colors.x + col * l.col_uw, l.colors.y + row * l.col_uh, l.col_uw, l.col_uh);
    (c as usize, at)
}

pub fn part_at(l: &Layout, x: i32, y: i32) -> Option<Part> {
    if l.pens.contains(x, y) {
        Some(Part::Pens)
    } else if l.tools.contains(x, y) {
        Some(Part::Tools)
    } else if l.cdisp.contains(x, y) {
        Some(Part::ColorDisplay)
    } else if l.colors.contains(x, y) {
        Some(Part::Colors)
    } else {
        None
    }
}

/// A button pressed in the panel.
pub fn mouse_down(dp: &mut Dp, but: u8, x: i32, y: i32) {
    let l = layout(dp);
    let Some(part) = part_at(&l, x, y) else {
        return;
    };
    match part {
        Part::Pens => {
            let n = l
                .pen_at(x - l.pens.x, y - l.pens.y)
                .map_or(-1, |n| n as i32);
            dp.cp_down = Some((part, n, but));
        }
        Part::Tools => {
            let (rx, ry) = (x - l.tools.x, y - l.tools.y);
            let n = l.act_at(rx, ry);
            // Which triangle of a shape button: hollow above the diagonal.
            dp.cp_lside = dp.fmt.vx(rx) % 24 + dp.fmt.vy(ry - l.nymag).rem_euclid(24) < 24;
            dp.cp_down = Some((part, n, but));
        }
        Part::ColorDisplay => dp.cp_down = Some((part, 0, but)),
        Part::Colors => {
            let c = l
                .col_at(x - l.colors.x, y - l.colors.y)
                .clamp(0, dp.n_colors as i32 - 1) as dpaint_engine::Pixel;
            if but == 1 {
                dp.cp_chg_col(dp.slot_pixel(c as usize));
            } else {
                dp.cp_chg_bg(dp.slot_pixel(c as usize));
            }
            dp.cp_down = None;
        }
    }
}

/// The button released: act on what was pressed.
pub fn mouse_up(dp: &mut Dp) {
    let Some((part, n, but)) = dp.cp_down.take() else {
        return;
    };
    match part {
        Part::Pens => {
            if n >= 0 {
                let pen = PEN_NUMS[n as usize];
                if but == 1 {
                    dp.cp_chg_pen(pen);
                } else {
                    dp.size_pen(pen);
                }
            }
        }
        Part::Tools => {
            // A double-click on a tool with settings opens them, as the
            // right button does.
            let double = but == 1
                && matches!(n, 2..=9 | 11..=13)
                && dp.last_tool_click.is_some_and(|(t, at)| t == n && dp.ticks.wrapping_sub(at) <= DOUBLE_TICKS);
            dp.last_tool_click = (but == 1 && !double).then_some((n, dp.ticks));
            if double {
                match n {
                    // Grid and Symmetry: the first click switched them;
                    // leave them as it did.
                    12 => dp.show_grid(),
                    13 => dp.do_sym_req(),
                    _ => act_button(dp, 2, n),
                }
            } else {
                act_button(dp, but, n)
            }
        }
        Part::ColorDisplay => {
            if but == 2 {
                dp.show_mixer();
            } else {
                dp.new_imode(IMode::ReadPix);
            }
        }
        Part::Colors => {}
    }
    dp.sync_menus();
}

/// The most ticks between a double-click's clicks (about 0.4 s).
const DOUBLE_TICKS: u32 = 24;

/// What a tool button does (`ActButton`).
fn act_button(dp: &mut Dp, but: u8, i: i32) {
    let left = dp.cp_lside;
    match i {
        0 => dp.new_imode(IMode::Shade),
        1 => {
            dp.eraser = false;
            dp.new_imode(IMode::Draw);
        }
        2 => {
            dp.new_imode(IMode::Vect);
            if but == 2 {
                dp.show_spacing();
            }
        }
        3 => {
            dp.new_imode(IMode::Curve1);
            if but == 2 {
                dp.show_spacing();
            }
        }
        4 => {
            dp.new_imode(IMode::Fill);
            if but == 2 {
                dp.show_fill_type();
            }
        }
        5 => {
            dp.new_imode(IMode::AirBrush);
            if but == 2 {
                dp.show_airbrush();
            }
        }
        // The right button on a filled shape opens the Fill Type
        // requester, as in DeluxePaint V.
        // And on an outline, the Spacing requester.
        6..=9 if left && but == 2 => {
            let im = [IMode::Rect, IMode::Circ, IMode::Oval, IMode::Poly][i as usize - 6];
            dp.new_imode(im);
            dp.show_spacing();
        }
        6..=9 if !left && but == 2 => {
            let im = [IMode::FRect, IMode::FCirc, IMode::FOval, IMode::FPoly][i as usize - 6];
            dp.new_imode(im);
            dp.show_fill_type();
        }
        6 => dp.new_but_imode(if left { IMode::Rect } else { IMode::FRect }, but),
        7 => dp.new_but_imode(if left { IMode::Circ } else { IMode::FCirc }, but),
        8 => dp.new_but_imode(if left { IMode::Oval } else { IMode::FOval }, but),
        9 => dp.new_but_imode(if left { IMode::Poly } else { IMode::FPoly }, but),
        // The right button: a menu of the pickup shapes and the last
        // brush.
        10 if but == 2 => {
            let at = layout(dp).act_box(10);
            dp.requester = Some(crate::requesters::Requester::Popup(Box::new(
                crate::popup::Popup::brush_selector(dp, at),
            )));
        }
        10 => dp.choose_sel_brush(),
        11 => {
            dp.new_imode(IMode::Text1);
            // The right button: the Choose Font dialog (DeluxePaint V).
            if but != 1 {
                dp.show_font_chooser();
            }
        }
        12 => {
            if but == 1 {
                dp.grid_on = !dp.grid_on
            } else {
                dp.show_grid()
            }
        }
        13 => {
            if but == 1 {
                dp.sym.on = !dp.sym.on
            } else {
                dp.do_sym_req()
            }
        }
        14 => dp.togl_magw(),
        // The magnifier's zoom (`MWZoom`): in, or out with Shift or the
        // right button.
        15 => dp.mw_zoom(if but == 2 || dp.shift { -1 } else { 1 }),
        16 if but == 2 => dp.redo(),
        16 => dp.undo(),
        // With frames, the right button asks which to clear.
        17 if but == 2 && dp.n_frames() > 1 => {
            dp.show_anim_form(crate::forms::FormKind::ClearFrames)
        }
        17 => dp.guarded(crate::confirm::After::Clear),
        18 => dp.choose_eraser(),
        19 => dp.choose_hand(),
        _ => {}
    }
}

/// Draws the whole panel.
pub fn draw(s: &mut Screen, dp: &Dp) {
    let l = layout(dp);
    let mb = dp.main_box();
    let area = Rect::new(dp.sw() - WIDTH, mb.y, WIDTH, mb.h);
    s.fill_rect(area, FACE);
    s.fill_rect(Rect::new(area.x, area.y, 1, area.h), BORDER);
    let (dark, lit_fg, accent) = (hex(DARK), hex(ACCENT_TEXT), hex(ACCENT));

    // The pen menu (`PenWPaint`): each pen drawn as the mark it makes.
    s.fill_rect(
        Rect::new(l.pens.x - 1, l.pens.y - 1, l.width + 1, l.pens.h + 1),
        BORDER,
    );
    let pen_lit = PEN_NUMS
        .iter()
        .position(|&p| p == dp.pen)
        .filter(|_| dp.pen != USER_BRUSH);
    let pen_down = match dp.cp_down {
        Some((Part::Pens, d, _)) if d >= 0 => Some(d as usize),
        _ => None,
    };
    for (n, &pen) in PEN_NUMS.iter().enumerate() {
        let b = l.pen_box(n);
        let cell = Rect::new(b.x, b.y, b.w - 1, b.h - 1);
        let (bg, fg) = if pen_down == Some(n) {
            (PRESSED, &dark)
        } else if pen_lit == Some(n) {
            (ACCENT, &lit_fg)
        } else {
            (BUTTON, &dark)
        };
        s.fill_rect(cell, bg);
        let side = cell.h.min(cell.w);
        s.icon(
            Rect::new(cell.x + (cell.w - side) / 2, cell.y + (cell.h - side) / 2, side, side),
            icons::pen(pen_type(pen), pen_size(pen), fg),
        );
    }

    // The tool buttons (`DispActMenu`).
    s.fill_rect(
        Rect::new(l.tools.x - 1, l.tools.y, l.tools.w + 1, l.tools.h + 2),
        BORDER,
    );
    let act = dp.imode.desc().activity;
    let act = if dp.imode == IMode::MagSpec {
        MAG_ACT
    } else {
        act
    };
    let mut lit: Vec<u8> = Vec::new();
    if dp.hand_tool {
        lit.push(19);
    } else if dp.eraser && dp.imode == IMode::Draw {
        lit.push(18);
    } else if act != MAG_ACT {
        lit.push(BUT_FOR_ACT[act as usize]);
    }
    if dp.grid_on {
        lit.push(BUT_FOR_ACT[GRID_ACT as usize]);
    }
    if dp.sym.on {
        lit.push(BUT_FOR_ACT[SYM_ACT as usize]);
    }
    if dp.mag_on || dp.imode == IMode::MagSpec {
        lit.push(BUT_FOR_ACT[MAG_ACT as usize]);
    }
    let lit_as = |i: i32| {
        lit.iter()
            .copied()
            .find(|&a| a != NO_ACT_BUT && (a & 0x1f) as i32 == i)
    };
    let down = match dp.cp_down {
        Some((Part::Tools, d, _)) => Some(d),
        _ => None,
    };
    for i in 0..N_ACT_BUTS {
        let r = l.act_box(i);
        let r = Rect::new(r.x - 1, r.y - 1, 23, 23);
        let shape = (6..10).contains(&i);
        let on = lit_as(i);
        let bg = if down == Some(i) {
            PRESSED
        } else if on.is_some() && !shape {
            ACCENT
        } else {
            BUTTON
        };
        s.fill_rect(r, bg);
        let svg = if shape {
            // A shape button shows which half is chosen (`CPShowBut`).
            let half = match on {
                Some(a) if a & LBACT != 0 => icons::Half::Outline,
                Some(a) if a & RBACT != 0 => icons::Half::Filled,
                _ => icons::Half::None,
            };
            icons::shape_button((i - 6) as usize, &dark, half, &accent, &lit_fg, &hex(BORDER))
        } else {
            let c = if bg == ACCENT { &lit_fg } else { &dark };
            if i == 15 {
                // The magnifier's zoom: in, or out while Shift is held.
                icons::zoom(!dp.shift, c)
            } else if i == 10 {
                // The Brush Selector shows its pickup shape.
                icons::selector(dp.pickup, c)
            } else {
                icons::tool(i as usize, c)
            }
        };
        s.icon(Rect::new(r.x + 1, r.y + 1, 21, 21), svg);
    }

    // The current colors (`cDspPaint`): background box, foreground disc.
    let cd = Rect::new(l.cdisp.x, l.cdisp.y, l.width, l.cdisp.h - 4);
    let rad = l.width / 5;
    let (ecx, ecy) = (cd.x + (l.width - 1) / 2, cd.y + cd.h / 2);
    if dp.rgb {
        // Colors that need not be in the palette: drawn in true color.
        // (Its last column is the frame's.)
        let pr = Rect::new(cd.x, cd.y, cd.w - 1, cd.h);
        let mut px = vec![dp.ps.bg; (pr.w.max(0) * pr.h.max(0)) as usize];
        dpaint_engine::geom::fill_ellipse(ecx, ecy, rad, rad * 2 / 3, |xx, yy, w| {
            for x in xx.max(pr.x)..(xx + w).min(pr.right()) {
                if yy >= pr.y && yy < pr.bottom() {
                    px[((yy - pr.y) * pr.w + x - pr.x) as usize] = dp.ps.fg;
                }
            }
        });
        s.picture(pr, px);
    } else {
        s.fill_rect(cd, dp.ps.bg as u16);
        let fg = dp.ps.fg as u16;
        dpaint_engine::geom::fill_ellipse(ecx, ecy, rad, rad * 2 / 3, |xx, yy, w| {
            s.fill_rect(Rect::new(xx, yy, w, 1), fg)
        });
    }
    s.frame(Rect::new(cd.x - 1, cd.y - 1, cd.w + 1, cd.h + 2), BORDER);

    // The color palette (`ColWPaint`), color numbers down the columns.
    s.fill_rect(
        Rect::new(l.colors.x - 1, l.colors.y, l.colors.w, l.colors.h),
        BORDER,
    );
    let mut pn = 0u8;
    for j in 0..l.col_cols {
        for i in 0..l.col_rows {
            let r = Rect::new(
                l.colors.x + j * l.col_uw,
                l.colors.y + 1 + i * l.col_uh,
                l.col_uw - 1,
                l.col_uh - 1,
            );
            s.fill_rect(r, pn);
            pn = pn.wrapping_add(1);
        }
    }
    // The foreground color's frame (`XorCol`), and the background's.
    let cell = |c: i32| {
        Rect::new(
            (c / l.col_rows) * l.col_uw + l.colors.x - 1,
            (c % l.col_rows) * l.col_uh + l.colors.y,
            l.col_uw + 1,
            l.col_uh + 1,
        )
    };
    if let Some(b) = dp.pixel_slot(dp.ps.bg) {
        let b = cell(b as i32);
        s.frame(Rect::new(b.x + 1, b.y + 1, b.w - 2, b.h - 2), DISABLED);
    }
    if let Some(f) = dp.pixel_slot(dp.ps.fg) {
        let f = cell(f as i32);
        s.frame(f, DARK);
        s.frame(Rect::new(f.x + 1, f.y + 1, f.w - 2, f.h - 2), WHITE);
    }
}
