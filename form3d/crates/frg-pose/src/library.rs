use std::collections::{BTreeMap, BTreeSet};

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::limits::Limits;
use crate::mirror::reflect;
use crate::skeleton::{Limb, Skeleton};
use crate::solve::{plant, PoseState, StanceRef};
use crate::stance::{Ground, Library};

pub const LIBRARY_FORMAT: u32 = 1;

/// The stance a full library pose is stored on: a floor stance near the rest pose, so its deltas read as turns from
/// it and the floor rule places the body.
pub const LIBRARY_STANCE: &str = "a_pose";

const PLANT_PASSES: usize = 8;

/// The highest leap a library may hold, in leg lengths.
const MAX_LIFT: f32 = 2.0;

/// What a library pose covers: the whole body (with its face), the fingers of a hand, or a part of the face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Full,
    Hands,
    Face,
    Eyes,
    Mouth,
}

impl Category {
    pub const ALL: [Category; 5] = [Category::Full, Category::Hands, Category::Face, Category::Eyes, Category::Mouth];

    pub fn as_str(self) -> &'static str {
        match self {
            Category::Full => "full",
            Category::Hands => "hands",
            Category::Face => "face",
            Category::Eyes => "eyes",
            Category::Mouth => "mouth",
        }
    }
}

/// Which hands a hand pose goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hands {
    Left,
    Right,
    Both,
}

/// Who made a library, as an app's About panel must show it: `line` is the whole credit in one line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Credit {
    pub title: String,
    pub author: String,
    pub licence: String,
    /// Where the licence's text is.
    #[serde(default)]
    pub licence_url: String,
    pub source: String,
    pub changes: String,
    pub line: String,
}

/// A face as frg-facesolve reads it: face control values by id (0 to 1) and each eye's direction in degrees (yaw
/// toward the character's left, pitch up; left eye first), for `FaceInput::expression` and `FaceInput::gaze`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FacePose {
    #[serde(default)]
    pub controls: BTreeMap<String, f32>,
    #[serde(default)]
    pub gaze: Option<[[f32; 2]; 2]>,
}

/// One pose of a library. `side` is the side a hand pose was authored on; `planted` says which feet (left, right)
/// stand on the floor and `lift` how high the lowest sole is above it in leg lengths (a leap); `residual` is the
/// share of the source face's landmark movement the controls leave (0 reproduces it all).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryPose {
    pub id: String,
    pub name: String,
    pub category: Category,
    #[serde(default)]
    pub tags: Vec<String>,
    pub side: String,
    /// The parts covered, as frg-motion slot names without a side, or face regions.
    pub covers: Vec<String>,
    #[serde(default)]
    pub planted: [bool; 2],
    #[serde(default)]
    pub lift: f32,
    #[serde(default)]
    pub face: Option<FacePose>,
    #[serde(default)]
    pub residual: Option<f32>,
    /// Whether part of the face was set by eye over the fitted values, which usually leaves a larger residual.
    #[serde(default)]
    pub reviewed: bool,
}

/// A library's joint rotations for one skeleton: pose id, then joint name, then the rotation from the joint's rest,
/// in its rest local frame (x, y, z, w), as `frg_body::Pose::rotations` takes them.
pub type PoseTarget = BTreeMap<String, BTreeMap<String, [f32; 4]>>;

/// A pose library: its credit, its poses, the face controls each face category owns, and the rotations for each base
/// (by the base name a skeleton carries). Read from the form3d-poses pack's `poses.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PoseLibrary {
    pub format: u32,
    pub name: String,
    pub credit: Credit,
    pub scopes: BTreeMap<String, Vec<String>>,
    pub poses: Vec<LibraryPose>,
    pub targets: BTreeMap<String, PoseTarget>,
}

/// A joint of a library's neutral skeleton: its slot in frg-motion's names (none for the end of a chain) and the
/// direction from its parent at rest, Y up, Z forward, X to the left. No lengths: a target body gives its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceJoint {
    pub name: String,
    pub parent: Option<String>,
    pub slot: Option<String>,
    pub direction: Option<[f32; 3]>,
}

/// Where a full pose stands, in leg lengths: the pelvis from the point midway between the ankles (its height above
/// the rest ankles), and each ankle's height above its rest height.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SourceRoot {
    pub pelvis: [f32; 3],
    pub ankles: [f32; 2],
}

/// A face as the source made it: each landmark's move from rest in the head's frame as a fraction of a rest
/// distance of its region, the jaw's turn and each eye's direction in degrees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceFace {
    pub moves: BTreeMap<String, [f32; 3]>,
    pub jaw: [f32; 3],
    pub gaze: [[f32; 2]; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourcePose {
    pub id: String,
    pub name: String,
    pub category: Category,
    #[serde(default)]
    pub tags: Vec<String>,
    pub side: String,
    /// Each covered joint's rotation from rest in the world frame (x, y, z, w).
    #[serde(default)]
    pub joints: BTreeMap<String, [f32; 4]>,
    #[serde(default)]
    pub root: Option<SourceRoot>,
    #[serde(default)]
    pub face: Option<SourceFace>,
}

/// A library before retargeting, from the pack's `neutral.json`: `frg_motion::bake_poses` turns it into a
/// `PoseTarget` for any skeleton with a name map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PoseSource {
    pub format: u32,
    pub library: String,
    pub skeleton: Vec<SourceJoint>,
    pub poses: Vec<SourcePose>,
}

fn quat(q: [f32; 4]) -> Option<Quat> {
    let q = Quat::from_array(q);
    (q.is_finite() && (q.length() - 1.0).abs() < 1e-2).then(|| q.normalize())
}

fn mirror_id(id: &str) -> String {
    if let Some(stem) = id.strip_suffix("_l") {
        format!("{stem}_r")
    } else if let Some(stem) = id.strip_suffix("_r") {
        format!("{stem}_l")
    } else if let Some(stem) = id.strip_suffix("_left") {
        format!("{stem}_right")
    } else if let Some(stem) = id.strip_suffix("_right") {
        format!("{stem}_left")
    } else {
        id.to_string()
    }
}

impl FacePose {
    /// The face with left and right exchanged.
    pub fn mirrored(&self) -> FacePose {
        FacePose { controls: self.controls.iter().map(|(k, v)| (mirror_id(k), *v)).collect(), gaze: self.gaze.map(|[l, r]| [[-r[0], r[1]], [-l[0], l[1]]]) }
    }
}

impl PoseSource {
    pub fn from_bytes(bytes: &[u8]) -> Result<PoseSource, String> {
        let s: PoseSource = serde_json::from_slice(bytes).map_err(|e| format!("not a neutral pose library: {e}"))?;
        if s.format != LIBRARY_FORMAT {
            return Err(format!("neutral pose library format {} is not the one this build reads ({LIBRARY_FORMAT})", s.format));
        }
        for (i, j) in s.skeleton.iter().enumerate() {
            if j.parent.as_ref().is_some_and(|p| !s.skeleton[..i].iter().any(|x| x.name == *p)) || j.parent.is_some() != j.direction.is_some() {
                return Err(format!("joint {} of the neutral skeleton has no parent before it or no direction", j.name));
            }
        }
        for p in &s.poses {
            for (j, q) in &p.joints {
                if !s.skeleton.iter().any(|x| x.name == *j) || quat(*q).is_none() {
                    return Err(format!("pose {}: {j} is not a joint of the neutral skeleton, or its rotation is not one", p.id));
                }
            }
        }
        Ok(s)
    }
}

impl PoseLibrary {
    /// Reads a library; another format, a repeated id or a value that is not a rotation is refused.
    pub fn from_bytes(bytes: &[u8]) -> Result<PoseLibrary, String> {
        let l: PoseLibrary = serde_json::from_slice(bytes).map_err(|e| format!("not a pose library: {e}"))?;
        if l.format != LIBRARY_FORMAT {
            return Err(format!("pose library format {} is not the one this build reads ({LIBRARY_FORMAT})", l.format));
        }
        let mut ids = BTreeSet::new();
        for p in &l.poses {
            if !ids.insert(p.id.as_str()) {
                return Err(format!("the pose library has two poses named {}", p.id));
            }
            let gaze = p.face.iter().filter_map(|f| f.gaze).flatten().flatten().all(|a| (-90.0..=90.0).contains(&a));
            if !(0.0..=MAX_LIFT).contains(&p.lift) || !gaze || p.face.iter().flat_map(|f| f.controls.values()).any(|v| !(0.0..=1.0).contains(v)) {
                return Err(format!("pose {} has a value outside its range", p.id));
            }
        }
        for (base, t) in &l.targets {
            l.check_target(base, t)?;
        }
        Ok(l)
    }

    fn check_target(&self, base: &str, t: &PoseTarget) -> Result<(), String> {
        for (id, joints) in t {
            if self.get(id).is_none() {
                return Err(format!("the {base} rotations name an unknown pose {id}"));
            }
            if let Some((j, _)) = joints.iter().find(|(_, q)| quat(**q).is_none()) {
                return Err(format!("pose {id}: the {base} rotation of {j} is not a rotation"));
            }
        }
        Ok(())
    }

    /// Adds or replaces the rotations for a base, as `frg_motion::bake_poses` makes them.
    pub fn add_target(&mut self, base: &str, target: PoseTarget) -> Result<(), String> {
        self.check_target(base, &target)?;
        self.targets.insert(base.to_string(), target);
        Ok(())
    }

    /// The categories the library has poses in, in `Category::ALL` order.
    pub fn categories(&self) -> Vec<Category> {
        Category::ALL.into_iter().filter(|c| self.poses.iter().any(|p| p.category == *c)).collect()
    }

    /// The poses of a category, or all of them, in library order.
    pub fn list(&self, category: Option<Category>) -> Vec<&LibraryPose> {
        self.poses.iter().filter(|p| category.is_none_or(|c| p.category == c)).collect()
    }

    pub fn get(&self, id: &str) -> Option<&LibraryPose> {
        self.poses.iter().find(|p| p.id == id)
    }

    /// Whether a full or hand pose has rotations for this skeleton's base.
    pub fn supports(&self, skel: &Skeleton, id: &str) -> bool {
        self.targets.get(&skel.base).is_some_and(|t| t.contains_key(id))
    }

    fn rows(&self, skel: &Skeleton, id: &str) -> Result<Vec<(usize, Quat)>, String> {
        let rows = self.targets.get(&skel.base).and_then(|t| t.get(id)).ok_or_else(|| format!("the pose library has no rotations of {id} for {}", skel.base))?;
        rows.iter().map(|(name, q)| Ok((skel.joint(name).ok_or_else(|| format!("the skeleton has no joint {name}"))?, quat(*q).ok_or("not a rotation")?))).collect()
    }

    /// A full-body pose applied over `base` by `amount` (0 keeps `base`, 1 is the pose), `mirrored` with left and
    /// right exchanged. The result stands on the floor (its stance is `LIBRARY_STANCE`, which `stances` must hold)
    /// whatever `base` stood or sat on: feet the pose plants are solved onto the floor with this skeleton's own leg
    /// lengths, a leap keeps its height. For a slider, keep `base` as it was when the drag began and call this for
    /// each value. The pose's face comes separately, from `face`. Over a kneeling or seated `base` the first step from
    /// 0 changes what the body rests on, so it jumps by up to 5 cm there.
    #[allow(clippy::too_many_arguments)]
    pub fn full(&self, skel: &Skeleton, stances: &Library, limits: &Limits, base: &PoseState, id: &str, amount: f32, mirrored: bool) -> Result<PoseState, String> {
        let pose = self.get(id).filter(|p| p.category == Category::Full).ok_or_else(|| format!("no full pose {id}"))?;
        let amount = share(amount)?;
        if amount == 0.0 {
            return Ok(base.clone());
        }
        let before = base.solve(skel, stances, limits)?;
        let rest_world = skel.world_rotations(&skel.rest_rotations());
        let mut turn = vec![Quat::IDENTITY; skel.len()];
        for (j, q) in self.rows(skel, id)? {
            if mirrored {
                turn[skel.mirror[j]] = across(&rest_world, j, skel.mirror[j], q);
            } else {
                turn[j] = q;
            }
        }
        let mut locals: Vec<Quat> = (0..skel.len()).map(|j| before.locals[j].slerp((skel.rest[j].r * turn[j]).normalize(), amount).normalize()).collect();
        let mut out = PoseState { stance: Some(StanceRef { name: LIBRARY_STANCE.to_string(), amount: 1.0, offset: Default::default(), mirrored: false }), deltas: BTreeMap::new(), ..base.clone() };
        let stood = out.solve(skel, stances, limits)?;
        if stood.ground != Ground::Feet {
            return Err(format!("the stance {LIBRARY_STANCE} does not stand on the floor"));
        }
        if pose.planted == [true, true] {
            plant(skel, &mut locals);
            for _ in 0..PLANT_PASSES {
                if !out.limits || !within(skel, limits, &mut locals, &stood.stance_locals) {
                    break;
                }
                plant(skel, &mut locals);
            }
        }
        let own: Vec<usize> = (0..skel.len()).filter(|j| !limits.followers.iter().any(|f| f.joint == *j)).collect();
        out.store(skel, &stood, &locals, &own);
        let floor = if before.ground == Ground::Feet { base.offset[1] * (1.0 - amount) } else { 0.0 };
        out.offset[1] = floor + pose.lift * leg_length(skel) * amount;
        Ok(out)
    }

    /// A hand pose applied over `base` to one or both hands by `amount`. Only the fingers move; a pose authored on
    /// one hand is mirrored through the rest frames for the other, and rotations of joints not under a hand are left out.
    #[allow(clippy::too_many_arguments)]
    pub fn hand(&self, skel: &Skeleton, stances: &Library, limits: &Limits, base: &PoseState, id: &str, hands: Hands, amount: f32) -> Result<PoseState, String> {
        self.get(id).filter(|p| p.category == Category::Hands).ok_or_else(|| format!("no hand pose {id}"))?;
        let amount = share(amount)?;
        let mut out = base.clone();
        if amount == 0.0 {
            return Ok(out);
        }
        let before = base.solve(skel, stances, limits)?;
        let rest_world = skel.world_rotations(&skel.rest_rotations());
        let mut locals = before.locals.clone();
        let mut touched = Vec::new();
        let palms: Vec<usize> = ["hand_l", "hand_r"].iter().filter_map(|r| skel.role(r)).collect();
        let finger = |j: usize| palms.iter().any(|h| *h != j && skel.descends_from(j, *h));
        for (j, q) in self.rows(skel, id)?.into_iter().filter(|r| finger(r.0)) {
            let m = skel.mirror[j];
            for (to, turn) in [(j, q), (m, across(&rest_world, j, m, q))] {
                let left = skel.side_of(to) > 0.0;
                if (left && hands == Hands::Right) || (!left && hands == Hands::Left) || touched.contains(&to) {
                    continue;
                }
                locals[to] = before.locals[to].slerp((skel.rest[to].r * turn).normalize(), amount).normalize();
                touched.push(to);
            }
        }
        out.store(skel, &before, &locals, &touched);
        Ok(out)
    }

    /// A face, eye or mouth pose (or a full pose's face) applied over `base` by `amount`. Only the controls the
    /// pose's category owns change; an eye pose leaves the mouth alone and a mouth pose the eyes. The gaze changes
    /// with full poses only: the library's other poses do not turn the eyes.
    pub fn face(&self, id: &str, base: &FacePose, amount: f32, mirrored: bool) -> Result<FacePose, String> {
        let pose = self.get(id).ok_or_else(|| format!("no pose {id}"))?;
        let face = pose.face.as_ref().ok_or_else(|| format!("the pose {id} has no face"))?;
        let amount = share(amount)?;
        let face = if mirrored { face.mirrored() } else { face.clone() };
        let scope = self.scopes.get(pose.category.as_str());
        let mut out = base.clone();
        let ids: BTreeSet<&String> = base.controls.keys().chain(face.controls.keys()).filter(|c| scope.is_none_or(|s| s.contains(c))).collect();
        for c in ids {
            let (from, to) = (base.controls.get(c).copied().unwrap_or(0.0), face.controls.get(c).copied().unwrap_or(0.0));
            let v = from + (to - from) * amount;
            if v.abs() < 1e-4 {
                out.controls.remove(c);
            } else {
                out.controls.insert(c.clone(), v);
            }
        }
        if let Some(to) = face.gaze {
            let from = base.gaze.unwrap_or_default();
            let mut g = from;
            for (e, eye) in g.iter_mut().enumerate() {
                for (a, v) in eye.iter_mut().enumerate() {
                    *v = from[e][a] + (to[e][a] - from[e][a]) * amount;
                }
            }
            out.gaze = Some(g);
        }
        Ok(out)
    }
}

fn share(amount: f32) -> Result<f32, String> {
    if amount.is_finite() {
        Ok(amount.clamp(0.0, 1.0))
    } else {
        Err("the amount is not a number".into())
    }
}

/// Brings the legs' joints within their limits as a solve will, and says whether any had to move: a foot held level
/// by the floor solve can pass its own range, and must be levelled again from where it can stand.
fn within(skel: &Skeleton, limits: &Limits, locals: &mut [Quat], keep: &[Quat]) -> bool {
    let mut moved = false;
    for limb in [Limb::LegLeft, Limb::LegRight] {
        for j in skel.chain(limb).into_iter().flatten() {
            let rest = skel.rest[j].r;
            let to = (rest * limits.clamp(j, rest.inverse() * locals[j], rest.inverse() * keep[j])).normalize();
            moved |= to.angle_between(locals[j]) > 1e-3;
            locals[j] = to;
        }
    }
    moved
}

/// A rotation from rest at joint `from`, as its mirror pair `to` makes it.
fn across(rest_world: &[Quat], from: usize, to: usize, q: Quat) -> Quat {
    let world = rest_world[from] * q * rest_world[from].inverse();
    (rest_world[to].inverse() * reflect(world) * rest_world[to]).normalize()
}

fn leg_length(skel: &Skeleton) -> f32 {
    let w = skel.world(&skel.rest_rotations(), Vec3::ZERO);
    let of = |a: &str, b: &str| Some(w[skel.role(a)?].p.y - w[skel.role(b)?].p.y);
    let legs: Vec<f32> = [of("thigh_l", "foot_l"), of("thigh_r", "foot_r")].into_iter().flatten().collect();
    if legs.is_empty() {
        0.0
    } else {
        legs.iter().sum::<f32>() / legs.len() as f32
    }
}
