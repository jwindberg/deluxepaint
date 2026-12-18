//! Perspective (DeluxePaint V's Effect ▸ Perspective): the brush as a flat
//! plane in 3D, turned about its handle and seen from in front of the
//! perspective center. Screen x runs right, y down and z into the screen;
//! the eye is `dist` pixels in front of the screen, looking at `center`.

use crate::bitmap::Bitmap;
use crate::brush::Brush;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Persp {
    /// Rotations about the x, y and z axes, in degrees.
    pub rx: f32,
    pub ry: f32,
    pub rz: f32,
    /// How far behind the screen the brush's handle is.
    pub z: f32,
    /// The eye's distance from the screen: smaller means stronger
    /// foreshortening.
    pub dist: f32,
    /// The perspective center (the eye's line of sight) on the screen.
    pub center: (f32, f32),
}

type V3 = [f32; 3];

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The brush plane placed for a handle at a screen point: the handle in
/// 3D and the plane's x and y directions.
struct Frame {
    h: V3,
    a: V3,
    b: V3,
}

impl Persp {
    pub fn new(center: (f32, f32)) -> Self {
        Self {
            rx: 0.0,
            ry: 0.0,
            rz: 0.0,
            z: 0.0,
            dist: 800.0,
            center,
        }
    }

    /// Whether the brush lies flat on the screen at its own size.
    pub fn is_flat(&self) -> bool {
        self.rx.rem_euclid(360.0) == 0.0
            && self.ry.rem_euclid(360.0) == 0.0
            && self.rz.rem_euclid(360.0) == 0.0
            && self.z == 0.0
    }

    /// The rotation's columns: where the brush's x, y and z axes point
    /// (z, then y, then x rotation applied last to first: R = Rz·Ry·Rx).
    fn axes(&self) -> (V3, V3) {
        let (sx, cx) = self.rx.to_radians().sin_cos();
        let (sy, cy) = self.ry.to_radians().sin_cos();
        let (sz, cz) = self.rz.to_radians().sin_cos();
        // Rx·e: x axis unchanged; y axis to (0, cx, sx).
        let rot = |v: V3| -> V3 {
            let v = [v[0], v[1] * cx - v[2] * sx, v[1] * sx + v[2] * cx];
            let v = [v[0] * cy + v[2] * sy, v[1], -v[0] * sy + v[2] * cy];
            [v[0] * cz - v[1] * sz, v[0] * sz + v[1] * cz, v[2]]
        };
        (rot([1.0, 0.0, 0.0]), rot([0.0, 1.0, 0.0]))
    }

    fn frame(&self, at: (i32, i32)) -> Frame {
        let k = (self.dist + self.z) / self.dist;
        let h = [
            (at.0 as f32 - self.center.0) * k,
            (at.1 as f32 - self.center.1) * k,
            self.z,
        ];
        let (a, b) = self.axes();
        Frame { h, a, b }
    }

    /// The screen point a 3D point projects to, if it is in front of the
    /// eye.
    fn project(&self, p: V3) -> Option<(f32, f32)> {
        let d = self.dist + p[2];
        (d > 1.0).then(|| {
            (
                self.center.0 + p[0] * self.dist / d,
                self.center.1 + p[1] * self.dist / d,
            )
        })
    }

    /// The brush rectangle's four corners on screen, with the handle at
    /// `at`, or None when part of it is behind the eye.
    pub fn corners(&self, brush: &Brush, at: (i32, i32)) -> Option<[(f32, f32); 4]> {
        let f = self.frame(at);
        let (x0, y0) = (-brush.xoffs as f32, -brush.yoffs as f32);
        let (x1, y1) = (x0 + brush.w() as f32, y0 + brush.h() as f32);
        let pt = |u: f32, v: f32| {
            self.project([
                f.h[0] + u * f.a[0] + v * f.b[0],
                f.h[1] + u * f.a[1] + v * f.b[1],
                f.h[2] + u * f.a[2] + v * f.b[2],
            ])
        };
        Some([pt(x0, y0)?, pt(x1, y0)?, pt(x1, y1)?, pt(x0, y1)?])
    }

    /// The brush's axes through the handle on screen, for feedback: the
    /// ends of its x and y center lines.
    pub fn axis_lines(&self, brush: &Brush, at: (i32, i32)) -> Option<[(f32, f32); 4]> {
        let f = self.frame(at);
        let pt = |u: f32, v: f32| {
            self.project([
                f.h[0] + u * f.a[0] + v * f.b[0],
                f.h[1] + u * f.a[1] + v * f.b[1],
                f.h[2] + u * f.a[2] + v * f.b[2],
            ])
        };
        let (x0, y0) = (-brush.xoffs as f32, -brush.yoffs as f32);
        let (x1, y1) = (x0 + brush.w() as f32, y0 + brush.h() as f32);
        Some([pt(x0, 0.0)?, pt(x1, 0.0)?, pt(0.0, y0)?, pt(0.0, y1)?])
    }

    /// Where the ray through screen point (sx, sy) meets the brush plane,
    /// in brush pixels from its handle, if it meets it in front of the eye.
    fn hit(&self, f: &Frame, n: V3, sx: f32, sy: f32) -> Option<(f32, f32)> {
        let e = [0.0, 0.0, -self.dist];
        let d = [sx - self.center.0, sy - self.center.1, self.dist];
        let den = dot(n, d);
        if den.abs() < 1e-6 {
            return None;
        }
        let he = [f.h[0] - e[0], f.h[1] - e[1], f.h[2] - e[2]];
        let t = dot(n, he) / den;
        if t <= 0.0 {
            return None;
        }
        let q = [
            e[0] + t * d[0] - f.h[0],
            e[1] + t * d[1] - f.h[1],
            e[2] + t * d[2] - f.h[2],
        ];
        Some((dot(q, f.a), dot(q, f.b)))
    }
}

/// The largest brush perspective makes, either way.
const MAX_SIDE: i32 = 4096;

/// The brush as it looks turned in 3D with its handle at `at`: a new
/// brush, with its handle placed so that painting it at `at` puts it where
/// it belongs. None when it is edge-on or behind the eye.
pub fn perspective_brush(brush: &Brush, p: &Persp, at: (i32, i32)) -> Option<Brush> {
    if p.is_flat() {
        return Some(brush.clone());
    }
    let cs = p.corners(brush, at)?;
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (x, y) in cs {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let (bx, by) = (x0.floor() as i32, y0.floor() as i32);
    let (w, h) = (
        (x1.ceil() as i32 - bx).clamp(1, MAX_SIDE),
        (y1.ceil() as i32 - by).clamp(1, MAX_SIDE),
    );
    let f = p.frame(at);
    let n = cross(f.a, f.b);
    let mut pict = Bitmap::new(w, h, brush.xpcolor);
    let mut mask = vec![false; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = ((bx + x) as f32 + 0.5, (by + y) as f32 + 0.5);
            let Some((u, v)) = p.hit(&f, n, sx, sy) else { continue };
            let (ux, vy) = (
                (u + brush.xoffs as f32).floor() as i32,
                (v + brush.yoffs as f32).floor() as i32,
            );
            if ux < 0 || vy < 0 || ux >= brush.w() || vy >= brush.h() {
                continue;
            }
            let i = (vy * brush.w() + ux) as usize;
            if brush.mask[i] {
                pict.set(x, y, brush.pict.get(ux, vy));
                mask[(y * w + x) as usize] = true;
            }
        }
    }
    Some(Brush {
        pict,
        mask,
        xoffs: at.0 - bx,
        yoffs: at.1 - by,
        xpcolor: brush.xpcolor,
        is_pen: brush.is_pen,
    })
}

/// Fill Screen: the brush's plane tiled with it, over a w by h picture.
/// The result is a brush to paint with its corner at (0, 0).
pub fn perspective_fill(brush: &Brush, p: &Persp, at: (i32, i32), w: i32, h: i32) -> Brush {
    let f = p.frame(at);
    let n = cross(f.a, f.b);
    let (bw, bh) = (brush.w().max(1), brush.h().max(1));
    let mut pict = Bitmap::new(w, h, brush.xpcolor);
    let mut mask = vec![false; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let Some((u, v)) = p.hit(&f, n, x as f32 + 0.5, y as f32 + 0.5) else {
                continue;
            };
            let ux = ((u + brush.xoffs as f32).floor() as i32).rem_euclid(bw);
            let vy = ((v + brush.yoffs as f32).floor() as i32).rem_euclid(bh);
            if brush.mask[(vy * bw + ux) as usize] {
                pict.set(x, y, brush.pict.get(ux, vy));
                mask[(y * w + x) as usize] = true;
            }
        }
    }
    Brush {
        pict,
        mask,
        xoffs: 0,
        yoffs: 0,
        xpcolor: brush.xpcolor,
        is_pen: false,
    }
}
