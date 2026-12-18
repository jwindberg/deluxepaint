//! Geometric primitives (GEOM.C, CONIC.C, POLYF.C): each walks its pixels
//! and calls a function for every point or horizontal span, so the caller
//! decides how a point is painted (a dot, the brush, XOR feedback).

/// Bresenham's line from (x1,y1) to (x2,y2), both ends included
/// (`PLineWith`).
pub fn line(x1: i32, y1: i32, x2: i32, y2: i32, mut f: impl FnMut(i32, i32)) {
    let (mut dx, mut dy) = (x2 - x1, y2 - y1);
    let xinc = if dx < 0 {
        dx = -dx;
        -1
    } else {
        1
    };
    let yinc = if dy < 0 {
        dy = -dy;
        -1
    } else {
        1
    };
    let (mut x, mut y) = (x1, y1);
    f(x, y);
    if dx > dy {
        let incr1 = 2 * dy;
        let mut del = incr1 - dx;
        let incr2 = del - dx;
        for _ in 0..dx {
            x += xinc;
            if del < 0 {
                del += incr1
            } else {
                y += yinc;
                del += incr2
            }
            f(x, y);
        }
    } else {
        let incr1 = 2 * dx;
        let mut del = incr1 - dy;
        let incr2 = del - dy;
        for _ in 0..dy {
            y += yinc;
            if del < 0 {
                del += incr1
            } else {
                x += xinc;
                del += incr2
            }
            f(x, y);
        }
    }
}

/// Calls `f` for (x,y) mirrored into all four quadrants around the center,
/// without repeating points on the axes (`quadpts`).
fn quad(xc: i32, yc: i32, x: i32, y: i32, f: &mut impl FnMut(i32, i32)) {
    f(xc + x, yc + y);
    if y != 0 {
        f(xc + x, yc - y);
    }
    if x != 0 {
        f(xc - x, yc + y);
        if y != 0 {
            f(xc - x, yc - y);
        }
    }
}

/// One quadrant of an ellipse with semi-axes a and b, from (0,b) to (a,0),
/// each step a king's move.
fn quadrant(a: i32, b: i32, mut f: impl FnMut(i32, i32)) {
    if a == 0 {
        for y in (0..=b).rev() {
            f(0, y);
        }
        return;
    }
    if b == 0 {
        for x in 0..=a {
            f(x, 0);
        }
        return;
    }
    let (a2, b2) = (a as i64 * a as i64, b as i64 * b as i64);
    let (mut x, mut y) = (0i64, b as i64);
    // Region 1: slope > -1.
    let mut d1 = b2 - a2 * b as i64 + a2 / 4;
    let (mut dx, mut dy) = (2 * b2 * x, 2 * a2 * y);
    while dx < dy {
        f(x as i32, y as i32);
        if d1 < 0 {
            x += 1;
            dx += 2 * b2;
            d1 += dx + b2;
        } else {
            x += 1;
            y -= 1;
            dx += 2 * b2;
            dy -= 2 * a2;
            d1 += dx - dy + b2;
        }
    }
    // Region 2.
    let mut d2 = b2 * (2 * x + 1) * (2 * x + 1) / 4 + a2 * (y - 1) * (y - 1) - a2 * b2;
    while y >= 0 {
        f(x as i32, y as i32);
        if d2 > 0 {
            y -= 1;
            dy -= 2 * a2;
            d2 += a2 - dy;
        } else {
            y -= 1;
            x += 1;
            dx += 2 * b2;
            dy -= 2 * a2;
            d2 += dx - dy + a2;
        }
    }
}

/// The outline of an ellipse centered at (xc,yc) (`PEllpsWith`; a circle
/// is an ellipse with a == b).
pub fn ellipse(xc: i32, yc: i32, a: i32, b: i32, mut f: impl FnMut(i32, i32)) {
    let (a, b) = (a.abs(), b.abs());
    let mut last = None;
    quadrant(a, b, |x, y| {
        if last != Some((x, y)) {
            quad(xc, yc, x, y, &mut f);
            last = Some((x, y));
        }
    });
}

/// The half-widths of a filled ellipse, row by row from y = 0 to b.
fn half_widths(a: i32, b: i32) -> Vec<i32> {
    let mut widths = vec![0; b as usize + 1];
    quadrant(a, b, |x, y| {
        let w = &mut widths[y as usize];
        *w = (*w).max(x);
    });
    widths
}

/// A filled ellipse as horizontal spans: `span(x, y, width)`
/// (`PFillEllps`).
pub fn fill_ellipse(xc: i32, yc: i32, a: i32, b: i32, mut span: impl FnMut(i32, i32, i32)) {
    let (a, b) = (a.abs(), b.abs());
    for (y, &x) in half_widths(a, b).iter().enumerate() {
        let y = y as i32;
        span(xc - x, yc + y, 2 * x + 1);
        if y != 0 {
            span(xc - x, yc - y, 2 * x + 1);
        }
    }
}

/// A conic curve from (x0,y0) to (x2,y2) whose tangents at the ends meet at
/// (x1,y1) (`PCurve`): here the parabola, a quadratic Bézier, walked one
/// connected pixel at a time.
pub fn curve(x0: i32, y0: i32, x1: i32, y1: i32, x2: i32, y2: i32, mut f: impl FnMut(i32, i32)) {
    let len = ((x1 - x0).abs() + (y1 - y0).abs() + (x2 - x1).abs() + (y2 - y1).abs()).max(1);
    let steps = len * 2;
    let mut last = (x0, y0);
    f(x0, y0);
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let u = 1.0 - t;
        let px = u * u * x0 as f64 + 2.0 * u * t * x1 as f64 + t * t * x2 as f64;
        let py = u * u * y0 as f64 + 2.0 * u * t * y1 as f64 + t * t * y2 as f64;
        let p = (px.round() as i32, py.round() as i32);
        if p != last {
            // Fill any gap so the curve stays connected.
            let mut first = true;
            line(last.0, last.1, p.0, p.1, |x, y| {
                if !first {
                    f(x, y);
                }
                first = false;
            });
            last = p;
        }
    }
}

/// Fills a polygon by the even-odd rule, calling `span(x, y, width)` for
/// each run of pixels whose centers are inside, and for its edges, as the
/// Amiga's area fill includes the outline (`mFillPoly`). Spans may overlap.
pub fn fill_polygon(points: &[(i32, i32)], mut span: impl FnMut(i32, i32, i32)) {
    for i in 0..points.len() {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        line(a.0, a.1, b.0, b.1, |x, y| span(x, y, 1));
    }
    if points.len() < 3 {
        return;
    }
    let ymin = points.iter().map(|p| p.1).min().unwrap();
    let ymax = points.iter().map(|p| p.1).max().unwrap();
    let mut xs: Vec<f64> = Vec::new();
    for y in ymin..=ymax {
        let fy = y as f64 + 0.5;
        xs.clear();
        for i in 0..points.len() {
            let (ax, ay) = points[i];
            let (bx, by) = points[(i + 1) % points.len()];
            let (ay, by) = (ay as f64 + 0.5, by as f64 + 0.5);
            if (ay <= fy) != (by <= fy) {
                let t = (fy - ay) / (by - ay);
                xs.push(ax as f64 + 0.5 + t * (bx - ax) as f64);
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for pair in xs.chunks(2) {
            if let [l, r] = pair {
                let x1 = (l - 0.5).ceil() as i32;
                let x2 = (r - 0.5).floor() as i32;
                if x2 >= x1 {
                    span(x1, y, x2 - x1 + 1);
                }
            }
        }
    }
}

/// Integer distance (DISTANCE.C): the length of (dx, dy), rounded.
pub fn distance(dx: i32, dy: i32) -> i32 {
    ((dx as f64).hypot(dy as f64)).round() as i32
}
