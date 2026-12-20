use std::collections::BTreeMap;

use glam::{EulerRot, Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::pack::BodyModel;
use crate::shape::Rest;

/// The named pose presets. Arm and leg directions are set in the body's own frame (Y up, Z forward, X to the
/// body's left), so a preset means the same on every base whatever its rest pose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    A,
    T,
    Relaxed,
    Contrapposto,
    Stride,
    Squat,
    Reach,
}

impl Preset {
    pub const ALL: [Preset; 7] = [Preset::A, Preset::T, Preset::Relaxed, Preset::Contrapposto, Preset::Stride, Preset::Squat, Preset::Reach];

    pub fn name(self) -> &'static str {
        match self {
            Preset::A => "a",
            Preset::T => "t",
            Preset::Relaxed => "relaxed",
            Preset::Contrapposto => "contrapposto",
            Preset::Stride => "stride",
            Preset::Squat => "squat",
            Preset::Reach => "reach",
        }
    }

    pub fn parse(text: &str) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| p.name().eq_ignore_ascii_case(text))
    }

    /// The presets whose feet are planted by a pelvis roll after posing.
    pub fn asymmetric(self) -> bool {
        matches!(self, Preset::Contrapposto | Preset::Reach)
    }
}

/// A pose: an optional preset, MHR model parameters by name (pose channels), and extra local rotations by joint
/// name (x, y, z, w), applied in that order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    #[serde(default)]
    pub preset: Option<Preset>,
    #[serde(default)]
    pub parameters: BTreeMap<String, f32>,
    #[serde(default)]
    pub rotations: BTreeMap<String, [f32; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Local {
    pub t: Vec3,
    pub r: Quat,
    pub s: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub p: Vec3,
    pub r: Quat,
    pub s: f32,
}

#[derive(Clone, Copy)]
struct Limb {
    abduct: f32,
    flex: f32,
    bend: f32,
}

struct Spec {
    arms: [Limb; 2],
    legs: [Limb; 2],
    widen: [bool; 2],
    spine_flex: f32,
    spine_side: f32,
    pelvis_roll: f32,
    head_flex: f32,
    head_side: f32,
}

const fn limb(abduct: f32, flex: f32, bend: f32) -> Limb {
    Limb { abduct, flex, bend }
}

fn spec(p: Preset) -> Spec {
    let flat = Spec { arms: [limb(45.0, 0.0, 8.0); 2], legs: [limb(3.0, 0.0, 0.0); 2], widen: [true; 2], spine_flex: 0.0, spine_side: 0.0, pelvis_roll: 0.0, head_flex: 0.0, head_side: 0.0 };
    match p {
        Preset::A => flat,
        Preset::T => Spec { arms: [limb(90.0, 0.0, 0.0); 2], widen: [false; 2], ..flat },
        Preset::Relaxed => Spec { arms: [limb(8.0, 3.0, 14.0); 2], ..flat },
        Preset::Contrapposto => Spec {
            arms: [limb(9.0, 2.0, 16.0), limb(7.0, -2.0, 10.0)],
            legs: [limb(5.0, 8.0, 14.0), limb(2.0, 0.0, 0.0)],
            spine_side: -8.0,
            pelvis_roll: -5.0,
            head_side: 3.0,
            ..flat
        },
        Preset::Stride => Spec { arms: [limb(8.0, -20.0, 18.0), limb(8.0, 22.0, 24.0)], legs: [limb(3.0, 24.0, 10.0), limb(3.0, -16.0, 4.0)], spine_flex: 3.0, ..flat },
        Preset::Squat => Spec { arms: [limb(14.0, 75.0, 10.0); 2], legs: [limb(20.0, 85.0, 120.0); 2], spine_flex: 28.0, head_flex: -15.0, ..flat },
        Preset::Reach => Spec {
            arms: [limb(10.0, 2.0, 14.0), limb(160.0, 20.0, 8.0)],
            legs: [limb(4.0, 0.0, 0.0), limb(3.0, 0.0, 0.0)],
            widen: [true, false],
            spine_side: 7.0,
            head_flex: -8.0,
            ..flat
        },
    }
}

pub(crate) fn rest_locals(model: &BodyModel, rest: &Rest) -> Vec<Local> {
    (0..model.joints.len())
        .map(|j| match model.parents[j] {
            None => Local { t: rest.joints[j], r: model.rest_rotation[j], s: 1.0 },
            Some(p) => {
                let inv = model.rest_rotation[p].inverse();
                Local { t: inv * (rest.joints[j] - rest.joints[p]), r: (inv * model.rest_rotation[j]).normalize(), s: 1.0 }
            }
        })
        .collect()
}

pub(crate) fn world(model: &BodyModel, locals: &[Local]) -> Vec<Frame> {
    let mut out: Vec<Frame> = Vec::with_capacity(locals.len());
    for (j, l) in locals.iter().enumerate() {
        let f = match model.parents[j] {
            None => Frame { p: l.t, r: l.r, s: l.s },
            Some(p) => {
                let up = out[p];
                Frame { p: up.p + up.r * (l.t * up.s), r: (up.r * l.r).normalize(), s: up.s * l.s }
            }
        };
        out.push(f);
    }
    out
}

pub(crate) fn apply_parameters(model: &BodyModel, locals: &mut [Local], params: &[f32]) {
    let Some(x) = &model.transform else { return };
    let ch = x.apply(params);
    for (j, l) in locals.iter_mut().enumerate() {
        let c = &ch[j * 7..j * 7 + 7];
        l.t += Vec3::new(c[0], c[1], c[2]);
        l.r = (l.r * Quat::from_euler(EulerRot::ZYX, c[5], c[4], c[3])).normalize();
        l.s *= c[6].exp2();
    }
}

fn rotate_world(model: &BodyModel, locals: &mut [Local], j: usize, d: Quat) {
    let up = model.parents[j].map_or(Quat::IDENTITY, |p| world(model, locals)[p].r);
    locals[j].r = (up.inverse() * d * up * locals[j].r).normalize();
}

fn swing(model: &BodyModel, locals: &mut [Local], j: usize, child: usize, target: Vec3) {
    let w = world(model, locals);
    let Some(u) = (w[child].p - w[j].p).try_normalize() else { return };
    let Some(d) = target.try_normalize() else { return };
    rotate_world(model, locals, j, Quat::from_rotation_arc(u, d));
}

fn set_world_rotation(model: &BodyModel, locals: &mut [Local], j: usize, target: Quat) {
    let up = model.parents[j].map_or(Quat::IDENTITY, |p| world(model, locals)[p].r);
    locals[j].r = (up.inverse() * target).normalize();
}

fn direction(side: f32, abduct: f32, flex: f32) -> (Vec3, Vec3) {
    let q = Quat::from_rotation_x(-flex.to_radians()) * Quat::from_rotation_z(side * abduct.to_radians());
    (q * Vec3::NEG_Y, q * Vec3::Z)
}

fn bent(u: Vec3, toward: Vec3, degrees: f32) -> Vec3 {
    let axis = u.cross(toward).try_normalize().unwrap_or(Vec3::X);
    Quat::from_axis_angle(axis, degrees.to_radians()) * u
}

fn dominant(model: &BodyModel, v: usize) -> usize {
    let k = model.influences;
    let w = &model.skin_weights[v * k..v * k + k];
    let best = (0..k).max_by(|a, b| w[*a].total_cmp(&w[*b]).then(b.cmp(a))).unwrap_or(0);
    model.skin_joints[v * k + best] as usize
}

/// Torso half-width over shoulder half-spacing, and mean thigh radius over hip half-spacing, on a rest body.
pub(crate) fn widths(model: &BodyModel, rest: &Rest) -> (f32, f32) {
    let one = |role: &str| model.role(role).and_then(|r| r.first().copied());
    let (Some(pelvis), Some(ul), Some(ur), Some(tl), Some(tr), Some(sl), Some(sr)) =
        (one("pelvis"), one("upperarm_l"), one("upperarm_r"), one("thigh_l"), one("thigh_r"), one("shin_l"), one("shin_r"))
    else {
        return (1.0, 1.0);
    };
    let j = &rest.joints;
    let cx = j[pelvis].x;
    let top = (j[ul].y + j[ur].y) * 0.5;
    let mut torso: Vec<usize> = model.role("spine").map_or(Vec::new(), |s| s.to_vec());
    torso.push(pelvis);
    let mut half = 0.0f32;
    let mut radius = (0.0f32, 0usize);
    for v in 0..model.mesh_vertices {
        let p = rest.positions[v];
        let d = dominant(model, v);
        if torso.contains(&d) && p.y > j[pelvis].y && p.y < top {
            half = half.max((p.x - cx).abs());
        }
        for (a, b) in [(tl, sl), (tr, sr)] {
            if d == a {
                let axis = j[b] - j[a];
                let t = ((p - j[a]).dot(axis) / axis.length_squared().max(1e-12)).clamp(0.0, 1.0);
                radius.0 += (p - (j[a] + axis * t)).length();
                radius.1 += 1;
            }
        }
    }
    let shoulders = ((j[ul].x - cx).abs() + (j[ur].x - cx).abs()) * 0.5;
    let hips = ((j[tl].x - cx).abs() + (j[tr].x - cx).abs()) * 0.5;
    let arm = if shoulders > 0.0 { half / shoulders } else { 1.0 };
    let leg = if hips > 0.0 && radius.1 > 0 { radius.0 / radius.1 as f32 / hips } else { 1.0 };
    (arm.max(1e-3), leg.max(1e-3))
}

pub(crate) fn apply_preset(model: &BodyModel, rest: &Rest, locals: &mut [Local], preset: Preset) {
    let s = spec(preset);
    let one = |role: &str| model.role(role).and_then(|r| r.first().copied());
    let (arm_ratio, leg_ratio) = widths(model, rest);
    let arm_extra = (90.0 * (arm_ratio / model.width_default.0 - 1.0)).clamp(0.0, 20.0);
    let leg_extra = (40.0 * (leg_ratio / model.width_default.1 - 1.0)).clamp(0.0, 10.0);
    if let Some(p) = one("pelvis") {
        rotate_world(model, locals, p, Quat::from_rotation_z(s.pelvis_roll.to_radians()));
    }
    if let Some(spine) = model.role("spine").map(|x| x.to_vec()) {
        let d = Quat::from_rotation_x(s.spine_flex.to_radians()) * Quat::from_rotation_z(-s.spine_side.to_radians());
        let part = Quat::IDENTITY.slerp(d, 1.0 / spine.len().max(1) as f32);
        for j in spine {
            rotate_world(model, locals, j, part);
        }
    }
    if let Some(h) = one("head") {
        rotate_world(model, locals, h, Quat::from_rotation_x(s.head_flex.to_radians()) * Quat::from_rotation_z(-s.head_side.to_radians()));
    }
    for (k, (side, tag)) in [(1.0f32, "l"), (-1.0f32, "r")].into_iter().enumerate() {
        let r = |name: &str| one(&format!("{name}_{tag}"));
        if let (Some(upper), Some(lower), Some(hand)) = (r("upperarm"), r("lowerarm"), r("hand")) {
            let a = s.arms[k];
            let abduct = a.abduct + if s.widen[k] { arm_extra } else { 0.0 };
            let (d, front) = direction(side, abduct, a.flex);
            swing(model, locals, upper, lower, d);
            swing(model, locals, lower, hand, bent(d, front, a.bend));
        }
        if let (Some(thigh), Some(shin), Some(foot)) = (r("thigh"), r("shin"), r("foot")) {
            let l = s.legs[k];
            let (d, front) = direction(side, l.abduct + leg_extra, l.flex);
            swing(model, locals, thigh, shin, d);
            swing(model, locals, shin, foot, bent(d, -front, l.bend));
            set_world_rotation(model, locals, foot, model.rest_rotation[foot]);
        }
    }
}

pub(crate) fn apply_rotations(model: &BodyModel, locals: &mut [Local], rotations: &BTreeMap<String, [f32; 4]>) -> Result<(), String> {
    for (name, q) in rotations {
        let j = model.joint(name).ok_or_else(|| format!("{} has no joint {name}", model.name))?;
        let d = Quat::from_array(*q);
        if d.length_squared() <= 0.0 {
            return Err(format!("the rotation for {name} is not a rotation"));
        }
        locals[j].r = (locals[j].r * d.normalize()).normalize();
    }
    Ok(())
}

/// The pose features of the corrective network: per joint from the first corrective joint on, the first two
/// columns of the joint's rotation relative to its rest orientation, minus the identity.
pub(crate) fn features(model: &BodyModel, rest: &[Local], posed: &[Local]) -> Vec<f32> {
    let mut out = Vec::with_capacity((model.joints.len() - model.first_corrective_joint) * 6);
    for j in model.first_corrective_joint..model.joints.len() {
        let m = Mat3::from_quat((rest[j].r.inverse() * posed[j].r).normalize());
        out.extend_from_slice(&[m.x_axis.x - 1.0, m.x_axis.y, m.x_axis.z, m.y_axis.x, m.y_axis.y - 1.0, m.y_axis.z]);
    }
    out
}
