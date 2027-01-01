use frg_groom::Scalp;
use glam::Vec3;

use crate::mesh::{turning, Mesh};
use crate::space::{Buckets, Ground, Space, HAIR};

const LOW: f32 = 0.009;
const SMOOTH: f32 = 0.003;
const BLANK: f32 = 0.006;
const FADE: f32 = 0.035;
const LEAST_TOP: f32 = 0.03;

/// Pieces that only stand in for hair: a smooth skull cap lying close on the scalp, as a hat or a cut leaves.
pub(crate) fn caps(mesh: &Mesh, ground: &Ground, scale: f32) -> Vec<bool> {
    let whole = mesh.area().max(1e-9);
    let mut out = vec![false; mesh.piece_area.len()];
    if mesh.piece_area.len() < 2 {
        return out;
    }
    for (k, cap) in out.iter_mut().enumerate() {
        if mesh.piece_area[k] < 0.04 * whole || mesh.piece_area[k] > 0.7 * whole {
            continue;
        }
        let tris: Vec<&[u32; 3]> = mesh.triangles.iter().zip(&mesh.pieces).filter(|(_, p)| **p as usize == k).map(|(t, _)| t).collect();
        let (mut low, mut n) = (0usize, 0usize);
        for t in tris.iter().step_by((tris.len() / 800).max(1)) {
            let c = t.iter().map(|v| mesh.points[*v as usize]).sum::<Vec3>() / 3.0;
            n += 1;
            low += (ground.clear(c).abs() < LOW * scale && ground.grows(c) > 0.05) as usize;
        }
        *cap = low * 10 > n * 8 && turning(mesh, &tris) < SMOOTH;
    }
    out
}

/// The hair's depth over each scalp point, and a dome over the part of the scalp whose hair is missing at the top:
/// as deep as the hair round it at its edge, settling to a few millimetres. None when nothing is missing.
pub(crate) fn dome(mesh: &Mesh, space: &Space, scalp: &Scalp, top: Vec3, had_cap: bool, scale: f32) -> Option<(Vec<Vec3>, Vec<[u32; 3]>)> {
    let n = scalp.positions.len();
    let grown = |v: usize| scalp.density[v] > 0.0;
    let mut depth = vec![f32::NAN; n];
    for v in (0..n).filter(|v| grown(*v)) {
        let (p, d) = (scalp.positions[v], scalp.normals[v]);
        let (mut t, mut last, mut first) = (1.5 * space.h, 0.0f32, f32::INFINITY);
        while t < 0.08 * scale {
            if space.kind_at(p + d * t) == HAIR {
                if t - last > 0.012 * scale && last > 0.0 {
                    break;
                }
                first = first.min(t);
                last = t;
            }
            t += 0.5 * space.h;
        }
        if last > 0.0 && first < 0.03 * scale {
            depth[v] = last;
        }
    }
    let weld = Buckets::new(&scalp.positions, 0.004 * scale);
    let mut to: Vec<u32> = (0..n as u32).collect();
    for v in 0..n {
        weld.around(scalp.positions[v], 1e-5, |i| {
            if scalp.positions[i as usize].distance_squared(scalp.positions[v]) < 1e-10 {
                to[v] = to[v].min(i);
            }
        });
    }
    let mut near: Vec<Vec<u32>> = vec![Vec::new(); n];
    for t in &scalp.triangles {
        for k in 0..3 {
            let (a, b) = (to[t[k] as usize], to[t[(k + 1) % 3] as usize]);
            if a != b && grown(a as usize) && grown(b as usize) {
                near[a as usize].push(b);
                near[b as usize].push(a);
            }
        }
    }
    near.iter_mut().for_each(|l| {
        l.sort_unstable();
        l.dedup();
    });
    let bare = |v: u32| depth[v as usize].is_nan();
    let start = (0..n as u32).filter(|v| to[*v as usize] == *v && grown(*v as usize) && bare(*v) && !near[*v as usize].is_empty()).min_by(|a, b| scalp.positions[*a as usize].distance_squared(top).total_cmp(&scalp.positions[*b as usize].distance_squared(top)))?;
    if scalp.positions[start as usize].distance(top) > 0.05 * scale {
        return None;
    }
    let mut inside = vec![false; n];
    inside[start as usize] = true;
    let mut list = vec![start];
    let mut at = 0;
    while at < list.len() {
        for u in near[list[at] as usize].clone() {
            if !inside[u as usize] && bare(u) {
                inside[u as usize] = true;
                list.push(u);
            }
        }
        at += 1;
    }
    let rim: Vec<u32> = list.iter().flat_map(|v| near[*v as usize].iter().copied()).filter(|u| !inside[*u as usize]).collect();
    let all: f32 = scalp.hair_area();
    let spread: f32 = scalp.triangles.iter().filter(|t| t.iter().all(|v| inside[to[*v as usize] as usize])).map(|t| {
        let [a, b, c] = t.map(|v| scalp.positions[v as usize]);
        0.5 * (b - a).cross(c - a).length()
    }).sum();
    if spread < LEAST_TOP * all || rim.len() < 6 {
        return None;
    }
    if !had_cap {
        let edge: Vec<Vec3> = mesh.open.iter().map(|(a, b)| 0.5 * (mesh.points[*a as usize] + mesh.points[*b as usize])).collect();
        let index = Buckets::new(&edge, 0.01 * scale);
        let cut = rim.iter().filter(|v| index.nearest(&edge, scalp.positions[**v as usize] + scalp.normals[**v as usize] * depth[**v as usize], 0.02 * scale).is_some()).count();
        if cut * 2 < rim.len() {
            return None;
        }
    }
    let mut ring = inside.clone();
    let mut edge: Vec<u32> = rim.clone();
    for _ in 0..2 {
        edge.iter().for_each(|v| ring[*v as usize] = true);
        edge = edge.iter().flat_map(|v| near[*v as usize].iter().copied()).filter(|u| !ring[*u as usize]).collect();
    }
    let blank = BLANK * scale;
    let mut d: Vec<f32> = (0..n).map(|v| if depth[v].is_nan() { blank } else { depth[v] }).collect();
    for _ in 0..400 {
        for v in &list {
            let v = *v as usize;
            let (mut s, mut w, mut len) = (0.0, 0.0, 0.0);
            for u in &near[v] {
                let l = scalp.positions[*u as usize].distance(scalp.positions[v]).max(1e-5);
                s += d[*u as usize] / l;
                w += 1.0 / l;
                len += l;
            }
            let cell = len / near[v].len().max(1) as f32;
            let hold = w * (cell / (FADE * scale)).powi(2);
            d[v] = (s + hold * blank) / (w + hold).max(1e-9);
        }
    }
    let mut number = vec![u32::MAX; n];
    let mut points = Vec::new();
    let mut triangles = Vec::new();
    for t in &scalp.triangles {
        let m = t.map(|v| to[v as usize]);
        if m.iter().all(|v| ring[*v as usize]) && m.iter().any(|v| inside[*v as usize]) {
            triangles.push(m.map(|v| {
                if number[v as usize] == u32::MAX {
                    number[v as usize] = points.len() as u32;
                    points.push(scalp.positions[v as usize] + scalp.normals[v as usize] * d[v as usize]);
                }
                number[v as usize]
            }));
        }
    }
    (!triangles.is_empty()).then_some((points, triangles))
}
