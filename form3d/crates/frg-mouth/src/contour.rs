use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::lips::Strip;

const SAMPLES: usize = 96;
const PARAMS: usize = 11;
const STEPS: [f32; PARAMS] = [0.01, 0.01, 1e-3, 0.01, 0.01, 1e-3, 0.01, 1e-3, 0.01, 1e-3, 0.01];

/// Our lip contour in a frontal plane (millimetres, x to the body's left, y up): the corners at
/// `center` plus and minus `half_width` (turned by `roll` radians); the upper rim rises to the bow peaks
/// `upper` above the corner line at `bow` of the half-width from the midline, dipping `notch` at the midline, its
/// sides shaped by `upper_fullness`; the lower rim falls `lower` below, shaped by `lower_fullness`; the opening
/// line bows by `opening` at the midline (positive is up).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LipContour {
    pub center: [f32; 2],
    pub roll: f32,
    pub half_width: f32,
    pub upper: f32,
    pub bow: f32,
    pub notch: f32,
    pub upper_fullness: f32,
    pub lower: f32,
    pub lower_fullness: f32,
    pub opening: f32,
}

impl Default for LipContour {
    fn default() -> Self {
        LipContour { center: [0.0, 0.0], roll: 0.0, half_width: 24.0, upper: 8.0, bow: 0.22, notch: 1.6, upper_fullness: 0.75, lower: 9.5, lower_fullness: 0.7, opening: 0.0 }
    }
}

/// A traced lip outline in the contour's frontal plane: points round the outer rim (any order, any count) and,
/// optionally, points along the opening.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LipTrace {
    pub outer: Vec<[f32; 2]>,
    #[serde(default)]
    pub opening: Vec<[f32; 2]>,
}

/// A fitted contour with its residuals (millimetres, point to curve) and the iterations taken.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LipFit {
    pub contour: LipContour,
    pub rms: f32,
    pub max: f32,
    pub iterations: u32,
}

impl LipContour {
    fn vector(&self) -> [f32; PARAMS] {
        [self.center[0], self.center[1], self.roll, self.half_width, self.upper, self.bow, self.notch, self.upper_fullness, self.lower, self.lower_fullness, self.opening]
    }

    fn from_vector(v: &[f32; PARAMS]) -> LipContour {
        let mut c = LipContour {
            center: [v[0], v[1]],
            roll: v[2],
            half_width: v[3],
            upper: v[4],
            bow: v[5],
            notch: v[6],
            upper_fullness: v[7],
            lower: v[8],
            lower_fullness: v[9],
            opening: v[10],
        };
        c.clamp();
        c
    }

    /// Keeps every parameter inside the range the curves stay ordered in.
    pub fn clamp(&mut self) {
        self.roll = self.roll.clamp(-0.6, 0.6);
        self.half_width = self.half_width.clamp(5.0, 60.0);
        self.upper = self.upper.clamp(0.5, 30.0);
        self.bow = self.bow.clamp(0.05, 0.6);
        self.notch = self.notch.clamp(0.0, 0.8 * self.upper);
        self.upper_fullness = self.upper_fullness.clamp(0.2, 3.0);
        self.lower = self.lower.clamp(0.5, 30.0);
        self.lower_fullness = self.lower_fullness.clamp(0.2, 3.0);
        self.opening = self.opening.clamp(-0.6 * self.lower, 0.6 * (self.upper - self.notch));
    }

    /// The upper rim's height above the corner line at x = `x` half-widths from the centre (-1 to 1).
    pub fn upper_y(&self, x: f32) -> f32 {
        let a = x.abs().min(1.0);
        if a < self.bow {
            let f = 1.0 - (a / self.bow).powi(2);
            self.upper - self.notch * f * f
        } else {
            let s = ((a - self.bow) / (1.0 - self.bow)).min(1.0);
            self.upper * (1.0 - s * s).max(0.0).powf(self.upper_fullness)
        }
    }

    pub fn lower_y(&self, x: f32) -> f32 {
        -self.lower * (1.0 - x.min(1.0).powi(2)).max(0.0).powf(self.lower_fullness)
    }

    pub fn opening_y(&self, x: f32) -> f32 {
        self.opening * (1.0 - x.min(1.0).powi(2)).max(0.0)
    }

    fn rot(&self) -> (f32, f32) {
        self.roll.sin_cos()
    }

    pub fn to_local(&self, p: [f32; 2]) -> [f32; 2] {
        let (s, c) = self.rot();
        let d = Vec2::from(p) - Vec2::from(self.center);
        [d.x * c + d.y * s, -d.x * s + d.y * c]
    }

    pub fn from_local(&self, p: [f32; 2]) -> [f32; 2] {
        let (s, c) = self.rot();
        [self.center[0] + p[0] * c - p[1] * s, self.center[1] + p[0] * s + p[1] * c]
    }

    fn xs(n: usize) -> impl Iterator<Item = f32> {
        (0..=n).map(move |i| -(std::f32::consts::PI * i as f32 / n as f32).cos())
    }

    /// The closed outer rim: the upper rim from the right corner to the left, then the lower rim back.
    pub fn outline(&self, samples: usize) -> Vec<[f32; 2]> {
        let n = samples.max(8);
        let a = self.half_width;
        let mut out: Vec<[f32; 2]> = Self::xs(n).map(|x| self.from_local([x * a, self.upper_y(x)])).collect();
        out.extend(Self::xs(n).collect::<Vec<_>>().into_iter().rev().skip(1).take(n - 1).map(|x| self.from_local([x * a, self.lower_y(x)])));
        out
    }

    /// The opening line from the right corner to the left.
    pub fn opening_line(&self, samples: usize) -> Vec<[f32; 2]> {
        let a = self.half_width;
        Self::xs(samples.max(8)).map(|x| self.from_local([x * a, self.opening_y(x)])).collect()
    }

    /// Where a frontal-plane point falls in the lip strips: (strip, u, v), u from the right corner (0) to the
    /// left (1), v as the strip runs (upper: rim 0 to opening 1; lower: opening 0 to rim 1). None off the lips.
    pub fn strip_coords(&self, p: [f32; 2]) -> Option<(Strip, f32, f32)> {
        let [x, y] = self.to_local(p);
        let xn = x / self.half_width;
        if xn.abs() > 1.0 {
            return None;
        }
        let (yo, u) = (self.opening_y(xn), 0.5 * (xn + 1.0));
        if y >= yo {
            let yu = self.upper_y(xn);
            (y <= yu && yu > yo).then(|| (Strip::Upper, u, ((yu - y) / (yu - yo)).clamp(0.0, 1.0)))
        } else {
            let yl = self.lower_y(xn);
            (y >= yl && yo > yl).then(|| (Strip::Lower, u, ((yo - y) / (yo - yl)).clamp(0.0, 1.0)))
        }
    }

    /// The frontal-plane point at (u, v) of a strip, the inverse of `strip_coords`.
    pub fn strip_point(&self, s: Strip, u: f32, v: f32) -> [f32; 2] {
        let xn = u.clamp(0.0, 1.0) * 2.0 - 1.0;
        let yo = self.opening_y(xn);
        let y = match s {
            Strip::Upper => self.upper_y(xn) + (yo - self.upper_y(xn)) * v,
            Strip::Lower => yo + (self.lower_y(xn) - yo) * v,
        };
        self.from_local([xn * self.half_width, y])
    }

    /// A first guess from a trace: the corners at the extreme points, the heights from the highest and lowest.
    pub fn guess(trace: &LipTrace) -> Option<LipContour> {
        let pts: Vec<Vec2> = trace.outer.iter().map(|p| Vec2::from(*p)).collect();
        let l = *pts.iter().min_by(|a, b| a.x.total_cmp(&b.x))?;
        let r = *pts.iter().max_by(|a, b| a.x.total_cmp(&b.x))?;
        let mut c = LipContour { center: ((l + r) * 0.5).to_array(), roll: (r.y - l.y).atan2(r.x - l.x), half_width: 0.5 * (r - l).length(), ..Default::default() };
        let local: Vec<[f32; 2]> = trace.outer.iter().map(|p| c.to_local(*p)).collect();
        c.upper = local.iter().map(|p| p[1]).fold(0.5, f32::max);
        c.lower = -local.iter().map(|p| p[1]).fold(-0.5, f32::min);
        c.notch = 0.2 * c.upper;
        c.clamp();
        Some(c)
    }

    /// Fits the contour to a trace by damped Gauss-Newton on the point-to-curve offsets, each trace point matched
    /// to its closest point on the current outer rim (or opening line) every evaluation.
    pub fn fit(trace: &LipTrace, start: Option<LipContour>) -> Result<LipFit, String> {
        if trace.outer.len() < 8 {
            return Err(format!("a lip trace needs at least 8 rim points, not {}", trace.outer.len()));
        }
        let start = start.or_else(|| LipContour::guess(trace)).ok_or("the lip trace has no points")?;
        let residuals = |v: &[f32; PARAMS]| -> Vec<f32> {
            let c = LipContour::from_vector(v);
            let rim = c.outline(SAMPLES);
            let open = c.opening_line(SAMPLES);
            let mut out = Vec::with_capacity(2 * (trace.outer.len() + trace.opening.len()));
            for (pts, curve, closed) in [(&trace.outer, &rim, true), (&trace.opening, &open, false)] {
                for q in pts.iter() {
                    let d = Vec2::from(*q) - closest(curve, Vec2::from(*q), closed);
                    out.push(d.x);
                    out.push(d.y);
                }
            }
            out
        };
        let cost = |r: &[f32]| r.iter().map(|x| (*x as f64).powi(2)).sum::<f64>();
        let mut v = start.vector();
        let mut r = residuals(&v);
        let mut c0 = cost(&r);
        let mut lambda = 1e-3f64;
        let mut iterations = 0;
        for _ in 0..200 {
            iterations += 1;
            let m = r.len();
            let mut jac = vec![[0.0f64; PARAMS]; m];
            for k in 0..PARAMS {
                let (mut a, mut b) = (v, v);
                a[k] += STEPS[k];
                b[k] -= STEPS[k];
                let (ra, rb) = (residuals(&a), residuals(&b));
                for i in 0..m {
                    jac[i][k] = ((ra[i] - rb[i]) / (2.0 * STEPS[k])) as f64;
                }
            }
            let mut jtj = [[0.0f64; PARAMS]; PARAMS];
            let mut jtr = [0.0f64; PARAMS];
            for i in 0..m {
                for a in 0..PARAMS {
                    jtr[a] += jac[i][a] * r[i] as f64;
                    for b in 0..PARAMS {
                        jtj[a][b] += jac[i][a] * jac[i][b];
                    }
                }
            }
            let mut improved = false;
            for _ in 0..12 {
                let mut a = jtj;
                for (k, row) in a.iter_mut().enumerate() {
                    row[k] += lambda * (jtj[k][k] + 1e-6);
                }
                let Some(step) = solve(a, jtr.map(|x| -x)) else { break };
                let mut nv = v;
                for k in 0..PARAMS {
                    nv[k] += step[k] as f32;
                }
                nv = LipContour::from_vector(&nv).vector();
                let nr = residuals(&nv);
                let nc = cost(&nr);
                if nc < c0 {
                    let gain = (c0 - nc) / c0.max(1e-12);
                    v = nv;
                    r = nr;
                    c0 = nc;
                    lambda = (lambda / 3.0).max(1e-9);
                    improved = gain > 1e-10;
                    break;
                }
                lambda *= 4.0;
            }
            if !improved {
                break;
            }
        }
        let n = (r.len() / 2).max(1);
        let dists: Vec<f32> = r.as_chunks::<2>().0.iter().map(|d| (d[0] * d[0] + d[1] * d[1]).sqrt()).collect();
        let rms = (dists.iter().map(|d| d * d).sum::<f32>() / n as f32).sqrt();
        Ok(LipFit { contour: LipContour::from_vector(&v), rms, max: dists.iter().copied().fold(0.0, f32::max), iterations })
    }
}

fn closest(curve: &[[f32; 2]], q: Vec2, closed: bool) -> Vec2 {
    let n = curve.len();
    let segs = if closed { n } else { n.saturating_sub(1) };
    let mut best = (f32::INFINITY, q);
    for i in 0..segs {
        let (a, b) = (Vec2::from(curve[i]), Vec2::from(curve[(i + 1) % n]));
        let e = b - a;
        let t = ((q - a).dot(e) / e.length_squared().max(1e-12)).clamp(0.0, 1.0);
        let p = a + e * t;
        let d = p.distance_squared(q);
        if d < best.0 {
            best = (d, p);
        }
    }
    best.1
}

fn solve(mut a: [[f64; PARAMS]; PARAMS], mut b: [f64; PARAMS]) -> Option<[f64; PARAMS]> {
    for col in 0..PARAMS {
        let piv = (col..PARAMS).max_by(|x, y| a[*x][col].abs().total_cmp(&a[*y][col].abs()))?;
        if a[piv][col].abs() < 1e-14 {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        for row in col + 1..PARAMS {
            let f = a[row][col] / a[col][col];
            let pivot = a[col];
            for (x, p) in a[row][col..].iter_mut().zip(&pivot[col..]) {
                *x -= f * p;
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = [0.0f64; PARAMS];
    for row in (0..PARAMS).rev() {
        let s: f64 = (row + 1..PARAMS).map(|k| a[row][k] * x[k]).sum();
        x[row] = (b[row] - s) / a[row][row];
    }
    Some(x)
}
