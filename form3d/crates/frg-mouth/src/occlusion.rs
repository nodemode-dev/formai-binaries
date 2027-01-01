use std::collections::BTreeMap;

use glam::{DVec2, DVec3, Mat4, Vec3};
use serde::{Deserialize, Serialize};

use crate::mesh::Mesh;
use crate::teeth::Dentition;

const CELL: f64 = 1.0;
const FACING: f64 = 1e-4;
const TOLERANCE: f32 = 0.05;
const ITERATIONS: usize = 48;

/// Where two crowns meet: the upper and lower tooth, the point on the upper surface (mouth frame, millimetres)
/// and the gap left there after seating (0 at the first contact, up to the contact tolerance).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub upper: u8,
    pub lower: u8,
    pub point: [f32; 3],
    pub gap: f32,
}

/// The exact contact of the two arches along the bite normal (+y): `lift` is how far the lower arch moves up to
/// touch the upper (negative when they overlap), with every tooth pair that comes within the tolerance of touching
/// there, closest first. `pairs` counts the triangle pairs whose shadows on the bite plane overlap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Occlusion {
    pub lift: f32,
    pub contacts: Vec<Contact>,
    pub pairs: usize,
}

struct Facet {
    tooth: u8,
    xz: [DVec2; 3],
    plane: (f64, f64, f64),
    lo: DVec2,
    hi: DVec2,
}

impl Facet {
    fn height(&self, p: DVec2) -> f64 {
        self.plane.0 * p.x + self.plane.1 * p.y + self.plane.2
    }
}

fn facets(meshes: &[(u8, &Mesh)], down: bool, m: Option<&Mat4>) -> Vec<Facet> {
    let mut out = Vec::new();
    for (tooth, mesh) in meshes {
        let pts: Vec<DVec3> = mesh.positions.iter().map(|p| m.map_or(Vec3::from(*p), |m| m.transform_point3(Vec3::from(*p))).as_dvec3()).collect();
        for t in mesh.indices.as_chunks::<3>().0 {
            let (a, b, c) = (pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]);
            let n = (b - a).cross(c - a);
            let len = n.length();
            if len <= 0.0 {
                continue;
            }
            let facing = if down { -n.y } else { n.y };
            if facing <= FACING * len {
                continue;
            }
            let plane = (-n.x / n.y, -n.z / n.y, a.y + (n.x * a.x + n.z * a.z) / n.y);
            let mut xz = [DVec2::new(a.x, a.z), DVec2::new(b.x, b.z), DVec2::new(c.x, c.z)];
            if (xz[1] - xz[0]).perp_dot(xz[2] - xz[0]) < 0.0 {
                xz.swap(1, 2);
            }
            let lo = xz[0].min(xz[1]).min(xz[2]);
            let hi = xz[0].max(xz[1]).max(xz[2]);
            out.push(Facet { tooth: *tooth, xz, plane, lo, hi });
        }
    }
    out
}

fn clip(subject: &[DVec2], clipper: &[DVec2; 3], poly: &mut Vec<DVec2>, input: &mut Vec<DVec2>) {
    poly.clear();
    poly.extend_from_slice(subject);
    for e in 0..3 {
        if poly.is_empty() {
            break;
        }
        let (a, b) = (clipper[e], clipper[(e + 1) % 3]);
        let edge = b - a;
        let side = |p: DVec2| edge.perp_dot(p - a);
        std::mem::swap(poly, input);
        poly.clear();
        for i in 0..input.len() {
            let (p, q) = (input[i], input[(i + 1) % input.len()]);
            let (sp, sq) = (side(p), side(q));
            if sp >= 0.0 {
                poly.push(p);
            }
            if (sp >= 0.0) != (sq >= 0.0) {
                poly.push(p + (q - p) * (sp / (sp - sq)));
            }
        }
    }
}

/// The exact first contact of `upper` (facing down) and `lower` (facing up) under a translation of the lower set
/// along +y: over each pair of triangles whose shadows on the bite plane overlap, the height difference is affine
/// on the overlap polygon, so its minimum is at one of the polygon's corners (a contained vertex or an edge
/// crossing); the smallest such minimum is the lift. `lower_transform` moves the lower meshes first.
pub fn contact_meshes(upper: &[(u8, &Mesh)], lower: &[(u8, &Mesh)], lower_transform: Option<&Mat4>, tolerance: f32) -> Option<Occlusion> {
    let up = facets(upper, true, None);
    let low = facets(lower, false, lower_transform);
    if up.is_empty() || low.is_empty() {
        return None;
    }
    let lo = low.iter().fold(DVec2::splat(f64::INFINITY), |m, f| m.min(f.lo));
    let hi = low.iter().fold(DVec2::splat(f64::NEG_INFINITY), |m, f| m.max(f.hi));
    let nx = (((hi.x - lo.x) / CELL) as usize + 1).min(4096);
    let nz = (((hi.y - lo.y) / CELL) as usize + 1).min(4096);
    let cell = |p: DVec2| (((p.x - lo.x) / CELL).floor().clamp(0.0, (nx - 1) as f64) as usize, ((p.y - lo.y) / CELL).floor().clamp(0.0, (nz - 1) as f64) as usize);
    let mut grid: Vec<Vec<u32>> = vec![Vec::new(); nx * nz];
    for (i, f) in low.iter().enumerate() {
        let (a, b) = (cell(f.lo), cell(f.hi));
        for z in a.1..=b.1 {
            for x in a.0..=b.0 {
                grid[z * nx + x].push(i as u32);
            }
        }
    }
    let mut stamp = vec![usize::MAX; low.len()];
    let mut best: BTreeMap<(u8, u8), (f64, DVec2, f64)> = BTreeMap::new();
    let (mut poly, mut spare) = (Vec::with_capacity(9), Vec::with_capacity(9));
    let mut pairs = 0usize;
    let mut global = f64::INFINITY;
    for (ui, u) in up.iter().enumerate() {
        if u.hi.x < lo.x || u.hi.y < lo.y || u.lo.x > hi.x || u.lo.y > hi.y {
            continue;
        }
        let (a, b) = (cell(u.lo), cell(u.hi));
        for z in a.1..=b.1 {
            for x in a.0..=b.0 {
                for li in &grid[z * nx + x] {
                    let li = *li as usize;
                    if stamp[li] == ui {
                        continue;
                    }
                    stamp[li] = ui;
                    let l = &low[li];
                    if l.hi.x < u.lo.x || l.hi.y < u.lo.y || l.lo.x > u.hi.x || l.lo.y > u.hi.y {
                        continue;
                    }
                    clip(&u.xz, &l.xz, &mut poly, &mut spare);
                    if poly.is_empty() {
                        continue;
                    }
                    pairs += 1;
                    for p in poly.iter().copied() {
                        let yu = u.height(p);
                        let g = yu - l.height(p);
                        global = global.min(g);
                        let e = best.entry((u.tooth, l.tooth)).or_insert((f64::INFINITY, p, yu));
                        if g < e.0 {
                            *e = (g, p, yu);
                        }
                    }
                }
            }
        }
    }
    if !global.is_finite() {
        return None;
    }
    let mut contacts: Vec<Contact> = best
        .iter()
        .filter(|(_, v)| v.0 <= global + tolerance as f64)
        .map(|(k, v)| Contact { upper: k.0, lower: k.1, point: [v.1.x as f32, v.2 as f32, v.1.y as f32], gap: (v.0 - global) as f32 })
        .collect();
    contacts.sort_by(|a, b| a.gap.total_cmp(&b.gap).then(a.upper.cmp(&b.upper)).then(a.lower.cmp(&b.lower)));
    Some(Occlusion { lift: global as f32, contacts, pairs })
}

type Set<'a> = Vec<(u8, &'a Mesh)>;

fn sets(d: &Dentition) -> (Set<'_>, Set<'_>) {
    let pick = |upper: bool| d.teeth.iter().filter(|t| t.upper == upper).map(|t| (t.id, &t.mesh)).collect::<Vec<_>>();
    (pick(true), pick(false))
}

/// The exact contact of a dentition's arches as they stand, the lower moving along the bite normal.
pub fn contact(d: &Dentition) -> Option<Occlusion> {
    let (u, l) = sets(d);
    contact_meshes(&u, &l, None, TOLERANCE)
}

/// A closure about a hinge: the rotation (radians, about the mouth-frame x axis through `hinge`; negative closes)
/// that brings the lower arch from where it stands to its first contact with the upper, found by bisection on the
/// exact contact, and the occlusion there. `None` when the arches already overlap or do not meet within `limit`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HingeClosure {
    pub angle: f32,
    pub occlusion: Occlusion,
}

pub fn hinge(hinge: Vec3, angle: f32) -> Mat4 {
    Mat4::from_translation(hinge) * Mat4::from_rotation_x(angle) * Mat4::from_translation(-hinge)
}

pub fn close_on_hinge(d: &Dentition, pivot: Vec3, limit: f32) -> Option<HingeClosure> {
    let (u, l) = sets(d);
    let gap = |a: f32| contact_meshes(&u, &l, Some(&hinge(pivot, a)), TOLERANCE);
    let start = gap(0.0)?;
    if start.lift <= 0.0 {
        return None;
    }
    let far = -limit.abs();
    if gap(far)?.lift > 0.0 {
        return None;
    }
    let (mut open, mut shut) = (0.0f32, far);
    for _ in 0..ITERATIONS {
        let m = 0.5 * (open + shut);
        if gap(m)?.lift > 0.0 {
            open = m;
        } else {
            shut = m;
        }
    }
    let occlusion = gap(open)?;
    Some(HingeClosure { angle: open, occlusion })
}
