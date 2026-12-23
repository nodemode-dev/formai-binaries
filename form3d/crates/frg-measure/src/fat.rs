use std::collections::BTreeMap;

use frg_body::{Shape, SliderTable};
use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::linalg::{cholesky, cholesky_solve, symmetric_eigen};
use crate::solve::{Measurer, VarKind};
use crate::tape::Kind;

const MIRRORED: f64 = 0.9;
const GIRTH_SLACK_M: f64 = 1e-5;
const FULLNESS: &str = "fullness";

/// The fat score as a direction over the measurer's variables: score = sum of `weights` times (value minus
/// `origin`). Built from the slider table's `fullness` slider, one unit of score is the change the slider makes
/// from 0 to 100.
#[derive(Debug, Clone, PartialEq)]
pub struct FatAxis {
    pub weights: Vec<f32>,
    pub origin: Vec<f32>,
}

/// How a fat adjustment runs: the tapes held fixed (the height is always held exactly, through the pin) and how
/// many corrections against the re-measured tapes follow the first update.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FatOptions {
    #[serde(default = "held")]
    pub held: Vec<String>,
    #[serde(default = "corrections")]
    pub corrections: usize,
    #[serde(default)]
    pub height_m: Option<f32>,
}

fn held() -> Vec<String> {
    vec!["shoulder_height".into(), "neck".into()]
}

fn corrections() -> usize {
    3
}

impl Default for FatOptions {
    fn default() -> Self {
        FatOptions { held: held(), corrections: corrections(), height_m: None }
    }
}

/// A finished fat adjustment: the new shape, the pinned height, the score before, asked for and reached, each
/// held tape before and after in centimetres, and how many mirrored modes the update used.
#[derive(Debug, Clone, PartialEq)]
pub struct FatAdjusted {
    pub shape: Shape,
    pub height_m: f32,
    pub score: (f32, f32, f32),
    pub held: Vec<(String, f32, f32)>,
    pub modes: usize,
}

fn mirror_map(positions: &[Vec3]) -> Vec<u32> {
    let lo = positions.iter().fold(Vec3::splat(f32::INFINITY), |a, p| a.min(*p));
    let hi = positions.iter().fold(Vec3::splat(f32::NEG_INFINITY), |a, p| a.max(*p));
    let cells = 48.0f32;
    let size = ((hi - lo).max_element() / cells).max(1e-6);
    let key = |p: Vec3| -> (i32, i32, i32) {
        let q = (p - lo) / size;
        (q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32)
    };
    let mut grid: BTreeMap<(i32, i32, i32), Vec<u32>> = BTreeMap::new();
    for (i, p) in positions.iter().enumerate() {
        grid.entry(key(*p)).or_default().push(i as u32);
    }
    positions
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let m = Vec3::new(-p.x, p.y, p.z);
            let (cx, cy, cz) = key(m);
            let mut best = (f32::INFINITY, i as u32);
            for r in 1..6 {
                for x in cx - r..=cx + r {
                    for y in cy - r..=cy + r {
                        for z in cz - r..=cz + r {
                            for j in grid.get(&(x, y, z)).map_or(&[][..], |v| v.as_slice()) {
                                let d = positions[*j as usize].distance_squared(m);
                                if d < best.0 || (d == best.0 && *j < best.1) {
                                    best = (d, *j);
                                }
                            }
                        }
                    }
                }
                if best.0.is_finite() {
                    break;
                }
            }
            best.1
        })
        .collect()
}

impl<'a> Measurer<'a> {
    /// The fat axis from the slider table's `fullness` slider on this measurer's model.
    pub fn fat_axis(&self, table: &SliderTable) -> Result<FatAxis, String> {
        let dir = table.direction(self.model, FULLNESS, 1.0)?;
        let defaults = table.apply(self.model, &table.defaults())?.shape;
        let key = |k: &VarKind, name: &str| match k {
            VarKind::Macro => format!("macro:{name}"),
            VarKind::Control(_) => format!("control:{name}"),
            VarKind::Component(_) => format!("component:{name}"),
        };
        let d: Vec<f32> = self.variables.iter().map(|v| dir.get(&key(&v.kind, &v.name)).copied().unwrap_or(0.0)).collect();
        let norm: f32 = d.iter().map(|x| x * x).sum();
        if norm <= 0.0 {
            return Err(format!("the fullness slider moves none of {}'s solve variables", self.model.name));
        }
        let origin = self.variables.iter().map(|v| self.value(&defaults, v)).collect();
        Ok(FatAxis { weights: d.iter().map(|x| x / norm).collect(), origin })
    }

    /// The fat score of `shape` on `axis`.
    pub fn fat_score(&self, axis: &FatAxis, shape: &Shape) -> f32 {
        self.variables.iter().enumerate().map(|(k, v)| axis.weights[k] * (self.value(shape, v) - axis.origin[k])).sum()
    }

    fn mirrored_modes(&self, shape: &Shape, x: &[f32]) -> Result<Vec<Vec<f64>>, String> {
        let positions = self.model.rest_standing(shape)?;
        let mirror = mirror_map(&positions);
        let all = self.model.rest(shape).positions.len();
        let m = positions.len();
        let cols: Vec<Vec<Vec3>> = self.variables.iter().enumerate().map(|(k, v)| self.column(shape, v, all, x[k])).collect();
        let n = cols.len();
        let mut g = vec![0.0f64; n * n];
        let mut b = vec![0.0f64; n * n];
        for i in 0..n {
            for j in 0..n {
                let mut gij = 0.0f64;
                let mut bij = 0.0f64;
                for v in 0..m {
                    let p = cols[i][v];
                    let q = cols[j][v];
                    let r = cols[j][mirror[v] as usize];
                    gij += p.dot(q) as f64;
                    bij += p.dot(Vec3::new(-r.x, r.y, r.z)) as f64;
                }
                g[i * n + j] = gij;
                b[i * n + j] = bij;
            }
        }
        let trace = (0..n).map(|i| g[i * n + i]).sum::<f64>() / n.max(1) as f64;
        for i in 0..n {
            g[i * n + i] += 1e-9 * trace.max(1e-30);
            for j in 0..i {
                let s = 0.5 * (b[i * n + j] + b[j * n + i]);
                b[i * n + j] = s;
                b[j * n + i] = s;
            }
        }
        let l = cholesky(&g, n).ok_or("the shape columns are degenerate")?;
        let solve_lower = |col: &[f64]| -> Vec<f64> {
            let mut y = vec![0.0f64; n];
            for i in 0..n {
                y[i] = (col[i] - (0..i).map(|k| l[i * n + k] * y[k]).sum::<f64>()) / l[i * n + i];
            }
            y
        };
        let mut c = vec![0.0f64; n * n];
        let mut half = vec![0.0f64; n * n];
        for j in 0..n {
            let col: Vec<f64> = (0..n).map(|i| b[i * n + j]).collect();
            let y = solve_lower(&col);
            for i in 0..n {
                half[i * n + j] = y[i];
            }
        }
        for i in 0..n {
            let row: Vec<f64> = (0..n).map(|j| half[i * n + j]).collect();
            let y = solve_lower(&row);
            for j in 0..n {
                c[i * n + j] = y[j];
            }
        }
        let (values, vectors) = symmetric_eigen(&c, n);
        let mut modes = Vec::new();
        for (k, lambda) in values.iter().enumerate() {
            if *lambda < MIRRORED {
                continue;
            }
            let w: Vec<f64> = (0..n).map(|i| vectors[i * n + k]).collect();
            let mut u = vec![0.0f64; n];
            for i in (0..n).rev() {
                u[i] = (w[i] - (i + 1..n).map(|r| l[r * n + i] * u[r]).sum::<f64>()) / l[i * n + i];
            }
            modes.push(u);
        }
        Ok(modes)
    }

    /// Changes the fat score of `shape` by `delta` while the height (exactly, by the pin) and the held tapes stay
    /// where they are: a minimum-norm update in the prior metric, restricted to the mirrored modes of the shape
    /// space (combinations of the solve variables whose surface change is its own mirror image), meeting the
    /// score and the held tapes to first order; then `corrections` further steps against the re-measured tapes,
    /// keeping every variable in its range. A girth that is not held may only follow the fat: one that the update
    /// would grow while fat is taken away, or shrink while it is added, stays at the size it had.
    pub fn adjust_fat(&self, shape: &Shape, axis: &FatAxis, delta: f32, opts: &FatOptions) -> Result<FatAdjusted, String> {
        self.model.check(shape)?;
        for name in &opts.held {
            if !self.tapes.iter().any(|t| &t.name == name) {
                return Err(format!("{} has no tape {name}", self.model.name));
            }
        }
        let height_m = match opts.height_m {
            Some(h) => h,
            None => self.frame(shape, None)?.extent * self.model.metres_per_unit,
        };
        let held: Vec<usize> = opts.held.iter().filter(|n| n.as_str() != "height").filter_map(|n| self.tapes.iter().position(|t| &t.name == n)).collect();
        let mut x: Vec<f32> = self.variables.iter().map(|v| self.value(shape, v)).collect();
        let before = self.fat_score(axis, shape);
        let goal = before + delta;
        let f0 = self.frame(shape, Some(height_m))?;
        let targets: Vec<f32> = held.iter().map(|i| self.read(&f0, &self.tapes[*i], true).0).collect();
        let sign = if delta < 0.0 { -1.0f64 } else { 1.0 };
        let girths: Vec<(usize, f32)> = self
            .tapes
            .iter()
            .enumerate()
            .filter(|(i, t)| delta != 0.0 && !held.contains(i) && matches!(t.kind, Kind::Girth { .. }))
            .map(|(i, t)| (i, self.read(&f0, t, true).0))
            .collect();
        let n = x.len();
        let sigma2: Vec<f64> = self.variables.iter().map(|v| (v.sigma as f64).powi(2)).collect();
        let mut used = 0;
        for _ in 0..=opts.corrections {
            let now = self.with(shape, &x);
            let f = self.frame(&now, Some(height_m))?;
            let modes = self.mirrored_modes(&now, &x)?;
            used = modes.len();
            if modes.is_empty() {
                return Err(format!("{} has no mirrored shape modes to adjust", self.model.name));
            }
            let all = self.model.rest(&now).positions.len();
            let cols: Vec<Vec<Vec3>> = self.variables.iter().enumerate().map(|(k, v)| self.column(&now, v, all, x[k])).collect();
            let p = modes.len();
            let on_modes = |r: &[f64]| -> Vec<f64> { modes.iter().map(|u| (0..n).map(|i| r[i] * u[i]).sum()).collect() };
            let tape_row = |i: usize, start: f32| -> (Vec<f64>, f64) {
                let (value, grad) = self.read(&f, &self.tapes[i], true);
                let row: Vec<f64> = cols.iter().map(|col| grad.iter().map(|(v, d)| d.dot(col[*v as usize]) as f64).sum()).collect();
                (on_modes(&row), (start - value) as f64)
            };
            let weights: Vec<f64> = axis.weights.iter().map(|w| *w as f64).collect();
            let mut a: Vec<Vec<f64>> = vec![on_modes(&weights)];
            let mut rhs: Vec<f64> = vec![(goal - self.fat_score(axis, &now)) as f64];
            for (h, i) in held.iter().enumerate() {
                let (row, gap) = tape_row(*i, targets[h]);
                a.push(row);
                rhs.push(gap);
            }
            let mut loose: Vec<(Vec<f64>, f64)> = girths.iter().map(|(i, start)| tape_row(*i, *start)).collect();
            let hinv: Vec<f64> = (0..p).map(|k| modes[k].iter().zip(&sigma2).map(|(u, s)| u * u / s).sum::<f64>().max(1e-30).recip()).collect();
            let mut h = vec![0.0f64; p * p];
            for i in 0..p {
                for j in 0..p {
                    h[i * p + j] = (0..n).map(|k| modes[i][k] * modes[j][k] / sigma2[k]).sum();
                }
            }
            let solve_h = |b: &[f64]| cholesky_solve(&h, p, b).unwrap_or_else(|| b.iter().zip(&hinv).map(|(x, y)| x * y).collect());
            let mut ht: Vec<Vec<f64>> = a.iter().map(|r| solve_h(r)).collect();
            let z: Vec<f64> = loop {
                let q = a.len();
                let mut k = vec![0.0f64; q * q];
                for r in 0..q {
                    for s in 0..q {
                        k[r * q + s] = (0..p).map(|t| a[r][t] * ht[s][t]).sum::<f64>() + if r == s { 1e-9 } else { 0.0 };
                    }
                }
                let Some(y) = cholesky_solve(&k, q, &rhs) else { return Err("the fat adjustment is singular".into()) };
                let z: Vec<f64> = (0..p).map(|t| (0..q).map(|r| ht[r][t] * y[r]).sum()).collect();
                let against = |(row, gap): &(Vec<f64>, f64)| sign * (gap - row.iter().zip(&z).map(|(r, z)| r * z).sum::<f64>());
                let worst = loose.iter().map(against).enumerate().filter(|(_, d)| *d > GIRTH_SLACK_M).max_by(|a, b| a.1.total_cmp(&b.1));
                let Some((g, _)) = worst else { break z };
                let (row, gap) = loose.swap_remove(g);
                ht.push(solve_h(&row));
                a.push(row);
                rhs.push(gap);
            };
            for (i, v) in self.variables.iter().enumerate() {
                let step: f64 = (0..p).map(|t| z[t] * modes[t][i]).sum();
                x[i] = (x[i] + step as f32).clamp(v.range[0], v.range[1]);
            }
        }
        let out = self.with(shape, &x);
        let f = self.frame(&out, Some(height_m))?;
        let held_out = held.iter().enumerate().map(|(h, i)| (self.tapes[*i].name.clone(), targets[h], self.read(&f, &self.tapes[*i], true).0)).collect();
        Ok(FatAdjusted { score: (before, goal, self.fat_score(axis, &out)), shape: out, height_m, held: held_out, modes: used })
    }
}
