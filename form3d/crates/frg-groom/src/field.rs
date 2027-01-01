use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::scalp::{closest_on_triangle, vertex_normals};

/// A signed distance field on a regular grid (metres, negative inside), sampled trilinearly. Built from a mesh by
/// exact distances near the surface, then two raster sweeps that pass each cell's closest triangle to its
/// neighbours (a closest point transform); the sign counts the surfaces a grid row crosses before the cell, each
/// by its facing (a winding number along the row), and falls back to the side of the closest point's interpolated
/// normal on a row whose crossings do not close.
#[derive(Debug, Clone)]
pub struct Field {
    pub origin: Vec3,
    pub cell: f32,
    pub dims: [usize; 3],
    pub values: Vec<f32>,
}

/// A body proxy: the points within `radius` of the segment from `a` to `b`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Capsule {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub radius: f32,
}

impl Capsule {
    /// Signed distance from the surface and the outward direction at `p`.
    pub fn distance(&self, p: Vec3) -> (f32, Vec3) {
        let (a, b) = (Vec3::from(self.a), Vec3::from(self.b));
        let ab = b - a;
        let t = if ab.length_squared() > 0.0 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
        let d = p - (a + ab * t);
        let len = d.length();
        (len - self.radius, if len > 1e-9 { d / len } else { Vec3::Y })
    }

    pub fn transformed(&self, f: impl Fn(Vec3) -> Vec3) -> Capsule {
        Capsule { a: f(Vec3::from(self.a)).to_array(), b: f(Vec3::from(self.b)).to_array(), radius: self.radius }
    }
}

impl Field {
    /// The field of a mesh over its bounds grown by `margin`, with cells of `cell` metres.
    pub fn from_mesh(positions: &[Vec3], triangles: &[[u32; 3]], cell: f32, margin: f32) -> Result<Field, String> {
        if triangles.is_empty() {
            return Err("a field needs triangles".into());
        }
        let lo = triangles.iter().flatten().map(|v| positions[*v as usize]).fold(Vec3::splat(f32::INFINITY), Vec3::min) - Vec3::splat(margin);
        let hi = triangles.iter().flatten().map(|v| positions[*v as usize]).fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max) + Vec3::splat(margin);
        Field::in_box(positions, triangles, cell, lo, hi)
    }

    /// The field of a closed mesh over the box from `lo` to `hi` only (a region of a larger body); pass the
    /// triangles near the box, as far out as any distance inside it needs to be right.
    pub fn in_box(positions: &[Vec3], triangles: &[[u32; 3]], cell: f32, lo: Vec3, hi: Vec3) -> Result<Field, String> {
        Field::in_box_closed(positions, triangles, triangles, cell, lo, hi)
    }

    /// As `in_box`, with `closed` the whole closed mesh `triangles` was taken from: inside and outside are then
    /// counted along each grid row through every surface of it, so a deep or overlapped place (an arm sunk into
    /// the torso, the middle of the chest) is not called outside by the facing of a nearer surface.
    pub fn in_box_closed(positions: &[Vec3], triangles: &[[u32; 3]], closed: &[[u32; 3]], cell: f32, lo: Vec3, hi: Vec3) -> Result<Field, String> {
        if triangles.is_empty() || cell <= 0.0 {
            return Err("a field needs triangles and a positive cell size".into());
        }
        let normals = vertex_normals(positions, triangles);
        let dims = [0, 1, 2].map(|k| (((hi[k] - lo[k]) / cell).ceil() as usize + 1).max(2));
        let count = dims[0] * dims[1] * dims[2];
        if count > 8_000_000 {
            return Err(format!("a field of {count} cells is too large; use a larger cell"));
        }
        let at = |i: usize, j: usize, k: usize| lo + Vec3::new(i as f32, j as f32, k as f32) * cell;
        let index = |i: usize, j: usize, k: usize| (k * dims[1] + j) * dims[0] + i;
        let mut closest: Vec<u32> = vec![u32::MAX; count];
        let mut dist: Vec<f32> = vec![f32::INFINITY; count];
        let measure = |p: Vec3, t: usize| -> f32 {
            let tri = triangles[t];
            let (a, b, c) = (positions[tri[0] as usize], positions[tri[1] as usize], positions[tri[2] as usize]);
            let w = closest_on_triangle(p, a, b, c);
            (a * w[0] + b * w[1] + c * w[2]).distance(p)
        };
        let balls: Vec<(Vec3, f32)> = triangles
            .iter()
            .map(|t| {
                let pts = t.map(|v| positions[v as usize]);
                let m = (pts[0] + pts[1] + pts[2]) / 3.0;
                (m, pts.iter().map(|q| q.distance(m)).fold(0.0, f32::max) + cell * 1e-3)
            })
            .collect();
        let too_far = |p: Vec3, t: usize, best: f32| -> bool { p.distance_squared(balls[t].0) > (best + balls[t].1).powi(2) };
        for (t, tri) in triangles.iter().enumerate() {
            let pts = tri.map(|v| positions[v as usize]);
            let tlo = pts[0].min(pts[1]).min(pts[2]);
            let thi = pts[0].max(pts[1]).max(pts[2]);
            let range = |k: usize| {
                let a = (((tlo[k] - lo[k]) / cell).floor() as isize - 1).max(0) as usize;
                let b = (((thi[k] - lo[k]) / cell).ceil() as usize + 1).min(dims[k] - 1);
                a..=b
            };
            for k in range(2) {
                for j in range(1) {
                    for i in range(0) {
                        let x = index(i, j, k);
                        if too_far(at(i, j, k), t, dist[x]) {
                            continue;
                        }
                        let d = measure(at(i, j, k), t);
                        if d < dist[x] {
                            dist[x] = d;
                            closest[x] = t as u32;
                        }
                    }
                }
            }
        }
        for pass in 0..2 {
            let order: Vec<usize> = if pass == 0 { (0..count).collect() } else { (0..count).rev().collect() };
            for x in order {
                let i = x % dims[0];
                let j = (x / dims[0]) % dims[1];
                let k = x / (dims[0] * dims[1]);
                let p = at(i, j, k);
                let mut tried = [u32::MAX; 8];
                let mut slot = 0;
                for dk in -1i32..=1 {
                    for dj in -1i32..=1 {
                        for di in -1i32..=1 {
                            if pass == 1 && (dk, dj, di) <= (0, 0, 0) {
                                continue;
                            }
                            let (ni, nj, nk) = (i as i32 + di, j as i32 + dj, k as i32 + dk);
                            if ni < 0 || nj < 0 || nk < 0 || ni >= dims[0] as i32 || nj >= dims[1] as i32 || nk >= dims[2] as i32 {
                                continue;
                            }
                            let t = closest[index(ni as usize, nj as usize, nk as usize)];
                            if t == u32::MAX || t == closest[x] || tried.contains(&t) {
                                continue;
                            }
                            tried[slot % 8] = t;
                            slot += 1;
                            if too_far(p, t as usize, dist[x]) {
                                continue;
                            }
                            let d = measure(p, t as usize);
                            if d < dist[x] {
                                dist[x] = d;
                                closest[x] = t;
                            }
                        }
                    }
                }
            }
        }
        let winding = row_winding(positions, closed, cell, lo, dims);
        let mut values = vec![0.0f32; count];
        for x in 0..count {
            if let Some(inside) = winding[x] {
                values[x] = if inside { -dist[x] } else { dist[x] };
                if dist[x].is_finite() {
                    continue;
                }
            }
            let i = x % dims[0];
            let j = (x / dims[0]) % dims[1];
            let k = x / (dims[0] * dims[1]);
            let p = at(i, j, k);
            let Some(tri) = triangles.get(closest[x] as usize).copied() else {
                values[x] = (hi - lo).length();
                continue;
            };
            let (a, b, c) = (positions[tri[0] as usize], positions[tri[1] as usize], positions[tri[2] as usize]);
            let w = closest_on_triangle(p, a, b, c);
            let q = a * w[0] + b * w[1] + c * w[2];
            let n = normals[tri[0] as usize] * w[0] + normals[tri[1] as usize] * w[1] + normals[tri[2] as usize] * w[2];
            values[x] = if (p - q).dot(n) < 0.0 { -dist[x] } else { dist[x] };
        }
        Ok(Field { origin: lo, cell, dims, values })
    }

    /// Whether `p` lies inside the grid, where the field is measured rather than extrapolated.
    pub fn contains(&self, p: Vec3) -> bool {
        let g = (p - self.origin) / self.cell;
        g.x >= 0.0 && g.y >= 0.0 && g.z >= 0.0 && g.x <= (self.dims[0] - 1) as f32 && g.y <= (self.dims[1] - 1) as f32 && g.z <= (self.dims[2] - 1) as f32
    }

    fn value(&self, i: usize, j: usize, k: usize) -> f32 {
        self.values[(k * self.dims[1] + j) * self.dims[0] + i]
    }

    /// The signed distance at `p`; outside the grid, the distance to the grid plus the nearest border value.
    pub fn distance(&self, p: Vec3) -> f32 {
        let g = (p - self.origin) / self.cell;
        let max = Vec3::new((self.dims[0] - 1) as f32, (self.dims[1] - 1) as f32, (self.dims[2] - 1) as f32);
        let c = g.clamp(Vec3::ZERO, max);
        let outside = (g - c).length() * self.cell;
        let (i, j, k) = ((c.x.floor() as usize).min(self.dims[0] - 2), (c.y.floor() as usize).min(self.dims[1] - 2), (c.z.floor() as usize).min(self.dims[2] - 2));
        let f = c - Vec3::new(i as f32, j as f32, k as f32);
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let x00 = lerp(self.value(i, j, k), self.value(i + 1, j, k), f.x);
        let x10 = lerp(self.value(i, j + 1, k), self.value(i + 1, j + 1, k), f.x);
        let x01 = lerp(self.value(i, j, k + 1), self.value(i + 1, j, k + 1), f.x);
        let x11 = lerp(self.value(i, j + 1, k + 1), self.value(i + 1, j + 1, k + 1), f.x);
        let v = lerp(lerp(x00, x10, f.y), lerp(x01, x11, f.y), f.z);
        v + outside
    }

    /// The outward direction at `p` (the normalised gradient by central differences).
    pub fn gradient(&self, p: Vec3) -> Vec3 {
        let h = 0.5 * self.cell;
        let g = Vec3::new(
            self.distance(p + Vec3::X * h) - self.distance(p - Vec3::X * h),
            self.distance(p + Vec3::Y * h) - self.distance(p - Vec3::Y * h),
            self.distance(p + Vec3::Z * h) - self.distance(p - Vec3::Z * h),
        );
        g.try_normalize().unwrap_or(Vec3::Y)
    }
}

fn row_winding(positions: &[Vec3], triangles: &[[u32; 3]], cell: f32, lo: Vec3, dims: [usize; 3]) -> Vec<Option<bool>> {
    let rows = dims[1] * dims[2];
    let mut hits: Vec<Vec<(f32, i32)>> = vec![Vec::new(); rows];
    for tri in triangles {
        let [a, b, c] = tri.map(|v| positions[v as usize]);
        let n = (b - a).cross(c - a);
        if n.x.abs() < 1e-14 {
            continue;
        }
        let s = if n.x < 0.0 { 1 } else { -1 };
        let edge = |p: Vec3, q: Vec3, y: f32, z: f32| (q.y - p.y) * (z - p.z) - (q.z - p.z) * (y - p.y);
        let span = |k: usize| {
            let (mn, mx) = (a[k].min(b[k]).min(c[k]), a[k].max(b[k]).max(c[k]));
            let from = ((mn - lo[k]) / cell).ceil().max(0.0) as usize;
            let to = (((mx - lo[k]) / cell).floor().max(-1.0) + 1.0) as usize;
            from..to.min(dims[k])
        };
        for k in span(2) {
            let z = lo.z + k as f32 * cell;
            for j in span(1) {
                let y = lo.y + j as f32 * cell;
                let (e0, e1, e2) = (edge(b, c, y, z), edge(c, a, y, z), edge(a, b, y, z));
                let all_pos = e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0;
                let all_neg = e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0;
                let total = e0 + e1 + e2;
                if !(all_pos || all_neg) || total.abs() < 1e-20 {
                    continue;
                }
                let x = (a.x * e0 + b.x * e1 + c.x * e2) / total;
                hits[k * dims[1] + j].push((x, s));
            }
        }
    }
    let mut out = vec![None; rows * dims[0]];
    for (r, row) in hits.iter_mut().enumerate() {
        if row.iter().map(|h| h.1).sum::<i32>() != 0 {
            continue;
        }
        row.sort_by(|p, q| p.0.total_cmp(&q.0));
        let mut w = 0;
        let mut next = 0;
        for i in 0..dims[0] {
            let x = lo.x + i as f32 * cell;
            while next < row.len() && row[next].0 < x {
                w += row[next].1;
                next += 1;
            }
            out[r * dims[0] + i] = Some(w > 0);
        }
    }
    out
}
