use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::skeleton::{rotate_world, set_world_rotation, Limb, Skeleton};

const LIBRARY: &str = include_str!("../data/stances.json");

/// A limb's direction and bend in degrees. `abduct` swings it out to the side from hanging, `flex` forward,
/// `bend` folds the elbow or knee, `plane` turns the bend toward the midline, `twist` rolls the limb inward.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LimbValues {
    pub abduct: f32,
    pub flex: f32,
    pub bend: f32,
    pub plane: f32,
    pub twist: f32,
}

/// A hand or foot in degrees: `flex` (toward the palm, or the toes down), `side` (the hand toward the thumb, the
/// sole turned inward), `twist` (the hand rolled inward about the forearm, the toes turned inward), `curl` (fingers
/// or toes toward the palm or sole).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EndValues {
    pub flex: f32,
    pub side: f32,
    pub twist: f32,
    pub curl: f32,
}

/// One side's values: clavicle (raise, forward), arm, hand, leg, foot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SideValues {
    pub clavicle: [f32; 2],
    pub arm: LimbValues,
    pub hand: EndValues,
    pub leg: LimbValues,
    pub foot: EndValues,
}

/// The trunk in degrees, each as (forward bend, bend toward the body's left, turn toward the left).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Posture {
    pub pelvis: [f32; 3],
    pub spine: [f32; 3],
    pub neck: [f32; 3],
    pub head: [f32; 3],
}

/// A stance's numbers: the posture, the values both sides share, and each side's own values added to them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Values {
    pub posture: Posture,
    pub both: SideValues,
    pub left: SideValues,
    pub right: SideValues,
}

fn limb_fields(l: &mut LimbValues) -> [&mut f32; 5] {
    [&mut l.abduct, &mut l.flex, &mut l.bend, &mut l.plane, &mut l.twist]
}

fn end_fields(e: &mut EndValues) -> [&mut f32; 4] {
    [&mut e.flex, &mut e.side, &mut e.twist, &mut e.curl]
}

fn side_fields(s: &mut SideValues) -> Vec<&mut f32> {
    let mut out: Vec<&mut f32> = s.clavicle.iter_mut().collect();
    out.extend(limb_fields(&mut s.arm));
    out.extend(end_fields(&mut s.hand));
    out.extend(limb_fields(&mut s.leg));
    out.extend(end_fields(&mut s.foot));
    out
}

impl Values {
    /// Every number, in a fixed order.
    pub fn fields(&mut self) -> Vec<&mut f32> {
        let p = &mut self.posture;
        let mut out: Vec<&mut f32> = p.pelvis.iter_mut().chain(p.spine.iter_mut()).chain(p.neck.iter_mut()).chain(p.head.iter_mut()).collect();
        out.extend(side_fields(&mut self.both));
        out.extend(side_fields(&mut self.left));
        out.extend(side_fields(&mut self.right));
        out
    }

    /// Every number times `k`.
    pub fn scaled(mut self, k: f32) -> Values {
        for f in self.fields() {
            *f *= k;
        }
        self
    }

    /// The sum of two sets of values, number by number.
    pub fn plus(mut self, mut other: Values) -> Values {
        for (a, b) in self.fields().into_iter().zip(other.fields()) {
            *a += *b;
        }
        self
    }

    /// One side's values: `both` plus that side's own.
    pub fn side(&self, left: bool) -> SideValues {
        let mut out = self.both;
        let mut own = if left { self.left } else { self.right };
        for (a, b) in side_fields(&mut out).into_iter().zip(side_fields(&mut own)) {
            *a += *b;
        }
        out
    }

    /// The mirror image: the sides swapped and the posture's sideways bends and turns negated.
    pub fn mirrored(mut self) -> Values {
        std::mem::swap(&mut self.left, &mut self.right);
        for t in [&mut self.posture.pelvis, &mut self.posture.spine, &mut self.posture.neck, &mut self.posture.head] {
            t[1] = -t[1];
            t[2] = -t[2];
        }
        self
    }

    /// The symmetric copy of one side onto the other, with the posture's sideways bends and turns removed.
    pub fn copied(mut self, from_left: bool) -> Values {
        if from_left {
            self.right = self.left;
        } else {
            self.left = self.right;
        }
        for t in [&mut self.posture.pelvis, &mut self.posture.spine, &mut self.posture.neck, &mut self.posture.head] {
            t[1] = 0.0;
            t[2] = 0.0;
        }
        self
    }
}

/// Where a stance meets the ground: standing on both feet on the floor (the two-leg solver), sitting on a seat at a
/// height in millimetres with the feet on the floor, or resting on whatever part is lowest (floor sitting,
/// kneeling, lying).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Ground {
    #[default]
    Feet,
    Seat { height_mm: f32 },
    Lowest,
}

fn yes() -> bool {
    true
}

/// A named stance template.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stance {
    pub name: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub ground: Ground,
    /// Whether the body's abduction hint widens the arms and legs.
    #[serde(default = "yes")]
    pub widen: bool,
    #[serde(default)]
    pub values: Values,
}

/// A set of stances by name: form3d's own library, or one an app reads from its own JSON.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Library {
    pub stances: Vec<Stance>,
}

impl Library {
    /// form3d's library of about twenty stances.
    pub fn builtin() -> Library {
        Library::from_json(LIBRARY).unwrap_or_default()
    }

    /// A library from a JSON array of stances.
    pub fn from_json(text: &str) -> Result<Library, String> {
        let stances: Vec<Stance> = serde_json::from_str(text).map_err(|e| format!("stance library: {e}"))?;
        for (i, s) in stances.iter().enumerate() {
            if s.name.is_empty() || stances[..i].iter().any(|t| t.name == s.name) {
                return Err(format!("stance library: stance {i} has an empty or repeated name"));
            }
        }
        Ok(Library { stances })
    }

    pub fn get(&self, name: &str) -> Option<&Stance> {
        self.stances.iter().find(|s| s.name == name)
    }

    pub fn names(&self) -> Vec<&str> {
        self.stances.iter().map(|s| s.name.as_str()).collect()
    }

    /// Adds a stance, replacing one of the same name.
    pub fn add(&mut self, stance: Stance) {
        match self.stances.iter().position(|s| s.name == stance.name) {
            Some(i) => self.stances[i] = stance,
            None => self.stances.push(stance),
        }
    }
}

fn trunk(t: [f32; 3]) -> Quat {
    Quat::from_rotation_y(t[2].to_radians()) * Quat::from_rotation_x(t[0].to_radians()) * Quat::from_rotation_z(-t[1].to_radians())
}

fn turn_toward(v: Vec3, axis: Vec3, toward: Vec3, degrees: f32) -> Vec3 {
    let a = axis.try_normalize().unwrap_or(Vec3::Y);
    let sign = if a.cross(v).dot(toward) >= 0.0 { 1.0 } else { -1.0 };
    Quat::from_axis_angle(a, sign * degrees.to_radians()) * v
}

fn swing_to(skel: &Skeleton, locals: &mut [Quat], j: usize, child: usize, target: Vec3) {
    let w = skel.world(locals, Vec3::ZERO);
    let (Some(u), Some(d)) = ((w[child].p - w[j].p).try_normalize(), target.try_normalize()) else { return };
    rotate_world(skel, locals, j, Quat::from_rotation_arc(u, d));
}

fn align_hinge(skel: &Skeleton, locals: &mut [Quat], limb: Limb, upper: usize, d: Vec3, desired: Vec3) {
    let w = skel.world(locals, Vec3::ZERO);
    let (Some(h), Some(want)) = (skel.hinge(limb, &w), desired.try_normalize()) else { return };
    let Some(h) = (h - d * d.dot(h)).try_normalize() else { return };
    let angle = d.dot(h.cross(want)).atan2(h.dot(want));
    rotate_world(skel, locals, upper, Quat::from_axis_angle(d, angle));
}

fn bent(d: Vec3, toward: Vec3, degrees: f32) -> Vec3 {
    let axis = d.cross(toward).try_normalize().unwrap_or(Vec3::X);
    Quat::from_axis_angle(axis, degrees.to_radians()) * d
}

/// A hand's palm normal and its finger direction at a pose, from its index and little finger chains.
pub(crate) fn palm(skel: &Skeleton, w: &[crate::skeleton::Frame], hand: usize, side: f32) -> Option<(Vec3, Vec3)> {
    let first = |token: &str| skel.children[hand].iter().copied().find(|c| skel.names[*c].to_ascii_lowercase().contains(token));
    let index = first("index")?;
    let pinky = first("pinky").or_else(|| first("little"))?;
    let middle = first("middle").unwrap_or(index);
    let dir = (w[middle].p - w[hand].p).try_normalize()?;
    let across = w[index].p - w[pinky].p;
    let normal = (dir.cross(across) * side).try_normalize()?;
    Some((normal, dir))
}

fn curl_chains(skel: &Skeleton, locals: &mut [Quat], end: usize, normal: Vec3, degrees: f32) {
    if degrees == 0.0 {
        return;
    }
    for &first in &skel.children[end].clone() {
        let thumb = skel.names[first].to_ascii_lowercase().contains("thumb");
        let angle = if thumb { degrees * 0.5 } else { degrees };
        let mut at = Some(first);
        while let Some(j) = at {
            let Some(next) = skel.next(j) else { break };
            let w = skel.world(locals, Vec3::ZERO);
            if let Some(axis) = (w[next].p - w[j].p).cross(normal).try_normalize() {
                rotate_world(skel, locals, j, Quat::from_axis_angle(axis, angle.to_radians()));
            }
            at = Some(next);
        }
    }
}

/// Poses `locals` (starting from rest) into a stance's values: pelvis, spine shared over its joints, neck, head,
/// clavicles, then each arm and leg set by direction in the body's frame (so a stance reads the same on any base),
/// with the hands, fingers, feet and toes after them. With `flat_feet` (standing, seated on a chair) the feet keep
/// their rest orientation turned with the leg's heading, else they follow the shins; then the foot values flex
/// them. `widen` adds the skeleton's abduction hint.
pub fn apply(skel: &Skeleton, locals: &mut [Quat], v: &Values, widen: bool, flat_feet: bool) {
    let p = &v.posture;
    if let Some(j) = skel.role("pelvis") {
        rotate_world(skel, locals, j, trunk(p.pelvis));
    }
    let spine = skel.role_all("spine").to_vec();
    if !spine.is_empty() {
        let part = Quat::IDENTITY.slerp(trunk(p.spine), 1.0 / spine.len() as f32);
        for j in spine {
            rotate_world(skel, locals, j, part);
        }
    }
    if let Some(j) = skel.role("neck") {
        rotate_world(skel, locals, j, trunk(p.neck));
    }
    if let Some(j) = skel.role("head") {
        rotate_world(skel, locals, j, trunk(p.head));
    }
    for (left, tag) in [(true, "l"), (false, "r")] {
        let side = if left { 1.0 } else { -1.0 };
        let s = v.side(left);
        let medial = Vec3::X * -side;
        let r = |name: &str| skel.role(&format!("{name}_{tag}"));
        if let (Some(c), Some(u)) = (r("clavicle"), r("upperarm")) {
            let w = skel.world(locals, Vec3::ZERO);
            if let Some(d) = (w[u].p - w[c].p).try_normalize() {
                let up = Quat::from_axis_angle(d.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::Z), s.clavicle[0].to_radians());
                let fwd = Quat::from_axis_angle(d.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::Y), s.clavicle[1].to_radians());
                rotate_world(skel, locals, c, fwd * up);
            }
        }
        if let (Some(upper), Some(lower), Some(hand)) = (r("upperarm"), r("lowerarm"), r("hand")) {
            let a = s.arm;
            let abduct = a.abduct + if widen { skel.abduction.arms } else { 0.0 };
            let q = Quat::from_rotation_x(-a.flex.to_radians()) * Quat::from_rotation_z(side * abduct.to_radians());
            let (d, front) = (q * Vec3::NEG_Y, q * Vec3::Z);
            let toward = turn_toward(front, d, medial, a.plane + a.twist);
            swing_to(skel, locals, upper, lower, d);
            align_hinge(skel, locals, if left { Limb::ArmLeft } else { Limb::ArmRight }, upper, d, d.cross(toward));
            let e = bent(d, toward, a.bend);
            swing_to(skel, locals, lower, hand, e);
            let h = s.hand;
            if h.twist != 0.0 {
                let carrier = skel.parents[hand].filter(|p| *p != lower).unwrap_or(hand);
                rotate_world(skel, locals, carrier, Quat::from_axis_angle(e, side * h.twist.to_radians()));
            }
            let w = skel.world(locals, Vec3::ZERO);
            if let Some((normal, dir)) = palm(skel, &w, hand, side) {
                if h.flex != 0.0 {
                    if let Some(axis) = dir.cross(normal).try_normalize() {
                        rotate_world(skel, locals, hand, Quat::from_axis_angle(axis, h.flex.to_radians()));
                    }
                }
                if h.side != 0.0 {
                    rotate_world(skel, locals, hand, Quat::from_axis_angle(normal, side * h.side.to_radians()));
                }
                let w = skel.world(locals, Vec3::ZERO);
                if let Some((normal, _)) = palm(skel, &w, hand, side) {
                    curl_chains(skel, locals, hand, normal, h.curl);
                }
            } else if h.flex != 0.0 {
                let axis = d.cross(e).try_normalize().unwrap_or(Vec3::X * side);
                rotate_world(skel, locals, hand, Quat::from_axis_angle(axis, h.flex.to_radians()));
            }
        }
        if let (Some(thigh), Some(shin), Some(foot)) = (r("thigh"), r("shin"), r("foot")) {
            let l = s.leg;
            let abduct = l.abduct + if widen { skel.abduction.legs } else { 0.0 };
            let q = Quat::from_rotation_x(-l.flex.to_radians()) * Quat::from_rotation_z(side * abduct.to_radians());
            let (d, front) = (q * Vec3::NEG_Y, q * Vec3::Z);
            let knee = turn_toward(front, d, medial, l.twist);
            let back = turn_toward(-knee, d, medial, l.plane);
            swing_to(skel, locals, thigh, shin, d);
            align_hinge(skel, locals, if left { Limb::LegLeft } else { Limb::LegRight }, thigh, d, d.cross(back));
            let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
            let heading = if flat(d).length() > 0.5 { flat(d) } else { flat(-back) };
            let yaw = heading.try_normalize().map_or(Quat::IDENTITY, |h| Quat::from_rotation_arc(Vec3::Z, h));
            swing_to(skel, locals, shin, foot, bent(d, back, l.bend));
            if flat_feet {
                let rest_foot = skel.world_rotations(&skel.rest_rotations())[foot];
                set_world_rotation(skel, locals, foot, (yaw * rest_foot).normalize());
            }
            let f = s.foot;
            let w = skel.world(locals, Vec3::ZERO);
            let toe = r("toe").or_else(|| skel.next(foot));
            let ahead = toe.and_then(|t| (w[t].p - w[foot].p).try_normalize()).unwrap_or(yaw * Vec3::Z);
            let limb = if left { Limb::LegLeft } else { Limb::LegRight };
            let lateral = skel.hinge(limb, &w).or_else(|| Vec3::Y.cross(ahead).try_normalize()).unwrap_or(Vec3::X);
            if f.flex != 0.0 {
                rotate_world(skel, locals, foot, Quat::from_axis_angle(lateral, f.flex.to_radians()));
            }
            if f.side != 0.0 {
                rotate_world(skel, locals, foot, Quat::from_axis_angle(ahead, -side * f.side.to_radians()));
            }
            if f.twist != 0.0 {
                rotate_world(skel, locals, foot, Quat::from_axis_angle(Vec3::Y, -side * f.twist.to_radians()));
            }
            if let (Some(t), true) = (toe, f.curl != 0.0) {
                rotate_world(skel, locals, t, Quat::from_axis_angle(lateral, f.curl.to_radians()));
            }
        }
    }
}
