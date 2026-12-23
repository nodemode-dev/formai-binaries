use glam::{Quat, Vec3};

use crate::head::{Basis, Landmark};
use crate::linalg::Cholesky;

pub const LAMBDA: f32 = 0.03;
pub const SPEED: f32 = 0.2;
const PIN_EPS: f64 = 1e-9;
const RIDGE: f64 = 0.02;

/// A pointer drag on screen turned into a move in the head's frame: the delta in pixels over the camera's right
/// and up axes at the marker's depth (`units_per_pixel` there), scaled by `speed`, rotated into the head frame by
/// the inverse of `head`. With `depth_only` the move becomes pure depth along the head's forward axis, its size
/// the drag's length and its sign the sign of the larger of the horizontal and vertical drag.
#[allow(clippy::too_many_arguments)]
pub fn drag_delta(right: Vec3, up: Vec3, dx: f32, dy: f32, units_per_pixel: f32, speed: f32, head: Quat, depth_only: bool) -> Vec3 {
    let world = (right * dx - up * dy) * units_per_pixel * speed.clamp(0.01, 1.0);
    if depth_only {
        let sign = if dx.abs() >= dy.abs() { dx.signum() } else { -dy.signum() };
        return Vec3::new(0.0, 0.0, world.length() * sign);
    }
    head.inverse() * world
}

/// A marker solve set up for one choice of dragged and pinned markers, factored once and reused for every drag
/// step: the coefficient change x minimising sum over dragged markers of |A_k x - d_k|^2 + lambda R(x) with every
/// pinned marker held exactly (A_p x = 0, by the Schur complement of the constraint), then a stabilising pass that
/// adds the untouched markers with the negative of their predicted motion as targets, so neighbours stay put.
/// R(x) is the size of the whole head displacement, x^T G x with G the basis Gram matrix, plus a small ridge, both
/// scaled to the markers' rows, so a wide column (a whole-head target) costs what it moves and local columns win.
pub struct MarkerSolve {
    k: usize,
    rows: Vec<Vec<Vec3>>,
    dragged: Vec<usize>,
    pinned: Vec<usize>,
    untouched: Vec<usize>,
    first: Stage,
    second: Stage,
}

struct Stage {
    h: Cholesky,
    hc: Vec<Vec<f64>>,
    s: Option<Cholesky>,
}

fn stage(rows: &[Vec<Vec3>], k: usize, soft: &[usize], pinned: &[usize], lambda: f32, gram: &[f64]) -> Result<Stage, String> {
    let mut h = vec![0.0f64; k * k];
    let mut trace = 0.0f64;
    for m in soft {
        for a in 0..k {
            for b in a..k {
                let v = rows[*m][a].dot(rows[*m][b]) as f64;
                h[a * k + b] += v;
            }
        }
    }
    for a in 0..k {
        for b in 0..a {
            h[a * k + b] = h[b * k + a];
        }
        trace += h[a * k + a];
    }
    let gtrace: f64 = (0..k).map(|a| gram[a * k + a]).sum::<f64>().max(1e-12);
    let scale = lambda.clamp(1e-5, 1.0) as f64 * trace.max(1e-12) / gtrace;
    let floor = RIDGE * gtrace / k as f64;
    for a in 0..k {
        for b in 0..k {
            h[a * k + b] += scale * gram[a * k + b];
        }
        h[a * k + a] += scale * floor;
    }
    let h = Cholesky::new(&h, k).ok_or("the marker solve is singular")?;
    let mut hc = Vec::new();
    for p in pinned {
        let columns: [Vec<f64>; 3] = std::array::from_fn(|axis| (0..k).map(|a| rows[*p][a][axis] as f64).collect());
        for c in columns {
            hc.push(h.solve(&c));
        }
    }
    let s = if hc.is_empty() {
        None
    } else {
        let c3 = hc.len();
        let mut s = vec![0.0f64; c3 * c3];
        for i in 0..c3 {
            let ci: Vec<f64> = (0..k).map(|a| rows[pinned[i / 3]][a][i % 3] as f64).collect();
            for j in 0..c3 {
                s[i * c3 + j] = ci.iter().zip(&hc[j]).map(|(x, y)| x * y).sum::<f64>();
            }
            s[i * c3 + i] += PIN_EPS * (1.0 + s[i * c3 + i]);
        }
        Some(Cholesky::new(&s, c3).ok_or("the pinned markers cannot all be held")?)
    };
    Ok(Stage { h, hc, s })
}

impl Stage {
    fn solve(&self, g: &[f64], pinned_rows: impl Fn(usize) -> Vec<f64>) -> Vec<f64> {
        let y = self.h.solve(g);
        let Some(s) = &self.s else { return y };
        let r: Vec<f64> = (0..self.hc.len()).map(|i| pinned_rows(i).iter().zip(&y).map(|(a, b)| a * b).sum()).collect();
        let mu = s.solve(&r);
        let mut x = y;
        for (i, m) in mu.iter().enumerate() {
            for (xa, ha) in x.iter_mut().zip(&self.hc[i]) {
                *xa -= m * ha;
            }
        }
        x
    }
}

impl MarkerSolve {
    /// Sets up the solve over `basis` for the markers `landmarks`, of which `dragged` move and `pinned` are held.
    pub fn new(basis: &Basis, landmarks: &[Landmark], dragged: &[usize], pinned: &[usize], lambda: f32) -> Result<MarkerSolve, String> {
        let k = basis.columns.len();
        if dragged.is_empty() {
            return Err("no marker is dragged".into());
        }
        if dragged.iter().chain(pinned).any(|m| *m >= landmarks.len()) || dragged.iter().any(|m| pinned.contains(m)) {
            return Err("a marker is out of range, or both dragged and pinned".into());
        }
        let rows: Vec<Vec<Vec3>> = landmarks.iter().map(|l| basis.row(l.vertex)).collect();
        let untouched: Vec<usize> = (0..landmarks.len()).filter(|m| !dragged.contains(m) && !pinned.contains(m)).collect();
        let gram = basis.gram();
        let first = stage(&rows, k, dragged, pinned, lambda, &gram)?;
        let both: Vec<usize> = dragged.iter().chain(&untouched).copied().collect();
        let second = stage(&rows, k, &both, pinned, lambda, &gram)?;
        Ok(MarkerSolve { k, rows, dragged: dragged.to_vec(), pinned: pinned.to_vec(), untouched, first, second })
    }

    fn rhs(&self, soft: &[(usize, Vec3)]) -> Vec<f64> {
        let mut g = vec![0.0f64; self.k];
        for (m, d) in soft {
            for (a, ga) in g.iter_mut().enumerate() {
                *ga += self.rows[*m][a].dot(*d) as f64;
            }
        }
        g
    }

    fn pin_row(&self, i: usize) -> Vec<f64> {
        (0..self.k).map(|a| self.rows[self.pinned[i / 3]][a][i % 3] as f64).collect()
    }

    fn predict(&self, m: usize, x: &[f64]) -> Vec3 {
        self.rows[m].iter().zip(x).map(|(r, w)| *r * *w as f32).sum()
    }

    /// The new coefficients for one drag step: `start` plus the solved change for `targets` (one move per dragged
    /// marker, model units, in the order given to `new`), each coefficient clamped to the basis limit unless it
    /// was already beyond it.
    pub fn solve(&self, basis: &Basis, start: &[f32], targets: &[Vec3]) -> Vec<f32> {
        let soft: Vec<(usize, Vec3)> = self.dragged.iter().copied().zip(targets.iter().copied()).collect();
        let x1 = self.first.solve(&self.rhs(&soft), |i| self.pin_row(i));
        let mut second: Vec<(usize, Vec3)> = soft.iter().map(|(m, d)| (*m, *d - self.predict(*m, &x1))).collect();
        second.extend(self.untouched.iter().map(|m| (*m, -self.predict(*m, &x1))));
        let x2 = self.second.solve(&self.rhs(&second), |i| self.pin_row(i));
        (0..self.k)
            .map(|a| {
                let s = start.get(a).copied().unwrap_or(0.0);
                let v = s + (x1[a] + x2[a]) as f32;
                let cap = basis.limit.max(s.abs());
                v.clamp(-cap, cap)
            })
            .collect()
    }

    /// Where each marker moves for a coefficient change, for previews and reports.
    pub fn motion(&self, change: &[f32]) -> Vec<Vec3> {
        let x: Vec<f64> = change.iter().map(|v| *v as f64).collect();
        (0..self.rows.len()).map(|m| self.predict(m, &x)).collect()
    }
}
