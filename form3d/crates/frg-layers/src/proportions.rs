use std::collections::BTreeMap;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::body::Body;
use crate::segment::{Axis, Segment, SEGMENTS};
use crate::util::{bell, finite, range};

pub const LENGTH_PCT: [f32; 2] = [70.0, 140.0];
pub const SECTION_PCT: [f32; 2] = [50.0, 200.0];
pub const SHIFT_MM: f32 = 80.0;
pub const RADIUS_MM: [f32; 2] = [20.0, 300.0];

fn hundred() -> f32 {
    100.0
}

/// Percent scales of one segment: along its axis (`length_pct`), across it toward the body's side (`width_pct`)
/// and toward its front (`depth_pct`). 100 leaves it as it is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Scale {
    #[serde(default = "hundred")]
    pub length_pct: f32,
    #[serde(default = "hundred")]
    pub width_pct: f32,
    #[serde(default = "hundred")]
    pub depth_pct: f32,
}

impl Default for Scale {
    fn default() -> Self {
        Scale { length_pct: 100.0, width_pct: 100.0, depth_pct: 100.0 }
    }
}

impl Scale {
    fn factors(&self) -> Vec3 {
        Vec3::new(
            range(self.length_pct, LENGTH_PCT[0], LENGTH_PCT[1], 100.0) / 100.0,
            range(self.width_pct, SECTION_PCT[0], SECTION_PCT[1], 100.0) / 100.0,
            range(self.depth_pct, SECTION_PCT[0], SECTION_PCT[1], 100.0) / 100.0,
        )
    }
}

/// A landmark moved by millimetres in the body frame (x to the body's left, y up, z forward): the start of a
/// segment (its proximal joint: hip, knee, ankle, shoulder, elbow, wrist, neck base and so on) or, with `end`,
/// its distal end. The skin of that segment and of the segments meeting there follows within `radius_mm`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Landmark {
    pub segment: Segment,
    #[serde(default)]
    pub end: bool,
    #[serde(default)]
    pub shift_mm: [f32; 3],
    #[serde(default = "landmark_radius")]
    pub radius_mm: f32,
}

fn landmark_radius() -> f32 {
    90.0
}

/// The proportions layer: percent scales per segment, then landmark shifts in millimetres.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Proportions {
    #[serde(default)]
    pub segments: BTreeMap<Segment, Scale>,
    #[serde(default)]
    pub landmarks: Vec<Landmark>,
}

fn field(axis: &Axis, k: Vec3, p: Vec3) -> Vec3 {
    let (t, across) = axis.split(p);
    let along = if t <= 0.0 {
        0.0
    } else if t >= axis.length {
        axis.length * (k.x - 1.0)
    } else {
        t * (k.x - 1.0)
    };
    axis.dir * along + axis.width * (across.dot(axis.width) * (k.y - 1.0)) + axis.front * (across.dot(axis.front) * (k.z - 1.0))
}

impl Proportions {
    pub fn is_identity(&self) -> bool {
        self.segments.values().all(|s| s.factors() == Vec3::ONE) && self.landmarks.iter().all(|l| l.shift_mm == [0.0; 3])
    }

    pub fn check(&self) -> Result<(), String> {
        for s in self.segments.values() {
            finite("proportions", &[s.length_pct, s.width_pct, s.depth_pct])?;
        }
        for l in &self.landmarks {
            finite("proportions landmark", &[l.shift_mm[0], l.shift_mm[1], l.shift_mm[2], l.radius_mm])?;
        }
        Ok(())
    }

    pub(crate) fn apply(&self, body: &mut Body) {
        if self.is_identity() {
            return;
        }
        self.scale(body);
        body.moved();
        body.refresh();
        self.shift(body);
        body.moved();
        body.refresh();
    }

    fn scale(&self, body: &mut Body) {
        let mut k = [Vec3::ONE; SEGMENTS];
        for (s, scale) in &self.segments {
            k[s.index()] = scale.factors();
        }
        if k.iter().all(|x| *x == Vec3::ONE) {
            return;
        }
        let axes = body.axes;
        let mut carry = [Vec3::ZERO; SEGMENTS];
        for s in Segment::ALL {
            let Some(parent) = s.parent() else { continue };
            let (Some(pa), Some(root)) = (axes[parent.index()], body.segments.root(s)) else {
                carry[s.index()] = carry[parent.index()];
                continue;
            };
            let at = if s == Segment::Abdomen { pa.end } else { body.joints[root] };
            carry[s.index()] = carry[parent.index()] + field(&pa, k[parent.index()], at);
        }
        let displace = |s: usize, p: Vec3| axes[s].map_or(Vec3::ZERO, |a| field(&a, k[s], p)) + carry[s];
        let moved: Vec<Vec3> = (0..body.positions.len())
            .map(|v| {
                let m = body.segments.members(v);
                let p = body.positions[v];
                (0..SEGMENTS).filter(|s| m[*s] > 0.0).map(|s| displace(s, p) * m[s]).sum::<Vec3>()
            })
            .collect();
        let joint_moves: Vec<Vec3> = (0..body.joints.len()).map(|j| body.segments.joint_segment(j).map_or(Vec3::ZERO, |s| displace(s.index(), body.joints[j]))).collect();
        for (p, d) in body.positions.iter_mut().zip(moved) {
            *p += d;
        }
        for (p, d) in body.joints.iter_mut().zip(joint_moves) {
            *p += d;
        }
    }

    fn shift(&self, body: &mut Body) {
        for l in &self.landmarks {
            if l.shift_mm == [0.0; 3] {
                continue;
            }
            let Some(axis) = body.axis(l.segment) else { continue };
            let point = if l.end { axis.end } else { axis.start };
            let shift = Vec3::from_array(l.shift_mm.map(|x| range(x, -SHIFT_MM, SHIFT_MM, 0.0))) * body.mm;
            let radius = range(l.radius_mm, RADIUS_MM[0], RADIUS_MM[1], landmark_radius()) * body.mm;
            let mut mask = vec![l.segment];
            if l.end {
                mask.extend(Segment::ALL.into_iter().filter(|c| c.parent() == Some(l.segment)));
            } else if let Some(p) = l.segment.parent() {
                mask.push(p);
                mask.extend(Segment::ALL.into_iter().filter(|c| c.parent() == Some(p) && *c != l.segment && c.side() == l.segment.side()));
            }
            for v in 0..body.positions.len() {
                let m: f32 = mask.iter().map(|s| body.member(v, *s)).sum::<f32>().min(1.0);
                if m <= 0.0 {
                    continue;
                }
                let w = bell((body.positions[v] - point).length() / radius);
                body.positions[v] += shift * (w * m);
            }
            for j in 0..body.joints.len() {
                if body.segments.joint_segment(j).is_some_and(|s| mask.contains(&s)) {
                    let w = bell((body.joints[j] - point).length() / radius);
                    body.joints[j] += shift * w;
                }
            }
        }
    }
}
