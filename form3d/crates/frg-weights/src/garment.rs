use std::collections::HashMap;

use frg_core::Mesh;
use glam::Vec3;

use crate::infl::{read, sort_desc, trim, write, Infl};
use crate::ops::{fail, Fail};
use crate::topo::{diagonal, Topo};

/// How weights are carried from a body onto a garment fitted over it. A garment point blends every body triangle
/// within `radius` whose closest point is no more than a few `band`s farther than the nearest one, each weighted by
/// a Gaussian of that extra distance and by how well the triangle faces the same way as the garment
/// (`facing` from 0, ignored, to 1, back-facing triangles left out). `limit` influences are kept, then `smooth`
/// passes of `step` average them over the garment's welded edges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GarmentOptions {
    pub radius: f32,
    pub band: f32,
    pub facing: f32,
    pub limit: usize,
    pub smooth: usize,
    pub step: f32,
}

impl Default for GarmentOptions {
    fn default() -> Self {
        GarmentOptions { radius: 0.08, band: 0.01, facing: 0.75, limit: 4, smooth: 1, step: 0.5 }
    }
}

/// What a garment transfer did: garment vertices, welded points (UV seam copies merged), points that found no body
/// triangle within the radius and took the nearest anywhere, and the mean and largest distance to the body.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GarmentReport {
    pub vertices: usize,
    pub points: usize,
    pub far: usize,
    pub mean_distance: f32,
    pub max_distance: f32,
}

struct Body {
    corners: Vec<[Vec3; 3]>,
    normals: Vec<Vec3>,
    triangles: Vec<[usize; 3]>,
    weights: Vec<Infl>,
    cell: f32,
    grid: HashMap<[i32; 3], Vec<u32>>,
}

fn closest(p: Vec3, t: &[Vec3; 3]) -> ([f32; 3], f32) {
    let (a, b, c) = (t[0], t[1], t[2]);
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    let w = if d1 <= 0.0 && d2 <= 0.0 {
        [1.0, 0.0, 0.0]
    } else {
        let bp = p - b;
        let (d3, d4) = (ab.dot(bp), ac.dot(bp));
        let vc = d1 * d4 - d3 * d2;
        let cp = p - c;
        let (d5, d6) = (ab.dot(cp), ac.dot(cp));
        let vb = d5 * d2 - d1 * d6;
        let va = d3 * d6 - d5 * d4;
        if d3 >= 0.0 && d4 <= d3 {
            [0.0, 1.0, 0.0]
        } else if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            let v = d1 / (d1 - d3);
            [1.0 - v, v, 0.0]
        } else if d6 >= 0.0 && d5 <= d6 {
            [0.0, 0.0, 1.0]
        } else if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            let x = d2 / (d2 - d6);
            [1.0 - x, 0.0, x]
        } else if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
            let x = (d4 - d3) / ((d4 - d3) + (d5 - d6));
            [0.0, 1.0 - x, x]
        } else {
            let denom = 1.0 / (va + vb + vc);
            let (v, x) = (vb * denom, vc * denom);
            [1.0 - v - x, v, x]
        }
    };
    let q = a * w[0] + b * w[1] + c * w[2];
    (w, (q - p).length())
}

impl Body {
    fn new(mesh: &Mesh, cell: f32) -> Body {
        let pos: Vec<Vec3> = mesh.positions.iter().map(|p| Vec3::from(*p)).collect();
        let mut corners = Vec::new();
        let mut normals = Vec::new();
        let mut triangles = Vec::new();
        let mut grid: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        let key = |p: Vec3| [(p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32];
        for tri in mesh.indices.as_chunks::<3>().0 {
            let t = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            if t.iter().any(|i| *i >= pos.len()) {
                continue;
            }
            let c = [pos[t[0]], pos[t[1]], pos[t[2]]];
            let Some(n) = (c[1] - c[0]).cross(c[2] - c[0]).try_normalize() else { continue };
            let id = corners.len() as u32;
            let (lo, hi) = (key(c[0].min(c[1]).min(c[2])), key(c[0].max(c[1]).max(c[2])));
            for x in lo[0]..=hi[0] {
                for y in lo[1]..=hi[1] {
                    for z in lo[2]..=hi[2] {
                        grid.entry([x, y, z]).or_default().push(id);
                    }
                }
            }
            corners.push(c);
            normals.push(n);
            triangles.push(t);
        }
        let weights = (0..pos.len()).map(|v| read(mesh, v)).collect();
        Body { corners, normals, triangles, weights, cell, grid }
    }

    fn near(&self, p: Vec3, radius: f32) -> Vec<u32> {
        let r = (radius / self.cell).ceil() as i32;
        let k = [(p.x / self.cell).floor() as i32, (p.y / self.cell).floor() as i32, (p.z / self.cell).floor() as i32];
        let mut out = Vec::new();
        for x in -r..=r {
            for y in -r..=r {
                for z in -r..=r {
                    if let Some(list) = self.grid.get(&[k[0] + x, k[1] + y, k[2] + z]) {
                        out.extend_from_slice(list);
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

fn prune(mut list: Infl, limit: usize) -> Infl {
    sort_desc(&mut list);
    list.retain(|e| e.1 > 1e-6);
    list.truncate(limit);
    let total: f32 = list.iter().map(|e| e.1).sum();
    if total > 0.0 {
        list.iter_mut().for_each(|e| e.1 /= total);
    }
    list
}

fn add(acc: &mut Infl, joint: u16, w: f32) {
    match acc.iter_mut().find(|e| e.0 == joint) {
        Some(e) => e.1 += w,
        None => acc.push((joint, w)),
    }
}

/// Transfers skin weights from a body mesh onto a garment mesh fitted over it (both in the bind pose, in the same
/// space, the garment's joints then being the body's): per welded garment point, a blend of the nearby body
/// triangles' barycentric weights as `GarmentOptions` describes, the same weights written to every UV seam copy of
/// the point, pruned to the limit and smoothed over the welded edges. The garment's previous skin is replaced.
pub fn transfer_garment(body: &Mesh, garment: &mut Mesh, options: &GarmentOptions) -> Result<GarmentReport, Fail> {
    if !body.skinned() {
        return Err(fail("bad_args", format!("body mesh {} is not skinned", body.name)));
    }
    if garment.positions.is_empty() {
        return Err(fail("bad_args", format!("garment mesh {} is empty", garment.name)));
    }
    let scale = diagonal(&body.positions).max(1e-6);
    let radius = if options.radius > 0.0 { options.radius } else { scale * 0.05 };
    let band = if options.band > 0.0 { options.band } else { scale * 0.006 };
    let limit = options.limit.clamp(1, 8);
    let b = Body::new(body, radius.max(scale * 0.01));
    if b.corners.is_empty() {
        return Err(fail("bad_args", format!("body mesh {} has no triangles", body.name)));
    }
    let topo = Topo::build(garment);
    let mut normals = garment.normals.clone();
    if normals.len() != garment.positions.len() {
        let mut copy = garment.clone();
        copy.compute_normals();
        normals = copy.normals;
    }
    let mut reps: Vec<u32> = topo.rep.iter().enumerate().filter(|(i, r)| **r as usize == *i).map(|(i, _)| i as u32).collect();
    reps.sort_unstable();
    let mut point_weights: HashMap<u32, Infl> = HashMap::with_capacity(reps.len());
    let (mut far, mut sum, mut max) = (0usize, 0.0f64, 0.0f32);
    for &r in &reps {
        let members = topo.members(r);
        let p = Vec3::from(garment.positions[r as usize]);
        let n = members.iter().map(|m| Vec3::from(normals[*m as usize])).sum::<Vec3>().try_normalize();
        let mut found: Vec<(u32, [f32; 3], f32, f32)> = Vec::new();
        for t in b.near(p, radius) {
            let (w, d) = closest(p, &b.corners[t as usize]);
            if d > radius {
                continue;
            }
            let facing = n.map_or(1.0, |n| (1.0 - options.facing) + options.facing * n.dot(b.normals[t as usize]).max(0.0));
            if facing > 0.0 {
                found.push((t, w, d, facing));
            }
        }
        if found.is_empty() {
            far += 1;
            let best = (0..b.corners.len() as u32).map(|t| (t, closest(p, &b.corners[t as usize]))).min_by(|x, y| x.1 .1.total_cmp(&y.1 .1).then(x.0.cmp(&y.0)));
            if let Some((t, (w, d))) = best {
                found.push((t, w, d, 1.0));
            }
        }
        let nearest = found.iter().map(|f| f.2).fold(f32::INFINITY, f32::min);
        sum += nearest as f64;
        max = max.max(nearest);
        let mut acc: Infl = Vec::new();
        for (t, w, d, facing) in found {
            let x = (d - nearest) / band;
            if x > 3.0 {
                continue;
            }
            let k = facing * (-x * x).exp();
            for (c, bw) in b.triangles[t as usize].iter().zip(w) {
                for (j, jw) in &b.weights[*c] {
                    add(&mut acc, *j, k * bw * jw);
                }
            }
        }
        point_weights.insert(r, prune(acc, limit));
    }
    for _ in 0..options.smooth {
        let step = options.step.clamp(0.0, 1.0);
        let mut next: HashMap<u32, Infl> = HashMap::with_capacity(reps.len());
        for &r in &reps {
            let own = &point_weights[&r];
            let nbrs = &topo.nbr[r as usize];
            if nbrs.is_empty() || step == 0.0 {
                next.insert(r, own.clone());
                continue;
            }
            let mut acc: Infl = own.iter().map(|e| (e.0, e.1 * (1.0 - step))).collect();
            let share = step / nbrs.len() as f32;
            for m in nbrs {
                if let Some(list) = point_weights.get(m) {
                    for (j, w) in list {
                        add(&mut acc, *j, w * share);
                    }
                }
            }
            next.insert(r, prune(acc, limit));
        }
        point_weights = next;
    }
    garment.skin.clear();
    for v in 0..garment.positions.len() {
        let r = topo.rep[v];
        if let Some(list) = point_weights.get(&r) {
            write(garment, v, list);
        }
    }
    trim(garment);
    Ok(GarmentReport { vertices: garment.positions.len(), points: reps.len(), far, mean_distance: (sum / reps.len().max(1) as f64) as f32, max_distance: max })
}
