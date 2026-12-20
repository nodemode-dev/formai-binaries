use std::collections::{HashMap, VecDeque};

use glam::Vec3;

use crate::comp::Comp;
use crate::surf::{cg, Lap};
use crate::voxel::Sparse;

pub struct BodyMesh {
    pub pos: Vec<Vec3>,
    pub tris: Vec<[u32; 3]>,
    pub weights: Vec<Sparse>,
}

pub struct BodyIndex<'a> {
    body: &'a BodyMesh,
    cell: f32,
    grid: HashMap<[i32; 3], Vec<u32>>,
    smooth: Vec<Vec3>,
}

fn smooth_normals(pos: &[Vec3], tris: &[[u32; 3]]) -> Vec<Vec3> {
    let mut acc = vec![Vec3::ZERO; pos.len()];
    for t in tris {
        let p = [pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]];
        let face = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        if face == Vec3::ZERO {
            continue;
        }
        for k in 0..3 {
            let a = (p[(k + 1) % 3] - p[k]).normalize_or_zero();
            let b = (p[(k + 2) % 3] - p[k]).normalize_or_zero();
            acc[t[k] as usize] += face * a.dot(b).clamp(-1.0, 1.0).acos();
        }
    }
    acc.iter().map(|v| v.normalize_or_zero()).collect()
}

fn key(p: Vec3, cell: f32) -> [i32; 3] {
    [(p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32]
}

pub fn closest_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (Vec3, [f32; 3]) {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, [1.0, 0.0, 0.0]);
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return (b, [0.0, 1.0, 0.0]);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return (a + ab * v, [1.0 - v, v, 0.0]);
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return (c, [0.0, 0.0, 1.0]);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return (a + ac * w, [1.0 - w, 0.0, w]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (b + (c - b) * w, [0.0, 1.0 - w, w]);
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    (a + ab * v + ac * w, [1.0 - v - w, v, w])
}

impl<'a> BodyIndex<'a> {
    pub fn new(body: &'a BodyMesh, cell: f32) -> BodyIndex<'a> {
        let mut grid: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (ti, t) in body.tris.iter().enumerate() {
            let p = [body.pos[t[0] as usize], body.pos[t[1] as usize], body.pos[t[2] as usize]];
            let lo = p[0].min(p[1]).min(p[2]);
            let hi = p[0].max(p[1]).max(p[2]);
            let (k0, k1) = (key(lo, cell), key(hi, cell));
            for x in k0[0]..=k1[0] {
                for y in k0[1]..=k1[1] {
                    for z in k0[2]..=k1[2] {
                        grid.entry([x, y, z]).or_default().push(ti as u32);
                    }
                }
            }
        }
        let smooth = smooth_normals(&body.pos, &body.tris);
        BodyIndex { body, cell, grid, smooth }
    }

    fn mix(&self, ti: usize, bary: [f32; 3]) -> Sparse {
        let t = self.body.tris[ti];
        let mut acc: Sparse = Vec::new();
        for c in 0..3 {
            for (j, w) in &self.body.weights[t[c] as usize] {
                match acc.iter_mut().find(|e| e.0 == *j) {
                    Some(e) => e.1 += bary[c] * w,
                    None => acc.push((*j, bary[c] * w)),
                }
            }
        }
        acc
    }

    fn nearest_any(&self, p: Vec3, radius: f32) -> Option<(usize, [f32; 3])> {
        let k = key(p, self.cell);
        let reach = (radius / self.cell).ceil() as i32;
        let mut best: Option<(f32, usize, [f32; 3])> = None;
        for x in k[0] - reach..=k[0] + reach {
            for y in k[1] - reach..=k[1] + reach {
                for z in k[2] - reach..=k[2] + reach {
                    let Some(list) = self.grid.get(&[x, y, z]) else { continue };
                    for ti in list {
                        let t = self.body.tris[*ti as usize];
                        let (q, bary) = closest_on_triangle(p, self.body.pos[t[0] as usize], self.body.pos[t[1] as usize], self.body.pos[t[2] as usize]);
                        let d = (q - p).length();
                        if d <= radius && best.is_none_or(|b| b.0 > d) {
                            best = Some((d, *ti as usize, bary));
                        }
                    }
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    pub fn closest_row(&self, p: Vec3, radius: f32) -> Option<Sparse> {
        self.nearest_any(p, radius).map(|(ti, bary)| self.mix(ti, bary))
    }

    pub fn query(&self, p: Vec3, normal: Vec3, radius: f32, cos_limit: f32, signed: bool) -> Option<Sparse> {
        let (ti, bary) = self.nearest_any(p, radius)?;
        if normal != Vec3::ZERO {
            let t = self.body.tris[ti];
            let hit = (self.smooth[t[0] as usize] * bary[0] + self.smooth[t[1] as usize] * bary[1] + self.smooth[t[2] as usize] * bary[2]).normalize_or_zero();
            let dot = hit.dot(normal);
            if !(if signed { dot >= cos_limit } else { dot.abs() >= cos_limit }) {
                return None;
            }
        }
        Some(self.mix(ti, bary))
    }
}

pub struct ClothOut {
    pub weights: Vec<Sparse>,
    pub transferred: usize,
    pub inpainted: usize,
    pub fallback: usize,
}

fn clamped_laplacian(c: &Comp) -> Lap {
    let n = c.pos.len();
    let mut area = vec![0f32; n];
    let mut edge: HashMap<(u32, u32), f32> = HashMap::with_capacity(c.tris.len() * 2);
    for t in &c.tris {
        let p = [c.pos[t[0] as usize], c.pos[t[1] as usize], c.pos[t[2] as usize]];
        let a2 = (p[1] - p[0]).cross(p[2] - p[0]).length();
        for k in 0..3 {
            area[t[k] as usize] += a2 / 6.0;
            let (i, j) = (t[(k + 1) % 3], t[(k + 2) % 3]);
            let (e1, e2) = (p[(k + 1) % 3] - p[k], p[(k + 2) % 3] - p[k]);
            *edge.entry((i.min(j), i.max(j))).or_insert(0.0) += 0.5 * e1.dot(e2) / e1.cross(e2).length().max(1e-12);
        }
    }
    let mut entries: Vec<(u32, u32, f32)> = Vec::with_capacity(edge.len() * 2);
    for ((i, j), w) in edge {
        let w = w.max(1e-6);
        entries.push((i, j, w));
        entries.push((j, i, w));
    }
    entries.sort_unstable_by_key(|e| (e.0, e.1));
    let mut start = vec![0u32; n + 1];
    let mut diag = vec![0f32; n];
    let mut col: Vec<u32> = Vec::with_capacity(entries.len());
    let mut w: Vec<f32> = Vec::with_capacity(entries.len());
    for (i, j, x) in entries {
        col.push(j);
        w.push(x);
        start[i as usize + 1] += 1;
        diag[i as usize] += x;
    }
    for i in 0..n {
        start[i + 1] += start[i];
        if diag[i] <= 1e-12 {
            diag[i] = 1e-6;
        }
        if area[i] <= 1e-14 {
            area[i] = 1e-10;
        }
    }
    Lap { start, col, w, diag, area }
}

fn rigid_row(c: &Comp, index: &BodyIndex, radius: f32) -> Option<Sparse> {
    let mut acc: Sparse = Vec::new();
    for p in &c.pos {
        for (j, x) in index.closest_row(*p, radius * 8.0)? {
            match acc.iter_mut().find(|e| e.0 == j) {
                Some(e) => e.1 += x,
                None => acc.push((j, x)),
            }
        }
    }
    let total: f32 = acc.iter().map(|e| e.1).sum();
    if total <= 1e-9 {
        return None;
    }
    acc.iter_mut().for_each(|e| e.1 /= total);
    Some(acc)
}

pub fn transfer(c: &Comp, index: &BodyIndex, radius: f32, fallback: impl Fn(Vec3) -> u16) -> ClothOut {
    let n = c.pos.len();
    let cos = 35f32.to_radians().cos();
    let run = |signed: bool| -> Vec<Option<Sparse>> { (0..n).map(|i| index.query(c.pos[i], c.nrm[i], radius, cos, signed)).collect() };
    let mut got = run(true);
    if got.iter().filter(|g| g.is_some()).count() * 10 < n {
        got = run(false);
    }
    let transferred = got.iter().filter(|g| g.is_some()).count();
    let mut reach = vec![false; n];
    let mut queue: VecDeque<usize> = VecDeque::new();
    for i in 0..n {
        if got[i].is_some() {
            reach[i] = true;
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        for q in c.adj.of(i) {
            if !reach[*q as usize] {
                reach[*q as usize] = true;
                queue.push_back(*q as usize);
            }
        }
    }
    let mut out: Vec<Sparse> = vec![Vec::new(); n];
    let mut fallback_count = 0;
    let rigid = if transferred == 0 { rigid_row(c, index, radius) } else { None };
    for i in 0..n {
        if let Some(w) = got[i].take() {
            out[i] = w;
        } else if !reach[i] {
            out[i] = rigid.clone().unwrap_or_else(|| vec![(fallback(c.pos[i]), 1.0)]);
            fallback_count += 1;
        }
    }
    let free: Vec<bool> = (0..n).map(|i| out[i].is_empty()).collect();
    let inpainted = free.iter().filter(|f| **f).count();
    if inpainted > 0 {
        let lap = clamped_laplacian(c);
        let zero = vec![0f32; n];
        let mut joints: Vec<u16> = out.iter().flat_map(|s| s.iter().filter(|e| e.1 > 1e-4).map(|e| e.0)).collect();
        joints.sort_unstable();
        joints.dedup();
        let mut result: Vec<Sparse> = vec![Vec::new(); n];
        for j in joints {
            let value = |i: usize| out[i].iter().find(|e| e.0 == j).map_or(0.0, |e| e.1);
            let known: Vec<f32> = (0..n).map(|i| if free[i] { 0.0 } else { value(i) }).collect();
            let mut kb = vec![0f32; n];
            lap.mul(&known, &mut kb, &zero);
            let b: Vec<f32> = (0..n).map(|i| if free[i] { -kb[i] } else { 0.0 }).collect();
            let mut x = vec![0f32; n];
            for i in 0..n {
                if free[i] {
                    let nb = c.adj.of(i);
                    let mut s = 0.0;
                    let mut cnt = 0;
                    for q in nb {
                        if !free[*q as usize] {
                            s += known[*q as usize];
                            cnt += 1;
                        }
                    }
                    x[i] = if cnt > 0 { s / cnt as f32 } else { 0.0 };
                }
            }
            cg(&lap, &zero, &b, &mut x, Some(&free), 400, 1e-4);
            for i in 0..n {
                if free[i] && x[i] > 1e-5 {
                    result[i].push((j, x[i]));
                }
            }
        }
        for i in 0..n {
            if free[i] {
                out[i] = std::mem::take(&mut result[i]);
                if out[i].is_empty() {
                    out[i] = vec![(fallback(c.pos[i]), 1.0)];
                    fallback_count += 1;
                }
            }
        }
    }
    ClothOut { weights: out, transferred, inpainted, fallback: fallback_count }
}
