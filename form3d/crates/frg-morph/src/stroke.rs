use std::collections::HashMap;

use frg_core::{Document, Mesh};
use glam::{Mat3, Mat4, Vec3};

use crate::{edit, graph, world_of, Change, Fail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Grab,
    Push,
    Smooth,
    Erase,
    Inflate,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        Some(match s {
            "grab" => Mode::Grab,
            "push" => Mode::Push,
            "smooth" => Mode::Smooth,
            "erase" => Mode::Erase,
            "inflate" => Mode::Inflate,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Falloff {
    Smooth,
    Linear,
    Sharp,
    Constant,
    Hard(f32),
}

impl Falloff {
    pub fn at(&self, t: f32) -> f32 {
        if !(0.0..1.0).contains(&t) {
            return if t <= 0.0 && matches!(self, Falloff::Constant | Falloff::Hard(_)) { 1.0 } else { 0.0 };
        }
        match self {
            Falloff::Smooth => (1.0 - t * t) * (1.0 - t * t),
            Falloff::Linear => 1.0 - t,
            Falloff::Sharp => (1.0 - t) * (1.0 - t),
            Falloff::Constant => 1.0,
            Falloff::Hard(h) => {
                if t <= *h {
                    1.0
                } else {
                    let x = ((t - h) / (1.0 - h)).clamp(0.0, 1.0);
                    1.0 - x * x * (3.0 - 2.0 * x)
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Brush {
    pub mode: Mode,
    pub points: Vec<[f32; 3]>,
    pub radius: f32,
    pub strength: f32,
    pub falloff: Falloff,
    pub mirror: bool,
    pub plane: Option<f32>,
    pub at_weight: f32,
}

struct Dab {
    center: Vec3,
    pull: Vec3,
}

struct Grid {
    cell: f32,
    map: HashMap<(i32, i32, i32), Vec<u32>>,
}

impl Grid {
    fn key(&self, p: Vec3) -> (i32, i32, i32) {
        let q = p / self.cell;
        (q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32)
    }

    fn collect(&self, wp: &[Vec3], c: Vec3, r: f32, falloff: &Falloff) -> Vec<(u32, f32)> {
        let (a, b) = (self.key(c - Vec3::splat(r)), self.key(c + Vec3::splat(r)));
        let mut out = Vec::new();
        for x in a.0..=b.0 {
            for y in a.1..=b.1 {
                for z in a.2..=b.2 {
                    if let Some(list) = self.map.get(&(x, y, z)) {
                        for v in list {
                            let d = wp[*v as usize].distance(c);
                            if d < r {
                                let f = falloff.at(d / r);
                                if f > 0.0 {
                                    out.push((*v, f));
                                }
                            }
                        }
                    }
                }
            }
        }
        out.sort_unstable_by_key(|e| e.0);
        out
    }
}

fn resample(points: &[Vec3], step: f32) -> Vec<Vec3> {
    let mut out = vec![points[0]];
    let mut left = step;
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = a.distance(b);
        if len <= 0.0 {
            continue;
        }
        let mut at = 0.0f32;
        while len - at >= left {
            at += left;
            out.push(a + (b - a) * (at / len));
            left = step;
        }
        left -= len - at;
    }
    out
}

fn vertex_normals(positions: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut acc = vec![Vec3::ZERO; positions.len()];
    for t in indices.as_chunks::<3>().0 {
        let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
        if a >= acc.len() || b >= acc.len() || c >= acc.len() {
            continue;
        }
        let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        acc[a] += n;
        acc[b] += n;
        acc[c] += n;
    }
    acc
}

fn add(delta: &mut [f32; 3], d: Vec3) {
    *delta = [delta[0] + d.x, delta[1] + d.y, delta[2] + d.z];
}

pub fn stroke(doc: &mut Document, mesh: usize, name: &str, brush: &Brush) -> Result<Change, Fail> {
    let bad = |m: &str| Fail::new("bad_args", m);
    if brush.points.is_empty() || brush.points.len() > 200_000 || brush.points.iter().flatten().any(|c| !c.is_finite()) {
        return Err(bad("points must be between 1 and 200000 finite positions"));
    }
    if !brush.radius.is_finite() || brush.radius <= 0.0 {
        return Err(bad("radius must be a positive number of metres"));
    }
    if !brush.strength.is_finite() || brush.strength.abs() > 1.0 {
        return Err(bad("strength must be between -1 and 1"));
    }
    if brush.mode != Mode::Push && brush.mode != Mode::Inflate && brush.strength < 0.0 {
        return Err(bad("strength must not be negative for this brush"));
    }
    if !brush.at_weight.is_finite() || !(0.05..=2.0).contains(&brush.at_weight) {
        return Err(bad("at_weight must be between 0.05 and 2"));
    }
    if brush.mode == Mode::Grab && brush.points.len() < 2 {
        return Err(bad("grab needs a start and an end point"));
    }
    let m = world_of(doc, mesh);
    edit::apply(doc, mesh, name, |mesh_ref, _, delta| run(mesh_ref, m, brush, delta))
}

fn run(mesh: &Mesh, m: Mat4, b: &Brush, delta: &mut [[f32; 3]]) -> Result<(), Fail> {
    let lin = Mat3::from_mat4(m);
    if lin.determinant().abs() < 1e-12 {
        return Err(Fail::new("bad_args", "the mesh node transform is singular"));
    }
    let inv = lin.inverse();
    let minv = m.inverse();
    let a = b.at_weight;
    let local: Vec<Vec3> = mesh.positions.iter().zip(delta.iter()).map(|(p, d)| Vec3::from(*p) + Vec3::from(*d) * a).collect();
    let wp: Vec<Vec3> = local.iter().map(|p| m.transform_point3(*p)).collect();
    let r = b.radius;
    let mut grid = Grid { cell: r, map: HashMap::new() };
    for (i, p) in wp.iter().enumerate() {
        let k = grid.key(*p);
        grid.map.entry(k).or_default().push(i as u32);
    }
    let plane = if b.mirror { Some(b.plane.unwrap_or_else(|| crate::sym::estimate_plane(mesh))) } else { None };
    let flip_point = |p: Vec3| -> Vec3 {
        let l = minv.transform_point3(p);
        m.transform_point3(Vec3::new(2.0 * plane.unwrap_or(0.0) - l.x, l.y, l.z))
    };
    let flip_vec = |v: Vec3| -> Vec3 {
        let l = inv * v;
        lin * Vec3::new(-l.x, l.y, l.z)
    };
    let pts: Vec<Vec3> = b.points.iter().map(|p| Vec3::from(*p)).collect();
    let mut dabs: Vec<Dab> = Vec::new();
    if b.mode == Mode::Grab {
        dabs.push(Dab { center: pts[0], pull: pts[pts.len() - 1] - pts[0] });
    } else {
        let length: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        let step = (r * 0.25).max(length / 4000.0);
        for c in resample(&pts, step) {
            dabs.push(Dab { center: c, pull: Vec3::ZERO });
        }
    }
    if plane.is_some() {
        let mut both = Vec::with_capacity(dabs.len() * 2);
        for d in dabs {
            let mirrored = Dab { center: flip_point(d.center), pull: flip_vec(d.pull) };
            both.push(d);
            both.push(mirrored);
        }
        dabs = both;
    }
    let normals: Vec<Vec3> = if matches!(b.mode, Mode::Push | Mode::Inflate) {
        let nm = inv.transpose();
        vertex_normals(&local, &mesh.indices).into_iter().map(|n| (nm * n).normalize_or_zero()).collect()
    } else {
        Vec::new()
    };
    let welded = if b.mode == Mode::Smooth { Some(graph::welded(mesh)) } else { None };
    for dab in dabs {
        let hit = grid.collect(&wp, dab.center, r, &b.falloff);
        if hit.is_empty() {
            continue;
        }
        match b.mode {
            Mode::Grab => {
                for (v, f) in hit {
                    add(&mut delta[v as usize], inv * (dab.pull * (b.strength * f)) / a);
                }
            }
            Mode::Push | Mode::Inflate => {
                let amount = b.strength * r * 0.05;
                let shared = if b.mode == Mode::Push { hit.iter().map(|(v, f)| normals[*v as usize] * *f).sum::<Vec3>().normalize_or_zero() } else { Vec3::ZERO };
                for (v, f) in hit {
                    let dir = if b.mode == Mode::Push { shared } else { normals[v as usize] };
                    add(&mut delta[v as usize], inv * (dir * (amount * f)) / a);
                }
            }
            Mode::Erase => {
                for (v, f) in hit {
                    let k = 1.0 - (b.strength * f).min(1.0);
                    let d = &mut delta[v as usize];
                    *d = [d[0] * k, d[1] * k, d[2] * k];
                }
            }
            Mode::Smooth => {
                let Some(g) = welded.as_ref() else { continue };
                let mut next: Vec<(u32, Vec3)> = Vec::with_capacity(hit.len());
                for (v, f) in &hit {
                    let nb = &g.nbr[g.wid[*v as usize] as usize];
                    if nb.is_empty() {
                        continue;
                    }
                    let mean = nb.iter().map(|j| Vec3::from(delta[g.members[*j as usize][0] as usize])).sum::<Vec3>() / nb.len() as f32;
                    let cur = Vec3::from(delta[*v as usize]);
                    next.push((*v, cur + (mean - cur) * (b.strength * *f).min(1.0)));
                }
                for (v, d) in next {
                    delta[v as usize] = d.to_array();
                }
            }
        }
    }
    Ok(())
}
