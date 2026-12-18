//! Composes the screen each frame: the picture with the current mode's
//! feedback, the magnifier, the title bar, the control panel, menus,
//! requesters and the pointer sprite. DeluxePaint drew feedback onto the
//! screen and erased it again; drawing it on a fresh copy of the picture
//! each frame gives the same look.

use dpaint_engine::{Bitmap, Brush, PaintMode, Pixel, Rect};

use crate::dp::{Capture, DIV_W, Dp, Pickup, STATUS_H};
use crate::draw::{self, E, M, Op, PE, S};
use crate::menus;
use crate::modes::*;
use crate::panel;
use crate::requesters;
use crate::screen::{
    ACCENT, BAR, BORDER, DARK, DISABLED, FACE, PIXGRID, SHADOW, Screen, TEXT, WORKSPACE,
};

/// Paints the brush at (x, y) as feedback in the current paint mode
/// (`obmv`).
fn show_brush(dp: &Dp, bm: &mut Bitmap, x: i32, y: i32) {
    if dp.persp_on {
        show_persp(dp, bm, x, y);
        return;
    }
    let mut p = dp.pnts;
    p[M] = (x, y);
    dp.feedback_op(bm, Op::Splat, &p, false);
}

fn xor_brush(dp: &Dp, bm: &mut Bitmap, b: &Brush, x: i32, y: i32, thin: bool) {
    let clip = dp.clip();
    if thin {
        draw::xor_pixel(bm, &clip, dp.xor_n(), x, y);
        return;
    }
    let mut ps = dp.ps.clone();
    ps.mode = PaintMode::Xor;
    ps.erasing = false;
    ps.paint_brush(bm, &clip, b, x, y);
}

/// Perspective's feedback: the center as a small cross, and the turned
/// brush as a wire frame with its axes, or the brush itself while flat.
fn show_persp(dp: &Dp, bm: &mut Bitmap, x: i32, y: i32) {
    let clip = dp.clip();
    let n = dp.xor_n();
    let (cx, cy) = (dp.persp.center.0 as i32, dp.persp.center.1 as i32);
    draw::xor_line(bm, &clip, n, (cx - 6, cy), (cx + 6, cy));
    draw::xor_line(bm, &clip, n, (cx, cy - 6), (cx, cy - 1));
    draw::xor_line(bm, &clip, n, (cx, cy + 1), (cx, cy + 6));
    if dp.persp_centering {
        xhair(dp, bm, x, y);
        return;
    }
    let b = dp.cur_brush();
    if dp.persp.is_flat() {
        let mut p = dp.pnts;
        p[M] = (x, y);
        dp.feedback_op(bm, Op::Splat, &p, false);
    }
    let r = |p: (f32, f32)| (p.0.round() as i32, p.1.round() as i32);
    if let Some(c) = dp.persp.corners(b, (x, y)) {
        for i in 0..4 {
            draw::xor_line(bm, &clip, n, r(c[i]), r(c[(i + 1) % 4]));
        }
    }
    if let Some(a) = dp.persp.axis_lines(b, (x, y)) {
        draw::xor_line(bm, &clip, n, r(a[0]), r(a[1]));
        draw::xor_line(bm, &clip, n, r(a[2]), r(a[3]));
    }
}

/// The crosshair through (x, y), across the painting area (`minvXHair`).
fn xhair(dp: &Dp, bm: &mut Bitmap, x: i32, y: i32) {
    let clip = dp.clip();
    for xx in clip.x..clip.right() {
        draw::xor_pixel(bm, &clip, dp.xor_n(), xx, y);
    }
    for yy in clip.y..clip.bottom() {
        if yy != y {
            draw::xor_pixel(bm, &clip, dp.xor_n(), x, yy);
        }
    }
}

/// The brush's box, for the rotate and bend modes (`invbrbox`).
fn brush_box(dp: &Dp, bm: &mut Bitmap, x: i32, y: i32) {
    let b = dp.cur_brush();
    draw::xor_frame(
        bm,
        &dp.clip(),
        dp.xor_n(),
        Rect::new(x - b.xoffs, y - b.yoffs, b.w(), b.h()),
    );
}

/// The rotated outline of the brush, pinned at its corner (`XorRotB1`).
fn rot_box(dp: &Dp, bm: &mut Bitmap, x: i32, y: i32) {
    let b = dp.cur_brush();
    let (w, h) = (b.w() as f64, b.h() as f64);
    let (sn, cs) = dp.rot_sincos(x, y);
    let pin = dp.pin;
    let f = |v: f64| v.round() as i32;
    let p1 = (pin.0 + f(w * cs), pin.1 + f(w * sn));
    let p2 = (p1.0 + f(h * sn), p1.1 + f(-h * cs));
    let p3 = (pin.0 + f(h * sn), pin.1 + f(-h * cs));
    let (clip, n) = (dp.clip(), dp.xor_n());
    draw::xor_line(bm, &clip, n, pin, p1);
    draw::xor_line(bm, &clip, n, p1, p2);
    draw::xor_line(bm, &clip, n, p2, p3);
    draw::xor_line(bm, &clip, n, p3, pin);
}

/// The feedback the current mode shows (each mode's show procedures).
fn feedback(dp: &Dp, bm: &mut Bitmap) {
    if dp.show_pending(bm) {
        return;
    }
    let up = !dp.down;
    let p = dp.pnts;
    let (mx, my) = p[M];
    let clip = dp.clip();
    let n = dp.xor_n();
    match dp.imode {
        IMode::Shade | IMode::Draw | IMode::AirBrush => {
            if up {
                show_brush(dp, bm, mx, my)
            }
        }
        IMode::Vect | IMode::Curve1 | IMode::Poly => {
            if up {
                show_brush(dp, bm, mx, my)
            } else {
                dp.feedback_op(bm, Op::Vec, &p, false)
            }
        }
        IMode::Curve2 => dp.feedback_op(bm, Op::Crv, &p, false),
        IMode::Rect | IMode::Circ | IMode::Oval => {
            if up {
                show_brush(dp, bm, mx, my);
                xhair(dp, bm, mx, my);
            } else {
                let op = match dp.imode {
                    IMode::Rect => Op::FrBox,
                    IMode::Circ => Op::Cir,
                    _ => Op::Oval,
                };
                dp.feedback_op(bm, op, &p, false);
            }
        }
        IMode::FRect | IMode::FCirc | IMode::FOval => {
            if up {
                xhair(dp, bm, mx, my);
            } else {
                let op = match dp.imode {
                    IMode::FRect => Op::FilBox,
                    IMode::FCirc => Op::FCir,
                    _ => Op::FOval,
                };
                dp.feedback_op(bm, op, &p, false);
            }
        }
        IMode::SelBrush => match dp.pickup {
            Pickup::Rect if !up => draw::xor_frame(bm, &clip, n, dp.sel_box()),
            Pickup::Lasso if !dp.lasso.is_empty() => {
                for w in dp.lasso.windows(2) {
                    draw::xor_line(bm, &clip, n, w[0], w[1]);
                }
                let last = *dp.lasso.last().unwrap();
                if last != (mx, my) {
                    draw::xor_line(bm, &clip, n, last, (mx, my));
                }
            }
            _ => xhair(dp, bm, mx, my),
        },
        IMode::MagSpec => draw::xor_frame(bm, &clip, n, dp.mag_spec_box()),
        IMode::SymCent => xhair(dp, bm, mx, my),
        IMode::Text1 | IMode::Text2 => {
            let (cw, ch) = dp.char_size();
            let asc = dp.char_ascent();
            if up && dp.text.active {
                if (dp.text.blink / 20).is_multiple_of(2) {
                    let r = Rect::new(dp.text.x, dp.text.y - asc, cw, ch);
                    draw::xor_frame(bm, &clip, n, r);
                }
            } else if up || dp.down {
                let r = Rect::new(mx, my - asc, cw, ch);
                draw::xor_frame(bm, &clip, n, r);
            }
        }
        IMode::GridSpec => {
            let (tx, ty) = dp.tgrid;
            let (ox, oy) = dp.grorg;
            for i in 0..5 {
                draw::xor_line(bm, &clip, n, (ox, oy + i * ty), (ox + 4 * tx, oy + i * ty));
                draw::xor_line(bm, &clip, n, (ox + i * tx, oy), (ox + i * tx, oy + 4 * ty));
            }
        }
        IMode::StrBrush | IMode::ShrBrush => show_brush(dp, bm, mx, my),
        IMode::RotBrush => {
            if up {
                show_brush(dp, bm, mx, my);
                brush_box(dp, bm, mx, my);
            } else {
                rot_box(dp, bm, mx, my);
            }
        }
        IMode::HBend | IMode::VBend => {
            if up {
                show_brush(dp, bm, mx, my);
                brush_box(dp, bm, mx, my);
            } else {
                let q = dp.bend_points(mx, my);
                let horiz = dp.imode == IMode::HBend;
                let o = if horiz {
                    (dp.cur_brush().w() - 1, 0)
                } else {
                    (0, dp.cur_brush().h() - 1)
                };
                let off = |pt: (i32, i32)| (pt.0 - o.0, pt.1 - o.1);
                draw::xor_line(bm, &clip, n, off(q[0]), q[0]);
                draw::xor_line(bm, &clip, n, off(q[2]), q[2]);
                draw::xor_curve(bm, &clip, n, q[0], q[1], q[2]);
                draw::xor_curve(bm, &clip, n, off(q[0]), off(q[1]), off(q[2]));
            }
        }
        IMode::SizePen => {
            let (pen, (x, y)) = dp.size_preview();
            let mut ps = dp.ps.clone();
            ps.mode = PaintMode::Color;
            ps.erasing = false;
            ps.painting = false;
            ps.paint_brush(bm, &clip, &pen, x, y);
        }
        IMode::Poly2 => {
            if up {
                draw::xor_line(bm, &clip, n, p[PE], p[M]);
            } else {
                dp.feedback_op(bm, Op::ChVec, &p, false);
            }
        }
        IMode::FPoly => {
            if up {
                draw::xor_pixel(bm, &clip, n, mx, my);
            } else {
                draw::xor_line(bm, &clip, n, p[S], p[M]);
            }
        }
        IMode::FPoly2 => {
            for w in dp.poly.windows(2) {
                draw::xor_line(bm, &clip, n, w[0], w[1]);
            }
            draw::xor_line(bm, &clip, n, p[PE], p[M]);
        }
        IMode::Fill | IMode::ReadPix | IMode::Null | IMode::GetFPat => {}
    }
    let _ = E;

    // Symmetry: the other positions in XOR (`SymShowOb`).
    let flag = if up { SYMUP } else { SYMDN };
    if dp.sym.on && dp.flags & flag != 0 && dp.flags & NOSYM == 0 {
        let thin = dp.flags & NOBR != 0 || dp.pen == 0;
        let b = dp.cur_brush().clone();
        for set in dp.sym.positions(&[p[M]], dp.fmt.aspect()).iter().skip(1) {
            let (x, y) = set[0];
            xor_brush(dp, bm, &b, x, y, thin);
        }
    }
}

/// The system pointer to show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pointer {
    Arrow,
    Cross,
    Fill,
    Wait,
    Move,
    Hidden,
    /// Over a view that a drag would move, and moving it.
    Grab,
    Grabbing,
}

pub fn pointer(dp: &Dp) -> Pointer {
    if dp.busy {
        return Pointer::Wait;
    }
    let (x, y) = dp.pointer;
    if dp.capture == Some(Capture::Pan) {
        return Pointer::Grabbing;
    }
    let pane_capture = matches!(dp.capture, Some(Capture::Pane(_)));
    let in_pane = dp.requester.is_none()
        && !dp.menu.open
        && (dp.capture.is_none() || pane_capture)
        && (pane_capture || (dp.pane_at(x, y).is_some() && !crate::input::on_scrollbar(dp, x, y)));
    if !in_pane {
        return Pointer::Arrow;
    }
    if dp.pan_ready() && !pane_capture {
        return Pointer::Grab;
    }
    let paint = if dp.paint_curs_on {
        Pointer::Cross
    } else {
        Pointer::Hidden
    };
    match dp.imode.desc().cursor {
        Cursor::Default | Cursor::Cross | Cursor::Pick => paint,
        Cursor::Fill => Pointer::Fill,
        Cursor::Zzz => Pointer::Wait,
        Cursor::Size => Pointer::Move,
    }
}

/// The status bar: paint mode, pointer position, picture size and name.
fn status_bar(s: &mut Screen, dp: &Dp) {
    let (w, h) = (s.w(), s.bm.h);
    let r = Rect::new(0, h - STATUS_H, w, STATUS_H);
    s.fill_rect(r, BAR);
    s.fill_rect(Rect::new(0, r.y, w, 1), BORDER);
    let base = r.y + (STATUS_H + crate::text::ASCENT) / 2 - 1;
    let mode = dpaint_engine::PaintMode::from_index(dp.user_mode).name();
    let mut x = 10;
    if let Some(h) = dp.move_hint().or_else(|| dp.mixer_hint()) {
        s.text(h, x, base, TEXT);
        return;
    }
    x += s.text(&format!("Mode: {mode}"), x, base, TEXT) + 24;
    if dp.n_frames() > 1 {
        let f = format!("Frame {} / {}", dp.anim.cur + 1, dp.n_frames());
        x += s.text(&f, x, base, TEXT) + 24;
    }
    x += s.text(&format!("{}%", dp.zoom_percent()), x, base, TEXT) + 24;
    if dp.mag_on {
        x += s.text(&format!("Magnifier {}×", dp.mag_n), x, base, TEXT) + 24;
    }
    if dp.persp_on {
        let p = &dp.persp;
        x += s.text(
            &format!("Perspective {:.0}°, {:.0}°, {:.0}°", p.rx, p.ry, p.rz),
            x,
            base,
            TEXT,
        ) + 24;
    }
    if dp.imode == IMode::SelBrush {
        x += s.text(&format!("Pick up: {}", dp.pickup.name()), x, base, TEXT) + 24;
    }
    if let Some((cx, cy)) = dp.coords.filter(|_| dp.inside) {
        let label = if dp.down { "Size" } else { "Position" };
        s.text(&format!("{label}: {cx}, {cy}"), x, base, TEXT);
    }
    x += 150;
    x += s.text(
        &if dp.rgb {
            format!("{} × {}, RGB", dp.canvas.w, dp.canvas.h)
        } else {
            format!("{} × {}, {} colors", dp.canvas.w, dp.canvas.h, dp.n_colors)
        },
        x,
        base,
        TEXT,
    ) + 24;
    // The effects that are on (DeluxePaint V's title-bar letters).
    let mut fx: Vec<String> = Vec::new();
    if dp.stencil_painting {
        fx.push("Painting stencil".into());
    } else if dp.stencil.is_some() && dp.stencil_on {
        fx.push("Stencil".into());
    }
    if dp.fixed_bg.is_some() {
        fx.push("Fixed background".into());
    }
    if dp.process_on {
        fx.push(format!("{:?}", dp.process));
    }
    if dp.translucent_on {
        fx.push(format!("Translucent {}%", dp.translucency));
    }
    if dp.aa != dpaint_engine::paint::AntiAlias::None {
        fx.push(format!("Anti-alias {:?}", dp.aa));
    }
    if !fx.is_empty() {
        s.text(&fx.join(" · "), x, base, ACCENT);
    }
    let name = dp.doc_name();
    let nw = crate::text::width(&name);
    s.text(&name, w - nw - 10, base, DISABLED);
}

/// The picture in the painting view at its zoom, over the screen rect r
/// (`pic_screen_rect`).
fn show_view(s: &mut Screen, dp: &Dp, disp: &Bitmap, r: Rect) {
    let mp = dp.main_pane();
    let (up, down) = dp.zoom_ratio();
    let (ox, oy) = (r.x - mp.x, r.y - mp.y);
    let pic = |sx: i32, sy: i32| {
        (
            dp.src_pos.0 + ((ox + sx) * down).div_euclid(up),
            dp.src_pos.1 + ((oy + sy) * down).div_euclid(up),
        )
    };
    let stencil = dp.shown_stencil();
    // The LightTable's layers, shown in the picture's background.
    let lt = &dp.anim.lt;
    let layers: Vec<(&Bitmap, i32)> = if lt.on {
        lt.layers
            .iter()
            .filter(|l| l.on)
            .filter_map(|l| {
                let f = dp.layer_frame(l)?;
                (f.w == disp.w && f.h == disp.h).then_some((f, if lt.dim { l.dim } else { 0 }))
            })
            .collect()
    } else {
        Vec::new()
    };
    if down > 1 || !layers.is_empty() || dp.rgb {
        // In true color: zoomed out, each screen pixel averages the
        // picture pixels under it; the LightTable dims its layers.
        let cols = dp.display_colors();
        let rgb = dp.rgb;
        let shown = |p: Pixel| if rgb { p & 0xffffff } else { cols[p as usize] };
        let bg = dp.ps.bg;
        let color = |x: i32, y: i32| {
            let c = disp.get(x, y);
            if c == bg {
                let i = (y * disp.w + x) as usize;
                for &(f, dim) in &layers {
                    let p = f.pixels[i];
                    if p != bg {
                        return crate::anim::dim_rgb(shown(p), dim, shown(bg));
                    }
                }
            }
            shown(c)
        };
        let mut px = vec![0u32; (r.w * r.h) as usize];
        for y in 0..r.h {
            for x in 0..r.w {
                let (cx, cy) = pic(x, y);
                let (mut rr, mut gg, mut bb, mut n, mut st) = (0u32, 0u32, 0u32, 0u32, 0u32);
                for yy in cy..(cy + down).min(disp.h) {
                    for xx in cx..(cx + down).min(disp.w) {
                        let c = color(xx, yy);
                        rr += c >> 16 & 255;
                        gg += c >> 8 & 255;
                        bb += c & 255;
                        n += 1;
                        if stencil.is_some_and(|m| m.get(xx, yy) != 0) {
                            st += 1;
                        }
                    }
                }
                let n = n.max(1);
                let (mut rr, mut gg, mut bb) = (rr / n, gg / n, bb / n);
                if st > 0 {
                    // Protected pixels tinted toward the stencil's pink.
                    let w = 128 * st / n;
                    let mix = |a: u32, b: u32| (a * (256 - w) + b * w) / 256;
                    (rr, gg, bb) = (mix(rr, 0xff), mix(gg, 0x5f), mix(bb, 0xa0));
                }
                px[(y * r.w + x) as usize] = rr << 16 | gg << 8 | bb;
            }
        }
        if up >= 8 && dp.pixel_grid {
            for y in 0..r.h {
                for x in 0..r.w {
                    if (ox + x).rem_euclid(up) == 0 || (oy + y).rem_euclid(up) == 0 {
                        px[(y * r.w + x) as usize] = 0x8a8a8a;
                    }
                }
            }
        }
        s.picture(r, px);
        // The scroll bars stay in front of it.
        for (track, _) in dp.scrollbars().iter().flatten() {
            s.begin_layer(*track);
        }
        return;
    }
    let (sx0, sy0) = pic(0, 0);
    s.magnify(disp, sx0, sy0, r, up, up, WORKSPACE);
    if let Some(st) = stencil {
        // Protected pixels in a half-tone (Stencil ▸ Show and Paint).
        for y in 0..r.h {
            for x in 0..r.w {
                let (cx, cy) = pic(x, y);
                if (r.x + x + r.y + y) & 1 == 0 && st.get(cx, cy) != 0 {
                    s.bm.set(r.x + x, r.y + y, crate::screen::STENCIL);
                }
            }
        }
    }
    if up >= 8 && dp.pixel_grid {
        // Lines between the pixels.
        let first = |o: i32| (up - o.rem_euclid(up)) % up;
        let mut x = first(ox);
        while x < r.w {
            s.fill_rect(Rect::new(r.x + x, r.y, 1, r.h), PIXGRID);
            x += up;
        }
        let mut y = first(oy);
        while y < r.h {
            s.fill_rect(Rect::new(r.x, r.y + y, r.w, 1), PIXGRID);
            y += up;
        }
    }
}

/// Composes the whole window.
pub fn compose(dp: &Dp, s: &mut Screen) {
    s.resize(dp.sw(), dp.sh());
    s.clear();
    let mut disp = dp.canvas.clone();
    let show_fb = dp.inside && dp.requester.is_none() && !dp.menu.open && !dp.busy;
    if show_fb && !dp.move_showing() {
        feedback(dp, &mut disp);
    }
    crate::movereq::overlay(dp, &mut disp);
    if let Some(bm) = dp.cam_display() {
        disp = bm;
    }
    // The picture in its view, on a dark workspace.
    let mp = dp.main_pane();
    s.fill_rect(dp.main_box(), WORKSPACE);
    if let Some(r) = dp.pic_screen_rect() {
        s.fill_rect(
            Rect::new(r.x + 2, r.y + 2, r.w, r.h).intersect(&mp).unwrap_or_default(),
            DARK,
        );
        show_view(s, dp, &disp, r);
    }
    for (track, thumb) in dp.scrollbars().iter().flatten() {
        s.fill_rect(*track, DARK);
        let held = matches!(dp.capture, Some(Capture::Scroll { .. }));
        s.fill_rect(
            Rect::new(thumb.x + 1, thumb.y + 1, thumb.w - 2, thumb.h - 2),
            if held { DISABLED } else { SHADOW },
        );
    }
    if dp.mag_on {
        let mb = dp.main_box();
        let div = Rect::new(mb.w / 3, mb.y, DIV_W, mb.h);
        s.fill_rect(div, FACE);
        s.fill_rect(Rect::new(div.x, div.y, 1, div.h), BORDER);
        s.fill_rect(Rect::new(div.right() - 1, div.y, 1, div.h), BORDER);
        let gp = dp.mag_pane();
        let magnify = if dp.rgb { Screen::magnify_rgb } else { Screen::magnify };
        magnify(
            s,
            &disp,
            dp.mag_pos.0,
            dp.mag_pos.1,
            gp,
            dp.mag_n,
            dp.mag_n,
            WORKSPACE,
        );
    }
    if dp.cp_showing {
        panel::draw(s, dp);
    }
    crate::strip::draw(s, dp);
    if dp.status_showing {
        status_bar(s, dp);
    }
    crate::mixer::draw(s, dp);
    let g = menus::geometry(&dp.menus);
    menus::draw(s, &dp.menus, &g, &dp.menu);
    requesters::draw(s, dp);
    crate::tips::draw(s, dp);
}
