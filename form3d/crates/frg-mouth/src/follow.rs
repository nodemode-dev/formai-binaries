use std::collections::{BTreeMap, BTreeSet};

use frg_body::{BodyModel, Evaluated, Options, Pose, Shape};
use frg_facesolve::{FaceInput, FaceRig};
use glam::{Mat4, Vec3};

use crate::place::{Jaw, Placement, SKIN_CLEARANCE_MM};
use crate::teeth::Dentition;

const CELL_M: f32 = 0.0005;
const GRID_M: f32 = 0.002;
const COVERED_MM: f32 = 1e-3;

type Cell = (i32, i32);

fn cell(v: Vec3, size: f32) -> Cell {
    ((v.x / size).floor() as i32, (v.y / size).floor() as i32)
}

/// How the mouth moves for one face control at full weight, as rigid motions of the rest body (metres) applied after
/// the arches' rest placement: the upper arch with the gum and the lower arch with its gum and the tongue. `lower`
/// carries the lower jaw's motion of the control (frg-facesolve's `jaw_motion` through `Placement::jaw_from`, which
/// MHR's `c_jaw` never turns for an expression), and each arch goes straight back as far as that control's skin
/// needs so no crown or cuff shows through it (`Placement::seat_depth`).
#[derive(Debug, Clone, PartialEq)]
pub struct ArchMotion {
    pub control: String,
    pub upper: Mat4,
    pub lower: Mat4,
}

impl ArchMotion {
    /// A point of the arch (`upper` or not) at the rest placement, moved by this control at `weight` (linear, as a
    /// morph target blends).
    pub fn apply(&self, upper: bool, point: Vec3, weight: f32) -> Vec3 {
        let m = if upper { self.upper } else { self.lower };
        point + (m.transform_point3(point) - point) * weight
    }
}

/// The skin in front of the mouth, its triangles sorted into the cells of a grid as seen from the front.
pub(crate) struct Front {
    tris: Vec<[Vec3; 3]>,
    low: Cell,
    size: [i32; 2],
    grid: Vec<Vec<u32>>,
}

impl Front {
    pub(crate) fn new(skin: &Evaluated, skip: &BTreeSet<u32>, lo: Vec3, hi: Vec3) -> Front {
        let p = |i: u32| Vec3::from(skin.positions[i as usize]);
        let mut tris = Vec::new();
        let (low, high) = (cell(lo, GRID_M), cell(hi, GRID_M));
        let size = [(high.0 - low.0 + 1).clamp(0, 4096), (high.1 - low.1 + 1).clamp(0, 4096)];
        let mut grid: Vec<Vec<u32>> = vec![Vec::new(); (size[0] * size[1]) as usize];
        for (f, t) in skin.indices.as_chunks::<3>().0.iter().enumerate() {
            if skip.contains(&(f as u32)) {
                continue;
            }
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            let (mn, mx) = (a.min(b).min(c), a.max(b).max(c));
            if mx.x < lo.x || mn.x > hi.x || mx.y < lo.y || mn.y > hi.y {
                continue;
            }
            let k = tris.len() as u32;
            tris.push([a, b, c]);
            let (c0, c1) = (cell(mn, GRID_M), cell(mx, GRID_M));
            for y in (c0.1 - low.1).max(0)..=(c1.1 - low.1).min(size[1] - 1) {
                for x in (c0.0 - low.0).max(0)..=(c1.0 - low.0).min(size[0] - 1) {
                    grid[(y * size[0] + x) as usize].push(k);
                }
            }
        }
        Front { tris, low, size, grid }
    }

    /// The frontmost skin depth (z, metres) over `w`'s xy, counting only skin no more than `window` behind `w` (the far
    /// side of the head, or skin seen through a parted mouth, does not count), or none.
    pub(crate) fn at(&self, w: Vec3, window: f32) -> Option<f32> {
        let mut best: Option<f32> = None;
        let c = cell(w, GRID_M);
        let (x, y) = (c.0 - self.low.0, c.1 - self.low.1);
        let here = if x >= 0 && y >= 0 && x < self.size[0] && y < self.size[1] { self.grid.get((y * self.size[0] + x) as usize) } else { None };
        for k in here.into_iter().flatten() {
            let [a, b, c] = self.tris[*k as usize];
            let (a2, b2, c2, q) = (a.truncate(), b.truncate(), c.truncate(), w.truncate());
            let d = (b2 - a2).perp_dot(c2 - a2);
            if d.abs() < 1e-14 {
                continue;
            }
            let l1 = (b2 - q).perp_dot(c2 - q) / d;
            let l2 = (c2 - q).perp_dot(a2 - q) / d;
            let l3 = 1.0 - l1 - l2;
            if l1 >= 0.0 && l2 >= 0.0 && l3 >= 0.0 {
                let z = l1 * a.z + l2 * b.z + l3 * c.z;
                if z >= w.z - window {
                    best = Some(best.map_or(z, |m: f32| m.max(z)));
                }
            }
        }
        best
    }
}

fn frontmost(points: &[Vec3]) -> Vec<Vec3> {
    let mut best: BTreeMap<Cell, Vec3> = BTreeMap::new();
    for p in points {
        let e = best.entry(cell(*p, CELL_M)).or_insert(*p);
        if p.z > e.z {
            *e = *p;
        }
    }
    best.into_values().collect()
}

fn depths(skin: &Evaluated, skip: &BTreeSet<u32>, arches: &[Vec<Vec3>; 2]) -> [f32; 2] {
    let (lo, hi) = arches.iter().flatten().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
    let front = Front::new(skin, skip, lo - Vec3::splat(0.03), hi + Vec3::splat(0.03));
    [0, 1].map(|k| {
        let mut worst = 0.0f32;
        for w in frontmost(&arches[k]) {
            if let Some(z) = front.at(w, 0.012) {
                worst = worst.max((w.z - z) * 1000.0 + SKIN_CLEARANCE_MM);
            }
        }
        worst
    })
}

impl Placement {
    /// How far each arch (upper, lower; millimetres) must go straight back (world -z) so no vertex of `teeth`
    /// (crowns and cuffs, the lower arch at `jaw`) lies in front of `skin` plus `SKIN_CLEARANCE_MM`; 0 where it is
    /// inside already. The test `seat_inside` makes, for one skin, without moving the placement; triangles in `skip`
    /// (a `MouthOpening`'s band) do not count.
    pub fn seat_depth(&self, skin: &Evaluated, jaw: &Jaw, skip: &[u32], teeth: &Dentition) -> [f32; 2] {
        let (mu, ml) = (self.upper(&skin.joints), self.lower(&skin.joints, jaw));
        let arches: [Vec<Vec3>; 2] = [
            teeth.arch_mesh(true).positions.iter().map(|p| mu.transform_point3(Vec3::from(*p))).collect(),
            teeth.arch_mesh(false).positions.iter().map(|p| ml.transform_point3(Vec3::from(*p))).collect(),
        ];
        let skip: BTreeSet<u32> = skip.iter().copied().collect();
        depths(skin, &skip, &arches)
    }

    /// The mouth's motion for every face control `model` drives (see `ArchMotion`), for this placement fitted on
    /// `model` at `shape` and `options`, blended linearly by control weights as morph targets are. Each control's
    /// lower jaw motion at full weight comes from the face rig through `jaw_from`. The set-backs are then chosen so
    /// the arches stay inside the skin for each control alone and for every built-in pose (frg-facesolve's `pose`),
    /// beyond what the rest face needs: each starts at its own control's need, and a pose still short raises its
    /// controls by the smallest change that covers it, in proportion to their weights. Every control and pose is then
    /// checked, and one left short by more than a micrometre is an error, never a quiet result. Controls that move
    /// neither arch are left out. Needs a body with an expression basis (MHR). The blend is linear in position, so at
    /// part weight a turned lower arch is slightly smaller about its hinge (1 percent at half of a 16 degree turn).
    pub fn control_motions(&self, model: &BodyModel, shape: &Shape, options: &Options, teeth: &Dentition, skip: &[u32]) -> Result<Vec<ArchMotion>, String> {
        let rig = FaceRig::new(model)?;
        if !rig.has_expressions() {
            return Err(format!("{}: no expression basis for the mouth to follow", model.name));
        }
        let skip: BTreeSet<u32> = skip.iter().copied().collect();
        let rest_map = self.rest_map(model, shape, options)?;
        let rest = model.evaluate(shape, &Pose::default(), options)?;
        let lower_rest = self.lower(&rest.joints, &Jaw::default());
        let placed: [Vec<Vec3>; 2] = [
            teeth.arch_mesh(true).positions.iter().map(|p| self.upper(&rest.joints).transform_point3(Vec3::from(*p))).collect(),
            teeth.arch_mesh(false).positions.iter().map(|p| lower_rest.transform_point3(Vec3::from(*p))).collect(),
        ];
        let base = depths(&rest, &skip, &placed);
        let ids: Vec<String> = rig.controls().iter().map(|c| c.id.clone()).collect();
        let mut jaws: BTreeMap<String, Mat4> = BTreeMap::new();
        let mut cases: Vec<(BTreeMap<String, f32>, Evaluated)> = Vec::new();
        for id in &ids {
            let input = FaceInput { expression: [(id.clone(), 1.0)].into_iter().collect(), ..Default::default() };
            let skin = rig.evaluate(model, shape, &Pose::default(), options, &input, None)?;
            let jaw = self.jaw_from(&rest_map, &rig.jaw_motion(model, shape, &input, None)?);
            jaws.insert(id.clone(), self.lower(&skin.joints, &jaw) * lower_rest.inverse());
            cases.push((input.expression, skin));
        }
        for name in frg_facesolve::pose_names() {
            let Some(w) = frg_facesolve::pose(name) else { continue };
            let w: BTreeMap<String, f32> = w.into_iter().filter(|(k, v)| *v > 0.0 && jaws.contains_key(k)).map(|(k, v)| (k, v.min(1.0))).collect();
            if w.is_empty() {
                continue;
            }
            let input = FaceInput { expression: w.clone(), ..Default::default() };
            cases.push((w, rig.evaluate(model, shape, &Pose::default(), options, &input, None)?));
        }
        let needs: Vec<[f32; 2]> = cases
            .iter()
            .map(|(w, skin)| {
                let lower: Vec<Vec3> = placed[1]
                    .iter()
                    .map(|p| *p + w.iter().map(|(id, x)| (jaws[id].transform_point3(*p) - *p) * *x).sum::<Vec3>())
                    .collect();
                let d = depths(skin, &skip, &[placed[0].clone(), lower]);
                [(d[0] - base[0]).max(0.0), (d[1] - base[1]).max(0.0)]
            })
            .collect();
        let mut back: BTreeMap<String, [f32; 2]> = ids.iter().map(|id| (id.clone(), [0.0; 2])).collect();
        for ((w, _), need) in cases.iter().zip(&needs).take(ids.len()) {
            if let Some(id) = w.keys().next() {
                back.insert(id.clone(), *need);
            }
        }
        for ((w, _), need) in cases.iter().zip(&needs).skip(ids.len()) {
            let norm: f32 = w.values().map(|x| x * x).sum();
            for k in 0..2 {
                let have: f32 = w.iter().map(|(id, x)| back[id][k] * x).sum();
                let deficit = need[k] - have;
                if deficit > 0.0 {
                    for (id, x) in w {
                        if let Some(b) = back.get_mut(id) {
                            b[k] += deficit * x / norm;
                        }
                    }
                }
            }
        }
        for ((w, _), need) in cases.iter().zip(&needs) {
            for k in 0..2 {
                let have: f32 = w.iter().map(|(id, x)| back[id][k] * x).sum();
                let covered = have + COVERED_MM >= need[k];
                if !covered {
                    let controls: Vec<&str> = w.keys().map(String::as_str).collect();
                    return Err(format!("{}: the mouth cannot be kept inside the skin for {}: {:.3} mm of {:.3} mm", model.name, controls.join(", "), have, need[k]));
                }
            }
        }
        let mut out = Vec::new();
        for id in &ids {
            let b = back[id];
            let upper = Mat4::from_translation(Vec3::new(0.0, 0.0, -0.001 * b[0]));
            let lower = Mat4::from_translation(Vec3::new(0.0, 0.0, -0.001 * b[1])) * jaws[id];
            let still = |m: &Mat4| m.abs_diff_eq(Mat4::IDENTITY, 1e-6);
            if still(&upper) && still(&lower) {
                continue;
            }
            out.push(ArchMotion { control: id.clone(), upper, lower });
        }
        Ok(out)
    }
}
