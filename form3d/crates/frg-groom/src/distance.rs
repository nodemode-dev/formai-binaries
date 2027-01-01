use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::near::Nearest;
use crate::scalp::{closest_on_triangle, vertex_normals};

const SIDE: usize = 8;
const BLOCK: usize = SIDE * SIDE * SIDE;
const SPARE: f32 = 1.0001;
/// From the middle of four cells to their farthest corner, in cells.
const AROUND: f32 = 3.4642;

/// A signed distance field on a regular grid (metres, negative inside), sampled trilinearly. A grid point is measured
/// when it is first asked for and kept: hair lies near the skin, so a few points in a hundred are ever needed, and a
/// field of a body that has just changed costs next to nothing to have. The distance is the exact one to the closest
/// triangle; the sign counts the surfaces a grid row crosses before the point, each by its facing (a winding number
/// along the row), and falls back to the side of the closest point's interpolated normal on a row whose crossings do
/// not close. A copy shares what is measured.
#[derive(Clone)]
pub struct Field {
    pub origin: Vec3,
    pub cell: f32,
    pub dims: [usize; 3],
    held: Arc<Held>,
}

struct Held {
    solid: Arc<Solid>,
    part: bool,
    over: Option<Field>,
    wide: [usize; 2],
    blocks: Vec<OnceLock<Box<[AtomicU32]>>>,
}

struct Solid {
    tree: Nearest,
    points: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    closed: Vec<[u32; 3]>,
    normals: OnceLock<Vec<Vec3>>,
    rows: OnceLock<Rows>,
}

struct Rows {
    start: Vec<u32>,
    hits: Vec<(f32, i32)>,
}

impl std::fmt::Debug for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Field").field("origin", &self.origin).field("cell", &self.cell).field("dims", &self.dims).finish_non_exhaustive()
    }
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
        Ok(Field::split(positions, triangles, closed, cell, lo, hi, |_| true)?.1)
    }

    /// As `in_box_closed`, twice over: the field of the triangles for which `part` is true, and of all of them. In the
    /// first, a point nearer to the rest than to the part reads as outside, so the rest is empty space there. The two
    /// share their work; where the part has no triangle both are the whole.
    pub fn split(positions: &[Vec3], triangles: &[[u32; 3]], closed: &[[u32; 3]], cell: f32, lo: Vec3, hi: Vec3, part: impl Fn(&[u32; 3]) -> bool) -> Result<(Field, Field), String> {
        if triangles.is_empty() || cell <= 0.0 {
            return Err("a field needs triangles and a positive cell size".into());
        }
        let dims = [0, 1, 2].map(|k| (((hi[k] - lo[k]) / cell).ceil() as usize + 1).max(2));
        let count = dims[0] * dims[1] * dims[2];
        if count > 8_000_000 {
            return Err(format!("a field of {count} cells is too large; use a larger cell"));
        }
        let own: Vec<bool> = triangles.iter().map(part).collect();
        let solid = Arc::new(Solid { tree: Nearest::new(positions, triangles, |t| own[t]), points: positions.to_vec(), triangles: triangles.to_vec(), closed: closed.to_vec(), normals: OnceLock::new(), rows: OnceLock::new() });
        let made = |part: bool| Field { origin: lo, cell, dims, held: Arc::new(Held::new(solid.clone(), part, None, dims)) };
        let whole = made(false);
        let part = if own.contains(&true) && own.contains(&false) { made(true) } else { whole.clone() };
        Ok((part, whole))
    }

    /// This field, nowhere nearer than `other` inside `other`'s grid: a part of a skin is never nearer than the whole of
    /// it, and where an open mesh was cut in two the cut is not solid.
    pub fn no_nearer_than(&self, other: &Field) -> Field {
        Field { held: Arc::new(Held::new(self.held.solid.clone(), self.held.part, Some(other.clone()), self.dims)), ..*self }
    }

    /// Whether `p` lies inside the grid, where the field is measured rather than extrapolated.
    pub fn contains(&self, p: Vec3) -> bool {
        let g = (p - self.origin) / self.cell;
        g.x >= 0.0 && g.y >= 0.0 && g.z >= 0.0 && g.x <= (self.dims[0] - 1) as f32 && g.y <= (self.dims[1] - 1) as f32 && g.z <= (self.dims[2] - 1) as f32
    }

    /// The signed distance at a grid point.
    pub fn value(&self, i: usize, j: usize, k: usize) -> f32 {
        let held = &self.held;
        let block = held.blocks[(k / SIDE * held.wide[1] + j / SIDE) * held.wide[0] + i / SIDE].get_or_init(|| (0..BLOCK).map(|_| AtomicU32::new(0)).collect());
        let slot = &block[(k % SIDE * SIDE + j % SIDE) * SIDE + i % SIDE];
        let bits = slot.load(Ordering::Relaxed);
        if bits != 0 {
            return f32::from_bits(bits);
        }
        let v = self.measure([i, j, k]);
        slot.store(if v == 0.0 { (-0.0f32).to_bits() } else { v.to_bits() }, Ordering::Relaxed);
        v
    }

    fn known(&self, at: [usize; 3]) -> Option<f32> {
        if (0..3).any(|k| at[k] >= self.dims[k]) {
            return None;
        }
        let block = self.held.blocks[(at[2] / SIDE * self.held.wide[1] + at[1] / SIDE) * self.held.wide[0] + at[0] / SIDE].get()?;
        let bits = block[(at[2] % SIDE * SIDE + at[1] % SIDE) * SIDE + at[0] % SIDE].load(Ordering::Relaxed);
        (bits != 0).then(|| f32::from_bits(bits).abs())
    }

    fn measure(&self, at: [usize; 3]) -> f32 {
        let (held, solid) = (&*self.held, &*self.held.solid);
        let p = self.origin + Vec3::new(at[0] as f32, at[1] as f32, at[2] as f32) * self.cell;
        let mut within = f32::INFINITY;
        if held.over.is_none() {
            for k in 0..3 {
                for by in [usize::MAX, 1] {
                    let mut next = at;
                    next[k] = next[k].wrapping_add(by);
                    if let Some(d) = self.known(next) {
                        within = within.min((d + self.cell) * SPARE);
                    }
                }
            }
        }
        let find = |part: bool| solid.tree.closest(p, within * within, part).or_else(|| solid.tree.closest(p, f32::INFINITY, part));
        let Some((near, t, own)) = find(false) else { return (self.dims[0] + self.dims[1] + self.dims[2]) as f32 * self.cell };
        let d = near.sqrt();
        let (d, t, apart) = match held.part && !own {
            true => find(true).map_or((d, t, false), |(far, t, _)| (far.sqrt(), t, d + 1e-6 < far.sqrt())),
            false => (d, t, false),
        };
        let inside = solid.rows.get_or_init(|| Rows::new(&solid.points, &solid.closed, self.cell, self.origin, self.dims)).inside(at[2] * self.dims[1] + at[1], p.x).unwrap_or_else(|| solid.behind(p, t));
        let v = if inside && !apart { -d } else { d };
        match &held.over {
            Some(other) if other.contains(p) => v.max(other.distance(p)),
            _ => v,
        }
    }

    /// The signed distance at `p` where it may be under `within`; nothing where it surely is not, which is known from one
    /// grid point instead of eight.
    pub fn distance_within(&self, p: Vec3, within: f32) -> Option<f32> {
        let g = (p - self.origin) / self.cell;
        if g.min_element() >= 0.0 {
            let middle = [g.x, g.y, g.z].map(|x| (x as usize & !3) + 2);
            if (0..3).all(|k| middle[k] < self.dims[k]) && self.value(middle[0], middle[1], middle[2]) - AROUND * self.cell > within {
                return None;
            }
        }
        Some(self.distance(p))
    }

    /// The signed distance at `p`; outside the grid, the distance to the grid plus the nearest border value.
    pub fn distance(&self, p: Vec3) -> f32 {
        let g = (p - self.origin) / self.cell;
        let max = Vec3::new((self.dims[0] - 1) as f32, (self.dims[1] - 1) as f32, (self.dims[2] - 1) as f32);
        let c = g.clamp(Vec3::ZERO, max);
        let outside = (g - c).length() * self.cell;
        let (i, j, k) = ((c.x as usize).min(self.dims[0] - 2), (c.y as usize).min(self.dims[1] - 2), (c.z as usize).min(self.dims[2] - 2));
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

impl Held {
    fn new(solid: Arc<Solid>, part: bool, over: Option<Field>, dims: [usize; 3]) -> Held {
        let n = dims.map(|d| d.div_ceil(SIDE));
        Held { solid, part, over, wide: [n[0], n[1]], blocks: (0..n[0] * n[1] * n[2]).map(|_| OnceLock::new()).collect() }
    }
}

impl Solid {
    fn behind(&self, p: Vec3, t: u32) -> bool {
        let normals = self.normals.get_or_init(|| vertex_normals(&self.points, &self.triangles));
        let t = self.triangles[t as usize].map(|v| v as usize);
        let [a, b, c] = t.map(|v| self.points[v]);
        let w = closest_on_triangle(p, a, b, c);
        let n = normals[t[0]] * w[0] + normals[t[1]] * w[1] + normals[t[2]] * w[2];
        (p - (a * w[0] + b * w[1] + c * w[2])).dot(n) < 0.0
    }
}

impl Rows {
    fn new(positions: &[Vec3], triangles: &[[u32; 3]], cell: f32, lo: Vec3, dims: [usize; 3]) -> Rows {
        let mut found: Vec<(u32, f32, i32)> = Vec::new();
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
                    found.push(((k * dims[1] + j) as u32, (a.x * e0 + b.x * e1 + c.x * e2) / total, s));
                }
            }
        }
        let mut start = vec![0u32; dims[1] * dims[2] + 1];
        found.iter().for_each(|h| start[h.0 as usize + 1] += 1);
        for r in 1..start.len() {
            start[r] += start[r - 1];
        }
        let mut next = start.clone();
        let mut hits = vec![(0.0f32, 0i32); found.len()];
        for (r, x, s) in found {
            hits[next[r as usize] as usize] = (x, s);
            next[r as usize] += 1;
        }
        Rows { start, hits }
    }

    /// Whether the point at `x` of a row is inside, or nothing where the row's crossings do not close.
    fn inside(&self, row: usize, x: f32) -> Option<bool> {
        let hits = &self.hits[self.start[row] as usize..self.start[row + 1] as usize];
        let (before, all) = hits.iter().fold((0, 0), |(w, all), h| (if h.0 < x { w + h.1 } else { w }, all + h.1));
        (all == 0).then_some(before > 0)
    }
}
