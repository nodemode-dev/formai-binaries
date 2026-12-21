use frg_body::Shape;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::body::Body;
use crate::segment::Segment;
use crate::util::{bell, finite, normals, range, smoothstep};

pub const PROJECTION_MM: [f32; 2] = [-60.0, 120.0];
pub const LIFT_MM: f32 = 60.0;
pub const SPREAD_MM: f32 = 40.0;
pub const PATCH_RADIUS_MM: [f32; 2] = [30.0, 200.0];
pub const CENTRE_MM: f32 = 60.0;
pub const FOLD_MM: [f32; 2] = [-10.0, 20.0];
const POLE: f32 = 0.35;

/// A surface patch in material coordinates (millimetres on the skin of the model's default body, so a patch rides
/// the same skin whatever the shape): `projection_mm` out along the surface normal, `lift_mm` up, `spread_mm`
/// away from the midline, within `radius_mm` of its centre, which sits at the patch's apex on the current shape
/// moved by `centre_mm` (outward, up). `upper_pole` from -1 to 1 moves fullness from below the centre to above
/// it; `fold_mm` deepens the fold under the patch.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    #[serde(default)]
    pub projection_mm: f32,
    #[serde(default)]
    pub lift_mm: f32,
    #[serde(default)]
    pub spread_mm: f32,
    #[serde(default)]
    pub radius_mm: Option<f32>,
    #[serde(default)]
    pub upper_pole: f32,
    #[serde(default)]
    pub centre_mm: [f32; 2],
    #[serde(default)]
    pub fold_mm: f32,
}

impl Default for Patch {
    fn default() -> Self {
        Patch { projection_mm: 0.0, lift_mm: 0.0, spread_mm: 0.0, radius_mm: None, upper_pole: 0.0, centre_mm: [0.0; 2], fold_mm: 0.0 }
    }
}

impl Patch {
    fn is_identity(&self) -> bool {
        self.projection_mm == 0.0 && self.lift_mm == 0.0 && self.spread_mm == 0.0 && self.fold_mm == 0.0
    }

    fn values(&self) -> [f32; 8] {
        [self.projection_mm, self.lift_mm, self.spread_mm, self.radius_mm.unwrap_or(100.0), self.upper_pole, self.centre_mm[0], self.centre_mm[1], self.fold_mm]
    }
}

/// The breast layer: one patch per side over the chest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Breasts {
    #[serde(default)]
    pub left: Patch,
    #[serde(default)]
    pub right: Patch,
}

/// The glute layer: one patch per side over the buttocks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Glutes {
    #[serde(default)]
    pub left: Patch,
    #[serde(default)]
    pub right: Patch,
}

#[derive(Clone, Copy, PartialEq)]
enum Region {
    Breast,
    Glute,
}

const BREAST_RADIUS_MM: f32 = 85.0;
const GLUTE_RADIUS_MM: f32 = 115.0;
const APEX_BAND_MM: f32 = 4.0;
const MIDLINE_MM: f32 = 15.0;
const BREAST_BAND: [f32; 2] = [0.07, 0.19];
const STEER: f32 = 0.75;

/// Material coordinates: each vertex's place on the model's default body, in millimetres, with its normal there.
pub(crate) struct Material {
    pub at: Vec<Vec3>,
    pub normal: Vec<Vec3>,
    pub midline: f32,
}

impl Material {
    pub fn new(body: &Body) -> Material {
        let m = body.model.vertex_count();
        let rest = body.model.rest(&Shape::default());
        let mm = body.model.metres_per_unit * 1000.0;
        let at: Vec<Vec3> = rest.positions[..m].iter().map(|p| *p * mm).collect();
        let normal = normals(&at, body.model.triangles());
        let hip = |s: Segment| body.segments.root(s).and_then(|j| rest.joints.get(j)).map(|p| p.x * mm);
        let midline = match (hip(Segment::ThighL), hip(Segment::ThighR)) {
            (Some(l), Some(r)) => (l + r) * 0.5,
            _ => 0.0,
        };
        Material { at, normal, midline }
    }
}

impl Breasts {
    pub fn symmetric(p: Patch) -> Breasts {
        Breasts { left: p, right: p }
    }

    pub fn is_identity(&self) -> bool {
        self.left.is_identity() && self.right.is_identity()
    }

    pub fn check(&self) -> Result<(), String> {
        finite("breasts", &[self.left.values(), self.right.values()].concat())
    }

    pub(crate) fn apply(&self, body: &mut Body, material: &Material) {
        apply(body, material, Region::Breast, [self.left, self.right]);
    }
}

impl Glutes {
    pub fn symmetric(p: Patch) -> Glutes {
        Glutes { left: p, right: p }
    }

    pub fn is_identity(&self) -> bool {
        self.left.is_identity() && self.right.is_identity()
    }

    pub fn check(&self) -> Result<(), String> {
        finite("glutes", &[self.left.values(), self.right.values()].concat())
    }

    pub(crate) fn apply(&self, body: &mut Body, material: &Material) {
        apply(body, material, Region::Glute, [self.left, self.right]);
    }
}

fn region_weight(body: &Body, material: &Material, v: usize, region: Region, side: f32) -> f32 {
    match region {
        Region::Breast => {
            let m = body.member(v, Segment::Chest) + body.member(v, Segment::Abdomen) + body.member(v, Segment::ClavicleL) + body.member(v, Segment::ClavicleR);
            m.min(1.0) * smoothstep(0.0, 0.35, material.normal[v].z)
        }
        Region::Glute => {
            let thigh = if side > 0.0 { Segment::ThighL } else { Segment::ThighR };
            let m = body.member(v, Segment::Pelvis) + body.member(v, Segment::Abdomen) + body.member(v, thigh);
            m.min(1.0) * smoothstep(0.0, 0.35, -material.normal[v].z)
        }
    }
}

fn apex(body: &Body, material: &Material, region: Region, side: f32, cx_mat: f32) -> Option<Vec2> {
    let cx = body.midline();
    let (candidates, toward): (Vec<usize>, f32) = match region {
        Region::Breast => {
            let (l, r) = (body.axis(Segment::UpperArmL)?, body.axis(Segment::UpperArmR)?);
            let hw = body.half_span(Segment::UpperArmL, Segment::UpperArmR)?;
            let shoulder = (l.start.y + r.start.y) * 0.5;
            let floor = body.positions.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
            let stature = body.model.crown().iter().filter_map(|i| body.positions.get(*i as usize)).map(|p| p.y).fold(f32::NEG_INFINITY, f32::max) - floor;
            let (lo, hi) = (shoulder - stature * BREAST_BAND[1], shoulder - stature * BREAST_BAND[0]);
            let c = (0..body.positions.len())
                .filter(|v| body.member(*v, Segment::Chest) >= 0.5 && smoothstep(0.0, 0.35, material.normal[*v].z) >= 0.5)
                .filter(|v| {
                    let p = body.positions[*v];
                    let x = (p.x - cx) * side;
                    x > hw * 0.2 && x < hw * 0.9 && p.y > lo && p.y < hi
                })
                .collect();
            (c, 1.0)
        }
        Region::Glute => {
            let thigh = body.axis(if side > 0.0 { Segment::ThighL } else { Segment::ThighR })?;
            let pelvis = body.axis(Segment::Pelvis)?;
            let hh = body.half_span(Segment::ThighL, Segment::ThighR)?;
            let (lo, hi) = (thigh.start.y - thigh.length * 0.35, pelvis.end.y);
            let c = (0..body.positions.len())
                .filter(|v| region_weight(body, material, *v, region, side) >= 0.5)
                .filter(|v| {
                    let p = body.positions[*v];
                    let x = (p.x - cx) * side;
                    x > hh * 0.1 && x < hh * 1.6 && p.y > lo && p.y < hi
                })
                .collect();
            (c, -1.0)
        }
    };
    let depth = |v: usize| body.positions[v].z * toward;
    let top = candidates.iter().map(|v| depth(*v)).fold(f32::NEG_INFINITY, f32::max);
    let band = APEX_BAND_MM * body.mm;
    let (mut sum, mut total) = (Vec2::ZERO, 0.0f32);
    for v in candidates {
        let w = 1.0 - (top - depth(v)) / band;
        if w > 0.0 {
            sum += Vec2::new((material.at[v].x - cx_mat) * side, material.at[v].y) * w;
            total += w;
        }
    }
    (total > 0.0).then(|| sum / total)
}

fn apply(body: &mut Body, material: &Material, region: Region, patches: [Patch; 2]) {
    if patches.iter().all(|p| p.is_identity()) {
        return;
    }
    body.refresh();
    let cx_mat = material.midline;
    let default_radius = if region == Region::Breast { BREAST_RADIUS_MM } else { GLUTE_RADIUS_MM };
    let mut delta = vec![Vec3::ZERO; body.positions.len()];
    for (patch, side) in patches.iter().zip([1.0f32, -1.0]) {
        if patch.is_identity() {
            continue;
        }
        let Some(top) = apex(body, material, region, side, cx_mat) else { continue };
        let centre = top
            + Vec2::new(range(patch.centre_mm[0], -CENTRE_MM, CENTRE_MM, 0.0), range(patch.centre_mm[1], -CENTRE_MM, CENTRE_MM, 0.0));
        let radius = range(patch.radius_mm.unwrap_or(default_radius), PATCH_RADIUS_MM[0], PATCH_RADIUS_MM[1], default_radius);
        let pole = range(patch.upper_pole, -1.0, 1.0, 0.0);
        let projection = range(patch.projection_mm, PROJECTION_MM[0], PROJECTION_MM[1], 0.0) * body.mm;
        let lift = range(patch.lift_mm, -LIFT_MM, LIFT_MM, 0.0) * body.mm;
        let spread = range(patch.spread_mm, -SPREAD_MM, SPREAD_MM, 0.0) * body.mm;
        let fold = range(patch.fold_mm, FOLD_MM[0], FOLD_MM[1], 0.0) * body.mm;
        let mut touched = Vec::new();
        let mut facing = Vec3::ZERO;
        for (v, a) in material.at.iter().enumerate() {
            let half = smoothstep(-MIDLINE_MM, MIDLINE_MM, (a.x - cx_mat) * side);
            if half <= 0.0 {
                continue;
            }
            let w = region_weight(body, material, v, region, side) * half;
            if w <= 0.0 {
                continue;
            }
            let du = ((a.x - cx_mat) * side - centre.x) / radius;
            let dv = a.y - centre.y;
            let dv = dv / (radius * if dv >= 0.0 { 1.0 + POLE * pole } else { 1.0 - POLE * pole });
            let b = bell((du * du + dv * dv).sqrt());
            let crease = bell(du) * (-((dv + 0.9) / 0.14).powi(2)).exp();
            if b > 0.0 || crease > 1e-4 {
                facing += body.normals[v] * (b * w);
                touched.push((v, w, b, crease));
            }
        }
        let facing = facing.try_normalize();
        for (v, w, b, crease) in touched {
            let n = body.normals[v];
            let along = facing.and_then(|f| n.lerp(f, STEER).try_normalize()).unwrap_or(n);
            delta[v] += (along * (projection * b.sqrt()) - n * (fold * crease) + Vec3::Y * (lift * b) + Vec3::X * (side * spread * b)) * w;
        }
    }
    for (p, d) in body.positions.iter_mut().zip(delta) {
        *p += d;
    }
    body.moved();
}
