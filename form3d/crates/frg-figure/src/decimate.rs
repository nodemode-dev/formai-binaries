use std::cmp::Ordering;
use std::collections::BinaryHeap;

use glam::{DVec3, Vec3};

use crate::topo::{self, QuickMap};
use crate::FigMesh;

#[derive(Clone, Copy, Default)]
struct Quadric {
    a: [f64; 6],
    b: [f64; 3],
    c: f64,
    w: f64,
}

impl Quadric {
    fn plane(n: DVec3, d: f64, w: f64) -> Quadric {
        Quadric { a: [n.x * n.x * w, n.x * n.y * w, n.x * n.z * w, n.y * n.y * w, n.y * n.z * w, n.z * n.z * w], b: [n.x * d * w, n.y * d * w, n.z * d * w], c: d * d * w, w }
    }

    fn add(&mut self, o: &Quadric) {
        for k in 0..6 {
            self.a[k] += o.a[k];
        }
        for k in 0..3 {
            self.b[k] += o.b[k];
        }
        self.c += o.c;
        self.w += o.w;
    }

    fn at(&self, p: DVec3) -> f64 {
        let a = &self.a;
        let q = a[0] * p.x * p.x + a[3] * p.y * p.y + a[5] * p.z * p.z + 2.0 * (a[1] * p.x * p.y + a[2] * p.x * p.z + a[4] * p.y * p.z);
        (q + 2.0 * (self.b[0] * p.x + self.b[1] * p.y + self.b[2] * p.z) + self.c).max(0.0)
    }
}

struct Entry {
    cost: f64,
    from: u32,
    to: u32,
    stamp: u32,
}

impl PartialEq for Entry {
    fn eq(&self, o: &Entry) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Entry {}
impl PartialOrd for Entry {
    fn partial_cmp(&self, o: &Entry) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Entry {
    fn cmp(&self, o: &Entry) -> Ordering {
        o.cost.total_cmp(&self.cost).then(o.from.cmp(&self.from)).then(o.to.cmp(&self.to))
    }
}

struct Work {
    at: Vec<DVec3>,
    group: Vec<u32>,
    wedges: Vec<u16>,
    tris: Vec<[u32; 3]>,
    alive: Vec<bool>,
    around: Vec<Vec<u32>>,
    quad: Vec<Quadric>,
    rim: Vec<bool>,
    locked: Vec<bool>,
    hold: Vec<[(u16, f32); 4]>,
    move_: Vec<f32>,
    stamp: Vec<u32>,
}

impl Work {
    fn g(&self, t: u32) -> [u32; 3] {
        self.tris[t as usize].map(|v| self.group[v as usize])
    }

    fn ring(&self, u: u32, out: &mut Vec<u32>) {
        out.clear();
        for t in &self.around[u as usize] {
            for g in self.g(*t) {
                if g != u && !out.contains(&g) {
                    out.push(g);
                }
            }
        }
    }

    fn penalty(&self, u: u32, v: u32) -> f64 {
        let (a, b) = (&self.hold[u as usize], &self.hold[v as usize]);
        let find = |l: &[(u16, f32); 4], j: u16| l.iter().filter(|x| x.0 == j).map(|x| x.1).sum::<f32>();
        let mut d = 0.0;
        for x in a.iter().filter(|x| x.1 > 0.0) {
            d += (x.1 - find(b, x.0)).abs();
        }
        for x in b.iter().filter(|x| x.1 > 0.0) {
            d += if find(a, x.0) == 0.0 { x.1 } else { 0.0 };
        }
        let l = (self.at[u as usize] - self.at[v as usize]).length();
        let bend = 0.25 * d as f64 * l;
        let face = 0.35 * (self.move_[u as usize] - self.move_[v as usize]).abs() as f64;
        let long = 0.02 * l;
        self.quad[u as usize].w * (bend * bend + face * face + long * long)
    }

    fn allowed(&self, u: u32, v: u32, scratch: &mut Vec<u32>, pairs: &mut Vec<(u32, u32)>) -> bool {
        if self.locked[u as usize] {
            return false;
        }
        pairs.clear();
        let mut shared = 0;
        let to = self.at[v as usize];
        for t in &self.around[u as usize] {
            let w = self.tris[*t as usize];
            let g = self.g(*t);
            let ku = if g[0] == u { 0 } else if g[1] == u { 1 } else { 2 };
            if let Some(kv) = (0..3).find(|k| g[*k] == v) {
                shared += 1;
                if !pairs.contains(&(w[ku], w[kv])) {
                    pairs.push((w[ku], w[kv]));
                }
                continue;
            }
            let p = g.map(|x| self.at[x as usize]);
            let mut q = p;
            q[ku] = to;
            let (n0, n1) = ((p[1] - p[0]).cross(p[2] - p[0]), (q[1] - q[0]).cross(q[2] - q[0]));
            let (l0, l1) = (n0.length(), n1.length());
            if l1 <= 1e-14 || (l0 > 1e-14 && n0.dot(n1) < 0.25 * l0 * l1) {
                return false;
            }
            let long = (q[1] - q[0]).length_squared().max((q[2] - q[1]).length_squared()).max((q[0] - q[2]).length_squared());
            if l1 < 0.02 * long && l1 / long < 0.5 * l0 / (p[1] - p[0]).length_squared().max((p[2] - p[1]).length_squared()).max((p[0] - p[2]).length_squared()).max(1e-30) {
                return false;
            }
        }
        if shared == 0 || shared > 2 || (self.rim[u as usize] && shared != 1) {
            return false;
        }
        for (i, a) in pairs.iter().enumerate() {
            if pairs.iter().skip(i + 1).any(|b| a.0 == b.0 && a.1 != b.1) {
                return false;
            }
        }
        if pairs.len() != self.wedges[u as usize] as usize {
            return false;
        }
        scratch.clear();
        for t in &self.around[v as usize] {
            for g in self.g(*t) {
                if g != v && g != u && !scratch.contains(&g) {
                    scratch.push(g);
                }
            }
        }
        let mut seen: [u32; 8] = [u32::MAX; 8];
        let mut common = 0;
        for t in &self.around[u as usize] {
            for g in self.g(*t) {
                if g != u && g != v && scratch.contains(&g) && !seen[..common].contains(&g) {
                    if common >= 8 {
                        return false;
                    }
                    seen[common] = g;
                    common += 1;
                }
            }
        }
        common == shared
    }
}

fn corners(m: &FigMesh) -> Vec<u32> {
    let mut seen: QuickMap<([u32; 3], [u32; 2], [u32; 2]), u32> = QuickMap::default();
    let two = |x: Option<&[f32; 2]>| x.map_or([0; 2], |u| u.map(|v| (v + 0.0).to_bits()));
    (0..m.positions.len()).map(|v| *seen.entry((topo::key(&m.positions[v]), two(m.uvs.get(v)), two(m.uvs1.get(v)))).or_insert(v as u32)).collect()
}

/// Brings a mesh down to about `target` triangles by joining points onto their neighbours: flat map seams, open rims,
/// joint weights and shapes stay as they are on every point that is kept. Returns how many triangles are left.
pub fn reduce(m: &mut FigMesh, target: usize) -> usize {
    let start = m.triangles.len();
    if start <= target {
        return start;
    }
    let same = corners(m);
    let reshade = same.iter().enumerate().any(|(v, s)| *s as usize != v && m.normals.get(v) != m.normals.get(*s as usize));
    let weld = topo::weld(&m.positions);
    let n = weld.count;
    let mut at = vec![DVec3::ZERO; n];
    let mut hold = vec![[(0u16, 0.0f32); 4]; n];
    let mut move_ = vec![0.0f32; n];
    for (v, g) in weld.of.iter().enumerate() {
        at[*g as usize] = Vec3::from(m.positions[v]).as_dvec3();
        if m.skinned() {
            hold[*g as usize] = std::array::from_fn(|k| (m.joints[v][k], m.weights[v][k]));
        }
    }
    let mut total = vec![0.0f32; m.positions.len()];
    for s in &m.morphs {
        for (v, d) in s.vertices.iter().zip(&s.deltas) {
            total[*v as usize] += Vec3::from(*d).length();
        }
    }
    for (v, g) in weld.of.iter().enumerate() {
        move_[*g as usize] = move_[*g as usize].max(total[v]);
    }
    let tris: Vec<[u32; 3]> = m.triangles.iter().map(|t| t.map(|v| same[v as usize])).filter(|t| { let g = t.map(|v| weld.of[v as usize]); g[0] != g[1] && g[1] != g[2] && g[0] != g[2] }).collect();
    let mut w = Work {
        alive: vec![true; tris.len()],
        around: vec![Vec::new(); n],
        quad: vec![Quadric::default(); n],
        rim: vec![false; n],
        locked: vec![false; n],
        stamp: vec![0; n],
        wedges: vec![0; n],
        group: weld.of,
        at,
        tris,
        hold,
        move_,
    };
    let mut used = vec![false; m.positions.len()];
    let mut edges: Vec<(u64, u32, u8)> = Vec::with_capacity(w.tris.len() * 3);
    for i in 0..w.tris.len() {
        for v in w.tris[i] {
            if !std::mem::replace(&mut used[v as usize], true) {
                w.wedges[w.group[v as usize] as usize] += 1;
            }
        }
        let g = w.g(i as u32);
        let p = g.map(|x| w.at[x as usize]);
        let cross = (p[1] - p[0]).cross(p[2] - p[0]);
        let area = cross.length() * 0.5;
        if let Some(nn) = cross.try_normalize() {
            let q = Quadric::plane(nn, -nn.dot(p[0]), area);
            g.iter().for_each(|x| w.quad[*x as usize].add(&q));
        }
        for k in 0..3 {
            w.around[g[k] as usize].push(i as u32);
            let (a, b) = (g[k], g[(k + 1) % 3]);
            edges.push(((a.min(b) as u64) << 32 | a.max(b) as u64, i as u32, k as u8));
        }
    }
    edges.sort_unstable();
    let mut i = 0;
    while i < edges.len() {
        let mut j = i + 1;
        while j < edges.len() && edges[j].0 == edges[i].0 {
            j += 1;
        }
        let (a, b) = ((edges[i].0 >> 32) as u32, edges[i].0 as u32);
        let side = |e: &(u64, u32, u8)| {
            let t = w.tris[e.1 as usize];
            let (x, y) = (t[e.2 as usize], t[(e.2 as usize + 1) % 3]);
            (x.min(y), x.max(y))
        };
        let seam = j - i == 2 && side(&edges[i]) != side(&edges[i + 1]);
        if j - i > 2 {
            w.locked[a as usize] = true;
            w.locked[b as usize] = true;
        }
        if j - i == 1 || seam {
            let g = w.g(edges[i].1);
            let p = g.map(|x| w.at[x as usize]);
            let face = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
            let along = w.at[b as usize] - w.at[a as usize];
            if let Some(nn) = along.cross(face).try_normalize() {
                let q = Quadric::plane(nn, -nn.dot(w.at[a as usize]), along.length_squared() * if seam { 1.0 } else { 4.0 });
                w.quad[a as usize].add(&q);
                w.quad[b as usize].add(&q);
            }
            if j - i == 1 {
                w.rim[a as usize] = true;
                w.rim[b as usize] = true;
            }
        }
        i = j;
    }
    drop(edges);

    let (mut ring, mut scratch, mut pairs) = (Vec::new(), Vec::new(), Vec::new());
    let mut options: Vec<(f64, u32)> = Vec::new();
    let mut heap = BinaryHeap::with_capacity(n);
    let mut best = |w: &Work, u: u32, ring: &mut Vec<u32>, scratch: &mut Vec<u32>, pairs: &mut Vec<(u32, u32)>| -> Option<Entry> {
        if w.locked[u as usize] || w.around[u as usize].is_empty() {
            return None;
        }
        w.ring(u, ring);
        options.clear();
        options.extend(ring.iter().map(|v| {
            let p = w.at[*v as usize];
            (w.quad[u as usize].at(p) + w.quad[*v as usize].at(p) + w.penalty(u, *v), *v)
        }));
        options.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        options.iter().find(|o| w.allowed(u, o.1, scratch, pairs)).map(|o| Entry { cost: o.0, from: u, to: o.1, stamp: w.stamp[u as usize] })
    };
    for u in 0..n as u32 {
        if let Some(e) = best(&w, u, &mut ring, &mut scratch, &mut pairs) {
            heap.push(e);
        }
    }
    let mut left = w.tris.len();
    while left > target {
        let Some(e) = heap.pop() else { break };
        let (u, v) = (e.from, e.to);
        if e.stamp != w.stamp[u as usize] || w.around[u as usize].is_empty() {
            continue;
        }
        if !w.allowed(u, v, &mut scratch, &mut pairs) {
            w.stamp[u as usize] += 1;
            if let Some(e) = best(&w, u, &mut ring, &mut scratch, &mut pairs) {
                heap.push(e);
            }
            continue;
        }
        let list = std::mem::take(&mut w.around[u as usize]);
        for t in list {
            let g = w.g(t);
            if g.contains(&v) {
                w.alive[t as usize] = false;
                left -= 1;
                for x in g {
                    if x != u {
                        w.around[x as usize].retain(|y| *y != t);
                    }
                }
            } else {
                for k in 0..3 {
                    if g[k] == u {
                        let from = w.tris[t as usize][k];
                        if let Some(p) = pairs.iter().find(|p| p.0 == from) {
                            w.tris[t as usize][k] = p.1;
                        }
                    }
                }
                w.around[v as usize].push(t);
            }
        }
        let q = w.quad[u as usize];
        w.quad[v as usize].add(&q);
        w.ring(v, &mut ring);
        let mut touched = ring.clone();
        touched.push(v);
        for x in touched {
            w.stamp[x as usize] += 1;
            if let Some(e) = best(&w, x, &mut ring, &mut scratch, &mut pairs) {
                heap.push(e);
            }
        }
    }
    m.triangles = w.tris.iter().zip(&w.alive).filter(|t| *t.1).map(|t| *t.0).collect();
    m.drop_loose();
    if reshade {
        m.compute_normals();
    }
    m.triangles.len()
}
