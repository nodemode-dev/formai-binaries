use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::noise::{bump, cells3, fbm3, hash, smoothstep, unit};
use crate::pigment::Pigment;

/// Where a regional modifier is centred on a body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Cheek,
    Nose,
    UnderEye,
    Forehead,
    Chin,
    UpperLip,
    Ear,
    Elbow,
    Knee,
    Knuckles,
}

/// One centre of a region: a point in metres in the body's frame and the radius it reaches.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    pub role: Role,
    pub position: [f32; 3],
    pub radius: f32,
}

/// The anchors of one body, with its up and front directions (for sun exposure). An app builds them from its body's
/// landmarks and joints; frg-look knows no body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anchors {
    pub anchors: Vec<Anchor>,
    pub up: [f32; 3],
    pub front: [f32; 3],
}

impl Default for Anchors {
    fn default() -> Self {
        Anchors { anchors: Vec::new(), up: [0.0, 1.0, 0.0], front: [0.0, 0.0, 1.0] }
    }
}

impl Anchors {
    /// The strongest compact falloff of any anchor of `role` at `p`, 0 to 1.
    pub fn weight(&self, role: Role, p: Vec3) -> f32 {
        self.anchors.iter().filter(|a| a.role == role && a.radius > 0.0).map(|a| bump(p.distance(Vec3::from(a.position)) / a.radius)).fold(0.0, f32::max)
    }
}

/// The regional modifiers of spec 6, each a strength from 0 (off) to 1 (full), with the noise scales in metres and a
/// seed for the procedural ones.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Modifiers {
    pub flush: f32,
    pub joint_redness: f32,
    pub under_eye: f32,
    pub mottling: f32,
    pub mottling_scale_m: f32,
    pub sun: f32,
    pub patches: f32,
    pub patch_scale_m: f32,
    pub patch_density: f32,
    pub t_zone_oil: f32,
    pub sweat: f32,
    pub fuzz: f32,
    pub seed: u32,
}

impl Default for Modifiers {
    fn default() -> Self {
        Modifiers {
            flush: 0.35,
            joint_redness: 0.3,
            under_eye: 0.25,
            mottling: 0.15,
            mottling_scale_m: 0.035,
            sun: 0.2,
            patches: 0.0,
            patch_scale_m: 0.009,
            patch_density: 0.35,
            t_zone_oil: 0.3,
            sweat: 0.0,
            fuzz: 0.25,
            seed: 1,
        }
    }
}

/// The skin's state at one point: its pigment, and the surface terms the specular and sheen read.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SkinPoint {
    pub pigment: Pigment,
    pub oil: f32,
    pub wetness: f32,
    pub fuzz: f32,
}

/// How strongly a pigment patch shows at a point, 0 to 1. On the body, skin that faces the sun: shoulders and
/// forearms before undersides. On the head, where freckles gather and not where the sun strikes: the nose and the
/// cheeks, then the forehead, faintly between them, and none on the scalp. The head is found from the chin and
/// forehead anchors; without both, exposure alone decides.
fn patch_weight(anchors: &Anchors, p: Vec3, n: Vec3, exposure: f32) -> f32 {
    let body = 0.35 + 0.65 * exposure;
    let place = |r: Role| anchors.anchors.iter().find(|a| a.role == r).map(|a| Vec3::from(a.position));
    let (Some(chin), Some(forehead)) = (place(Role::Chin), place(Role::Forehead)) else { return body };
    let face = chin.distance(forehead);
    if face <= 1e-6 {
        return body;
    }
    let front = Vec3::from(anchors.front).normalize_or_zero();
    let centre = forehead - front * (0.8 * face);
    let head = 1.0 - smoothstep(1.45, 1.75, p.distance(centre) / face);
    let w = |r: Role| anchors.anchors.iter().filter(|a| a.role == r && a.radius > 0.0).map(|a| bump(p.distance(Vec3::from(a.position)) / (1.5 * a.radius))).fold(0.0, f32::max);
    let below = 1.0 - smoothstep(0.1, 0.5, (p - forehead).dot(Vec3::from(anchors.up).normalize_or_zero()) / face);
    let gathers = (1.5 * w(Role::Nose).max(w(Role::Cheek))).min(1.0).max(0.6 * w(Role::Forehead) * below).max(0.35 * n.dot(front).max(0.0) * below);
    body + (gathers - body) * head
}

/// The base pigment changed by the regional modifiers at one point with its unit normal.
pub fn evaluate(base: &Pigment, m: &Modifiers, anchors: &Anchors, p: Vec3, n: Vec3) -> SkinPoint {
    let mut g = *base;
    let w = |r: Role| anchors.weight(r, p);
    let (cheek, nose, under_eye, forehead, chin, upper_lip) = (w(Role::Cheek), w(Role::Nose), w(Role::UnderEye), w(Role::Forehead), w(Role::Chin), w(Role::UpperLip));
    let joint = w(Role::Elbow).max(w(Role::Knee)).max(w(Role::Knuckles));
    let ear = w(Role::Ear);

    let flush = m.flush * cheek.max(0.7 * nose).max(0.5 * ear);
    g.hemoglobin *= 1.0 + 1.6 * flush;
    g.oxygenation += 0.08 * flush;

    let jr = m.joint_redness * joint;
    g.hemoglobin *= 1.0 + 1.2 * jr;
    g.melanin *= 1.0 + 0.25 * jr;

    let ue = m.under_eye * under_eye;
    g.hemoglobin *= 1.0 + 0.9 * ue;
    g.oxygenation -= 0.35 * ue;
    g.melanin *= 1.0 + 0.3 * ue;
    g.epidermis_um -= 30.0 * ue;

    if m.mottling > 0.0 && m.mottling_scale_m > 0.0 {
        let q = p / m.mottling_scale_m;
        let v = 2.0 * fbm3(q.x, q.y, q.z, 3, 0.5, m.seed) - 1.0;
        g.hemoglobin *= (1.0 + 0.7 * m.mottling * v).max(0.2);
        g.oxygenation -= 0.1 * m.mottling * v.max(0.0);
    }

    let up = Vec3::from(anchors.up).normalize_or_zero();
    let front = Vec3::from(anchors.front).normalize_or_zero();
    let exposure = (0.65 * smoothstep(-0.1, 0.9, n.dot(up)) + 0.35 * n.dot(front).max(0.0)).clamp(0.0, 1.0);
    let sun = m.sun * exposure;
    g.melanin *= 1.0 + 0.8 * sun;
    g.epidermis_um += 25.0 * sun;
    g.eumelanin += 0.1 * sun;

    if m.patches > 0.0 && m.patch_scale_m > 0.0 {
        let q = p / m.patch_scale_m;
        let (f1, _, id) = cells3(q.x, q.y, q.z, m.seed ^ 0x5eed);
        if unit(id) < m.patch_density {
            let size = 0.18 + 0.27 * unit(hash(id));
            let v = bump(f1 / size) * patch_weight(anchors, p, n, exposure);
            g.melanin *= 1.0 + 2.5 * m.patches * v;
            g.eumelanin -= 0.3 * m.patches * v;
        }
    }

    let t_zone = forehead.max(nose).max(chin);
    let oil = (m.t_zone_oil * t_zone).clamp(0.0, 1.0);
    let wetness = (m.sweat * (0.35 + 0.65 * forehead.max(upper_lip).max(nose))).clamp(0.0, 1.0);
    let fuzz = (m.fuzz * (0.5 + 0.5 * cheek.max(forehead).max(upper_lip))).clamp(0.0, 1.0);
    SkinPoint { pigment: g.clamped(), oil, wetness, fuzz }
}

/// `evaluate` at every point given: a mesh's vertices, or a texture's texels with the surface position and normal
/// under each. Patches are 2 to 4 mm across at the default scale, about one vertex of a body mesh, so an app that
/// shows them paints a texture; per vertex they read as blotches.
pub fn evaluate_all(base: &Pigment, m: &Modifiers, anchors: &Anchors, positions: &[[f32; 3]], normals: &[[f32; 3]]) -> Vec<SkinPoint> {
    positions.iter().zip(normals).map(|(p, n)| evaluate(base, m, anchors, Vec3::from(*p), Vec3::from(*n).normalize_or_zero())).collect()
}
