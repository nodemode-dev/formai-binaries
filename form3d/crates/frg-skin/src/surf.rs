use glam::Vec3;

use crate::comp::Comp;
use crate::skel::{seg_point, Seg, Skel};
use crate::voxel::Sparse;

pub fn closest(pos: &[Vec3], segs: &[Seg]) -> Vec<Sparse> {
    pos.iter()
        .map(|p| {
            let mut best = (f32::INFINITY, 0u16);
            for s in segs {
                let (d, _) = seg_point(s.a, s.b, *p);
                if d < best.0 {
                    best = (d, s.joint);
                }
            }
            vec![(best.1, 1.0)]
        })
        .collect()
}

pub fn hierarchy(pos: &[Vec3], skel: &Skel) -> Vec<Sparse> {
    pos.iter()
        .map(|p| {
            let ds: Vec<(f32, u16)> = skel.segs.iter().map(|s| (seg_point(s.a, s.b, *p).0, s.joint)).collect();
            let dmin = ds.iter().map(|d| d.0).fold(f32::INFINITY, f32::min);
            let mut best = (u32::MAX, f32::INFINITY, 0u16);
            for (d, j) in &ds {
                if *d <= dmin * 1.15 + 1e-4 {
                    let depth = skel.depth[*j as usize];
                    if depth < best.0 || (depth == best.0 && *d < best.1) {
                        best = (depth, *d, *j);
                    }
                }
            }
            vec![(best.2, 1.0)]
        })
        .collect()
}

pub struct Lap {
    pub start: Vec<u32>,
    pub col: Vec<u32>,
    pub w: Vec<f32>,
    pub diag: Vec<f32>,
    pub area: Vec<f32>,
}

pub fn laplacian(c: &Comp) -> Lap {
    let n = c.pos.len();
    let mut area = vec![0f32; n];
    let mut entries: Vec<(u32, u32, f32)> = Vec::with_capacity(c.tris.len() * 6);
    for t in &c.tris {
        let p = [c.pos[t[0] as usize], c.pos[t[1] as usize], c.pos[t[2] as usize]];
        let a2 = (p[1] - p[0]).cross(p[2] - p[0]).length();
        for k in 0..3 {
            area[t[k] as usize] += a2 / 6.0;
        }
        for k in 0..3 {
            let (i, j, o) = (t[(k + 1) % 3], t[(k + 2) % 3], t[k]);
            let (e1, e2) = (p[(k + 1) % 3] - p[k], p[(k + 2) % 3] - p[k]);
            let cross = e1.cross(e2).length().max(1e-12);
            let cot = (e1.dot(e2) / cross).max(0.0) * 0.5;
            let _ = o;
            entries.push((i, j, cot));
            entries.push((j, i, cot));
        }
    }
    entries.sort_unstable_by_key(|e| (e.0, e.1));
    let mut start = vec![0u32; n + 1];
    let mut col: Vec<u32> = Vec::new();
    let mut w: Vec<f32> = Vec::new();
    let mut diag = vec![0f32; n];
    let mut last = (u32::MAX, u32::MAX);
    for (i, j, x) in entries {
        if (i, j) == last {
            *w.last_mut().unwrap() += x;
        } else {
            col.push(j);
            w.push(x);
            start[i as usize + 1] += 1;
            last = (i, j);
        }
        diag[i as usize] += x;
    }
    for i in 0..n {
        start[i + 1] += start[i];
    }
    for i in 0..n {
        if diag[i] <= 1e-12 {
            diag[i] = 1e-6;
        }
        if area[i] <= 1e-14 {
            area[i] = 1e-10;
        }
    }
    Lap { start, col, w, diag, area }
}

impl Lap {
    pub fn mul(&self, x: &[f32], y: &mut [f32], shift: &[f32]) {
        for i in 0..self.diag.len() {
            let mut s = (self.diag[i] + shift[i]) * x[i];
            for k in self.start[i] as usize..self.start[i + 1] as usize {
                s -= self.w[k] * x[self.col[k] as usize];
            }
            y[i] = s;
        }
    }
}

pub fn cg(lap: &Lap, shift: &[f32], b: &[f32], x: &mut [f32], free: Option<&[bool]>, iters: usize, tol: f32) {
    let n = b.len();
    let mask = |v: &mut [f32]| {
        if let Some(f) = free {
            for i in 0..n {
                if !f[i] {
                    v[i] = 0.0;
                }
            }
        }
    };
    let mut r = vec![0f32; n];
    let mut ap = vec![0f32; n];
    lap.mul(x, &mut ap, shift);
    for i in 0..n {
        r[i] = b[i] - ap[i];
    }
    mask(&mut r);
    let inv: Vec<f32> = (0..n).map(|i| 1.0 / (lap.diag[i] + shift[i]).max(1e-12)).collect();
    let mut z: Vec<f32> = (0..n).map(|i| r[i] * inv[i]).collect();
    let mut p = z.clone();
    let mut rz: f32 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
    let r0 = r.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-20);
    for _ in 0..iters {
        if r.iter().map(|v| v * v).sum::<f32>().sqrt() < tol * r0 {
            break;
        }
        lap.mul(&p, &mut ap, shift);
        mask(&mut ap);
        let pap: f32 = p.iter().zip(&ap).map(|(a, b)| a * b).sum();
        if pap.abs() < 1e-30 {
            break;
        }
        let alpha = rz / pap;
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
        }
        for i in 0..n {
            z[i] = r[i] * inv[i];
        }
        let rz2: f32 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
        let beta = rz2 / rz.max(1e-30);
        rz = rz2;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
    }
}

pub fn heat(c: &Comp, segs: &[Seg]) -> Vec<Sparse> {
    let n = c.pos.len();
    let mut near = vec![0u16; n];
    let mut dist = vec![0f32; n];
    for (i, p) in c.pos.iter().enumerate() {
        let mut best = (f32::INFINITY, 0u16);
        for s in segs {
            let (d, _) = seg_point(s.a, s.b, *p);
            if d < best.0 {
                best = (d, s.joint);
            }
        }
        near[i] = best.1;
        dist[i] = best.0.max(1e-4);
    }
    let lap = laplacian(c);
    let shift: Vec<f32> = (0..n).map(|i| lap.area[i] / (dist[i] * dist[i])).collect();
    let mut joints: Vec<u16> = near.clone();
    joints.sort_unstable();
    joints.dedup();
    let mut out: Vec<Sparse> = vec![Vec::new(); n];
    for j in joints {
        let b: Vec<f32> = (0..n).map(|i| if near[i] == j { shift[i] } else { 0.0 }).collect();
        let mut x: Vec<f32> = (0..n).map(|i| if near[i] == j { 1.0 } else { 0.0 }).collect();
        cg(&lap, &shift, &b, &mut x, None, 300, 1e-4);
        for i in 0..n {
            if x[i] > 1e-4 {
                out[i].push((j, x[i]));
            }
        }
    }
    for (i, s) in out.iter_mut().enumerate() {
        if s.is_empty() {
            s.push((near[i], 1.0));
        }
        let t: f32 = s.iter().map(|e| e.1).sum();
        s.iter_mut().for_each(|e| e.1 /= t);
    }
    out
}
