use std::collections::BTreeMap;

use frg_body::{BodyModel, Options, Pose, Shape};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

/// The joint roles a skeleton can name; `spine` may hold several joints, bottom first.
pub const ROLES: [&str; 20] = [
    "pelvis", "spine", "neck", "head", "clavicle_l", "clavicle_r", "upperarm_l", "upperarm_r", "lowerarm_l", "lowerarm_r", "hand_l", "hand_r", "thigh_l", "thigh_r", "shin_l", "shin_r", "foot_l", "foot_r",
    "toe_l", "toe_r",
];

const SOLE_SAMPLES: usize = 96;

/// A joint's rest transform in its parent's frame: translation in metres, rotation, uniform scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bone {
    pub t: Vec3,
    pub r: Quat,
    pub s: f32,
}

/// A joint's world placement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub p: Vec3,
    pub r: Quat,
    pub s: f32,
}

/// Extra abduction in degrees for wide bodies, so arms and thighs clear the torso: a neutral input another crate
/// (the body sliders) fills from the shape; stances that widen add it to their arm and leg abduction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Abduction {
    #[serde(default)]
    pub arms: f32,
    #[serde(default)]
    pub legs: f32,
}

impl From<frg_body::Abduction> for Abduction {
    fn from(a: frg_body::Abduction) -> Abduction {
        Abduction { arms: a.arms_deg, legs: a.legs_deg }
    }
}

/// One of the four limbs a two-link chain is solved on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Limb {
    ArmLeft,
    ArmRight,
    LegLeft,
    LegRight,
}

impl Limb {
    pub const ALL: [Limb; 4] = [Limb::ArmLeft, Limb::ArmRight, Limb::LegLeft, Limb::LegRight];

    /// +1 for the body's left (+X), -1 for its right.
    pub fn side(self) -> f32 {
        match self {
            Limb::ArmLeft | Limb::LegLeft => 1.0,
            Limb::ArmRight | Limb::LegRight => -1.0,
        }
    }

    pub fn is_leg(self) -> bool {
        matches!(self, Limb::LegLeft | Limb::LegRight)
    }

    pub fn roles(self) -> [&'static str; 3] {
        match self {
            Limb::ArmLeft => ["upperarm_l", "lowerarm_l", "hand_l"],
            Limb::ArmRight => ["upperarm_r", "lowerarm_r", "hand_r"],
            Limb::LegLeft => ["thigh_l", "shin_l", "foot_l"],
            Limb::LegRight => ["thigh_r", "shin_r", "foot_r"],
        }
    }

    /// The world direction the middle joint sits toward when the limb is straight: elbows back, knees forward.
    pub fn pole(self) -> Vec3 {
        if self.is_leg() {
            Vec3::Z
        } else {
            Vec3::new(0.0, -0.25, -1.0).normalize()
        }
    }
}

/// A posable skeleton: joints parents first, rest transforms in metres, roles, left and right pairs, and the
/// measurements the floor and seat solvers need. Built from a frg-body model or from plain arrays.
#[derive(Debug, Clone)]
pub struct Skeleton {
    pub base: String,
    pub names: Vec<String>,
    pub parents: Vec<Option<usize>>,
    pub children: Vec<Vec<usize>>,
    pub rest: Vec<Bone>,
    pub roles: BTreeMap<String, Vec<usize>>,
    pub mirror: Vec<usize>,
    /// Ankle height above the sole when the foot stands flat, left and right, metres.
    pub clearance: [f32; 2],
    /// Points on each sole (left, right) as (joint, offset in that joint's frame), for the floor contact.
    pub soles: [Vec<(usize, Vec3)>; 2],
    /// Since 0.15.0, from `from_body`: every rest vertex within 25 mm of each sole with its skin influences as
    /// (joint, weight, offset in that joint's frame), so `sole_low` follows the skinned mesh; empty from `new`.
    pub sole_skin: [Vec<Vec<(usize, f32, Vec3)>>; 2],
    /// Each limb's hinge axis (elbow, knee) in the lower joint's frame, in `Limb::ALL` order: bending the lower
    /// segment by a positive angle about it flexes the limb.
    pub hinges: [Option<Vec3>; 4],
    /// Depth of the buttocks and thighs behind the hip joints, which is the hip joints' height above a seat, metres.
    pub seat: f32,
    /// The top of the head in the head joint's frame, for head drags.
    pub crown: Vec3,
    pub abduction: Abduction,
    /// The height pin the skeleton was measured with, so an evaluation uses the same scale.
    pub height_m: Option<f32>,
}

fn swap_token(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let pairs = [("l_", "r_"), ("L_", "R_"), ("left", "right"), ("Left", "Right")];
    for (a, b) in pairs {
        if let Some(rest) = name.strip_prefix(a) {
            out.push(format!("{b}{rest}"));
        }
        if let Some(rest) = name.strip_prefix(b) {
            out.push(format!("{a}{rest}"));
        }
    }
    for (a, b) in [("_l", "_r"), ("_L", "_R"), (".l", ".r"), (".L", ".R"), ("Left", "Right")] {
        if let Some(rest) = name.strip_suffix(a) {
            out.push(format!("{rest}{b}"));
        }
        if let Some(rest) = name.strip_suffix(b) {
            out.push(format!("{rest}{a}"));
        }
    }
    for (a, b) in [("_l_", "_r_"), ("Left", "Right"), ("left", "right")] {
        if name.contains(a) {
            out.push(name.replacen(a, b, 1));
        }
        if name.contains(b) {
            out.push(name.replacen(b, a, 1));
        }
    }
    out
}

impl Skeleton {
    /// A skeleton from plain arrays. `rest` holds each joint's transform in its parent's frame (the root's in the
    /// world), in metres with the floor at y = 0, Y up, Z forward, X to the body's left. The ankle heights
    /// (clearance), the seat depth and the crown are estimated from the joints; `from_body` measures them on the mesh.
    pub fn new(base: &str, names: Vec<String>, parents: Vec<Option<usize>>, rest: Vec<Bone>, roles: BTreeMap<String, Vec<usize>>) -> Result<Skeleton, String> {
        let n = names.len();
        if parents.len() != n || rest.len() != n || n == 0 {
            return Err("a skeleton needs one parent and one rest transform per joint".into());
        }
        for (j, p) in parents.iter().enumerate() {
            if p.is_some_and(|p| p >= j) {
                return Err(format!("joint {} comes before its parent", names[j]));
            }
        }
        for (role, ids) in &roles {
            if ids.iter().any(|i| *i >= n) {
                return Err(format!("role {role} names a joint outside the skeleton"));
            }
        }
        let mut children = vec![Vec::new(); n];
        for (j, p) in parents.iter().enumerate() {
            if let Some(p) = p {
                children[*p].push(j);
            }
        }
        let mirror = (0..n).map(|j| swap_token(&names[j]).into_iter().find_map(|m| names.iter().position(|x| *x == m)).unwrap_or(j)).collect();
        let mut skel = Skeleton {
            base: base.to_string(),
            names,
            parents,
            children,
            rest,
            roles,
            mirror,
            clearance: [0.0; 2],
            soles: [Vec::new(), Vec::new()],
            sole_skin: [Vec::new(), Vec::new()],
            hinges: [None; 4],
            seat: 0.0,
            crown: Vec3::ZERO,
            abduction: Abduction::default(),
            height_m: None,
        };
        let w = skel.world(&skel.rest_rotations(), Vec3::ZERO);
        let top = w.iter().map(|f| f.p.y).fold(0.0f32, f32::max);
        for (k, (foot, toe)) in [("foot_l", "toe_l"), ("foot_r", "toe_r")].into_iter().enumerate() {
            let Some(f) = skel.role(foot) else { continue };
            skel.clearance[k] = w[f].p.y.max(0.0);
            let mut soles = Vec::new();
            for j in std::iter::once(f).chain(skel.role(toe)) {
                let floor = Vec3::new(w[j].p.x, 0.0, w[j].p.z);
                soles.push((j, w[j].r.inverse() * (floor - w[j].p) / w[j].s.max(1e-6)));
            }
            skel.soles[k] = soles;
        }
        for (k, limb) in Limb::ALL.into_iter().enumerate() {
            skel.hinges[k] = skel.rest_hinge(limb, &w);
        }
        let hips: Vec<f32> = ["thigh_l", "thigh_r"].iter().filter_map(|r| skel.role(r)).map(|j| w[j].p.y).collect();
        skel.seat = if hips.is_empty() { 0.0 } else { 0.18 * hips.iter().sum::<f32>() / hips.len() as f32 };
        if let Some(h) = skel.role("head") {
            let crown = Vec3::new(w[h].p.x, (top * 1.06).max(w[h].p.y), w[h].p.z);
            skel.crown = w[h].r.inverse() * (crown - w[h].p) / w[h].s.max(1e-6);
        }
        Ok(skel)
    }

    /// The skeleton of a frg-body model at a shape, in metres at `options.height_m` with the rest floor at y = 0,
    /// matching what `BodyModel::evaluate` gives with grounding off. The ankle heights, the seat depth and the
    /// crown are measured on the rest mesh.
    pub fn from_body(model: &BodyModel, shape: &Shape, options: &Options) -> Result<Skeleton, String> {
        Skeleton::from_layered(model, shape, options, &[], &[])
    }

    /// `from_body` on a body with rest-space offsets per mesh vertex and per joint (frg-layers' `Applied`),
    /// matching what `BodyModel::evaluate_layered` gives with the same offsets, so the bones, soles and seat
    /// follow the layered body; with no offsets it is `from_body`.
    pub fn from_layered(model: &BodyModel, shape: &Shape, options: &Options, offsets: &[Vec3], joints: &[Vec3]) -> Result<Skeleton, String> {
        let opts = Options { height_m: options.height_m, correctives: false, ground: false, plant_feet: false };
        let e = if offsets.is_empty() && joints.is_empty() {
            model.evaluate(shape, &Pose::default(), &opts)?
        } else {
            model.evaluate_layered(shape, &Pose::default(), &opts, offsets, joints)?
        };
        let rest: Vec<Bone> = e
            .locals
            .iter()
            .map(|m| {
                let (s, r, t) = m.to_scale_rotation_translation();
                Bone { t, r: r.normalize(), s: (s.x + s.y + s.z) / 3.0 }
            })
            .collect();
        let mut roles = BTreeMap::new();
        for role in ROLES {
            if let Some(ids) = model.role(role) {
                roles.insert(role.to_string(), ids.to_vec());
            }
        }
        let mut skel = Skeleton::new(model.kind.as_str(), model.joints.clone(), model.parents.clone(), rest, roles)?;
        skel.height_m = options.height_m;
        let positions: Vec<Vec3> = e.positions.iter().map(|p| Vec3::from(*p)).collect();
        skel.measure(&positions, &|v| model.influences_of(v), model.crown());
        Ok(skel)
    }

    /// Whether `joint` is `ancestor` or below it.
    pub fn descends_from(&self, joint: usize, ancestor: usize) -> bool {
        let mut at = Some(joint);
        while let Some(j) = at {
            if j == ancestor {
                return true;
            }
            at = self.parents.get(j).copied().flatten();
        }
        false
    }

    /// Measures the ankle heights, soles, seat depth and crown on a skinned mesh at rest, in the skeleton's space:
    /// its positions, each vertex's influences as (joint, weight) with the largest first, and the vertices the top
    /// of the head is among. `from_body` does this; a skeleton made with `new` for another skinned mesh calls it once.
    pub fn measure(&mut self, positions: &[Vec3], influences: &dyn Fn(usize) -> Vec<(usize, f32)>, crown: &[u32]) {
        let skel = self;
        let w = skel.world(&skel.rest_rotations(), Vec3::ZERO);
        let main: Vec<Option<usize>> = (0..positions.len()).map(|v| influences(v).first().map(|x| x.0)).collect();
        let dominant = |v: usize| main[v];
        for (k, foot) in ["foot_l", "foot_r"].into_iter().enumerate() {
            let Some(f) = skel.role(foot) else { continue };
            let foot_vertices: Vec<usize> = (0..positions.len()).filter(|v| dominant(*v).is_some_and(|d| skel.descends_from(d, f))).collect();
            let sole = foot_vertices.iter().map(|v| positions[*v].y).fold(f32::INFINITY, f32::min);
            if !sole.is_finite() {
                continue;
            }
            skel.clearance[k] = (w[f].p.y - sole).max(0.0);
            let mut near: Vec<usize> = foot_vertices.into_iter().filter(|v| positions[*v].y < sole + 0.025).collect();
            near.sort_by(|p, q| positions[*p].y.total_cmp(&positions[*q].y).then(p.cmp(q)));
            let stride = near.len().div_ceil(SOLE_SAMPLES).max(1);
            let mut soles: Vec<(usize, Vec3)> = Vec::new();
            for v in near.iter().copied().step_by(stride) {
                let Some(j) = dominant(v) else { continue };
                soles.push((j, w[j].r.inverse() * (positions[v] - w[j].p) / w[j].s.max(1e-6)));
            }
            if !soles.is_empty() {
                skel.soles[k] = soles;
            }
            skel.sole_skin[k] = near
                .iter()
                .map(|&v| {
                    let infl = influences(v);
                    let total: f32 = infl.iter().filter(|(j, _)| *j < w.len()).map(|x| x.1).sum::<f32>().max(1e-12);
                    infl.into_iter()
                        .filter(|(j, _)| *j < w.len())
                        .map(|(j, wt)| (j, wt / total, w[j].r.inverse() * (positions[v] - w[j].p) / w[j].s.max(1e-6)))
                        .collect()
                })
                .filter(|x: &Vec<(usize, f32, Vec3)>| !x.is_empty())
                .collect();
        }
        let mut depth = Vec::new();
        for (thigh, shin) in [("thigh_l", "shin_l"), ("thigh_r", "shin_r")] {
            let (Some(t), Some(s)) = (skel.role(thigh), skel.role(shin)) else { continue };
            let pelvis = skel.role("pelvis");
            let hip = w[t].p;
            let band = (w[t].p.y - w[s].p.y) * 0.35;
            let deepest = (0..positions.len())
                .filter(|v| dominant(*v).is_some_and(|d| (skel.descends_from(d, t) && !skel.descends_from(d, s)) || Some(d) == pelvis))
                .filter(|v| positions[*v].y < hip.y + 0.02 && positions[*v].y > hip.y - band && (positions[*v].x - hip.x).abs() < band)
                .map(|v| hip.z - positions[v].z)
                .fold(0.0f32, f32::max);
            depth.push(deepest);
        }
        if !depth.is_empty() {
            skel.seat = depth.iter().sum::<f32>() / depth.len() as f32;
        }
        if let Some(h) = skel.role("head") {
            let top = crown.iter().filter_map(|i| positions.get(*i as usize).copied()).max_by(|a, b| a.y.total_cmp(&b.y));
            if let Some(top) = top {
                let crown = Vec3::new(w[h].p.x, top.y, w[h].p.z);
                skel.crown = w[h].r.inverse() * (crown - w[h].p) / w[h].s.max(1e-6);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    pub fn joint(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    /// The first joint a role names.
    pub fn role(&self, role: &str) -> Option<usize> {
        self.roles.get(role).and_then(|r| r.first().copied())
    }

    pub fn role_all(&self, role: &str) -> &[usize] {
        self.roles.get(role).map_or(&[], |r| r.as_slice())
    }

    /// The root joints (no parent).
    pub fn roots(&self) -> Vec<usize> {
        (0..self.len()).filter(|j| self.parents[*j].is_none()).collect()
    }

    pub fn rest_rotations(&self) -> Vec<Quat> {
        self.rest.iter().map(|b| b.r).collect()
    }

    /// Forward kinematics: each joint's local rotation from `locals`, its rest translation and scale, and `root`
    /// added to the root joints' translations.
    pub fn world(&self, locals: &[Quat], root: Vec3) -> Vec<Frame> {
        let mut out: Vec<Frame> = Vec::with_capacity(self.len());
        for j in 0..self.len() {
            let b = self.rest[j];
            let r = locals.get(j).copied().unwrap_or(b.r);
            let f = match self.parents[j] {
                None => Frame { p: b.t + root, r, s: b.s },
                Some(p) => {
                    let up = out[p];
                    Frame { p: up.p + up.r * (b.t * up.s), r: (up.r * r).normalize(), s: up.s * b.s }
                }
            };
            out.push(f);
        }
        out
    }

    /// Each joint's world rotation only.
    pub fn world_rotations(&self, locals: &[Quat]) -> Vec<Quat> {
        let mut out: Vec<Quat> = Vec::with_capacity(self.len());
        for j in 0..self.len() {
            let r = locals.get(j).copied().unwrap_or(self.rest[j].r);
            out.push(match self.parents[j] {
                None => r,
                Some(p) => (out[p] * r).normalize(),
            });
        }
        out
    }

    /// The three joints of a limb chain (upper, lower, end).
    pub fn chain(&self, limb: Limb) -> Option<[usize; 3]> {
        let [a, b, c] = limb.roles();
        Some([self.role(a)?, self.role(b)?, self.role(c)?])
    }

    /// The child that continues a joint's bone: the role chain's next joint where one is named, else the child
    /// with the largest subtree, for a centre joint among its centre children where it has any (the neck, not a
    /// clavicle, after the top spine joint).
    pub fn next(&self, j: usize) -> Option<usize> {
        let size = |c: usize| {
            let mut n = 0;
            let mut stack = vec![c];
            while let Some(x) = stack.pop() {
                n += 1;
                stack.extend(&self.children[x]);
            }
            n
        };
        for limb in Limb::ALL {
            if let Some(ch) = self.chain(limb) {
                if ch[0] == j {
                    return Some(ch[1]);
                }
                if ch[1] == j {
                    return Some(ch[2]);
                }
            }
        }
        let centre = |c: usize| self.mirror[c] == c;
        let inner = centre(j) && self.children[j].iter().any(|c| centre(*c));
        self.children[j].iter().copied().filter(|c| !inner || centre(*c)).max_by(|a, b| size(*a).cmp(&size(*b)).then(b.cmp(a)))
    }

    /// The side of a joint by its mirror pair: +1 left (+X at rest), -1 right, 0 for a centre joint.
    pub fn side_of(&self, j: usize) -> f32 {
        let m = self.mirror[j];
        if m == j {
            return 0.0;
        }
        let w = self.world(&self.rest_rotations(), Vec3::ZERO);
        if w[j].p.x >= w[m].p.x {
            1.0
        } else {
            -1.0
        }
    }

    /// The world position of the crown point at a pose.
    pub fn crown_at(&self, w: &[Frame]) -> Option<Vec3> {
        let h = self.role("head")?;
        Some(w[h].p + w[h].r * (self.crown * w[h].s))
    }

    /// A limb's hinge at rest, in the lower joint's frame: the normal of the rest bend where the limb is bent more
    /// than 15 degrees, else the lower joint's own axis nearest to the anatomical guess (bone cross the body's front
    /// for an elbow, cross the back for a knee), signed so a positive turn flexes.
    fn rest_hinge(&self, limb: Limb, w: &[Frame]) -> Option<Vec3> {
        let [a, b, c] = self.chain(limb)?;
        let (upper, lower) = ((w[b].p - w[a].p).try_normalize()?, (w[c].p - w[b].p).try_normalize()?);
        let bend = upper.cross(lower);
        let guess = upper.cross(if limb.is_leg() { Vec3::NEG_Z } else { Vec3::Z }).try_normalize()?;
        let world = if bend.length() > 15f32.to_radians().sin() {
            bend.normalize()
        } else {
            let axes = [Vec3::X, Vec3::Y, Vec3::Z].map(|x| w[b].r * x);
            let best = axes.into_iter().max_by(|p, q| p.dot(guess).abs().total_cmp(&q.dot(guess).abs()))?;
            let snapped = best * best.dot(guess).signum();
            if snapped.dot(guess) > 0.7 {
                snapped
            } else {
                guess
            }
        };
        Some(w[b].r.inverse() * world)
    }

    /// A limb's hinge axis in world space at a pose.
    pub fn hinge(&self, limb: Limb, w: &[Frame]) -> Option<Vec3> {
        let k = Limb::ALL.iter().position(|l| *l == limb)?;
        let [_, b, _] = self.chain(limb)?;
        self.hinges[k].map(|h| (w[b].r * h).normalize())
    }

    /// The lowest point of a sole at a pose (side 0 left, 1 right), if the skeleton has one.
    pub fn sole_low(&self, side: usize, w: &[Frame]) -> Option<Vec3> {
        if !self.sole_skin[side].is_empty() {
            return self.sole_skin[side]
                .iter()
                .map(|infl| infl.iter().map(|(j, wt, o)| (w[*j].p + w[*j].r * (*o * w[*j].s)) * *wt).sum::<Vec3>())
                .min_by(|a, b| a.y.total_cmp(&b.y));
        }
        self.soles[side].iter().map(|(j, o)| w[*j].p + w[*j].r * (*o * w[*j].s)).min_by(|a, b| a.y.total_cmp(&b.y))
    }
}

pub(crate) fn rotate_world(skel: &Skeleton, locals: &mut [Quat], j: usize, d: Quat) {
    let up = skel.parents[j].map_or(Quat::IDENTITY, |p| skel.world_rotations(locals)[p]);
    locals[j] = (up.inverse() * d * up * locals[j]).normalize();
}

pub(crate) fn set_world_rotation(skel: &Skeleton, locals: &mut [Quat], j: usize, target: Quat) {
    let up = skel.parents[j].map_or(Quat::IDENTITY, |p| skel.world_rotations(locals)[p]);
    locals[j] = (up.inverse() * target).normalize();
}
