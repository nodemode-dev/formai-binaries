use frg_core::Mesh;
use glam::{Mat3, Mat4, Quat, Vec3};

use crate::skin::{influences, topo};

pub const PREVIEW_KEEP: usize = 12;
pub const SWEEPS: usize = 5;

#[derive(Clone, Copy)]
pub struct Slot {
    pub bone: u32,
    pub m: [f32; 10],
}

pub struct Ddm {
    pub rep: Vec<usize>,
    pub rows: Vec<Vec<Slot>>,
    pub smoothed: Vec<Vec3>,
}

type Acc = Vec<(u32, [f64; 10])>;

fn outer(u: Vec3, w: f64) -> [f64; 10] {
    let (x, y, z) = (f64::from(u.x), f64::from(u.y), f64::from(u.z));
    [x * x * w, x * y * w, x * z * w, y * y * w, y * z * w, z * z * w, x * w, y * w, z * w, w]
}

fn add(acc: &mut Acc, bone: u32, v: &[f64; 10]) {
    match acc.iter_mut().find(|e| e.0 == bone) {
        Some(e) => e.1.iter_mut().zip(v).for_each(|(a, b)| *a += b),
        None => acc.push((bone, *v)),
    }
}

pub fn build(mesh: &Mesh, joints: usize, iterations: usize, step: f32, keep: usize) -> Ddm {
    let t = topo(mesh);
    let n = mesh.positions.len();
    let seen_max = mesh.skin.iter().flat_map(|s| s.joints.iter()).flat_map(|j| j.iter()).map(|j| *j as usize + 1).max().unwrap_or(0);
    let nj = seen_max.min(joints).max(1);
    let mut cur: Vec<Acc> = vec![Vec::new(); n];
    for (v, slot) in cur.iter_mut().enumerate() {
        if t.rep[v] != v {
            continue;
        }
        let u = Vec3::from(mesh.positions[v]);
        for (j, w) in influences(mesh, v, nj) {
            add(slot, j as u32, &outer(u, f64::from(w)));
        }
    }
    let s = f64::from(step);
    let mut dense = vec![[0.0f64; 10]; nj];
    let mut hit = vec![false; nj];
    let mut touched: Vec<usize> = Vec::new();
    for _ in 0..iterations {
        let mut next: Vec<Acc> = vec![Vec::new(); n];
        for i in 0..n {
            if t.rep[i] != i {
                continue;
            }
            let nb = &t.adj[i];
            if nb.is_empty() {
                next[i] = cur[i].clone();
                continue;
            }
            let wn = s / nb.len() as f64;
            let sources = std::iter::once((i, 1.0 - s)).chain(nb.iter().map(|k| (*k, wn)));
            for (k, f) in sources {
                for (bone, v) in &cur[k] {
                    let b = *bone as usize;
                    if !hit[b] {
                        hit[b] = true;
                        touched.push(b);
                    }
                    dense[b].iter_mut().zip(v).for_each(|(a, x)| *a += x * f);
                }
            }
            touched.sort_unstable();
            for b in touched.drain(..) {
                if dense[b][9] > 1e-9 {
                    next[i].push((b as u32, dense[b]));
                }
                dense[b] = [0.0; 10];
                hit[b] = false;
            }
        }
        cur = next;
    }
    let mut rows: Vec<Vec<Slot>> = vec![Vec::new(); n];
    let mut smoothed = vec![Vec3::ZERO; n];
    for i in 0..n {
        if t.rep[i] != i {
            continue;
        }
        let mut list = std::mem::take(&mut cur[i]);
        list.sort_by(|a, b| b.1[9].total_cmp(&a.1[9]));
        list.truncate(keep);
        let total: f64 = list.iter().map(|e| e.1[9]).sum();
        let scale = if total > 1e-12 { 1.0 / total } else { 1.0 };
        let mut p = [0.0f64; 3];
        for (_, v) in &list {
            for k in 0..3 {
                p[k] += v[6 + k] * scale;
            }
        }
        rows[i] = list
            .iter()
            .map(|(bone, v)| {
                let v = v.map(|x| x * scale);
                let (a, b, c) = ([[v[0], v[1], v[2]], [v[1], v[3], v[4]], [v[2], v[4], v[5]]], [v[6], v[7], v[8]], v[9]);
                let s = |r: usize, k: usize| (a[r][k] - b[r] * p[k] - p[r] * b[k] + c * p[r] * p[k]) as f32;
                let m = [s(0, 0), s(0, 1), s(0, 2), s(1, 1), s(1, 2), s(2, 2), (b[0] - c * p[0]) as f32, (b[1] - c * p[1]) as f32, (b[2] - c * p[2]) as f32, c as f32];
                Slot { bone: *bone, m }
            })
            .collect();
        smoothed[i] = if list.is_empty() { Vec3::from(mesh.positions[i]) } else { Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) };
    }
    for i in 0..n {
        smoothed[i] = smoothed[t.rep[i]];
    }
    Ddm { rep: t.rep, rows, smoothed }
}

fn quat_of(n: [f32; 16]) -> Quat {
    let mut a = n;
    let scale = a.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    if scale < 1e-30 {
        return Quat::IDENTITY;
    }
    a.iter_mut().for_each(|x| *x /= scale);
    let mut v = [0.0f32; 16];
    for k in 0..4 {
        v[k * 4 + k] = 1.0;
    }
    for _ in 0..SWEEPS {
        for p in 0..3 {
            for q in (p + 1)..4 {
                let apq = a[p * 4 + q];
                if apq.abs() < 1e-12 {
                    continue;
                }
                let tau = (a[q * 4 + q] - a[p * 4 + p]) / (2.0 * apq);
                let sign = if tau >= 0.0 { 1.0 } else { -1.0 };
                let t = sign / (tau.abs() + (1.0 + tau * tau).sqrt());
                let c = 1.0 / (1.0 + t * t).sqrt();
                let s = t * c;
                for k in 0..4 {
                    let (x, y) = (a[k * 4 + p], a[k * 4 + q]);
                    a[k * 4 + p] = c * x - s * y;
                    a[k * 4 + q] = s * x + c * y;
                }
                for k in 0..4 {
                    let (x, y) = (a[p * 4 + k], a[q * 4 + k]);
                    a[p * 4 + k] = c * x - s * y;
                    a[q * 4 + k] = s * x + c * y;
                }
                for k in 0..4 {
                    let (x, y) = (v[k * 4 + p], v[k * 4 + q]);
                    v[k * 4 + p] = c * x - s * y;
                    v[k * 4 + q] = s * x + c * y;
                }
            }
        }
    }
    let mut best = 0;
    for k in 1..4 {
        if a[k * 4 + k] > a[best * 4 + best] {
            best = k;
        }
    }
    Quat::from_xyzw(v[4 + best], v[8 + best], v[12 + best], v[best]).normalize()
}

pub fn rotation(c: &[Vec3; 3]) -> Quat {
    let (sxx, sxy, sxz) = (c[0].x, c[0].y, c[0].z);
    let (syx, syy, syz) = (c[1].x, c[1].y, c[1].z);
    let (szx, szy, szz) = (c[2].x, c[2].y, c[2].z);
    quat_of([
        sxx + syy + szz, syz - szy, szx - sxz, sxy - syx,
        syz - szy, sxx - syy - szz, sxy + syx, szx + sxz,
        szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy,
        sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz,
    ])
}

impl Ddm {
    pub fn solve(&self, rest: &[Vec3], nrm: &[Vec3], skin: &[Mat4]) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
        let mut pos = Vec::with_capacity(rest.len());
        let mut out_n = Vec::with_capacity(nrm.len());
        for (i, u) in rest.iter().enumerate() {
            let r = self.rep[i];
            let row = &self.rows[r];
            let usable: Vec<&Slot> = row.iter().filter(|s| (s.bone as usize) < skin.len()).collect();
            if usable.is_empty() {
                pos.push(u.to_array());
                if let Some(n) = nrm.get(i) {
                    out_n.push(n.to_array());
                }
                continue;
            }
            let p = self.smoothed[r];
            let (mut q, mut c) = (Vec3::ZERO, [Vec3::ZERO; 3]);
            for s in usable {
                let m = &skin[s.bone as usize];
                let (x, y, z) = (m.x_axis.truncate(), m.y_axis.truncate(), m.z_axis.truncate());
                let t = m.w_axis.truncate() + x * p.x + y * p.y + z * p.z;
                let [a11, a12, a13, a22, a23, a33, b1, b2, b3, w] = s.m;
                c[0] += x * a11 + y * a12 + z * a13 + t * b1;
                c[1] += x * a12 + y * a22 + z * a23 + t * b2;
                c[2] += x * a13 + y * a23 + z * a33 + t * b3;
                q += x * b1 + y * b2 + z * b3 + t * w;
            }
            let rot = Mat3::from_quat(rotation(&c));
            pos.push((rot * (*u - p) + q).to_array());
            if let Some(n) = nrm.get(i) {
                out_n.push((rot * *n).to_array());
            }
        }
        (pos, out_n)
    }
}
