use frg_body::{BodyModel, Evaluated};
use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::segment::{Axis, Segment, Segments, SEGMENTS};
use crate::util::{finite, normals, range, window};

pub const MARGIN_MM: [f32; 2] = [0.0, 30.0];
pub const BAND_MM: [f32; 2] = [1.0, 30.0];
const REACH_QUANTILE: f32 = 0.9;
const NEAR: f32 = 0.2;
const EDGE: f32 = 0.15;

fn one() -> f32 {
    1.0
}

fn margin() -> f32 {
    6.0
}

fn band() -> f32 {
    4.0
}

/// Crease clearance: at the inner thighs and the armpits, a contact plane is found for the pose between the two
/// sides of the crease, and skin that has crossed it further than it did at rest is pushed back to `margin_mm`
/// on its own side along the plane's normal, easing in over `band_mm`. `thighs` and `armpits` scale each crease
/// from 0 (off) to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Crease {
    #[serde(default = "one")]
    pub thighs: f32,
    #[serde(default = "one")]
    pub armpits: f32,
    #[serde(default = "margin")]
    pub margin_mm: f32,
    #[serde(default = "band")]
    pub band_mm: f32,
}

impl Default for Crease {
    fn default() -> Self {
        Crease { thighs: 1.0, armpits: 1.0, margin_mm: margin(), band_mm: band() }
    }
}

/// A crease: the inner thighs, or the left or right armpit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pair {
    Thighs,
    ArmpitL,
    ArmpitR,
}

/// One crease's plane in the pose (metres), how many vertices it moved and the largest move in millimetres, and
/// (since 0.15.0) how far the two sides' skin overlaps across the plane in the pose and at rest, in millimetres
/// (negative is a gap).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    pub pair: Pair,
    pub point: Vec3,
    pub normal: Vec3,
    pub moved: usize,
    pub largest_mm: f32,
    pub depth_mm: f32,
    pub rest_depth_mm: f32,
}

/// The posed-space moves of crease clearance per mesh vertex (metres) and the planes that made them.
#[derive(Debug, Clone, Default)]
pub struct Clearance {
    pub displacements: Vec<Vec3>,
    pub contacts: Vec<Contact>,
}

struct Plane {
    point: Vec3,
    normal: Vec3,
    a: Axis,
    b: Axis,
    depth: f32,
    ta: f32,
    tb: f32,
}

const ARM_STATION: f32 = 0.9;
const THIGH_STATION: f32 = 0.8;

fn sides(pair: Pair) -> (&'static [Segment], &'static [Segment]) {
    match pair {
        Pair::Thighs => (&[Segment::ThighL], &[Segment::ThighR]),
        Pair::ArmpitL => (&[Segment::UpperArmL], &[Segment::Abdomen, Segment::Chest]),
        Pair::ArmpitR => (&[Segment::UpperArmR], &[Segment::Abdomen, Segment::Chest]),
    }
}

fn weight(segments: &Segments, v: usize, set: &[Segment]) -> f32 {
    set.iter().map(|s| segments.membership(v, *s)).sum::<f32>().min(1.0)
}

fn param(axis: &Axis, p: Vec3) -> f32 {
    (p - axis.start).dot(axis.dir) / axis.length
}

fn quantile(mut x: Vec<f32>, q: f32) -> Option<f32> {
    if x.is_empty() {
        return None;
    }
    x.sort_by(|a, b| a.total_cmp(b));
    Some(x[((x.len() - 1) as f32 * q).round() as usize])
}

fn plane(segments: &Segments, axes: &[Option<Axis>; SEGMENTS], positions: &[Vec3], pair: Pair) -> Option<Plane> {
    let (sa, sb) = sides(pair);
    let a = axes[sa[0].index()]?;
    let b = match pair {
        Pair::Thighs => axes[Segment::ThighR.index()]?,
        _ => {
            let low = axes[Segment::Abdomen.index()]?;
            let top = axes[Segment::Neck.index()].map_or(axes[Segment::Chest.index()]?.end, |n| n.start);
            Axis::new(low.start, top, 0.0)?
        }
    };
    let fallback = if pair == Pair::ArmpitR { Vec3::NEG_X } else { Vec3::X };
    let members = |set: &[Segment], axis: &Axis| -> Vec<(f32, Vec3)> {
        (0..positions.len()).filter(|v| weight(segments, *v, set) >= 0.5).map(|v| (param(axis, positions[v]), positions[v])).collect()
    };
    let (ma, mb) = (members(sa, &a), members(sb, &b));
    let thickness = |m: &[(f32, Vec3)], axis: &Axis| quantile(m.iter().map(|(_, p)| to_axis(axis, *p)).collect(), REACH_QUANTILE).unwrap_or(0.0);
    let (ta, tb) = (thickness(&ma, &a), thickness(&mb, &b));
    let top = if pair == Pair::Thighs { THIGH_STATION } else { ARM_STATION };
    let mut best: Option<Plane> = None;
    for k in 0..=STATIONS {
        let s = 0.1 + (top - 0.1) * k as f32 / STATIONS as f32;
        let pa = a.at(s);
        let t = param(&b, pa).clamp(0.0, 1.0);
        let pb = b.at(t);
        let across = pa - pb - a.dir * (pa - pb).dot(a.dir);
        let Some(normal) = across.try_normalize().or((pa - pb).try_normalize()) else { continue };
        let normal = if normal.is_finite() { normal } else { fallback };
        let surface = |m: &[(f32, Vec3)], at: f32, q: f32| quantile(m.iter().filter(|(u, _)| (u - at).abs() <= NEAR * 0.5).map(|(_, p)| (*p - pb).dot(normal)).collect(), q);
        let (Some(inner), Some(outer)) = (surface(&ma, s, 1.0 - REACH_QUANTILE), surface(&mb, t, REACH_QUANTILE)) else { continue };
        let depth = outer - inner;
        if best.as_ref().is_none_or(|p| depth > p.depth) {
            best = Some(Plane { point: pb + normal * (0.5 * (inner + outer)), normal, a, b, depth, ta, tb });
        }
    }
    best
}

/// Distance from a point to an axis segment.
fn to_axis(axis: &Axis, p: Vec3) -> f32 {
    p.distance(axis.at(param(axis, p).clamp(0.0, 1.0)))
}

/// 1 within `limit` of an axis, easing to 0 over `band` beyond it.
fn near_axis(axis: &Axis, p: Vec3, limit: f32, band: f32) -> f32 {
    (1.0 - (to_axis(axis, p) - limit) / band.max(1e-6)).clamp(0.0, 1.0)
}

const STATIONS: usize = 6;
const REACH_BAND: f32 = 0.02;

fn ramp(x: f32, band: f32) -> f32 {
    if x <= 0.0 {
        0.0
    } else if x < band {
        x * x / (2.0 * band)
    } else {
        x - band * 0.5
    }
}

fn configuration(segments: &Segments, e: &Evaluated) -> (Vec<Vec3>, [Option<Axis>; SEGMENTS]) {
    let positions: Vec<Vec3> = e.positions.iter().map(|p| Vec3::from_array(*p)).collect();
    let joints: Vec<Vec3> = e.joints.iter().map(|m| m.w_axis.truncate()).collect();
    let axes = segments.axes(&joints, &positions);
    (positions, axes)
}

impl Crease {
    pub fn is_off(&self) -> bool {
        let on = |x: f32| x.is_finite() && x > 0.0;
        !on(self.thighs) && !on(self.armpits)
    }

    pub fn check(&self) -> Result<(), String> {
        finite("crease", &[self.thighs, self.armpits, self.margin_mm, self.band_mm])
    }

    /// The clearance of `posed` against `rest`, the same body (same shape and layers, same options) in its bind
    /// pose: per vertex, only what the pose pushes across a crease plane beyond where it sat at rest is moved,
    /// so the rest body is left exactly as it is.
    pub fn clear(&self, model: &BodyModel, rest: &Evaluated, posed: &Evaluated) -> Result<Clearance, String> {
        self.check()?;
        let segments = Segments::new(model);
        let n = segments.vertex_count();
        if rest.positions.len() != n || posed.positions.len() != n || rest.joints.len() != model.joints.len() || posed.joints.len() != model.joints.len() {
            return Err("crease clearance needs two evaluations of this model".into());
        }
        let mut out = Clearance { displacements: vec![Vec3::ZERO; n], contacts: Vec::new() };
        if self.is_off() {
            return Ok(out);
        }
        let margin = range(self.margin_mm, MARGIN_MM[0], MARGIN_MM[1], margin()) * 0.001;
        let band = range(self.band_mm, BAND_MM[0], BAND_MM[1], band()) * 0.001;
        let (rest_p, rest_axes) = configuration(&segments, rest);
        let (pose_p, pose_axes) = configuration(&segments, posed);
        for (pair, strength) in [(Pair::Thighs, self.thighs), (Pair::ArmpitL, self.armpits), (Pair::ArmpitR, self.armpits)] {
            let strength = range(strength, 0.0, 1.0, 0.0);
            if strength <= 0.0 {
                continue;
            }
            let (Some(before), Some(now)) = (plane(&segments, &rest_axes, &rest_p, pair), plane(&segments, &pose_axes, &pose_p, pair)) else { continue };
            let (sa, sb) = sides(pair);
            let mut moved = 0usize;
            let mut largest = 0.0f32;
            let added = now.depth - before.depth.max(0.0);
            if added <= 0.0 {
                out.contacts.push(Contact { pair, point: now.point, normal: now.normal, moved, largest_mm: 0.0, depth_mm: now.depth * 1000.0, rest_depth_mm: before.depth * 1000.0 });
                continue;
            }
            let cap = (0.5 * added + margin).min(MARGIN_MM[1] * 0.001);
            for v in 0..n {
                let (ma, mb) = (weight(&segments, v, sa), weight(&segments, v, sb));
                if ma <= 0.0 && mb <= 0.0 {
                    continue;
                }
                let p = pose_p[v];
                let s = (p - now.point).dot(now.normal);
                let s_rest = (rest_p[v] - before.point).dot(before.normal);
                let mut push = 0.0;
                if ma > 0.0 {
                    let w = window(param(&now.b, p), 0.0, 1.0, EDGE) * near_axis(&now.b, p, now.tb + cap, REACH_BAND);
                    push += ramp(margin.min(s_rest) - s, band).min(cap) * ma * w;
                }
                if mb > 0.0 {
                    let w = window(param(&now.a, p), 0.0, 1.0, EDGE) * near_axis(&now.a, p, now.ta + cap, REACH_BAND);
                    push -= ramp(margin.min(-s_rest) + s, band).min(cap) * mb * w;
                }
                let d = now.normal * (push * strength);
                if d != Vec3::ZERO {
                    out.displacements[v] += d;
                    moved += 1;
                    largest = largest.max(d.length());
                }
            }
            out.contacts.push(Contact { pair, point: now.point, normal: now.normal, moved, largest_mm: largest * 1000.0, depth_mm: now.depth * 1000.0, rest_depth_mm: before.depth * 1000.0 });
        }
        Ok(out)
    }
}

impl Clearance {
    /// Moves the evaluated body's vertices by the clearance and recomputes its normals.
    pub fn apply(&self, model: &BodyModel, body: &mut Evaluated) {
        let mut positions: Vec<Vec3> = body.positions.iter().map(|p| Vec3::from_array(*p)).collect();
        for (p, d) in positions.iter_mut().zip(&self.displacements) {
            *p += *d;
        }
        body.normals = normals(&positions, model.triangles()).into_iter().map(|n| n.to_array()).collect();
        body.positions = positions.into_iter().map(|p| p.to_array()).collect();
    }
}
