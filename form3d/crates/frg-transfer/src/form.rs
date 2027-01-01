use std::collections::{BTreeMap, HashMap};

use glam::Vec3;

/// The bones two bodies can have in common, by their VRM humanoid names.
pub const BONES: [&str; 52] = [
    "hips", "spine", "chest", "upperChest", "neck", "head", "leftShoulder", "leftUpperArm", "leftLowerArm", "leftHand", "rightShoulder", "rightUpperArm", "rightLowerArm", "rightHand", "leftUpperLeg", "leftLowerLeg",
    "leftFoot", "leftToes", "rightUpperLeg", "rightLowerLeg", "rightFoot", "rightToes", "leftThumbMetacarpal", "leftThumbProximal", "leftThumbDistal", "leftIndexProximal", "leftIndexIntermediate", "leftIndexDistal",
    "leftMiddleProximal", "leftMiddleIntermediate", "leftMiddleDistal", "leftRingProximal", "leftRingIntermediate", "leftRingDistal", "leftLittleProximal", "leftLittleIntermediate", "leftLittleDistal",
    "rightThumbMetacarpal", "rightThumbProximal", "rightThumbDistal", "rightIndexProximal", "rightIndexIntermediate", "rightIndexDistal", "rightMiddleProximal", "rightMiddleIntermediate", "rightMiddleDistal",
    "rightRingProximal", "rightRingIntermediate", "rightRingDistal", "rightLittleProximal", "rightLittleIntermediate", "rightLittleDistal",
];

/// For each bone the one its length runs to.
const NEXT: [(&str, &str); 42] = [
    ("hips", "spine"), ("spine", "chest"), ("chest", "upperChest"), ("upperChest", "neck"), ("neck", "head"), ("leftShoulder", "leftUpperArm"), ("leftUpperArm", "leftLowerArm"), ("leftLowerArm", "leftHand"),
    ("leftHand", "leftMiddleProximal"), ("rightShoulder", "rightUpperArm"), ("rightUpperArm", "rightLowerArm"), ("rightLowerArm", "rightHand"), ("rightHand", "rightMiddleProximal"), ("leftUpperLeg", "leftLowerLeg"),
    ("leftLowerLeg", "leftFoot"), ("leftFoot", "leftToes"), ("rightUpperLeg", "rightLowerLeg"), ("rightLowerLeg", "rightFoot"), ("rightFoot", "rightToes"), ("leftThumbMetacarpal", "leftThumbProximal"),
    ("leftThumbProximal", "leftThumbDistal"), ("leftIndexProximal", "leftIndexIntermediate"), ("leftIndexIntermediate", "leftIndexDistal"), ("leftMiddleProximal", "leftMiddleIntermediate"),
    ("leftMiddleIntermediate", "leftMiddleDistal"), ("leftRingProximal", "leftRingIntermediate"), ("leftRingIntermediate", "leftRingDistal"), ("leftLittleProximal", "leftLittleIntermediate"),
    ("leftLittleIntermediate", "leftLittleDistal"), ("rightThumbMetacarpal", "rightThumbProximal"), ("rightThumbProximal", "rightThumbDistal"), ("rightIndexProximal", "rightIndexIntermediate"),
    ("rightIndexIntermediate", "rightIndexDistal"), ("rightMiddleProximal", "rightMiddleIntermediate"), ("rightMiddleIntermediate", "rightMiddleDistal"), ("rightRingProximal", "rightRingIntermediate"),
    ("rightRingIntermediate", "rightRingDistal"), ("rightLittleProximal", "rightLittleIntermediate"), ("rightLittleIntermediate", "rightLittleDistal"), ("leftMiddleDistal", ""), ("rightMiddleDistal", ""), ("head", ""),
];

pub(crate) fn bone(name: &str) -> Option<usize> {
    BONES.iter().position(|b| *b == name)
}

pub(crate) fn next(b: usize) -> Option<usize> {
    NEXT.iter().find(|n| n.0 == BONES[b]).and_then(|n| bone(n.1))
}

pub type Row = [(u8, f32); 4];

/// A body at rest: one vertex for each place on its skin, the joints, and the human bones among them.
pub struct Form {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub joints: Vec<Vec3>,
    pub parents: Vec<Option<usize>>,
    /// Which joint is which bone, by `BONES` names.
    pub human: BTreeMap<String, usize>,
    /// For each vertex the joints that hold it.
    pub weights: Vec<Vec<(usize, f32)>>,
    /// Named places on or in the head that both bodies have.
    pub marks: Vec<(String, Vec3)>,
}

/// The vertices of a mesh that was split at its seams, joined by place: for each vertex its joined one, and for each
/// joined one the first it came from.
pub fn weld(points: &[[f32; 3]]) -> (Vec<u32>, Vec<u32>) {
    let mut at: HashMap<[i32; 3], u32> = HashMap::new();
    let mut first = Vec::new();
    let of = points
        .iter()
        .enumerate()
        .map(|(v, p)| {
            *at.entry(p.map(|x| (x * 5e4).round() as i32)).or_insert_with(|| {
                first.push(v as u32);
                first.len() as u32 - 1
            })
        })
        .collect();
    (of, first)
}

/// Who lies beside whom on a surface, packed.
pub struct Beside {
    from: Vec<u32>,
    of: Vec<u32>,
}

impl Beside {
    pub fn new(count: usize, triangles: &[[u32; 3]]) -> Beside {
        let mut pairs: Vec<(u32, u32)> = Vec::with_capacity(triangles.len() * 6);
        for t in triangles {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if a != b {
                    pairs.push((a, b));
                    pairs.push((b, a));
                }
            }
        }
        pairs.sort_unstable();
        pairs.dedup();
        let mut from = vec![0u32; count + 1];
        pairs.iter().for_each(|p| from[p.0 as usize + 1] += 1);
        for k in 0..count {
            from[k + 1] += from[k];
        }
        Beside { from, of: pairs.into_iter().map(|p| p.1).collect() }
    }

    pub fn of(&self, v: usize) -> &[u32] {
        &self.of[self.from[v] as usize..self.from[v + 1] as usize]
    }

    pub fn even(&self, field: &mut Vec<Vec3>, rounds: usize, held: impl Fn(usize) -> f32) {
        let mut old = field.clone();
        for _ in 0..rounds {
            std::mem::swap(field, &mut old);
            for (v, out) in field.iter_mut().enumerate() {
                let near = self.of(v);
                let k = held(v);
                *out = old[v];
                if !near.is_empty() && k > 0.0 {
                    let mean = near.iter().map(|u| old[*u as usize]).sum::<Vec3>() / near.len() as f32;
                    *out = old[v].lerp(mean, k);
                }
            }
            old.copy_from_slice(field);
        }
    }
}

pub fn normals(points: &[Vec3], triangles: &[[u32; 3]]) -> Vec<Vec3> {
    let mut out = vec![Vec3::ZERO; points.len()];
    for t in triangles {
        let [a, b, c] = t.map(|v| points[v as usize]);
        let n = (b - a).cross(c - a);
        t.iter().for_each(|v| out[*v as usize] += n);
    }
    out.into_iter().map(|n| n.normalize_or(Vec3::Y)).collect()
}

impl Form {
    pub fn check(&self) -> Result<(), String> {
        let (n, j) = (self.points.len(), self.joints.len());
        if n == 0 || self.triangles.is_empty() {
            return Err("the body has no surface".into());
        }
        if self.weights.len() != n || self.parents.len() != j {
            return Err("the body's weights or joints do not fit its surface".into());
        }
        if self.triangles.iter().flatten().any(|v| *v as usize >= n) || self.weights.iter().flatten().any(|w| w.0 >= j) || self.human.values().any(|v| *v >= j) {
            return Err("the body points past its own surface or joints".into());
        }
        if self.points.iter().chain(&self.joints).any(|p| !p.is_finite()) {
            return Err("the body holds a place that is not a number".into());
        }
        Ok(())
    }

    pub(crate) fn at(&self, b: usize) -> Option<Vec3> {
        self.human.get(BONES[b]).map(|j| self.joints[*j])
    }

    /// Each joint's nearest human bone that `shared` names, itself or above it.
    pub(crate) fn above(&self, shared: &[bool]) -> Vec<usize> {
        let mut of: HashMap<usize, usize> = HashMap::new();
        for (k, name) in BONES.iter().enumerate().filter(|(k, _)| shared[*k]) {
            if let Some(j) = self.human.get(*name) {
                of.insert(*j, k);
            }
        }
        (0..self.joints.len())
            .map(|j| {
                let mut at = Some(j);
                let mut steps = 0;
                while let Some(k) = at {
                    if let Some(b) = of.get(&k) {
                        return *b;
                    }
                    steps += 1;
                    at = if steps > self.joints.len() { None } else { self.parents[k] };
                }
                0
            })
            .collect()
    }

    pub(crate) fn rows(&self, above: &[usize]) -> Vec<Row> {
        self.weights
            .iter()
            .map(|w| {
                let mut held: Vec<(u8, f32)> = Vec::with_capacity(4);
                for (j, s) in w.iter().filter(|x| x.1 > 0.0) {
                    let b = above[*j] as u8;
                    match held.iter_mut().find(|h| h.0 == b) {
                        Some(h) => h.1 += s,
                        None => held.push((b, *s)),
                    }
                }
                held.sort_by(|a, b| b.1.total_cmp(&a.1));
                held.truncate(4);
                let all: f32 = held.iter().map(|h| h.1).sum();
                if all <= 0.0 {
                    return [(0, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)];
                }
                std::array::from_fn(|k| held.get(k).map_or((0, 0.0), |h| (h.0, h.1 / all)))
            })
            .collect()
    }
}
