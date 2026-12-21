use std::collections::BTreeMap;

use glam::Vec3;
use serde::{Deserialize, Serialize};

/// How a fairing operator is built. `passes` low-pass passes, each a smoothing step by `lambda` and an inflating step
/// by `mu` (negative), so the layer is smoothed without shrinking; `strength` scales both steps per vertex together with
/// the mask; an edge whose faces meet at more than `crease_deg` on the rest mesh, or that has other than two faces, is
/// a crease.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FairOptions {
    pub passes: usize,
    pub strength: f32,
    pub lambda: f32,
    pub mu: f32,
    pub crease_deg: f32,
}

impl Default for FairOptions {
    fn default() -> Self {
        FairOptions { passes: 4, strength: 1.0, lambda: 0.5, mu: -0.53, crease_deg: 55.0 }
    }
}

/// A fairing operator precomputed from the rest mesh: one sparse row per masked vertex, the product of every pass,
/// applied to a displacement layer in a single sparse product. It follows welded edges only (no proximity), so the
/// two sides of a lip or lid seam never merge; edges are weighted by their hinge on the rest mesh; a vertex on a
/// crease line smooths along that line only, and a crease corner or end holds; vertices outside the mask hold and
/// feed the masked vertices beside them, so the faired region meets its untouched border smoothly.
#[derive(Debug, Clone, Default)]
pub struct Fairing {
    rows: Vec<u32>,
    starts: Vec<u32>,
    columns: Vec<u32>,
    values: Vec<f32>,
    creases: usize,
}

const PRUNE: f64 = 1e-7;

fn step(rows: &BTreeMap<u32, BTreeMap<u32, f64>>, links: &BTreeMap<u32, Vec<(u32, f64)>>, factor: &BTreeMap<u32, f64>) -> BTreeMap<u32, BTreeMap<u32, f64>> {
    let mut out = BTreeMap::new();
    for (v, row) in rows {
        let f = factor.get(v).copied().unwrap_or(0.0);
        let Some(list) = links.get(v).filter(|l| f != 0.0 && !l.is_empty()) else {
            out.insert(*v, row.clone());
            continue;
        };
        let mut next: BTreeMap<u32, f64> = BTreeMap::new();
        for (c, w) in row {
            *next.entry(*c).or_default() += (1.0 - f) * w;
        }
        for (u, w) in list {
            match rows.get(u) {
                Some(src) => {
                    for (c, x) in src {
                        *next.entry(*c).or_default() += f * w * x;
                    }
                }
                None => *next.entry(*u).or_default() += f * w,
            }
        }
        next.retain(|_, x| x.abs() > PRUNE);
        out.insert(*v, next);
    }
    out
}

impl Fairing {
    /// Builds the operator over the vertices whose `mask` is above zero, from the welded rest positions and triangles.
    pub fn new(rest: &[Vec3], triangles: &[[u32; 3]], mask: &[f32], opts: &FairOptions) -> Fairing {
        let on = |v: u32| mask.get(v as usize).copied().unwrap_or(0.0) > 0.0;
        let normal = |t: &[u32; 3]| (rest[t[1] as usize] - rest[t[0] as usize]).cross(rest[t[2] as usize] - rest[t[0] as usize]).normalize_or_zero();
        let mut faces: BTreeMap<(u32, u32), Vec<Vec3>> = BTreeMap::new();
        for t in triangles {
            if !t.iter().any(|v| on(*v)) || t.iter().any(|v| *v as usize >= rest.len()) {
                continue;
            }
            let n = normal(t);
            for e in 0..3 {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                if a != b {
                    faces.entry((a.min(b), a.max(b))).or_default().push(n);
                }
            }
        }
        let crease_cos = opts.crease_deg.clamp(0.0, 180.0).to_radians().cos();
        let mut all: BTreeMap<u32, Vec<(u32, f64)>> = BTreeMap::new();
        let mut along: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        let mut creases = 0;
        for ((a, b), ns) in &faces {
            let (hinge, crease) = if ns.len() == 2 {
                let c = ns[0].dot(ns[1]);
                let h = 0.5 * (1.0 + c);
                ((h * h) as f64, c < crease_cos)
            } else {
                (1.0, true)
            };
            if crease {
                creases += 1;
                along.entry(*a).or_default().push(*b);
                along.entry(*b).or_default().push(*a);
            }
            all.entry(*a).or_default().push((*b, hinge));
            all.entry(*b).or_default().push((*a, hinge));
        }
        let mut links: BTreeMap<u32, Vec<(u32, f64)>> = BTreeMap::new();
        for (v, list) in &all {
            if !on(*v) {
                continue;
            }
            let line = along.get(v).map_or(0, |l| l.len());
            let chosen: Vec<(u32, f64)> = match line {
                0 => list.clone(),
                2 => along[v].iter().map(|u| (*u, 1.0)).collect(),
                _ => Vec::new(),
            };
            let total: f64 = chosen.iter().map(|x| x.1).sum();
            if total > 0.0 {
                links.insert(*v, chosen.into_iter().map(|(u, w)| (u, w / total)).collect());
            }
        }
        let s = opts.strength.clamp(0.0, 1.0) as f64;
        let scaled = |f: f32| -> BTreeMap<u32, f64> { links.keys().map(|v| (*v, f as f64 * s * mask[*v as usize].min(1.0) as f64)).collect() };
        let (smooth, inflate) = (scaled(opts.lambda), scaled(opts.mu));
        let mut rows: BTreeMap<u32, BTreeMap<u32, f64>> = links.keys().map(|v| (*v, BTreeMap::from([(*v, 1.0)]))).collect();
        for _ in 0..opts.passes {
            rows = step(&rows, &links, &smooth);
            rows = step(&rows, &links, &inflate);
        }
        let mut out = Fairing { creases, ..Default::default() };
        out.starts.push(0);
        for (v, row) in rows {
            let total: f64 = row.values().sum();
            let norm = if total.abs() > 1e-9 { 1.0 / total } else { 1.0 };
            out.rows.push(v);
            for (c, w) in row {
                out.columns.push(c);
                out.values.push((w * norm) as f32);
            }
            out.starts.push(out.columns.len() as u32);
        }
        out
    }

    /// The vertices the operator moves.
    pub fn active(&self) -> &[u32] {
        &self.rows
    }

    /// The number of crease edges found on the rest mesh inside and around the mask.
    pub fn creases(&self) -> usize {
        self.creases
    }

    /// The number of stored weights.
    pub fn weights(&self) -> usize {
        self.values.len()
    }

    /// Fairs a displacement layer in place: every active vertex takes its row of the precomputed operator over the
    /// layer as it was before the call. Only the layer is touched, never positions, rest or posed.
    pub fn apply(&self, field: &mut [Vec3]) {
        let before = field.to_vec();
        for (k, v) in self.rows.iter().enumerate() {
            let (a, b) = (self.starts[k] as usize, self.starts[k + 1] as usize);
            let mut acc = Vec3::ZERO;
            for i in a..b {
                acc += before.get(self.columns[i] as usize).copied().unwrap_or(Vec3::ZERO) * self.values[i];
            }
            if let Some(slot) = field.get_mut(*v as usize) {
                *slot = acc;
            }
        }
    }
}
