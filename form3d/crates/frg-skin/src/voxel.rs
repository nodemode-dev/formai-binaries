use std::collections::{HashMap, HashSet};

use glam::Vec3;

use crate::skel::{seg_point, Seg};

pub type Sparse = Vec<(u16, f32)>;

#[derive(Clone, Copy)]
pub struct Params {
    pub bias: f32,
    pub keep: usize,
    pub power: f32,
    pub offset: f32,
    pub cull: f32,
    pub rel: f32,
}

struct Grid {
    n: [usize; 3],
    origin: Vec3,
    h: f32,
}

impl Grid {
    fn at(&self, x: usize, y: usize, z: usize) -> usize {
        x + self.n[0] * (y + self.n[1] * z)
    }

    fn cell(&self, p: Vec3) -> [i64; 3] {
        let g = (p - self.origin) / self.h;
        [g.x.floor() as i64, g.y.floor() as i64, g.z.floor() as i64]
    }

    fn centre(&self, c: [usize; 3]) -> Vec3 {
        self.origin + (Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) + 0.5) * self.h
    }

    fn inside(&self, c: [i64; 3]) -> bool {
        (0..3).all(|a| c[a] >= 0 && (c[a] as usize) < self.n[a])
    }
}

pub fn voxel_size(min: Vec3, max: Vec3, h_global: f32, res: usize) -> f32 {
    let ext = (max - min).max(Vec3::splat(1e-6));
    let thin = ext.min_element();
    let longest = ext.max_element();
    let mut h = h_global.min(thin / 10.0).max(longest / res as f32);
    let cap = 4.0e6 * (res as f32 / 256.0).powi(3).max(0.05);
    let cells = |h: f32| (ext.x / h + 5.0) * (ext.y / h + 5.0) * (ext.z / h + 5.0);
    while cells(h) > cap {
        h *= 1.1;
    }
    h
}

fn interior_votes(flags: &[u8], n: [usize; 3]) -> Vec<u8> {
    let mut votes = vec![0u8; flags.len()];
    let strides = [1usize, n[0], n[0] * n[1]];
    for axis in 0..3 {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        for i in 0..n[a] {
            for j in 0..n[b] {
                let base = i * strides[a] + j * strides[b];
                let mut inside = false;
                let mut in_run = false;
                for k in 0..n[axis] {
                    let at = base + k * strides[axis];
                    if flags[at] & 1 == 1 {
                        in_run = true;
                    } else {
                        if in_run {
                            inside = !inside;
                            in_run = false;
                        }
                        if inside {
                            votes[at] += 1;
                        }
                    }
                }
            }
        }
    }
    votes
}

pub fn solve(pos: &[Vec3], tris: &[[u32; 3]], segs: &[Seg], h: f32, closed: bool, parent: &[Option<usize>], p: &Params) -> Vec<Sparse> {
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for q in pos {
        lo = lo.min(*q);
        hi = hi.max(*q);
    }
    let pad = 3.0;
    let origin = lo - Vec3::splat(pad * h);
    let ext = hi + Vec3::splat(pad * h) - origin;
    let n = [(ext.x / h).ceil() as usize + 1, (ext.y / h).ceil() as usize + 1, (ext.z / h).ceil() as usize + 1];
    let grid = Grid { n, origin, h };
    let total = n[0] * n[1] * n[2];
    let mut flags = vec![0u8; total];
    for t in tris {
        let (a, b, c) = (pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]);
        let longest = (b - a).length().max((c - b).length()).max((a - c).length());
        let steps = ((longest / (0.4 * h)).ceil() as usize).clamp(1, 4000);
        for i in 0..=steps {
            for j in 0..=(steps - i) {
                let u = i as f32 / steps as f32;
                let v = j as f32 / steps as f32;
                let q = a + (b - a) * u + (c - a) * v;
                let cell = grid.cell(q);
                if grid.inside(cell) {
                    flags[grid.at(cell[0] as usize, cell[1] as usize, cell[2] as usize)] = 1;
                }
            }
        }
    }
    let strides = [1isize, n[0] as isize, (n[0] * n[1]) as isize];
    let mut stack: Vec<u32> = vec![0];
    flags[0] |= 2;
    while let Some(c) = stack.pop() {
        let c = c as usize;
        let (x, y, z) = (c % n[0], (c / n[0]) % n[1], c / (n[0] * n[1]));
        let co = [x, y, z];
        for a in 0..3 {
            for s in [-1isize, 1] {
                let v = co[a] as isize + s;
                if v < 0 || v as usize >= n[a] {
                    continue;
                }
                let nb = (c as isize + s * strides[a]) as usize;
                if flags[nb] & 3 == 0 {
                    flags[nb] |= 2;
                    stack.push(nb as u32);
                }
            }
        }
    }
    let surface_count = flags.iter().filter(|f| **f & 1 == 1).count();
    let solid_count = flags.iter().filter(|f| **f & 2 == 0).count();
    if !closed || solid_count < surface_count + surface_count / 2 {
        let votes = interior_votes(&flags, n);
        for (f, v) in flags.iter_mut().zip(votes) {
            if *f & 1 == 1 || v >= 2 {
                *f &= !2;
            } else {
                *f |= 2;
            }
        }
    }
    let mut sid = vec![u32::MAX; total];
    let mut cells: Vec<u32> = Vec::new();
    for (i, f) in flags.iter().enumerate() {
        if f & 2 == 0 {
            sid[i] = cells.len() as u32;
            cells.push(i as u32);
        }
    }
    if cells.is_empty() {
        return vec![Vec::new(); pos.len()];
    }
    let coord = |c: u32| -> [usize; 3] {
        let c = c as usize;
        [c % n[0], (c / n[0]) % n[1], c / (n[0] * n[1])]
    };
    let mut seeds: HashMap<(u32, u16), f32> = HashMap::new();
    let seg_box_far = 8.0 * h;
    let surface: Vec<u32> = {
        let mut s = Vec::new();
        for (k, c) in cells.iter().enumerate() {
            if flags[*c as usize] & 1 == 1 {
                s.push(k as u32);
            }
        }
        s
    };
    let mut pending: Vec<Seg> = Vec::new();
    let mut inner: HashSet<u16> = HashSet::new();
    for sg in segs {
        let len = (sg.b - sg.a).length();
        let count = ((len / (0.4 * h)).ceil() as usize).max(1);
        let mut found = false;
        for i in 0..=count {
            let q = sg.a.lerp(sg.b, i as f32 / count as f32);
            let cell = grid.cell(q);
            for dz in -1..=1 {
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let cc = [cell[0] + dx, cell[1] + dy, cell[2] + dz];
                        if !grid.inside(cc) {
                            continue;
                        }
                        let id = sid[grid.at(cc[0] as usize, cc[1] as usize, cc[2] as usize)];
                        if id == u32::MAX {
                            continue;
                        }
                        let centre = grid.centre([cc[0] as usize, cc[1] as usize, cc[2] as usize]);
                        let (d, t) = seg_point(sg.a, sg.b, centre);
                        if d <= 1.0 * h {
                            let e = seeds.entry((id, sg.joint)).or_insert(f32::INFINITY);
                            let d = d + p.bias * t * len;
                            if d < *e {
                                *e = d;
                            }
                            found = true;
                            inner.insert(sg.joint);
                        }
                    }
                }
            }
        }
        if !found {
            pending.push(*sg);
        }
    }
    for sg in pending {
        let len = (sg.b - sg.a).length();
        let linked = inner.is_empty() || inner.iter().any(|j| parent[*j as usize] == Some(sg.joint as usize) || parent[sg.joint as usize] == Some(*j as usize));
        if !linked {
            continue;
        }
        {
            let (smin, smax) = (sg.a.min(sg.b) - Vec3::splat(seg_box_far), sg.a.max(sg.b) + Vec3::splat(seg_box_far));
            if smax.cmplt(lo).any() || smin.cmpgt(hi).any() {
                continue;
            }
            let mut best = (f32::INFINITY, u32::MAX);
            for k in &surface {
                let centre = grid.centre(coord(cells[*k as usize]));
                let (d, t) = seg_point(sg.a, sg.b, centre);
                let d = d + p.bias * t * len;
                if d < best.0 {
                    best = (d, *k);
                }
            }
            if best.1 != u32::MAX && best.0 <= seg_box_far {
                let e = seeds.entry((best.1, sg.joint)).or_insert(f32::INFINITY);
                if best.0 < *e {
                    *e = best.0;
                }
            }
        }
    }
    let nv = cells.len();
    let k = p.keep.max(2);
    let mut lab_j = vec![0u16; nv * k];
    let mut lab_d = vec![0f32; nv * k];
    let mut cnt = vec![0u8; nv];
    let quantum = 0.2 * h;
    let mut buckets: Vec<Vec<(u32, u16, f32)>> = Vec::new();
    let put = |buckets: &mut Vec<Vec<(u32, u16, f32)>>, v: u32, j: u16, d: f32| {
        let b = (d / quantum) as usize;
        if b >= buckets.len() {
            buckets.resize_with(b + 1, Vec::new);
        }
        buckets[b].push((v, j, d));
    };
    for ((v, j), d) in &seeds {
        put(&mut buckets, *v, *j, *d);
    }
    let mut offs: Vec<(isize, f32)> = Vec::with_capacity(26);
    for dz in -1isize..=1 {
        for dy in -1isize..=1 {
            for dx in -1isize..=1 {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let len = ((dx * dx + dy * dy + dz * dz) as f32).sqrt() * h;
                offs.push((dx * strides[0] + dy * strides[1] + dz * strides[2], len));
            }
        }
    }
    let slack = 4.0 * h;
    let mut at = 0;
    while at < buckets.len() {
        let items = std::mem::take(&mut buckets[at]);
        at += 1;
        for (v, j, d) in items {
            let vi = v as usize;
            let c = cnt[vi] as usize;
            if c >= k {
                continue;
            }
            if lab_j[vi * k..vi * k + c].contains(&j) {
                continue;
            }
            if c > 0 && d > lab_d[vi * k] * p.cull + slack {
                continue;
            }
            lab_j[vi * k + c] = j;
            lab_d[vi * k + c] = d;
            cnt[vi] += 1;
            let base = cells[vi] as isize;
            for (off, len) in &offs {
                let nb = sid[(base + off) as usize];
                if nb == u32::MAX {
                    continue;
                }
                let ni = nb as usize;
                let nc = cnt[ni] as usize;
                if nc >= k {
                    continue;
                }
                let nd = d + len;
                if nc > 0 && (nd > lab_d[ni * k] * p.cull + slack || lab_j[ni * k..ni * k + nc].contains(&j)) {
                    continue;
                }
                put(&mut buckets, nb, j, nd);
            }
        }
    }
    let voxel_w = |id: usize| -> Sparse {
        let c = cnt[id] as usize;
        if c == 0 {
            return Vec::new();
        }
        let dmin = lab_d[id * k];
        let e = p.offset * h + p.rel * dmin;
        let mut out: Sparse = (0..c).map(|i| (lab_j[id * k + i], ((dmin + e) / (lab_d[id * k + i] + e)).powf(p.power))).collect();
        let s: f32 = out.iter().map(|x| x.1).sum();
        out.iter_mut().for_each(|x| x.1 /= s);
        out
    };
    pos.iter()
        .map(|q| {
            let g = (*q - origin) / h - Vec3::splat(0.5);
            let (fx, fy, fz) = (g.x.floor(), g.y.floor(), g.z.floor());
            let f = Vec3::new(g.x - fx, g.y - fy, g.z - fz);
            let mut acc: Sparse = Vec::new();
            let mut total = 0.0f32;
            for corner in 0..8 {
                let (ox, oy, oz) = (corner & 1, (corner >> 1) & 1, (corner >> 2) & 1);
                let cc = [fx as i64 + ox, fy as i64 + oy, fz as i64 + oz];
                if !grid.inside(cc) {
                    continue;
                }
                let id = sid[grid.at(cc[0] as usize, cc[1] as usize, cc[2] as usize)];
                if id == u32::MAX {
                    continue;
                }
                let tw = (if ox == 1 { f.x } else { 1.0 - f.x }) * (if oy == 1 { f.y } else { 1.0 - f.y }) * (if oz == 1 { f.z } else { 1.0 - f.z });
                let w = voxel_w(id as usize);
                if w.is_empty() {
                    continue;
                }
                total += tw;
                for (j, x) in w {
                    match acc.iter_mut().find(|e| e.0 == j) {
                        Some(e) => e.1 += tw * x,
                        None => acc.push((j, tw * x)),
                    }
                }
            }
            if total > 1e-6 {
                acc.iter_mut().for_each(|e| e.1 /= total);
                return acc;
            }
            let cell = grid.cell(*q);
            let mut best = (f32::INFINITY, 0usize);
            for dz in -2..=2 {
                for dy in -2..=2 {
                    for dx in -2..=2 {
                        let cc = [cell[0] + dx, cell[1] + dy, cell[2] + dz];
                        if !grid.inside(cc) {
                            continue;
                        }
                        let id = sid[grid.at(cc[0] as usize, cc[1] as usize, cc[2] as usize)];
                        if id == u32::MAX || cnt[id as usize] == 0 {
                            continue;
                        }
                        let d = (grid.centre([cc[0] as usize, cc[1] as usize, cc[2] as usize]) - *q).length();
                        if d < best.0 {
                            best = (d, id as usize);
                        }
                    }
                }
            }
            if best.0.is_finite() {
                voxel_w(best.1)
            } else {
                Vec::new()
            }
        })
        .collect()
}
