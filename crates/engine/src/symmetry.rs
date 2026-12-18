//! Symmetry (PSYM.C): every point painted is repeated around a center,
//! n times by rotation, and mirrored too when `mirror` is on.

pub const NSYM_MAX: i32 = 40;

#[derive(Clone, Debug, PartialEq)]
pub struct Symmetry {
    pub on: bool,
    pub n: i32,
    pub mirror: bool,
    pub cx: i32,
    pub cy: i32,
}

impl Symmetry {
    pub fn new(cx: i32, cy: i32) -> Self {
        Self {
            on: false,
            n: 6,
            mirror: true,
            cx,
            cy,
        }
    }

    /// The point sets to paint (`SymDo`): for each symmetry position, the
    /// given points moved there. With symmetry off, just the points.
    /// `aspect` is pixel height over width, so rotation is round on screen.
    pub fn positions(&self, pts: &[(i32, i32)], aspect: f64) -> Vec<Vec<(i32, i32)>> {
        if !self.on {
            return vec![pts.to_vec()];
        }
        let n = self.n.clamp(1, NSYM_MAX);
        let mut out = Vec::new();
        for j in 0..n {
            let a = j as f64 * std::f64::consts::TAU / n as f64;
            let (s, c) = a.sin_cos();
            let rotated: Vec<(i32, i32)> = pts
                .iter()
                .map(|&(x, y)| {
                    let dx = (x - self.cx) as f64;
                    let dy = (y - self.cy) as f64 * aspect;
                    let rx = dx * c + dy * s;
                    let ry = -dx * s + dy * c;
                    (
                        self.cx + rx.round() as i32,
                        self.cy + (ry / aspect).round() as i32,
                    )
                })
                .collect();
            if self.mirror {
                let mirrored = rotated.iter().map(|&(x, y)| (2 * self.cx - x, y)).collect();
                out.push(rotated);
                out.push(mirrored);
            } else {
                out.push(rotated);
            }
        }
        out
    }
}
