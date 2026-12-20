use glam::Vec3;
use std::collections::HashMap;

pub struct Hit {
    pub tri: u32,
    pub point: Vec3,
    pub bary: [f32; 3],
    pub d2: f32,
}

pub struct TriGrid {
    lo: Vec3,
    cell: f32,
    dims: [i32; 3],
    start: Vec<u32>,
    items: Vec<u32>,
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

impl TriGrid {
    pub fn new(verts: &[Vec3], tris: &[[u32; 3]]) -> TriGrid {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for v in verts {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
        if verts.is_empty() {
            lo = Vec3::ZERO;
            hi = Vec3::ZERO;
        }
        let mut side = 0.0f64;
        for t in tris {
            let (a, b, c) = (verts[t[0] as usize], verts[t[1] as usize], verts[t[2] as usize]);
            let e = (b - a).length().max((c - b).length()).max((a - c).length());
            side += e as f64;
        }
        let mean = if tris.is_empty() { 1.0 } else { (side / tris.len() as f64) as f32 };
        let extent = (hi - lo).max(Vec3::splat(1e-6));
        let mut cell = (mean * 1.5).max(extent.max_element() / 128.0).max(1e-6);
        loop {
            let d = (extent / cell).ceil().max(Vec3::ONE);
            if (d.x as f64) * (d.y as f64) * (d.z as f64) <= 2.0e6 {
                break;
            }
            cell *= 1.3;
        }
        let d = (extent / cell).ceil().max(Vec3::ONE);
        let dims = [d.x as i32, d.y as i32, d.z as i32];
        let total = (dims[0] as usize) * (dims[1] as usize) * (dims[2] as usize);
        let mut grid = TriGrid { lo, cell, dims, start: vec![0; total + 1], items: Vec::new() };
        let mut ranges = Vec::with_capacity(tris.len());
        for t in tris {
            let (a, b, c) = (verts[t[0] as usize], verts[t[1] as usize], verts[t[2] as usize]);
            let (l, h) = (a.min(b).min(c), a.max(b).max(c));
            ranges.push((grid.cell_of(l), grid.cell_of(h)));
        }
        for (l, h) in &ranges {
            for z in l[2]..=h[2] {
                for y in l[1]..=h[1] {
                    for x in l[0]..=h[0] {
                        let at = grid.index([x, y, z]);
                        grid.start[at + 1] += 1;
                    }
                }
            }
        }
        for i in 0..total {
            grid.start[i + 1] += grid.start[i];
        }
        let mut fill = grid.start.clone();
        grid.items = vec![0; grid.start[total] as usize];
        for (ti, (l, h)) in ranges.iter().enumerate() {
            for z in l[2]..=h[2] {
                for y in l[1]..=h[1] {
                    for x in l[0]..=h[0] {
                        let i = grid.index([x, y, z]);
                        grid.items[fill[i] as usize] = ti as u32;
                        fill[i] += 1;
                    }
                }
            }
        }
        grid
    }

    fn cell_of(&self, p: Vec3) -> [i32; 3] {
        let q = (p - self.lo) / self.cell;
        [
            (q.x.floor() as i32).clamp(0, self.dims[0] - 1),
            (q.y.floor() as i32).clamp(0, self.dims[1] - 1),
            (q.z.floor() as i32).clamp(0, self.dims[2] - 1),
        ]
    }

    fn index(&self, c: [i32; 3]) -> usize {
        (c[0] as usize) + (self.dims[0] as usize) * ((c[1] as usize) + (self.dims[1] as usize) * (c[2] as usize))
    }

    pub fn closest(&self, verts: &[Vec3], tris: &[[u32; 3]], p: Vec3, max_d: f32, accept: &dyn Fn(u32, Vec3) -> bool) -> Option<Hit> {
        let hi = self.lo + Vec3::new(self.dims[0] as f32, self.dims[1] as f32, self.dims[2] as f32) * self.cell;
        let q = p.clamp(self.lo, hi);
        let c = self.cell_of(q);
        let limit = self.dims[0].max(self.dims[1]).max(self.dims[2]);
        let mut best: Option<Hit> = None;
        let cap = if max_d.is_finite() { max_d * max_d } else { f32::INFINITY };
        for r in 0..=limit {
            for z in (c[2] - r).max(0)..=(c[2] + r).min(self.dims[2] - 1) {
                for y in (c[1] - r).max(0)..=(c[1] + r).min(self.dims[1] - 1) {
                    let edge_zy = (z - c[2]).abs() == r || (y - c[1]).abs() == r;
                    let step = if edge_zy || r == 0 { 1 } else { 2 * r };
                    let mut x = c[0] - r;
                    while x <= c[0] + r {
                        if x >= 0 && x < self.dims[0] {
                            let i = self.index([x, y, z]);
                            for k in self.start[i]..self.start[i + 1] {
                                let ti = self.items[k as usize];
                                let t = tris[ti as usize];
                                let (pt, bary) = closest_on_triangle(p, verts[t[0] as usize], verts[t[1] as usize], verts[t[2] as usize]);
                                let d2 = (pt - p).length_squared();
                                if d2 > cap || best.as_ref().is_some_and(|b| b.d2 <= d2) || !accept(ti, pt) {
                                    continue;
                                }
                                best = Some(Hit { tri: ti, point: pt, bary, d2 });
                            }
                        }
                        x += step;
                    }
                }
            }
            let reach = r as f32 * self.cell;
            if best.as_ref().is_some_and(|b| b.d2 <= reach * reach) || reach > max_d {
                break;
            }
        }
        best
    }
}

pub fn tri_normals(verts: &[Vec3], tris: &[[u32; 3]]) -> Vec<Vec3> {
    tris.iter()
        .map(|t| {
            let (a, b, c) = (verts[t[0] as usize], verts[t[1] as usize], verts[t[2] as usize]);
            (b - a).cross(c - a).try_normalize().unwrap_or(Vec3::Y)
        })
        .collect()
}

pub fn vertex_normals(verts: &[Vec3], tris: &[[u32; 3]]) -> Vec<Vec3> {
    let mut acc = vec![Vec3::ZERO; verts.len()];
    for t in tris {
        let (a, b, c) = (verts[t[0] as usize], verts[t[1] as usize], verts[t[2] as usize]);
        let n = (b - a).cross(c - a);
        for k in t {
            acc[*k as usize] += n;
        }
    }
    acc.into_iter().map(|n| n.try_normalize().unwrap_or(Vec3::Y)).collect()
}

pub fn edges(tris: &[[u32; 3]]) -> Vec<[u32; 2]> {
    let mut seen: HashMap<(u32, u32), ()> = HashMap::new();
    let mut out = Vec::new();
    for t in tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let key = (a.min(b), a.max(b));
            if seen.insert(key, ()).is_none() {
                out.push([key.0, key.1]);
            }
        }
    }
    out
}

pub fn adjacency(count: usize, tris: &[[u32; 3]]) -> Vec<Vec<u32>> {
    let mut adj = vec![Vec::new(); count];
    for e in edges(tris) {
        adj[e[0] as usize].push(e[1]);
        adj[e[1] as usize].push(e[0]);
    }
    adj
}

pub fn boundary_flags(tris: &[[u32; 3]]) -> Vec<[bool; 3]> {
    let mut count: HashMap<(u32, u32), u32> = HashMap::new();
    for t in tris {
        for k in 0..3 {
            let (a, b) = (t[(k + 1) % 3], t[(k + 2) % 3]);
            *count.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    tris.iter()
        .map(|t| {
            let mut f = [false; 3];
            for (k, slot) in f.iter_mut().enumerate() {
                let (a, b) = (t[(k + 1) % 3], t[(k + 2) % 3]);
                *slot = count.get(&(a.min(b), a.max(b))).copied().unwrap_or(0) < 2;
            }
            f
        })
        .collect()
}

pub fn on_boundary(flags: &[bool; 3], bary: &[f32; 3]) -> bool {
    (0..3).any(|k| flags[k] && bary[k] < 1e-3)
}
