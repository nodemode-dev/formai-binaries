use std::collections::{BTreeMap, BTreeSet};

use frg_body::{BodyModel, Evaluated, Options, Pose, Shape};
use glam::{Mat4, Vec3};

use crate::rig::{FaceInput, FaceRig};

pub const LID_CLEARANCE_MM: f32 = 0.6;
pub const BAND_SHRINK: f32 = 0.35;
const LID_POSES: [&str; 3] = ["lid_close", "lid_widen", "lid_tense"];
const REACH: f32 = 0.45;

/// Where an eyeball sits: on its eye joint (the joint's rest position, so a turn of the joint never moves the ball's
/// surface), its radius, and the line of sight at rest (+Z, the body's forward). Model units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EyeSeat {
    pub joint: usize,
    pub center: [f32; 3],
    pub radius: f32,
    pub axis: [f32; 3],
}

/// The eye openings of a head whose lids are one closed surface (MHR's LOD 1: a band of large triangles joins the
/// upper lid's margin to the lower lid's across each eye). `find` takes the triangles in front of each eye joint
/// that collapse when the face rig closes the lids (to under `BAND_SHRINK` of their area), grown across shared edges
/// from the one the joint's forward ray meets, so the lids part over the eyeball. Each eye's ball is seated on its
/// joint with the largest radius that stays `LID_CLEARANCE_MM` inside the skin at rest and with the lids closed,
/// widened or tensed, so the iris shows through the opening and the lids never pass through the ball. Display only:
/// the body's evaluation, vertex count and skinning are unchanged.
#[derive(Debug, Clone, PartialEq)]
pub struct EyeOpening {
    /// The triangles (index into the body's triangle list) left out across the two eyes.
    pub removed: Vec<u32>,
    /// Each eye's lid margin, a closed loop of body vertex ids; left eye first.
    pub rims: [Vec<u32>; 2],
    pub seats: [EyeSeat; 2],
    rest_joints: [Mat4; 2],
}

fn area(p: &[[f32; 3]], t: &[u32; 3]) -> f32 {
    let q = |i: u32| Vec3::from(p[i as usize]);
    (q(t[1]) - q(t[0])).cross(q(t[2]) - q(t[0])).length() * 0.5
}

fn ray_hit(o: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let (e1, e2) = (b - a, c - a);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let s = o - a;
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = d.dot(q) / det;
    let t = e2.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0).then_some(t)
}

fn closest_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}

fn rim_loop(tris: &[[u32; 3]], faces: &BTreeSet<u32>) -> Vec<u32> {
    let mut count: BTreeMap<(u32, u32), (usize, (u32, u32))> = BTreeMap::new();
    for f in faces {
        let t = tris[*f as usize];
        for k in 0..3 {
            let (x, y) = (t[k], t[(k + 1) % 3]);
            let e = count.entry((x.min(y), x.max(y))).or_insert((0, (x, y)));
            e.0 += 1;
        }
    }
    let mut next: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (n, (x, y)) in count.values() {
        if *n == 1 {
            next.entry(*x).or_default().push(*y);
        }
    }
    let mut used: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut best: Vec<u32> = Vec::new();
    for start in next.keys().copied().collect::<Vec<_>>() {
        let mut ring = vec![start];
        let mut at = start;
        while let Some(n) = next.get(&at).and_then(|ns| ns.iter().copied().find(|n| !used.contains(&(at, *n)))) {
            used.insert((at, n));
            if n == start {
                break;
            }
            ring.push(n);
            at = n;
        }
        if ring.len() > best.len() {
            best = ring;
        }
    }
    best
}

impl EyeOpening {
    /// Finds the eye openings and seats on `model`'s rest body at `shape` and `options` (see the type). Needs a body
    /// with an expression basis and eye joints (MHR); MPFB2's head has open lids of its own.
    pub fn find(model: &BodyModel, shape: &Shape, options: &Options) -> Result<EyeOpening, String> {
        let rig = FaceRig::new(model)?;
        if !rig.has_expressions() {
            return Err(format!("{}: no expression basis to find where the lids part", model.name));
        }
        let [Some(jl), Some(jr)] = rig.eye_joints() else { return Err(format!("{}: no eye joints to seat the eyeballs on", model.name)) };
        let rest = model.evaluate(shape, &Pose::default(), options)?;
        let both = |name: &str| FaceInput { expression: [(format!("{name}_l"), 1.0), (format!("{name}_r"), 1.0)].into_iter().collect(), ..Default::default() };
        let mut lids: Vec<Evaluated> = Vec::with_capacity(LID_POSES.len());
        for name in LID_POSES {
            lids.push(rig.evaluate(model, shape, &Pose::default(), options, &both(name), None)?);
        }
        let tris = rest.indices.as_chunks::<3>().0;
        let centre = |j: usize| rest.joints[j].transform_point3(Vec3::ZERO);
        let spacing = centre(jl).distance(centre(jr));
        if spacing <= 1e-5 {
            return Err(format!("{}: the eye joints coincide", model.name));
        }
        let p = |v: u32| Vec3::from(rest.positions[v as usize]);
        let shrink = |f: u32| {
            let t = &tris[f as usize];
            area(&lids[0].positions, t) / area(&rest.positions, t).max(1e-14)
        };
        let mut bands: Vec<BTreeSet<u32>> = Vec::with_capacity(2);
        for (side, j) in [("left", jl), ("right", jr)] {
            let c = centre(j);
            let near = |f: u32| {
                let m = tris[f as usize].iter().map(|v| p(*v)).sum::<Vec3>() / 3.0 - c;
                m.z > 0.0 && m.x.abs() < REACH * spacing && m.y.abs() < REACH * spacing
            };
            let seed = tris
                .iter()
                .enumerate()
                .filter_map(|(f, t)| ray_hit(c, Vec3::Z, p(t[0]), p(t[1]), p(t[2])).map(|d| (f as u32, d)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(f, _)| f)
                .filter(|f| shrink(*f) < BAND_SHRINK)
                .ok_or_else(|| format!("{}: the {side} eye has no closed band of skin in front of it", model.name))?;
            let mut edge_faces: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
            for (f, t) in tris.iter().enumerate().filter(|(f, _)| near(*f as u32) && shrink(*f as u32) < BAND_SHRINK) {
                for k in 0..3 {
                    let (x, y) = (t[k], t[(k + 1) % 3]);
                    edge_faces.entry((x.min(y), x.max(y))).or_default().push(f as u32);
                }
            }
            let mut band: BTreeSet<u32> = BTreeSet::new();
            let mut stack = vec![seed];
            while let Some(f) = stack.pop() {
                if !band.insert(f) {
                    continue;
                }
                let t = tris[f as usize];
                for k in 0..3 {
                    let (x, y) = (t[k], t[(k + 1) % 3]);
                    stack.extend(edge_faces.get(&(x.min(y), x.max(y))).into_iter().flatten().filter(|g| !band.contains(g)));
                }
            }
            bands.push(band);
        }
        let about: Vec<u32> = (0..rest.positions.len() as u32).filter(|v| p(*v).distance(centre(jl)).min(p(*v).distance(centre(jr))) < spacing).collect();
        let mirror_vertex = |v: u32| {
            let q = p(v);
            let m = Vec3::new(-q.x, q.y, q.z);
            let closer = |a: &u32, b: &u32| p(*a).distance_squared(m).total_cmp(&p(*b).distance_squared(m));
            let sure = spacing - m.distance(centre(jl)).min(m.distance(centre(jr)));
            let found = about.iter().copied().min_by(closer).filter(|v| p(*v).distance(m) < sure);
            found.or_else(|| (0..rest.positions.len() as u32).min_by(closer)).unwrap_or(v)
        };
        let sorted = |mut k: [u32; 3]| {
            k.sort_unstable();
            k
        };
        let mirrored = |band: &BTreeSet<u32>| -> BTreeSet<u32> {
            let twins: BTreeMap<u32, u32> = band.iter().flat_map(|f| tris[*f as usize]).collect::<BTreeSet<u32>>().into_iter().map(|v| (v, mirror_vertex(v))).collect();
            let wanted: BTreeSet<[u32; 3]> = band.iter().map(|f| sorted(tris[*f as usize].map(|v| twins[&v]))).collect();
            let held: BTreeSet<u32> = twins.into_values().collect();
            let (low, high) = (held.first().copied().unwrap_or(0), held.last().copied().unwrap_or(0));
            let by_corners: BTreeMap<[u32; 3], u32> = tris.iter().enumerate().filter(|(_, t)| t.iter().all(|v| (low..=high).contains(v) && held.contains(v))).map(|(f, t)| (sorted(*t), f as u32)).collect();
            wanted.iter().filter_map(|k| by_corners.get(k).copied()).collect()
        };
        let (from_left, from_right) = (mirrored(&bands[0]), mirrored(&bands[1]));
        bands[0].extend(from_right);
        bands[1].extend(from_left);
        let mut removed: BTreeSet<u32> = BTreeSet::new();
        let mut rims: Vec<Vec<u32>> = Vec::with_capacity(2);
        let mut seats: Vec<EyeSeat> = Vec::with_capacity(2);
        for ((side, j), band) in [("left", jl), ("right", jr)].into_iter().zip(&bands) {
            let c = centre(j);
            let unit = spacing / 0.064;
            let mut band = band.clone();
            let radius = loop {
                let r = Self::socket(tris, &band, &rest, &lids, j, c, spacing) - LID_CLEARANCE_MM * 0.001 * unit;
                let covered = |f: &u32| tris[*f as usize].iter().all(|v| (p(*v) - c).truncate().length() < r);
                let kept: BTreeSet<u32> = band.iter().copied().filter(covered).collect();
                if kept.len() == band.len() {
                    break r;
                }
                band = kept;
            };
            let rim = rim_loop(tris, &band);
            if rim.len() < 4 {
                return Err(format!("{}: the {side} eye's band has no closed edge", model.name));
            }
            if !(radius > 0.006 * unit && radius < 0.02 * unit) {
                return Err(format!("{}: the {side} eye's socket leaves a ball of {:.1} mm, outside 6 to 20 mm", model.name, radius * 1000.0 / unit));
            }
            removed.extend(band.iter().copied());
            rims.push(rim);
            seats.push(EyeSeat { joint: j, center: c.to_array(), radius, axis: [0.0, 0.0, 1.0] });
        }
        let [rl, rr]: [Vec<u32>; 2] = rims.try_into().map_err(|_| "two rims".to_string())?;
        let [sl, sr]: [EyeSeat; 2] = seats.try_into().map_err(|_| "two seats".to_string())?;
        Ok(EyeOpening { removed: removed.into_iter().collect(), rims: [rl, rr], seats: [sl, sr], rest_joints: [rest.joints[jl], rest.joints[jr]] })
    }

    fn socket(tris: &[[u32; 3]], band: &BTreeSet<u32>, rest: &Evaluated, lids: &[Evaluated], j: usize, c: Vec3, spacing: f32) -> f32 {
        let p = |v: u32| Vec3::from(rest.positions[v as usize]);
        let mut nearest = f32::MAX;
        for (f, t) in tris.iter().enumerate() {
            if band.contains(&(f as u32)) || t.iter().all(|v| p(*v).distance(c) > 0.5 * spacing) {
                continue;
            }
            for skin in std::iter::once(rest).chain(lids.iter()) {
                let q = |i: u32| Vec3::from(skin.positions[i as usize]);
                let at = skin.joints[j].transform_point3(Vec3::ZERO);
                nearest = nearest.min(closest_on_triangle(at, q(t[0]), q(t[1]), q(t[2])).distance(at));
            }
        }
        nearest
    }

    /// A triangle list (the body's, or `BodyModel::render_mesh`'s, whose triangles are the body's in the same order)
    /// without the bands across the eyes.
    pub fn open_indices(&self, indices: &[u32]) -> Vec<u32> {
        let gone: BTreeSet<u32> = self.removed.iter().copied().collect();
        indices.as_chunks::<3>().0.iter().enumerate().filter(|(f, _)| !gone.contains(&(*f as u32))).flat_map(|(_, t)| *t).collect()
    }

    /// The eyeball's placement on a posed body (`k` 0 the left eye): from the eye's own frame (centre at the origin,
    /// +Z the line of sight, the frame form3d-view's eye shading and frg-look's eye texture use) to the world, through
    /// the eye joint's posed transform, so the gaze turns it.
    pub fn ball(&self, posed: &Evaluated, k: usize) -> Mat4 {
        let s = &self.seats[k.min(1)];
        let rest = self.rest_joints[k.min(1)];
        let joint = posed.joints.get(s.joint).copied().unwrap_or(rest);
        let (_, turn, _) = (joint * rest.inverse()).to_scale_rotation_translation();
        let at = (joint * rest.inverse()).transform_point3(Vec3::from(s.center));
        Mat4::from_rotation_translation(turn, at)
    }
}
