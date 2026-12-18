//! The tool panel's icons as small SVG drawings on a 24-unit grid, drawn
//! anti-aliased at the display's resolution (they replace the original's
//! 11-pixel bitmaps). Rendered icons are cached by document and size.

use std::cell::RefCell;
use std::collections::HashMap;

use dpaint_engine::Rect;
use resvg::{tiny_skia, usvg};

thread_local! {
    static CACHE: RefCell<HashMap<(String, u32, u32), Option<tiny_skia::Pixmap>>> =
        RefCell::new(HashMap::new());
}

fn render(svg: &str, w: u32, h: u32) -> Option<tiny_skia::Pixmap> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
    let mut pm = tiny_skia::Pixmap::new(w, h)?;
    let size = tree.size();
    let t = tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(&tree, t, &mut pm.as_mut());
    Some(pm)
}

/// Draws an icon over r (logical pixels) into the physical buffer,
/// blending by its coverage, where `visible` allows.
pub fn composite(
    svg: &str,
    r: Rect,
    buf: &mut [u32],
    pw: usize,
    ph: usize,
    scale: u32,
    visible: &dyn Fn(i32, i32) -> bool,
) {
    let s = scale as i32;
    let (w, h) = ((r.w * s).max(1) as u32, (r.h * s).max(1) as u32);
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 512 {
            c.clear();
        }
        let pm = c
            .entry((svg.to_string(), w, h))
            .or_insert_with(|| render(svg, w, h));
        let Some(pm) = pm else { return };
        for y in 0..h as i32 {
            let py = r.y * s + y;
            if py < 0 || py as usize >= ph {
                continue;
            }
            for x in 0..w as i32 {
                let px = r.x * s + x;
                if px < 0 || px as usize >= pw || !visible(px / s, py / s) {
                    continue;
                }
                let p = pm.pixel(x as u32, y as u32).unwrap();
                let a = p.alpha() as u32;
                if a == 0 {
                    continue;
                }
                let d = &mut buf[py as usize * pw + px as usize];
                // Premultiplied source over the opaque destination.
                let mix = |src: u8, dst: u32| (src as u32 + dst * (255 - a) / 255).min(255);
                let (dr, dg, db) = ((*d >> 16) & 255, (*d >> 8) & 255, *d & 255);
                *d = (mix(p.red(), dr) << 16) | (mix(p.green(), dg) << 8) | mix(p.blue(), db);
            }
        }
    });
}

/// An SVG document on the 24-unit grid.
pub fn doc(body: &str) -> String {
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24'>{body}</svg>"
    )
}

/// Line work in color c.
fn stroke(c: &str, body: &str) -> String {
    format!(
        "<g fill='none' stroke='{c}' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'>{body}</g>"
    )
}

fn dots(c: &str, pts: &[(f32, f32, f32)]) -> String {
    pts.iter()
        .map(|(x, y, r)| format!("<circle cx='{x}' cy='{y}' r='{r}' fill='{c}'/>"))
        .collect()
}

/// The four shape tools' outlines, in tool order (rectangle, circle,
/// ellipse, polygon).
fn shape(i: usize) -> &'static str {
    match i {
        0 => "<rect x='4.5' y='4.5' width='15' height='15' rx='1.2'/>",
        1 => "<circle cx='12' cy='12' r='7.8'/>",
        2 => "<ellipse cx='12' cy='12' rx='9' ry='5.6'/>",
        _ => "<path d='M12 3.8L20.2 9.9L17.1 19.6H6.9L3.8 9.9Z'/>",
    }
}

/// Which half of a shape button is chosen.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Half {
    None,
    Outline,
    Filled,
}

/// A shape button: the outline above the diagonal, the filled shape below
/// it. The chosen half, if any, is lit (`accent` behind, `lit` in front).
pub fn shape_button(i: usize, fg: &str, half: Half, accent: &str, lit: &str, line: &str) -> String {
    let (ul_bg, ul_fg) = if half == Half::Outline { (Some(accent), lit) } else { (None, fg) };
    let (lr_bg, lr_fg) = if half == Half::Filled { (Some(accent), lit) } else { (None, fg) };
    let bg = |b: Option<&str>, pts: &str| {
        b.map_or(String::new(), |c| format!("<polygon points='{pts}' fill='{c}'/>"))
    };
    doc(&format!(
        "<defs><clipPath id='ul'><polygon points='0,0 24,0 0,24'/></clipPath>\
         <clipPath id='lr'><polygon points='24,0 24,24 0,24'/></clipPath></defs>\
         {}{}\
         <g clip-path='url(#ul)'>{}</g>\
         <g clip-path='url(#lr)'><g fill='{lr_fg}' stroke='{lr_fg}' stroke-width='1.8' stroke-linejoin='round'>{}</g></g>\
         <path d='M23 1L1 23' stroke='{line}' stroke-width='0.8'/>",
        bg(ul_bg, "0,0 24,0 0,24"),
        bg(lr_bg, "24,0 24,24 0,24"),
        stroke(ul_fg, shape(i)),
        shape(i),
    ))
}

/// The zoom tool: a magnifier with a plus, or a minus.
pub fn zoom(plus: bool, c: &str) -> String {
    let bar = if plus { "M8 10.5h5M10.5 8v5" } else { "M8 10.5h5" };
    doc(&stroke(
        c,
        &format!("<circle cx='10.5' cy='10.5' r='6'/><path d='M15 15l5 5{bar}'/>"),
    ))
}

/// The animation strip's icons, by name.
pub fn anim(name: &str, c: &str) -> String {
    let fill = |d: &str| format!("<path d='{d}' fill='{c}'/>");
    let body = match name {
        "first" => format!("{}{}", stroke(c, "<path d='M6 5v14'/>"), fill("M19 5v14L8 12z")),
        "prev" => fill("M17 5v14L6 12z"),
        "play" => fill("M7 5v14l12-7z"),
        "stop" => fill("M6.5 6.5h11v11h-11z"),
        "next" => fill("M7 5v14l11-7z"),
        "last" => format!("{}{}", stroke(c, "<path d='M18 5v14'/>"), fill("M5 5v14l11-7z")),
        "pingpong" => stroke(
            c,
            "<path d='M5 9h12l-3-3M19 15H7l3 3'/>",
        ),
        "plus" => stroke(c, "<path d='M12 5v14M5 12h14'/>"),
        "minus" => stroke(c, "<path d='M5 12h14'/>"),
        // The LightTable: a light bulb.
        _ => stroke(
            c,
            "<path d='M9 17.5h6M10 20.5h4M8.8 14.5c-1.6-1.2-2.8-3-2.8-5a6 6 0 0 1 12 0c0 2-1.2 3.8-2.8 5v2.9H8.8z'/>",
        ),
    };
    doc(&body)
}

/// A tool button's icon in color c, by button number (`ACT_BM`'s order).
/// The shape buttons (6 to 9) are drawn by `shape_button`.
pub fn tool(i: usize, c: &str) -> String {
    let body = match i {
        // Dotted freehand.
        0 => dots(
            c,
            &[
                (3.5, 17.0, 1.4),
                (6.5, 12.5, 1.4),
                (10.0, 10.5, 1.4),
                (13.5, 12.0, 1.4),
                (17.0, 12.5, 1.4),
                (20.0, 8.5, 1.4),
            ],
        ),
        // Freehand.
        1 => stroke(c, "<path d='M3 17c2.5-5 4.5-8 6.5-7s0.5 6 3.5 6s4-7 8-9.5'/>"),
        // Straight line.
        2 => format!(
            "{}{}",
            stroke(c, "<path d='M5.5 18.5L18.5 5.5'/>"),
            dots(c, &[(5.0, 19.0, 2.0), (19.0, 5.0, 2.0)])
        ),
        // Curve.
        3 => format!(
            "{}{}",
            stroke(c, "<path d='M4.5 19C5 10 11 5.5 19.5 5'/>"),
            dots(c, &[(4.5, 19.0, 2.0), (19.5, 5.0, 2.0)])
        ),
        // Fill: a tipped paint bucket and a drop.
        4 => format!(
            "{}<path d='M20 13.5c1.3 1.9 1.9 3.1 1.9 4a1.9 1.9 0 0 1-3.8 0c0-.9.6-2.1 1.9-4z' fill='{c}'/>",
            stroke(
                c,
                "<path d='M11.5 3.5L19 11l-7 7a1.6 1.6 0 0 1-2.2 0L4.5 12.7a1.6 1.6 0 0 1 0-2.2z'/>\
                 <path d='M8.5 2.5l3 3M4.8 11.3H19'/>"
            )
        ),
        // Airbrush: a spray can and its mist.
        5 => format!(
            "{}{}",
            stroke(
                c,
                "<rect x='4.5' y='10.5' width='9' height='10' rx='1.6'/><path d='M7 10.5V7.5h4v3M9 7.5V5.5'/>"
            ),
            dots(
                c,
                &[
                    (16.0, 5.0, 1.0),
                    (19.0, 3.5, 0.9),
                    (19.5, 7.0, 1.0),
                    (16.5, 9.0, 0.9),
                    (21.5, 10.0, 0.8),
                    (21.5, 4.8, 0.8),
                ]
            )
        ),
        6..=9 => stroke(c, shape(i - 6)),
        // Brush selector: a marquee.
        10 => format!(
            "<rect x='4' y='4' width='16' height='16' rx='1' fill='none' stroke='{c}' \
             stroke-width='1.8' stroke-dasharray='3.2 2.4' stroke-linecap='round'/>"
        ),
        // Text.
        11 => stroke(c, "<path d='M6 19.5L12 4.5L18 19.5M8.4 14h7.2'/>"),
        // Grid.
        12 => stroke(
            c,
            "<rect x='4' y='4' width='16' height='16' rx='1.2'/><path d='M9.3 4v16M14.7 4v16M4 9.3h16M4 14.7h16'/>",
        ),
        // Symmetry: spokes around a center.
        13 => format!(
            "{}{}",
            stroke(
                c,
                "<path d='M12 4.5v15M5.5 8.25l13 7.5M5.5 15.75l13-7.5' stroke-width='1.4'/>"
            ),
            dots(
                c,
                &[
                    (12.0, 12.0, 2.0),
                    (12.0, 3.5, 1.5),
                    (12.0, 20.5, 1.5),
                    (4.6, 7.75, 1.5),
                    (19.4, 16.25, 1.5),
                    (4.6, 16.25, 1.5),
                    (19.4, 7.75, 1.5),
                ]
            )
        ),
        // Magnifier.
        14 => stroke(c, "<circle cx='10.5' cy='10.5' r='6'/><path d='M15 15l5 5'/>"),
        // Eraser: a block tilted on its edge, and the line it leaves.
        18 => stroke(
            c,
            "<path d='M14.2 3.8l6 6a1.4 1.4 0 0 1 0 2L12 20H7.5l-3.7-3.7a1.4 1.4 0 0 1 0-2L12.2 3.8a1.4 1.4 0 0 1 2 0z'/>\
             <path d='M8.2 9.8l6 6M12 20h8.5'/>",
        ),
        // Hand: an open palm.
        19 => stroke(
            c,
            "<path d='M8 12.5V5.5a1.5 1.5 0 0 1 3 0V11M11 10.5V4a1.5 1.5 0 0 1 3 0v6.5M14 10.5V5.5a1.5 1.5 0 0 1 3 0V13\
             M17 9.5a1.5 1.5 0 0 1 3 0V15c0 3.6-2.6 6-6 6h-1.4c-2 0-3.3-.8-4.5-2.2L4.6 14.6a1.5 1.5 0 0 1 2.2-2L8 13.8'/>",
        ),
        // Undo.
        16 => stroke(c, "<path d='M9 13.5L4.5 9L9 4.5'/><path d='M4.5 9h10a5 5 0 0 1 0 10H11'/>"),
        // Clear: a trash can.
        _ => stroke(
            c,
            "<path d='M4 7h16M9.5 7V4.5h5V7M6.5 7l.9 12.5a1 1 0 0 0 1 .9h7.2a1 1 0 0 0 1-.9L17.5 7M10.3 10.5v6M13.7 10.5v6'/>",
        ),
    };
    doc(&body)
}

/// The Brush Selector's icon for its pickup shape: a marquee, a lasso or
/// a magic wand.
pub fn selector(p: crate::dp::Pickup, c: &str) -> String {
    use crate::dp::Pickup;
    match p {
        Pickup::Rect => tool(10, c),
        Pickup::Lasso => doc(&format!(
            "<path d='M12 4.5c4.7 0 8 2.3 8 5.2s-3.3 5.1-8 5.1-8-2.3-8-5.1 3.3-5.2 8-5.2z' fill='none' stroke='{c}' \
             stroke-width='1.8' stroke-dasharray='3 2.2' stroke-linecap='round'/>\
             <path d='M7.5 14c-1 1.6-.6 3.2 1 3.8s1.8 1.8 1 3.2' fill='none' stroke='{c}' stroke-width='1.6' stroke-linecap='round'/>"
        )),
        Pickup::Wand => doc(&format!(
            "{}{}",
            stroke(c, "<path d='M4 20L14 10'/><path d='M17 3.5v3M17 10.5v3M13.5 7h-3M23.5 7h-3M14.6 4.6l1.4 1.4M19.4 4.6L18 6M19.4 9.4L18 8'/>"),
            dots(c, &[(17.0, 7.0, 1.3)])
        )),
    }
}

/// A pen in the pen menu: a round or square brush of about its size, the
/// one-pixel pen, or a dot spray.
pub fn pen(kind: i32, size: i32, c: &str) -> String {
    use dpaint_engine::brush::{DOT_B, ROUND_B, SQUARE_B};
    let body = match kind {
        ROUND_B => {
            let r = 1.5 + size as f32 * 1.6;
            format!("<circle cx='12' cy='12' r='{r}' fill='{c}'/>")
        }
        SQUARE_B => {
            let s = 2.0 + size as f32 * 2.6;
            let o = 12.0 - s / 2.0;
            format!("<rect x='{o}' y='{o}' width='{s}' height='{s}' rx='0.6' fill='{c}'/>")
        }
        DOT_B => {
            let spread = 4.0 + size as f32 * 2.5;
            let pts = [(-1.0, -0.6), (0.3, -1.0), (1.0, -0.2), (-0.6, 0.5), (0.6, 0.9), (0.0, 0.0), (-1.0, 1.0)];
            pts.iter()
                .map(|(dx, dy)| {
                    format!(
                        "<circle cx='{}' cy='{}' r='1.5' fill='{c}'/>",
                        12.0 + dx * spread,
                        12.0 + dy * spread
                    )
                })
                .collect()
        }
        // The one-pixel pen.
        _ => format!("<circle cx='12' cy='12' r='1.4' fill='{c}'/>"),
    };
    doc(&body)
}
