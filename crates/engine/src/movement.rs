//! DeluxePaint V's Move requester: a brush moved and turned through 3D
//! over a number of stamps. This module works out where each stamp goes;
//! painting them is the program's job.
//!
//! A pose is the brush's handle in 3D (screen pixels from the perspective
//! center, y down, z into the screen, as in `perspective`) and its
//! orientation. The requester's distances have y up, as the manual says:
//! a positive Y distance moves the brush up the screen.

use crate::perspective::Persp;

pub type Mat3 = [[f32; 3]; 3];

pub const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn mul(a: &Mat3, b: &Mat3) -> Mat3 {
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

fn apply(m: &Mat3, v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn transpose(m: &Mat3) -> Mat3 {
    let mut t = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            t[i][j] = m[j][i];
        }
    }
    t
}

fn rot_x(deg: f32) -> Mat3 {
    let (s, c) = deg.to_radians().sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

fn rot_y(deg: f32) -> Mat3 {
    let (s, c) = deg.to_radians().sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

fn rot_z(deg: f32) -> Mat3 {
    let (s, c) = deg.to_radians().sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

/// The rotation Perspective's angles make: R = Rz·Ry·Rx.
pub fn from_euler(rx: f32, ry: f32, rz: f32) -> Mat3 {
    mul(&rot_z(rz), &mul(&rot_y(ry), &rot_x(rx)))
}

/// Perspective's angles for a rotation (the inverse of `from_euler`).
pub fn to_euler(m: &Mat3) -> (f32, f32, f32) {
    let sy = (-m[2][0]).clamp(-1.0, 1.0);
    let ry = sy.asin();
    let (rx, rz) = if sy.abs() < 0.99999 {
        (m[2][1].atan2(m[2][2]), m[1][0].atan2(m[0][0]))
    } else {
        // Gimbal lock: put it all in x.
        ((-m[1][2]).atan2(m[1][1]), 0.0)
    };
    (rx.to_degrees(), ry.to_degrees(), rz.to_degrees())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub h: [f32; 3],
    pub r: Mat3,
}

impl Pose {
    /// The pose of a brush stamped at a screen point under the
    /// perspective settings p (the flat brush when p is flat).
    pub fn stamped(p: &Persp, at: (f32, f32)) -> Pose {
        let k = (p.dist + p.z) / p.dist;
        Pose {
            h: [(at.0 - p.center.0) * k, (at.1 - p.center.1) * k, p.z],
            r: from_euler(p.rx, p.ry, p.rz),
        }
    }

    /// Perspective settings that paint this pose, and the screen point to
    /// paint them at. None when the handle is at or behind the eye.
    pub fn persp(&self, base: &Persp) -> Option<(Persp, (f32, f32))> {
        let d = base.dist + self.h[2];
        if d <= 1.0 {
            return None;
        }
        let (rx, ry, rz) = to_euler(&self.r);
        let p = Persp {
            rx,
            ry,
            rz,
            z: self.h[2],
            ..*base
        };
        let at = (
            base.center.0 + self.h[0] * base.dist / d,
            base.center.1 + self.h[1] * base.dist / d,
        );
        Some((p, at))
    }
}

/// The Move requester's settings (those its Move files keep, and more).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveSpec {
    /// X, Y (up) and Z (away) distance.
    pub dist: [f32; 3],
    /// Distances along the brush's own axes rather than the screen's.
    pub dist_brush: bool,
    /// Turns about X, Y and Z, in degrees.
    pub angle: [f32; 3],
    /// Turns about the brush's own axes (step by step) rather than adding
    /// to Perspective's angles.
    pub angle_brush: bool,
    /// The move ends where it began, one stamp past the last: it loops.
    pub cyclic: bool,
    pub count: usize,
    /// Stamps over which the move eases to a stop at its end.
    pub slow_in: usize,
    /// Stamps over which the move speeds up from its start.
    pub slow_out: usize,
}

impl Default for MoveSpec {
    fn default() -> Self {
        Self {
            dist: [0.0; 3],
            dist_brush: false,
            angle: [0.0; 3],
            angle_brush: true,
            cyclic: false,
            count: 1,
            slow_in: 0,
            slow_out: 0,
        }
    }
}

/// How far along the move (0 to 1) each of `steps + 1` positions is, with
/// the speed ramping up over `slow_out` steps and down over `slow_in`.
pub fn timing(steps: usize, slow_out: usize, slow_in: usize) -> Vec<f32> {
    if steps == 0 {
        return vec![1.0];
    }
    let v: Vec<f32> = (1..=steps)
        .map(|k| {
            let up = if slow_out > 0 { ((k as f32 - 0.5) / slow_out as f32).min(1.0) } else { 1.0 };
            let left = (steps - k) as f32 + 0.5;
            let down = if slow_in > 0 { (left / slow_in as f32).min(1.0) } else { 1.0 };
            up.min(down).max(0.0)
        })
        .collect();
    let total: f32 = v.iter().sum::<f32>().max(1e-6);
    let mut out = Vec::with_capacity(steps + 1);
    let mut acc = 0.0;
    out.push(0.0);
    for x in v {
        acc += x;
        out.push(acc / total);
    }
    out
}

/// The poses along a move from `start`, at progress values `ts` (each
/// 0 to 1, rising).
fn walk(spec: &MoveSpec, start: Pose, ts: &[f32]) -> Vec<Pose> {
    let d = [spec.dist[0], -spec.dist[1], spec.dist[2]];
    let e0 = to_euler(&start.r);
    let mut pose = start;
    let mut last_t = 0.0;
    let mut out = Vec::with_capacity(ts.len());
    for &t in ts {
        let dt = t - last_t;
        last_t = t;
        // Move first (along the brush's axes as they were), then turn.
        let step = [d[0] * dt, d[1] * dt, d[2] * dt];
        let step = if spec.dist_brush { apply(&pose.r, step) } else { step };
        for i in 0..3 {
            pose.h[i] += step[i];
        }
        pose.r = if spec.angle_brush {
            let a = spec.angle;
            mul(&pose.r, &from_euler(a[0] * dt, a[1] * dt, a[2] * dt))
        } else {
            let a = spec.angle;
            from_euler(e0.0 + a[0] * t, e0.1 + a[1] * t, e0.2 + a[2] * t)
        };
        out.push(pose);
    }
    out
}

/// The stamps of a move: `count` poses, and the pose the move ends at
/// (where the next move starts).
///
/// Going from `at` (come_to false), the first stamp is at `at`. A cyclic
/// move then stops one step short of the end, which is where it began on
/// the frame after the last. Coming to `at` (come_to true), the last
/// stamp is at `at`, and the move is worked out backwards from there.
pub fn stamps(spec: &MoveSpec, at: Pose, come_to: bool) -> (Vec<Pose>, Pose) {
    let n = spec.count.max(1);
    let steps = if spec.cyclic { n } else { n - 1 };
    let t = timing(steps, spec.slow_out, spec.slow_in);
    if !come_to {
        let all = walk(spec, at, &t);
        let end = *all.last().unwrap();
        let mut poses: Vec<Pose> = all.into_iter().take(n).collect();
        if n == 1 && !spec.cyclic {
            // A single stamp goes at the end of the move.
            poses = vec![end];
        }
        return (poses, end);
    }
    // Coming to: walk from a trial start, then shift and turn the whole
    // path so that it ends at `at`.
    let trial = walk(spec, Pose { h: [0.0; 3], r: IDENTITY }, &t);
    let q_end = trial.last().unwrap().r;
    // Start turned so that the end comes out at at.r.
    let r0 = mul(&at.r, &transpose(&q_end));
    let path = walk(spec, Pose { h: [0.0; 3], r: r0 }, &t);
    let end = path.last().unwrap().h;
    let shift = [at.h[0] - end[0], at.h[1] - end[1], at.h[2] - end[2]];
    let moved: Vec<Pose> = path
        .into_iter()
        .map(|mut p| {
            for i in 0..3 {
                p.h[i] += shift[i];
            }
            p
        })
        .collect();
    // The last n positions, ending on `at`.
    let poses = moved[moved.len() - n..].to_vec();
    (poses, at)
}

/// The settings of a Move file: FORM PRSP with a MOVE chunk of twelve
/// 16-bit numbers: the Brush boxes for distance and angle, Cyclic, the X,
/// Y and Z distances and angles, the count, slow in and slow out. (Read
/// from DeluxePaint V's example moves.)
pub fn read_move(data: &[u8]) -> Option<MoveSpec> {
    if data.len() < 12 + 8 + 24 || &data[0..4] != b"FORM" || &data[8..12] != b"PRSP" {
        return None;
    }
    let mut pos = 12;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let len = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().ok()?) as usize;
        let body = data.get(pos + 8..pos + 8 + len)?;
        if id == b"MOVE" && len >= 24 {
            let w = |i: usize| i16::from_be_bytes([body[i * 2], body[i * 2 + 1]]);
            return Some(MoveSpec {
                dist_brush: w(0) != 0,
                angle_brush: w(1) != 0,
                cyclic: w(2) != 0,
                dist: [w(3) as f32, w(4) as f32, w(5) as f32],
                angle: [w(6) as f32, w(7) as f32, w(8) as f32],
                count: w(9).max(1) as usize,
                slow_in: w(10).max(0) as usize,
                slow_out: w(11).max(0) as usize,
            });
        }
        pos += 8 + len + (len & 1);
    }
    None
}

pub fn write_move(spec: &MoveSpec) -> Vec<u8> {
    let r = |v: f32| (v.round().clamp(i16::MIN as f32, i16::MAX as f32)) as i16;
    let words = [
        spec.dist_brush as i16,
        spec.angle_brush as i16,
        spec.cyclic as i16,
        r(spec.dist[0]),
        r(spec.dist[1]),
        r(spec.dist[2]),
        r(spec.angle[0]),
        r(spec.angle[1]),
        r(spec.angle[2]),
        spec.count.min(i16::MAX as usize) as i16,
        spec.slow_in.min(i16::MAX as usize) as i16,
        spec.slow_out.min(i16::MAX as usize) as i16,
    ];
    let mut out = Vec::with_capacity(44);
    out.extend_from_slice(b"FORM");
    out.extend_from_slice(&36u32.to_be_bytes());
    out.extend_from_slice(b"PRSPMOVE");
    out.extend_from_slice(&24u32.to_be_bytes());
    for w in words {
        out.extend_from_slice(&w.to_be_bytes());
    }
    out
}
