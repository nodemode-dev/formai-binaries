use std::collections::BTreeMap;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::pack::{BodyModel, Kind};
use crate::shape::Shape;

/// The four blend regions, in the order of `RegionWeights` and of each vertex's mask.
pub const REGIONS: [&str; 4] = ["head", "torso", "arms", "legs"];

const SMOOTH_PASSES: usize = 8;
const LOCAL_SHARE: f32 = 0.9;
const RIDGE: f64 = 0.02;
const STEPS: usize = 6;
const BACKTRACK: usize = 8;
const OFFSET_FLOOR_MM: f32 = 0.05;

/// How much of one donor goes into each region. Each region's weights are normalised over the donors.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RegionWeights {
    pub head: f32,
    pub torso: f32,
    pub arms: f32,
    pub legs: f32,
}

impl RegionWeights {
    pub fn uniform(w: f32) -> RegionWeights {
        RegionWeights { head: w, torso: w, arms: w, legs: w }
    }

    pub fn get(&self, region: usize) -> f32 {
        [self.head, self.torso, self.arms, self.legs][region]
    }
}

/// A blended shape and how closely it reproduces the region-mixed donors: the root mean square and the largest
/// distance per mesh vertex, in millimetres at the default body's stature, between the blended rest body and the
/// mixed target.
///
/// Since 0.15.0 also the rest-space offsets per mesh vertex and per joint (the model's own units) that close the
/// rest of the gap, for `evaluate_layered`: shape values that act across the whole body (MHR's identity
/// components) cannot change one region alone, so with the offsets a region blend leaves the other regions where
/// they were and reaches its donors inside the region. Empty when the shape alone meets the target.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Blended {
    pub shape: Shape,
    pub rms_mm: f32,
    pub max_mm: f32,
    pub offsets: Vec<Vec3>,
    pub joints: Vec<Vec3>,
}

#[derive(Clone, Copy, PartialEq)]
enum Var {
    Macro,
    Control(usize),
    Component(usize),
}

impl BodyModel {
    fn region_of_joint(&self) -> Vec<usize> {
        let tags: [(&str, usize); 8] = [
            ("neck", 0), ("head", 0), ("upperarm_l", 2), ("upperarm_r", 2), ("clavicle_l", 1), ("clavicle_r", 1), ("thigh_l", 3), ("thigh_r", 3),
        ];
        (0..self.joints.len())
            .map(|j| {
                let mut best: Option<(usize, usize)> = None;
                for (role, region) in tags {
                    for r in self.role(role).unwrap_or(&[]) {
                        if self.descends_from(j, *r) {
                            let mut depth = 0;
                            let mut at = Some(*r);
                            while let Some(x) = at {
                                depth += 1;
                                at = self.parents[x];
                            }
                            if best.is_none_or(|b| depth > b.0) {
                                best = Some((depth, region));
                            }
                        }
                    }
                }
                best.map_or(1, |b| b.1)
            })
            .collect()
    }

    /// Soft region masks per mesh vertex (head, torso, arms, legs; each row sums to one): each vertex's strongest
    /// skin influence picks its region, then the masks are averaged over mesh neighbours a few times so a blend
    /// fades across the neck, shoulders and hips instead of stepping.
    pub fn region_masks(&self) -> Vec<[f32; 4]> {
        let by_joint = self.region_of_joint();
        let n = self.mesh_vertices;
        let mut masks: Vec<[f32; 4]> = (0..n)
            .map(|v| {
                let mut m = [0.0; 4];
                m[self.influences_of(v).first().map_or(1, |(j, _)| by_joint[*j])] = 1.0;
                m
            })
            .collect();
        let mut neighbours: Vec<Vec<u32>> = vec![Vec::new(); n];
        for t in &self.triangles {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                neighbours[a as usize].push(b);
                neighbours[b as usize].push(a);
            }
        }
        for list in neighbours.iter_mut() {
            list.sort_unstable();
            list.dedup();
        }
        for _ in 0..SMOOTH_PASSES {
            let prev = masks.clone();
            for (v, m) in masks.iter_mut().enumerate() {
                let list = &neighbours[v];
                if list.is_empty() {
                    continue;
                }
                let mut acc = [0.0f32; 4];
                for u in list {
                    for (a, x) in acc.iter_mut().zip(prev[*u as usize]) {
                        *a += x;
                    }
                }
                for r in 0..4 {
                    m[r] = 0.5 * prev[v][r] + 0.5 * acc[r] / list.len() as f32;
                }
            }
        }
        masks
    }

    fn stature(&self, positions: &[Vec3]) -> (f32, f32) {
        let floor = positions[..self.mesh_vertices].iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let crown = self.crown.iter().map(|i| positions[*i as usize].y).fold(f32::NEG_INFINITY, f32::max);
        (floor, (crown - floor).max(1e-6))
    }

    fn normalised(&self, shape: &Shape, height: f32) -> (Vec<Vec3>, f32) {
        let rest = self.rest(shape);
        let (floor, extent) = self.stature(&rest.positions);
        let s = height / extent;
        (rest.positions[..self.mesh_vertices].iter().map(|p| Vec3::new(p.x, p.y - floor, p.z) * s).collect(), s)
    }

    fn field(&self, shape: &Shape, height: f32) -> Vec<Vec3> {
        self.normalised(shape, height).0
    }

    fn normalised_joints(&self, shape: &Shape, height: f32) -> (Vec<Vec3>, f32) {
        let rest = self.rest(shape);
        let (floor, extent) = self.stature(&rest.positions);
        let s = height / extent;
        (rest.joints.iter().map(|p| Vec3::new(p.x, p.y - floor, p.z) * s).collect(), s)
    }

    fn energy_region(&self, comps: &[usize], masks: &[[f32; 4]]) -> Option<usize> {
        let mut field = vec![Vec3::ZERO; self.base.len()];
        for c in comps {
            self.add_component(*c, &mut field, 1.0);
        }
        let mut e = [0.0f32; 4];
        for (v, m) in masks.iter().enumerate() {
            let s = field[v].length_squared();
            for r in 0..4 {
                e[r] += s * m[r];
            }
        }
        let total: f32 = e.iter().sum();
        if total <= 0.0 {
            return Some(1);
        }
        (0..4).find(|r| e[*r] / total >= LOCAL_SHARE)
    }

    fn parameter_region(&self, by_joint: &[usize]) -> Vec<Option<usize>> {
        let Some(x) = &self.transform else { return vec![None; self.parameters.len()] };
        let mut seen: Vec<Vec<usize>> = vec![Vec::new(); self.parameters.len()];
        for row in 0..x.rows {
            for k in x.starts[row] as usize..x.starts[row + 1] as usize {
                if x.values[k] != 0.0 {
                    seen[x.columns[k] as usize].push(by_joint[row / 7]);
                }
            }
        }
        seen.into_iter()
            .map(|mut r| {
                r.sort_unstable();
                r.dedup();
                if r.len() == 1 { Some(r[0]) } else { None }
            })
            .collect()
    }

    /// Mixes donor bodies of this model by region and projects the mix back onto the model's own shape values.
    /// Each donor gives a weight per region (normalised over the donors per region; a region nobody weights takes
    /// the donors equally). The target is the region-masked mix of the donors' rest bodies, each first scaled to
    /// the default body's stature with its floor at zero (the height is pinned anyway), and every candidate is
    /// compared at that stature too, so donors of different heights mix without seams. Shape values
    /// that act within one region (at least 90 % of their displacement energy in it: MPFB2's regional controls and
    /// face targets, MHR's expressions, proportion channels of one region's joints) are mixed with that region's
    /// weights directly; the values that act across the body (MHR's identity components, MPFB2's macros and any
    /// wide control) start from the donors' mean, weighted by each region's share of the vertices, and are fitted
    /// to what remains of the target by damped Gauss-Newton (exact columns, MPFB2's macros through
    /// `coefficient_gradient`), kept to their ranges. Height is not part of a shape; the app pins it as it likes.
    pub fn blend(&self, donors: &[(Shape, RegionWeights)]) -> Result<Blended, String> {
        if donors.is_empty() {
            return Err("a blend needs at least one donor".into());
        }
        for (s, w) in donors {
            self.check(s)?;
            if (0..4).any(|r| w.get(r).is_nan() || w.get(r) < 0.0 || !w.get(r).is_finite()) {
                return Err("blend weights must be finite and not negative".into());
            }
        }
        let d = donors.len();
        let mut weights = vec![[0.0f32; 4]; d];
        for r in 0..4 {
            let total: f32 = donors.iter().map(|(_, w)| w.get(r)).sum();
            for (row, (_, w)) in weights.iter_mut().zip(donors) {
                row[r] = if total > 0.0 { w.get(r) / total } else { 1.0 / d as f32 };
            }
        }
        let masks = self.region_masks();
        let mut share = [0.0f32; 4];
        for m in &masks {
            for r in 0..4 {
                share[r] += m[r];
            }
        }
        let n = masks.len() as f32;
        let mean: Vec<f32> = weights.iter().map(|w| (0..4).map(|r| w[r] * share[r] / n).sum()).collect();
        let height = self.stature(&self.rest(&Shape::default()).positions).1;
        let fields: Vec<Vec<Vec3>> = donors.iter().map(|(s, _)| self.field(s, height)).collect();
        let target: Vec<Vec3> = (0..masks.len())
            .map(|v| (0..d).map(|k| fields[k][v] * (0..4).map(|r| masks[v][r] * weights[k][r]).sum::<f32>()).sum())
            .collect();

        let find = |name: &str| self.components.iter().position(|c| c.name == name);
        let mut vars: Vec<(String, Var)> = Vec::new();
        let mut out = Shape::default();
        let mix = |region: Option<usize>, values: &dyn Fn(&Shape) -> f32| -> f32 {
            (0..d).map(|k| values(&donors[k].0) * region.map_or(mean[k], |r| weights[k][r])).sum()
        };
        let mut names: Vec<String> = donors.iter().flat_map(|(s, _)| s.controls.keys().cloned()).collect();
        names.sort();
        names.dedup();
        for name in names {
            let Some(k) = self.controls.iter().position(|c| c.name == name) else { continue };
            let c = &self.controls[k];
            let comps: Vec<usize> = [find(&c.negative), find(&c.positive)].into_iter().flatten().collect();
            match self.energy_region(&comps, &masks) {
                Some(r) => {
                    out.controls.insert(name.clone(), mix(Some(r), &|s: &Shape| s.controls.get(&name).copied().unwrap_or(0.0)).clamp(c.range[0], c.range[1]));
                }
                None => vars.push((name, Var::Control(k))),
            }
        }
        let mut names: Vec<String> = donors.iter().flat_map(|(s, _)| s.components.keys().cloned()).collect();
        if self.kind == Kind::Mhr {
            names.extend(self.components.iter().filter(|c| c.group == "identity").map(|c| c.name.clone()));
        }
        names.sort();
        names.dedup();
        for name in names {
            let Some(c) = find(&name) else { continue };
            let global = self.components[c].group == "identity";
            match if global { None } else { self.energy_region(&[c], &masks) } {
                Some(r) => {
                    out.components.insert(name.clone(), mix(Some(r), &|s: &Shape| s.components.get(&name).copied().unwrap_or(0.0)));
                }
                None => vars.push((name, Var::Component(c))),
            }
        }
        for axis in &self.axes {
            vars.push((axis.name.clone(), Var::Macro));
        }
        let by_joint = self.region_of_joint();
        let regions = self.parameter_region(&by_joint);
        let mut names: Vec<String> = donors.iter().flat_map(|(s, _)| s.parameters.keys().cloned()).collect();
        names.sort();
        names.dedup();
        for name in names {
            let region = self.parameters.iter().position(|p| *p == name).and_then(|i| regions[i]);
            out.parameters.insert(name.clone(), mix(region, &|s: &Shape| s.parameters.get(&name).copied().unwrap_or(0.0)));
        }

        let value = |s: &Shape, name: &str, v: Var| -> f32 {
            match v {
                Var::Macro => self.macro_value(s, name),
                Var::Control(_) => s.controls.get(name).copied().unwrap_or(0.0),
                Var::Component(_) => s.components.get(name).copied().unwrap_or(0.0),
            }
        };
        let range = |name: &str, v: Var| -> [f32; 2] {
            match v {
                Var::Macro => self.macro_range(name),
                Var::Control(k) => self.controls[k].range,
                Var::Component(c) => self.components[c].range.unwrap_or([f32::NEG_INFINITY, f32::INFINITY]),
            }
        };
        let x0: Vec<f32> = vars.iter().map(|(name, v)| (0..d).map(|k| value(&donors[k].0, name, *v) * mean[k]).sum::<f32>()).collect();
        let x0: Vec<f32> = x0.iter().zip(&vars).map(|(x, (name, v))| { let [lo, hi] = range(name, *v); x.clamp(lo, hi) }).collect();
        let shape_of = |x: &[f32]| -> Shape {
            let mut s = out.clone();
            for ((name, v), value) in vars.iter().zip(x) {
                match v {
                    Var::Macro => s.macros.insert(name.clone(), *value),
                    Var::Control(_) => s.controls.insert(name.clone(), *value),
                    Var::Component(_) => s.components.insert(name.clone(), *value),
                };
            }
            s
        };
        let all = self.base.len();
        let m = self.mesh_vertices;
        let mut x = x0.clone();
        let nv = vars.len();
        for _ in 0..STEPS {
            let shape = shape_of(&x);
            let (now, scale) = self.normalised(&shape, height);
            let resid: Vec<Vec3> = target.iter().zip(&now).map(|(t, f)| *t - *f).collect();
            let cols: Vec<Vec<Vec3>> = vars
                .iter()
                .enumerate()
                .map(|(i, (name, v))| {
                    let mut col = vec![Vec3::ZERO; all];
                    match v {
                        Var::Macro => {
                            for (c, g) in self.coefficient_gradient(&shape, name).into_iter().enumerate() {
                                if g != 0.0 {
                                    self.add_component(c, &mut col, g);
                                }
                            }
                        }
                        Var::Component(c) => self.add_component(*c, &mut col, 1.0),
                        Var::Control(k) => {
                            let c = &self.controls[*k];
                            let at = x[i];
                            let (wp, wn) = if at > 0.0 { (1.0, 0.0) } else if at < 0.0 { (0.0, -1.0) } else { (0.5, -0.5) };
                            if let Some(p) = find(&c.positive) {
                                self.add_component(p, &mut col, wp);
                            }
                            if let Some(q) = find(&c.negative) {
                                self.add_component(q, &mut col, wn);
                            }
                        }
                    }
                    col.truncate(m);
                    col.iter_mut().for_each(|c| *c *= scale);
                    col
                })
                .collect();
            let mut a = vec![0.0f64; nv * nv];
            let mut b = vec![0.0f64; nv];
            for i in 0..nv {
                for j in i..nv {
                    let s: f64 = cols[i].iter().zip(&cols[j]).map(|(p, q)| p.dot(*q) as f64).sum();
                    a[i * nv + j] = s;
                    a[j * nv + i] = s;
                }
                b[i] = cols[i].iter().zip(&resid).map(|(p, r)| p.dot(*r) as f64).sum();
            }
            let scale = (0..nv).map(|i| a[i * nv + i]).sum::<f64>() / nv.max(1) as f64;
            for i in 0..nv {
                let lam = RIDGE * a[i * nv + i].max(1e-9 * scale.max(1e-12));
                a[i * nv + i] += lam;
                b[i] -= lam * (x[i] - x0[i]) as f64;
            }
            let Some(step) = solve(&a, nv, &b) else { break };
            let cost = |x: &[f32]| -> f64 {
                let f = self.field(&shape_of(x), height);
                let fit: f64 = target.iter().zip(&f).map(|(t, g)| (*t - *g).length_squared() as f64).sum();
                fit + (0..nv).map(|i| RIDGE * a[i * nv + i] / (1.0 + RIDGE) * ((x[i] - x0[i]) as f64).powi(2)).sum::<f64>()
            };
            let now_cost = cost(&x);
            let mut taken = false;
            let mut t = 1.0f64;
            for _ in 0..BACKTRACK {
                let trial: Vec<f32> = (0..nv)
                    .map(|i| {
                        let [lo, hi] = range(&vars[i].0, vars[i].1);
                        (x[i] + (t * step[i]) as f32).clamp(lo, hi)
                    })
                    .collect();
                if cost(&trial) < now_cost {
                    x = trial;
                    taken = true;
                    break;
                }
                t *= 0.5;
            }
            if !taken {
                break;
            }
        }
        let shape = shape_of(&x);
        let got = self.field(&shape, height);
        let mm = self.metres_per_unit * 1000.0;
        let mut sum = 0.0f64;
        let mut worst = 0.0f32;
        for (t, g) in target.iter().zip(&got) {
            let e = t.distance(*g) * mm;
            sum += (e as f64).powi(2);
            worst = worst.max(e);
        }
        let (offsets, joints) = if worst > OFFSET_FLOOR_MM {
            let (_, scale) = self.normalised(&shape, height);
            let offsets: Vec<Vec3> = target.iter().zip(&got).map(|(t, g)| (*t - *g) / scale).collect();
            let donor_joints: Vec<Vec<Vec3>> = donors.iter().map(|(s, _)| self.normalised_joints(s, height).0).collect();
            let (now_joints, _) = self.normalised_joints(&shape, height);
            let joints: Vec<Vec3> = (0..now_joints.len())
                .map(|j| {
                    let r = by_joint.get(j).copied().unwrap_or(1).min(3);
                    let t: Vec3 = (0..d).map(|k| donor_joints[k][j] * weights[k][r]).sum();
                    (t - now_joints[j]) / scale
                })
                .collect();
            (offsets, joints)
        } else {
            (Vec::new(), Vec::new())
        };
        let mut shape = shape;
        drop_defaults(&mut shape.controls);
        drop_defaults(&mut shape.components);
        drop_defaults(&mut shape.parameters);
        Ok(Blended { shape, rms_mm: (sum / m.max(1) as f64).sqrt() as f32, max_mm: worst, offsets, joints })
    }
}

fn drop_defaults(map: &mut BTreeMap<String, f32>) {
    map.retain(|_, v| *v != 0.0);
}

fn solve(a: &[f64], n: usize, b: &[f64]) -> Option<Vec<f64>> {
    let mut m: Vec<f64> = a.to_vec();
    let mut x: Vec<f64> = b.to_vec();
    for col in 0..n {
        let pivot = (col..n).max_by(|i, j| m[i * n + col].abs().total_cmp(&m[j * n + col].abs()))?;
        if m[pivot * n + col].abs() < 1e-300 {
            return None;
        }
        if pivot != col {
            for k in 0..n {
                m.swap(col * n + k, pivot * n + k);
            }
            x.swap(col, pivot);
        }
        for r in col + 1..n {
            let f = m[r * n + col] / m[col * n + col];
            if f != 0.0 {
                for k in col..n {
                    m[r * n + k] -= f * m[col * n + k];
                }
                x[r] -= f * x[col];
            }
        }
    }
    for col in (0..n).rev() {
        let mut s = x[col];
        for k in col + 1..n {
            s -= m[col * n + k] * x[k];
        }
        x[col] = s / m[col * n + col];
    }
    Some(x)
}
