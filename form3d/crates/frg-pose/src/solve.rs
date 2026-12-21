use std::collections::BTreeMap;

use frg_body::{BodyModel, Evaluated, Options, Pose, Shape};
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::ik::{self, Reach, ViewPlane};
use crate::limits::{from_degrees, to_degrees, Limits};
use crate::skeleton::{Frame, Limb, Skeleton};
use crate::stance::{self, Ground, Library, Values};

pub const FORMAT: u32 = 1;

/// A stance by name, scaled by `amount` and then offset by `offset`, number by number.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StanceRef {
    pub name: String,
    #[serde(default = "one")]
    pub amount: f32,
    #[serde(default)]
    pub offset: Values,
    /// Mirror the template (left and right swapped) before scaling.
    #[serde(default)]
    pub mirrored: bool,
}

fn one() -> f32 {
    1.0
}

fn yes() -> bool {
    true
}

fn format() -> u32 {
    FORMAT
}

/// A pose as it is stored: a stance, then per-joint local Euler deltas in degrees keyed by joint name (x first,
/// then y, then z, in the joint's own frame), then the placement on the ground, then a hand-placed translation in
/// metres. `limits` clamps every joint the deltas touch to its range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PoseState {
    #[serde(default = "format")]
    pub format: u32,
    #[serde(default)]
    pub stance: Option<StanceRef>,
    #[serde(default)]
    pub deltas: BTreeMap<String, [f32; 3]>,
    #[serde(default)]
    pub offset: [f32; 3],
    #[serde(default = "yes")]
    pub limits: bool,
}

impl Default for PoseState {
    fn default() -> Self {
        PoseState { format: FORMAT, stance: None, deltas: BTreeMap::new(), offset: [0.0; 3], limits: true }
    }
}

/// A solved pose: every joint's local rotation, the rotations before the deltas (the stance layer), the world
/// translation that places the body, the ground rule that placed it, and each joint's world frame.
#[derive(Debug, Clone)]
pub struct Solved {
    pub locals: Vec<Quat>,
    pub stance_locals: Vec<Quat>,
    pub root: Vec3,
    pub placement: Vec3,
    pub ground: Ground,
    pub world: Vec<Frame>,
}

/// A body evaluated at a pose: the frg-body result moved by the placement (for `Ground::Lowest`, onto the floor by
/// its lowest vertex), and the placement used, which drags take to turn world targets into the pose's space.
#[derive(Debug, Clone)]
pub struct Posed {
    pub body: Evaluated,
    pub placement: Vec3,
}

/// How high an ankle stands above the floor when its foot, at its current angle, touches the floor with its
/// lowest sole point (the foot clearance for a flat foot).
fn drop(skel: &Skeleton, w: &[Frame], k: usize) -> f32 {
    let limb = [Limb::LegLeft, Limb::LegRight][k];
    match (skel.chain(limb), skel.sole_low(k, w)) {
        (Some([_, _, c]), Some(low)) => w[c].p.y - low.y,
        _ => skel.clearance[k],
    }
}

fn ankle_targets(skel: &Skeleton, w: &[Frame]) -> Vec<(Limb, Vec3)> {
    [Limb::LegLeft, Limb::LegRight]
        .into_iter()
        .enumerate()
        .filter_map(|(k, limb)| {
            let [_, _, c] = skel.chain(limb)?;
            Some((limb, Vec3::new(w[c].p.x, drop(skel, w, k), w[c].p.z)))
        })
        .collect()
}

/// The two-leg floor solve: the root height at which the straighter leg reaches the floor with its stance bend,
/// lowered if needed so both can reach with their fitted lengths, then each leg solved to its ankle target (the
/// ankle at the height where its foot, at the stance's angle, touches the floor) with the foot's angle held.
pub(crate) fn plant(skel: &Skeleton, locals: &mut [Quat]) -> Vec3 {
    let w = skel.world(locals, Vec3::ZERO);
    let mut stance_y = f32::NEG_INFINITY;
    let mut reach_y = f32::INFINITY;
    for (k, limb) in [Limb::LegLeft, Limb::LegRight].into_iter().enumerate() {
        let Some([a, b, c]) = skel.chain(limb) else { continue };
        let hip = w[a].p;
        let off = w[c].p - hip;
        let horizontal = Vec3::new(off.x, 0.0, off.z).length();
        let length = ((w[b].p - hip).length() + (w[c].p - w[b].p).length()) * 0.999;
        let d = off.length();
        let h = drop(skel, &w, k);
        stance_y = stance_y.max(h + (d * d - horizontal * horizontal).max(0.0).sqrt() - hip.y);
        reach_y = reach_y.min(h + (length * length - horizontal * horizontal).max(0.0).sqrt() - hip.y);
    }
    if !stance_y.is_finite() || !reach_y.is_finite() {
        return Vec3::ZERO;
    }
    let root = Vec3::new(0.0, stance_y.min(reach_y), 0.0);
    let w = skel.world(locals, root);
    for (limb, target) in ankle_targets(skel, &w) {
        ik::two_link(skel, locals, root, limb, target, None, true);
    }
    foot_lock(skel, locals, root);
    root
}

pub const FOOT_LOCK_M: f32 = 0.0002;

/// Levels the two soles: while their lowest points differ by `FOOT_LOCK_M` or more (a foot the reach cap or the
/// sole sampling left low), the lower leg's ankle is raised by the gap with the foot's angle held. At most three
/// passes; a leg that cannot reach keeps what it has.
fn foot_lock(skel: &Skeleton, locals: &mut [Quat], root: Vec3) {
    for _ in 0..3 {
        let w = skel.world(locals, root);
        let (Some(l), Some(r)) = (skel.sole_low(0, &w), skel.sole_low(1, &w)) else { return };
        let gap = l.y - r.y;
        if gap.abs() < FOOT_LOCK_M {
            return;
        }
        let limb = if gap < 0.0 { Limb::LegLeft } else { Limb::LegRight };
        let Some([_, _, c]) = skel.chain(limb) else { return };
        ik::two_link(skel, locals, root, limb, w[c].p + Vec3::Y * gap.abs(), None, true);
    }
}

/// Sits the hips on a seat: the root height that puts the hip joints the seat depth above the seat, then each leg
/// solved to put its ankle at foot clearance above the floor below its stance position (dangling if it cannot reach).
fn seat(skel: &Skeleton, locals: &mut [Quat], height_mm: f32) -> Vec3 {
    let w = skel.world(locals, Vec3::ZERO);
    let hips: Vec<f32> = [Limb::LegLeft, Limb::LegRight].iter().filter_map(|l| skel.chain(*l)).map(|c| w[c[0]].p.y).collect();
    if hips.is_empty() {
        return Vec3::ZERO;
    }
    let hip_y = hips.iter().sum::<f32>() / hips.len() as f32;
    let root = Vec3::new(0.0, height_mm.max(0.0) / 1000.0 + skel.seat - hip_y, 0.0);
    let w = skel.world(locals, root);
    for (limb, target) in ankle_targets(skel, &w) {
        ik::two_link(skel, locals, root, limb, target, None, true);
    }
    root
}

impl PoseState {
    /// The stance's effective values, or none.
    pub fn values(&self, library: &Library) -> Option<(Values, Ground, bool)> {
        let r = self.stance.as_ref()?;
        let s = library.get(&r.name)?;
        let base = if r.mirrored { s.values.mirrored() } else { s.values };
        Some((base.scaled(r.amount).plus(r.offset), s.ground, s.widen))
    }

    /// Solves the pose on a skeleton: the stance on the rest pose, the ground rule (two-leg floor solve or seat),
    /// the deltas, the joint limits on the joints the deltas touch, the twist followers, and the placement: for
    /// `Feet` the lowest sole point goes back to the floor, for `Seat` the seat keeps the hips, for `Lowest` the
    /// placement is zero here and `evaluate` grounds the mesh; the hand-placed offset is added last.
    pub fn solve(&self, skel: &Skeleton, library: &Library, limits: &Limits) -> Result<Solved, String> {
        if let Some(r) = &self.stance {
            if library.get(&r.name).is_none() {
                return Err(format!("no stance named {}", r.name));
            }
        }
        let mut locals = skel.rest_rotations();
        let (ground, root) = match self.values(library) {
            Some((values, ground, widen)) => {
                stance::apply(skel, &mut locals, &values, widen, ground != Ground::Lowest);
                let root = match ground {
                    Ground::Feet => plant(skel, &mut locals),
                    Ground::Seat { height_mm } => seat(skel, &mut locals, height_mm),
                    Ground::Lowest => Vec3::ZERO,
                };
                (ground, root)
            }
            None => (Ground::Feet, Vec3::ZERO),
        };
        let stance_locals = locals.clone();
        for (name, e) in &self.deltas {
            let j = skel.joint(name).ok_or_else(|| format!("the skeleton has no joint {name}"))?;
            if e.iter().any(|x| !x.is_finite()) {
                return Err(format!("the delta for {name} is not a rotation"));
            }
            locals[j] = (locals[j] * from_degrees(*e)).normalize();
            if self.limits {
                let rest = skel.rest[j].r;
                let delta = limits.clamp(j, rest.inverse() * locals[j], rest.inverse() * stance_locals[j]);
                locals[j] = (rest * delta).normalize();
            }
        }
        limits.follow(skel, &mut locals);
        let mut world = skel.world(&locals, root);
        let mut placement = Vec3::ZERO;
        if ground == Ground::Feet && self.stance.is_some() {
            let lowest = (0..2).filter_map(|k| skel.sole_low(k, &world).map(|p| p.y)).fold(f32::INFINITY, f32::min);
            if lowest.is_finite() {
                placement.y = -lowest;
            }
        }
        placement += Vec3::from(self.offset);
        for f in world.iter_mut() {
            f.p += placement;
        }
        Ok(Solved { locals, stance_locals, root, placement, ground, world })
    }

    /// Writes the deltas that turn `stance_locals` into `locals` for the given joints (dropping near-zero ones).
    pub fn store(&mut self, skel: &Skeleton, solved: &Solved, locals: &[Quat], joints: &[usize]) {
        for &j in joints {
            let d = (solved.stance_locals[j].inverse() * locals[j]).normalize();
            let e = to_degrees(d);
            if e.iter().all(|x| x.abs() < 1e-4) {
                self.deltas.remove(&skel.names[j]);
            } else {
                self.deltas.insert(skel.names[j].clone(), e);
            }
        }
    }

    /// Drags a hand or foot to a world target (two-link IK), storing the result as deltas. `view` keeps the reach
    /// clamp in the camera's plane; `keep_end` holds the hand's or foot's world angle. `placement` is the one the
    /// shown body was placed with (`Posed::placement`, which `Ground::Lowest` needs); None takes the solve's own.
    #[allow(clippy::too_many_arguments)]
    pub fn drag_limb(&mut self, skel: &Skeleton, library: &Library, limits: &Limits, limb: Limb, target: Vec3, view: Option<ViewPlane>, keep_end: bool, placement: Option<Vec3>) -> Result<Reach, String> {
        let solved = self.solve(skel, library, limits)?;
        let mut locals = solved.locals.clone();
        let place = placement.unwrap_or(solved.placement);
        let reach = ik::two_link(skel, &mut locals, solved.root, limb, target - place, view, keep_end).ok_or("the skeleton has no such limb")?;
        let chain = skel.chain(limb).ok_or("the skeleton has no such limb")?;
        self.store(skel, &solved, &locals, &chain);
        Ok(reach)
    }

    /// Drags the hips by `delta` (metres, world): the pelvis moves rigidly and both legs are solved back to their
    /// planted ankles with the feet held flat. On the floor the vertical part goes into the legs (the floor rule
    /// keeps the feet down); seated or lying it moves the body.
    pub fn drag_hips(&mut self, skel: &Skeleton, library: &Library, limits: &Limits, delta: Vec3) -> Result<(), String> {
        let solved = self.solve(skel, library, limits)?;
        let mut locals = solved.locals.clone();
        let mut touched = Vec::new();
        for limb in [Limb::LegLeft, Limb::LegRight] {
            let Some(chain) = skel.chain(limb) else { continue };
            let ankle = solved.world[chain[2]].p - solved.placement;
            ik::two_link(skel, &mut locals, solved.root, limb, ankle - delta, None, true);
            touched.extend(chain);
        }
        self.store(skel, &solved, &locals, &touched);
        self.offset[0] += delta.x;
        self.offset[2] += delta.z;
        if solved.ground != Ground::Feet || self.stance.is_none() {
            self.offset[1] += delta.y;
        }
        Ok(())
    }

    /// Drags the chest (the top spine joint) toward a world target, the rotation shared evenly over the spine.
    pub fn drag_chest(&mut self, skel: &Skeleton, library: &Library, limits: &Limits, target: Vec3, placement: Option<Vec3>) -> Result<(), String> {
        let spine = skel.role_all("spine").to_vec();
        let top = *spine.last().ok_or("the skeleton has no spine")?;
        let solved = self.solve(skel, library, limits)?;
        let mut locals = solved.locals.clone();
        let share = 1.0 / spine.len() as f32;
        let joints: Vec<(usize, f32)> = spine.iter().map(|j| (*j, share)).collect();
        let effector = |w: &[Frame]| skel.next(top).map(|n| w[n].p).or(Some(w[top].p));
        ik::shared(skel, &mut locals, solved.root, &joints, effector, target - placement.unwrap_or(solved.placement));
        self.store(skel, &solved, &locals, &spine);
        Ok(())
    }

    /// Drags the top of the head toward a world target, shared over the head (45 %), the neck (35 %) and the top
    /// two spine joints (20 %).
    pub fn drag_head(&mut self, skel: &Skeleton, library: &Library, limits: &Limits, target: Vec3, placement: Option<Vec3>) -> Result<(), String> {
        let head = skel.role("head").ok_or("the skeleton has no head")?;
        let mut joints: Vec<(usize, f32)> = Vec::new();
        let spine = skel.role_all("spine");
        let upper: Vec<usize> = spine.iter().rev().take(2).rev().copied().collect();
        for j in &upper {
            joints.push((*j, 0.2 / upper.len() as f32));
        }
        if let Some(n) = skel.role("neck") {
            joints.push((n, 0.35));
        }
        joints.push((head, 0.45));
        let total: f32 = joints.iter().map(|x| x.1).sum();
        for j in joints.iter_mut() {
            j.1 /= total;
        }
        let solved = self.solve(skel, library, limits)?;
        let mut locals = solved.locals.clone();
        ik::shared(skel, &mut locals, solved.root, &joints, |w| skel.crown_at(w), target - placement.unwrap_or(solved.placement));
        let touched: Vec<usize> = joints.iter().map(|x| x.0).collect();
        self.store(skel, &solved, &locals, &touched);
        Ok(())
    }

    /// Serialises the pose as versioned JSON bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// Reads a pose written by `to_bytes`; a newer format is refused.
    pub fn from_bytes(bytes: &[u8]) -> Result<PoseState, String> {
        let p: PoseState = serde_json::from_slice(bytes).map_err(|e| format!("not a pose: {e}"))?;
        if p.format > FORMAT {
            return Err(format!("pose format {} is newer than this build reads ({FORMAT})", p.format));
        }
        Ok(p)
    }
}

impl Solved {
    /// The frg-body pose that gives these local rotations: each joint's rotation relative to its rest rotation, for
    /// `Pose::rotations`. The placement is not in it; `evaluate` applies it.
    pub fn body_pose(&self, skel: &Skeleton) -> Pose {
        let mut rotations = BTreeMap::new();
        for j in 0..skel.len() {
            let d = (skel.rest[j].r.inverse() * self.locals[j]).normalize();
            if d.w.abs() < 1.0 - 1e-10 {
                rotations.insert(skel.names[j].clone(), d.to_array());
            }
        }
        Pose { preset: None, parameters: BTreeMap::new(), rotations }
    }
}

/// Evaluates a frg-body body at a solved pose: frg-body with grounding off (the skeleton's height pin and
/// `correctives`, which an app passes as true only when a person turned MHR's pose correctives on: no crate here
/// does), then the whole result moved by the placement; for `Ground::Lowest` the lowest vertex is put on
/// y = 0 first. Joint and root matrices move with the mesh.
pub fn evaluate(model: &BodyModel, shape: &Shape, skel: &Skeleton, solved: &Solved, correctives: bool) -> Result<Posed, String> {
    let opts = Options { height_m: skel.height_m, correctives, ground: false, plant_feet: false };
    let body = model.evaluate(shape, &solved.body_pose(skel), &opts)?;
    place(body, skel, solved)
}

/// `evaluate` on a body with rest-space offsets per mesh vertex and per joint (frg-layers' `Applied::offsets` and
/// `Applied::joints`) through `BodyModel::evaluate_layered`, so edit layers pose with the stance. The skeleton
/// should come from `Skeleton::from_layered` with the same offsets.
pub fn evaluate_layered(model: &BodyModel, shape: &Shape, skel: &Skeleton, solved: &Solved, correctives: bool, offsets: &[Vec3], joints: &[Vec3]) -> Result<Posed, String> {
    let opts = Options { height_m: skel.height_m, correctives, ground: false, plant_feet: false };
    let body = model.evaluate_layered(shape, &solved.body_pose(skel), &opts, offsets, joints)?;
    place(body, skel, solved)
}

fn place(mut body: Evaluated, skel: &Skeleton, solved: &Solved) -> Result<Posed, String> {
    let mut placement = solved.placement;
    if solved.ground == Ground::Lowest {
        let lowest = body.positions.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        if lowest.is_finite() {
            placement.y -= lowest;
        }
    }
    let lift = solved.root + placement;
    for p in body.positions.iter_mut() {
        *p = (Vec3::from(*p) + lift).to_array();
    }
    let t = Mat4::from_translation(lift);
    for m in body.joints.iter_mut() {
        *m = t * *m;
    }
    for (j, m) in body.locals.iter_mut().enumerate() {
        if skel.parents[j].is_none() {
            *m = t * *m;
        }
    }
    Ok(Posed { body, placement })
}
