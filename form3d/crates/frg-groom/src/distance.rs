use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use frg_body::Tree;
use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::scalp::{closest_on_triangle, vertex_normals};

const SIDE: usize = 8;
const BLOCK: usize = SIDE * SIDE * SIDE;
const SPARE: f32 = 1.0001;
/// From the middle of four cells to their farthest corner, in cells.
const AROUND: f32 = 3.4642;
/// How many times as coarse the grid is that `distance_far` reads.
const WIDE: usize = 2;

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
    blocks: Vec<OnceLock<Box<[AtomicU64; BLOCK]>>>,
}

struct Solid {
    tree: Tree,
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
        let corners: Vec<[Vec3; 3]> = triangles.iter().map(|t| t.map(|v| positions[v as usize])).collect();
        let solid = Arc::new(Solid { tree: Tree::new(&corners, |t| u32::from(own[t])), points: positions.to_vec(), triangles: triangles.to_vec(), closed: closed.to_vec(), normals: OnceLock::new(), rows: OnceLock::new() });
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
        let (block, slot) = self.held.place([i, j, k]);
        self.at(self.held.block(block), slot, [i, j, k])
    }

    #[inline(always)]
    fn at(&self, block: &[AtomicU64; BLOCK], slot: usize, at: [usize; 3]) -> f32 {
        let held = block[slot % BLOCK].load(Ordering::Relaxed);
        if held != 0 {
            return f32::from_bits(held as u32);
        }
        let (v, t) = self.measure(at);
        let bits = if v == 0.0 { (-0.0f32).to_bits() } else { v.to_bits() };
        block[slot % BLOCK].store(u64::from(t) << 32 | u64::from(bits), Ordering::Relaxed);
        v
    }

    /// The closest triangle of a grid point, where it has been measured.
    fn known(&self, at: [usize; 3]) -> Option<u32> {
        if (0..3).any(|k| at[k] >= self.dims[k]) {
            return None;
        }
        let (block, slot) = self.held.place(at);
        let held = self.held.blocks[block].get()?[slot % BLOCK].load(Ordering::Relaxed);
        (held != 0).then_some((held >> 32) as u32)
    }

    #[inline(never)]
    fn measure(&self, at: [usize; 3]) -> (f32, u32) {
        let (held, solid) = (&*self.held, &*self.held.solid);
        let p = self.origin + Vec3::new(at[0] as f32, at[1] as f32, at[2] as f32) * self.cell;
        let mut within = f32::INFINITY;
        let mut tried = u32::MAX;
        for k in 0..3 {
            for by in [usize::MAX, 1] {
                let mut next = at;
                next[k] = next[k].wrapping_add(by);
                if let Some(t) = self.known(next).filter(|t| *t != tried) {
                    tried = t;
                    within = within.min(solid.to(p, t));
                }
            }
        }
        let within = within * SPARE + f32::MIN_POSITIVE;
        let find = |part: Option<u32>| solid.tree.closest(p, within, part).or_else(|| solid.tree.closest(p, f32::INFINITY, part));
        let Some(near) = find(None) else { return ((self.dims[0] + self.dims[1] + self.dims[2]) as f32 * self.cell, 0) };
        let (d, t) = (near.squared.sqrt(), near.triangle);
        let (d, t, apart) = match held.part && near.tag == 0 {
            true => find(Some(1)).map_or((d, t, false), |own| (own.squared.sqrt(), own.triangle, d + 1e-6 < own.squared.sqrt())),
            false => (d, t, false),
        };
        let inside = solid.rows.get_or_init(|| Rows::new(&solid.points, &solid.closed, self.cell, self.origin, self.dims)).inside(at[2] * self.dims[1] + at[1], p.x).unwrap_or_else(|| solid.behind(p, t));
        let v = if inside && !apart { -d } else { d };
        let v = match &held.over {
            Some(other) if other.contains(p) => v.max(other.distance(p)),
            _ => v,
        };
        (v, t)
    }

    /// The signed distance at `p` where it may be under `within`; nothing where it surely is not, which is known from one
    /// grid point instead of eight.
    pub fn distance_within(&self, p: Vec3, within: f32) -> Option<f32> {
        let g = (p - self.origin) / self.cell;
        let middle = [g.x, g.y, g.z].map(|x| (x as usize & !3) + 2);
        let past = g.min_element() >= 0.0 && (0..3).all(|k| middle[k] < self.dims[k]) && self.value(middle[0], middle[1], middle[2]) - AROUND * self.cell > within;
        (!past).then(|| self.distance(p))
    }

    /// The signed distance at `p`; outside the grid, the distance to the grid plus the nearest border value.
    pub fn distance(&self, p: Vec3) -> f32 {
        self.sampled(p, 1)
    }

    /// `distance` from a grid `WIDE` times as coarse: as good well away from the surface, where a field bends little, and
    /// far fewer points are measured for it.
    pub fn distance_far(&self, p: Vec3) -> f32 {
        self.sampled(p, WIDE)
    }

    fn sampled(&self, p: Vec3, step: usize) -> f32 {
        let g = (p - self.origin) / (self.cell * step as f32);
        let last = self.dims.map(|d| ((d - 1) / step).max(1));
        let c = g.clamp(Vec3::ZERO, Vec3::new(last[0] as f32, last[1] as f32, last[2] as f32));
        let outside = (g - c).length() * self.cell * step as f32;
        let [i, j, k] = [0, 1, 2].map(|n| (c[n] as usize).min(last[n] - 1));
        let f = c - Vec3::new(i as f32, j as f32, k as f32);
        if step > 1 {
            let v: [f32; 8] = std::array::from_fn(|n| {
                let at = [i + (n & 1), j + (n >> 1 & 1), k + (n >> 2)];
                self.value((at[0] * step).min(self.dims[0] - 1), (at[1] * step).min(self.dims[1] - 1), (at[2] * step).min(self.dims[2] - 1))
            });
            return blend(v, f) + outside;
        }
        let corners: [[usize; 3]; 8] = std::array::from_fn(|n| [i + (n & 1), j + (n >> 1 & 1), k + (n >> 2)]);
        let c: [f32; 8] = if [i, j, k].iter().all(|x| x % SIDE != SIDE - 1) {
            let (block, slot) = self.held.place([i, j, k]);
            let block = self.held.block(block);
            std::array::from_fn(|n| self.at(block, slot + (n & 1) + (n >> 1 & 1) * SIDE + (n >> 2) * SIDE * SIDE, corners[n]))
        } else {
            corners.map(|[i, j, k]| self.value(i, j, k))
        };
        blend(c, f) + outside
    }

    /// The outward direction at `p` (the normalised gradient by central differences).
    pub fn gradient(&self, p: Vec3) -> Vec3 {
        let h = 0.5 * self.cell;
        let along = |way: Vec3| self.distance(p + way * h) - self.distance(p - way * h);
        Vec3::new(along(Vec3::X), along(Vec3::Y), along(Vec3::Z)).try_normalize().unwrap_or(Vec3::Y)
    }
}

fn blend(c: [f32; 8], f: Vec3) -> f32 {
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let (x00, x10, x01, x11) = (lerp(c[0], c[1], f.x), lerp(c[2], c[3], f.x), lerp(c[4], c[5], f.x), lerp(c[6], c[7], f.x));
    lerp(lerp(x00, x10, f.y), lerp(x01, x11, f.y), f.z)
}

impl Held {
    fn new(solid: Arc<Solid>, part: bool, over: Option<Field>, dims: [usize; 3]) -> Held {
        let n = dims.map(|d| d.div_ceil(SIDE));
        Held { solid, part, over, wide: [n[0], n[1]], blocks: (0..n[0] * n[1] * n[2]).map(|_| OnceLock::new()).collect() }
    }

    /// The block of a grid point and its place in it.
    fn place(&self, [i, j, k]: [usize; 3]) -> (usize, usize) {
        ((k / SIDE * self.wide[1] + j / SIDE) * self.wide[0] + i / SIDE, (k % SIDE * SIDE + j % SIDE) * SIDE + i % SIDE)
    }

    fn block(&self, at: usize) -> &[AtomicU64; BLOCK] {
        self.blocks[at].get_or_init(|| Box::new([const { AtomicU64::new(0) }; BLOCK]))
    }
}

impl Solid {
    /// The squared distance from `p` to triangle `t`.
    fn to(&self, p: Vec3, t: u32) -> f32 {
        let [a, b, c] = self.triangles[t as usize].map(|v| self.points[v as usize]);
        let w = closest_on_triangle(p, a, b, c);
        (a * w[0] + b * w[1] + c * w[2]).distance_squared(p)
    }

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
