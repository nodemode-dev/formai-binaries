use frg_groom::{Head, Scalp};
use glam::Vec3;

use crate::mesh::{area_normal, corner, Mesh};

pub(crate) const AIR: u8 = 0;
pub(crate) const HAIR: u8 = 1;
pub(crate) const SKIN: u8 = 2;

const CELL: f32 = 0.003;
const MOST_CELLS: usize = 4_000_000;
const MARGIN: f32 = 0.012;
const SHEET: f32 = 0.007;
const DEEPEST: f32 = 0.11;

/// The nearest of a set of points, by buckets.
pub(crate) struct Buckets {
    lo: Vec3,
    size: f32,
    dims: [i32; 3],
    start: Vec<u32>,
    items: Vec<u32>,
}

impl Buckets {
    pub fn new(points: &[Vec3], size: f32) -> Buckets {
        let (lo, hi) = points.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p)));
        let (lo, hi) = if points.is_empty() { (Vec3::ZERO, Vec3::ZERO) } else { (lo, hi) };
        let size = size.max((hi - lo).max_element() / 200.0).max(1e-6);
        let dims = ((hi - lo) / size).to_array().map(|x| x.floor() as i32 + 1);
        let n = (dims[0] * dims[1] * dims[2]) as usize;
        let mut b = Buckets { lo, size, dims, start: vec![0; n + 1], items: vec![0; points.len()] };
        let at: Vec<usize> = points.iter().map(|p| b.slot(b.cell(*p)).unwrap_or(0)).collect();
        at.iter().for_each(|k| b.start[*k + 1] += 1);
        for k in 0..n {
            b.start[k + 1] += b.start[k];
        }
        let mut next = b.start.clone();
        for (i, k) in at.iter().enumerate() {
            b.items[next[*k] as usize] = i as u32;
            next[*k] += 1;
        }
        b
    }

    fn cell(&self, p: Vec3) -> [i32; 3] {
        ((p - self.lo) / self.size).to_array().map(|x| x.floor() as i32)
    }

    fn slot(&self, c: [i32; 3]) -> Option<usize> {
        (0..3).all(|k| c[k] >= 0 && c[k] < self.dims[k]).then(|| ((c[2] * self.dims[1] + c[1]) * self.dims[0] + c[0]) as usize)
    }

    /// Calls `f` with every point whose bucket is within `reach` of `p`.
    pub fn around(&self, p: Vec3, reach: f32, mut f: impl FnMut(u32)) {
        let lo = self.cell(p - Vec3::splat(reach));
        let hi = self.cell(p + Vec3::splat(reach));
        let (lo, hi) = ([0, 1, 2].map(|k| lo[k].max(0)), [0, 1, 2].map(|k| hi[k].min(self.dims[k] - 1)));
        for z in lo[2]..=hi[2] {
            for y in lo[1]..=hi[1] {
                for x in lo[0]..=hi[0] {
                    if let Some(s) = self.slot([x, y, z]) {
                        self.items[self.start[s] as usize..self.start[s + 1] as usize].iter().for_each(|i| f(*i));
                    }
                }
            }
        }
    }

    /// The nearest point to `p` within `reach`, and how far it is.
    pub fn nearest(&self, points: &[Vec3], p: Vec3, reach: f32) -> Option<(u32, f32)> {
        let mut r = self.size;
        loop {
            let mut best: Option<(u32, f32)> = None;
            self.around(p, r.min(reach), |i| {
                let d = points[i as usize].distance_squared(p);
                if best.is_none_or(|b| d < b.1 || (d == b.1 && i < b.0)) {
                    best = Some((i, d));
                }
            });
            if let Some((i, d)) = best {
                if d.sqrt() <= r {
                    return (d.sqrt() <= reach).then(|| (i, d.sqrt()));
                }
            }
            if r >= reach {
                return None;
            }
            r *= 2.0;
        }
    }
}

/// The head's skin for quick questions: the growth (0 to 1) at the nearest skin point, the nearest scalp point, and
/// how far a place is outside the head and body.
pub(crate) struct Ground<'a> {
    pub head: &'a Head,
    pub scalp: &'a Scalp,
    near: Buckets,
}

impl<'a> Ground<'a> {
    pub fn new(head: &'a Head, scalp: &'a Scalp) -> Ground<'a> {
        Ground { head, scalp, near: Buckets::new(&scalp.positions, 0.008) }
    }

    /// The growth density of the skin nearest `p` (0 where no skin is within reach).
    pub fn grows(&self, p: Vec3) -> f32 {
        self.near.nearest(&self.scalp.positions, p, 0.05).map_or(0.0, |(v, _)| self.scalp.density[v as usize])
    }

    pub fn clear(&self, p: Vec3) -> f32 {
        let d = self.head.whole.distance(p);
        if self.head.body.contains(p) { d.min(self.head.body.distance(p)) } else { d }
    }

    /// Outward from the head at `p`, and how far out it is.
    pub fn out(&self, p: Vec3) -> (Vec3, f32) {
        (self.head.whole.gradient(p), self.head.whole.distance(p))
    }

    /// The skin point right under `p`.
    pub fn foot(&self, p: Vec3) -> Vec3 {
        let mut q = p;
        for _ in 0..3 {
            let (n, d) = self.out(q);
            q -= n * d;
        }
        q
    }
}

/// What the mesh has in one cell: area, mean place, the tensor of its normals (so winding does not matter) and the
/// mean colour.
#[derive(Clone, Copy, Default)]
pub(crate) struct Surface {
    pub area: f32,
    pub place: Vec3,
    pub tensor: [f32; 6],
    pub colour: Vec3,
    pub edge: [f32; 6],
}

pub(crate) fn outer(v: Vec3, w: f32) -> [f32; 6] {
    [v.x * v.x * w, v.y * v.y * w, v.z * v.z * w, v.x * v.y * w, v.x * v.z * w, v.y * v.z * w]
}

/// The space the hair fills, on a grid: each cell is air, hair or the inside of the head, `which` names the cells
/// the mesh runs through.
pub(crate) struct Space {
    pub lo: Vec3,
    pub h: f32,
    pub dims: [usize; 3],
    pub kind: Vec<u8>,
    pub which: Vec<u32>,
    pub surface: Vec<Surface>,
    pub cells: Vec<u32>,
}

impl Space {
    pub fn index(&self, c: [i32; 3]) -> Option<usize> {
        (0..3).all(|k| c[k] >= 0 && (c[k] as usize) < self.dims[k]).then(|| (c[2] as usize * self.dims[1] + c[1] as usize) * self.dims[0] + c[0] as usize)
    }

    pub fn cell(&self, p: Vec3) -> [i32; 3] {
        ((p - self.lo) / self.h).to_array().map(|x| x.floor() as i32)
    }

    pub fn coords(&self, i: usize) -> [i32; 3] {
        [(i % self.dims[0]) as i32, ((i / self.dims[0]) % self.dims[1]) as i32, (i / (self.dims[0] * self.dims[1])) as i32]
    }

    pub fn centre(&self, i: usize) -> Vec3 {
        let c = self.coords(i);
        self.lo + (Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) + 0.5) * self.h
    }

    pub fn kind_at(&self, p: Vec3) -> u8 {
        self.index(self.cell(p)).map_or(AIR, |i| self.kind[i])
    }

    /// Steps in index to the six face neighbours.
    pub fn six(&self) -> [isize; 6] {
        let (x, y) = (self.dims[0] as isize, (self.dims[0] * self.dims[1]) as isize);
        [1, -1, x, -x, y, -y]
    }

    pub fn inner(&self, i: usize) -> bool {
        let c = self.coords(i);
        (0..3).all(|k| c[k] > 0 && (c[k] as usize) < self.dims[k] - 1)
    }

    /// Finds the hair's space: cells the mesh runs through, gaps of two cells closed, air let in from outside, then
    /// everything between the mesh and the growing scalp under it, and a sheet's depth elsewhere.
    pub fn new(mesh: &Mesh, ground: &Ground, scale: f32, card: &[bool]) -> Result<Space, String> {
        let (a, b) = mesh.bounds();
        let roots = ground.scalp.positions.iter().zip(&ground.scalp.density).filter(|(_, d)| **d > 0.0).map(|(p, _)| *p);
        let (a, b) = roots.fold((a, b), |(a, b), p| (a.min(p), b.max(p)));
        let (lo, hi) = (a - Vec3::splat(MARGIN * scale), b + Vec3::splat(MARGIN * scale));
        let size = hi - lo;
        let mut h = CELL * scale;
        let count = |h: f32| size.to_array().iter().map(|x| (x / h).ceil() as usize + 1).product::<usize>();
        while count(h) > MOST_CELLS {
            h *= 1.1;
        }
        if !h.is_finite() || h <= 0.0 {
            return Err("The hair has no size that can be read.".into());
        }
        let dims = size.to_array().map(|x| (x / h).ceil() as usize + 1);
        let n = dims[0] * dims[1] * dims[2];
        let mut s = Space { lo, h, dims, kind: vec![AIR; n], which: vec![u32::MAX; n], surface: Vec::new(), cells: Vec::new() };
        s.lay(mesh, card);
        s.fill();
        for i in 0..n {
            let sunk = if s.which[i] == u32::MAX { 0.0 } else { -1.5 * h };
            if ground.clear(s.centre(i)) < sunk {
                s.kind[i] = SKIN;
            }
        }
        s.reach_in(ground, scale);
        Ok(s)
    }

    fn slot(&mut self, i: usize) -> &mut Surface {
        if self.which[i] == u32::MAX {
            self.which[i] = self.surface.len() as u32;
            self.surface.push(Surface::default());
            self.cells.push(i as u32);
        }
        &mut self.surface[self.which[i] as usize]
    }

    fn lay(&mut self, mesh: &Mesh, card: &[bool]) {
        let step = 0.45 * self.h;
        for (ti, t) in mesh.triangles.iter().enumerate() {
            let [a, b, c] = corner(&mesh.points, t);
            let an = area_normal(&mesh.points, t);
            let area = an.length();
            let normal = an / area;
            let cols = mesh.colours.as_ref().map(|k| corner(k, t));
            let m = ((a.distance(b).max(b.distance(c)).max(c.distance(a)) / step).ceil() as usize).clamp(1, 400);
            let part = area / (m * m) as f32;
            for i in 0..m {
                for j in 0..(2 * (m - i) - 1) {
                    let up = j % 2 == 0;
                    let k = j / 2;
                    let (u, v) = if up { (i as f32 + 1.0 / 3.0, k as f32 + 1.0 / 3.0) } else { (i as f32 + 2.0 / 3.0, k as f32 + 2.0 / 3.0) };
                    let (u, v) = (u / m as f32, v / m as f32);
                    let p = a + (b - a) * u + (c - a) * v;
                    let Some(x) = self.index(self.cell(p)) else { continue };
                    let col = cols.map_or(Vec3::ZERO, |q| q[0] + (q[1] - q[0]) * u + (q[2] - q[0]) * v);
                    let s = self.slot(x);
                    s.area += part;
                    s.place += p * part;
                    s.colour += col * part;
                    let o = outer(normal, part);
                    (0..6).for_each(|q| s.tensor[q] += o[q]);
                }
            }
            let _ = ti;
        }
        for (a, b) in &mesh.open {
            let (p, q) = (mesh.points[*a as usize], mesh.points[*b as usize]);
            if !card[*a as usize] {
                continue;
            }
            let len = p.distance(q);
            let dir = (q - p) / len.max(1e-9);
            let m = (len / step).ceil().max(1.0) as usize;
            for k in 0..m {
                let at = p.lerp(q, (k as f32 + 0.5) / m as f32);
                if let Some(x) = self.index(self.cell(at)) {
                    let o = outer(dir, len / m as f32);
                    let s = self.slot(x);
                    (0..6).for_each(|q| s.edge[q] += o[q]);
                }
            }
        }
        for s in &mut self.surface {
            if s.area > 0.0 {
                s.place /= s.area;
                s.colour /= s.area;
            }
        }
        for i in 0..self.cells.len() {
            if self.surface[i].area <= 0.0 {
                self.surface[i].place = self.centre(self.cells[i] as usize);
            }
        }
    }

    fn grow(&self, on: &[bool]) -> Vec<bool> {
        let mut out = on.to_vec();
        let (x, xy) = (self.dims[0], self.dims[0] * self.dims[1]);
        for (stride, axis) in [(1usize, 0usize), (x, 1), (xy, 2)] {
            let old = out.clone();
            for (i, o) in out.iter_mut().enumerate() {
                if *o {
                    continue;
                }
                let c = self.coords(i)[axis] as usize;
                *o = (c > 0 && old[i - stride]) || (c + 1 < self.dims[axis] && old[i + stride]);
            }
        }
        out
    }

    fn fill(&mut self) {
        let wall: Vec<bool> = self.which.iter().map(|w| *w != u32::MAX).collect();
        let thick = self.grow(&wall);
        let mut air = vec![false; wall.len()];
        let mut stack = Vec::new();
        for i in 0..wall.len() {
            if !self.inner(i) && !thick[i] {
                air[i] = true;
                stack.push(i);
            }
        }
        let six = self.six();
        while let Some(i) = stack.pop() {
            let c = self.coords(i);
            for (k, d) in six.iter().enumerate() {
                let axis = k / 2;
                if (k % 2 == 0 && c[axis] as usize + 1 >= self.dims[axis]) || (k % 2 == 1 && c[axis] == 0) {
                    continue;
                }
                let j = (i as isize + d) as usize;
                if !air[j] && !thick[j] {
                    air[j] = true;
                    stack.push(j);
                }
            }
        }
        let back = self.grow(&air);
        for i in 0..wall.len() {
            self.kind[i] = if wall[i] || !back[i] { HAIR } else { AIR };
        }
    }

    fn reach_in(&mut self, ground: &Ground, scale: f32) {
        let half = 0.5 * self.h;
        for k in 0..self.cells.len() {
            let p = self.surface[k].place;
            let (out, d) = ground.out(p);
            if d <= 0.0 {
                continue;
            }
            let foot = ground.foot(p);
            let roots = d < DEEPEST * scale && ground.grows(foot) > 0.05;
            let (to, depth) = if roots { (foot, d) } else { (p - out * (SHEET * scale).min(d), (SHEET * scale).min(d)) };
            let steps = (depth / half).ceil() as usize;
            for i in 0..=steps {
                let q = p.lerp(to, i as f32 / steps.max(1) as f32);
                if let Some(x) = self.index(self.cell(q)) {
                    if self.kind[x] == AIR {
                        self.kind[x] = HAIR;
                    }
                }
            }
        }
    }
}

/// `values` smoothed over the grid by a Gaussian of `sigma` cells, each axis in turn.
pub(crate) fn blur<const N: usize>(values: &mut [[f32; N]], dims: [usize; 3], sigma: f32) {
    let r = (2.5 * sigma).ceil() as usize;
    let w: Vec<f32> = (0..=r).map(|k| (-0.5 * (k as f32 / sigma).powi(2)).exp()).collect();
    let total: f32 = w[0] + 2.0 * w[1..].iter().sum::<f32>();
    let w: Vec<f32> = w.iter().map(|x| x / total).collect();
    let (x, xy) = (dims[0], dims[0] * dims[1]);
    let lines = [(1usize, dims[0], dims[1], x, dims[2], xy), (x, dims[1], x, 1, dims[2], xy), (xy, dims[2], x, 1, dims[1], x)];
    for (stride, len, m, step, outer, leap) in lines {
        let mut line = vec![[0.0f32; N]; len + 2 * r];
        for first in (0..outer).flat_map(|o| (0..m).map(move |i| o * leap + i * step)) {
            let mut any = false;
            for k in 0..len {
                let v = values[first + k * stride];
                any |= v.iter().any(|q| *q != 0.0);
                line[r + k] = v;
            }
            if !any {
                continue;
            }
            for k in 0..len {
                let mut acc = line[r + k].map(|v| v * w[0]);
                for (q, wq) in w.iter().enumerate().skip(1) {
                    let (p, m) = (&line[r + k + q], &line[r + k - q]);
                    for c in 0..N {
                        acc[c] += (p[c] + m[c]) * wq;
                    }
                }
                values[first + k * stride] = acc;
            }
        }
    }
}

/// The eigenvalues (largest first) and eigenvectors of a symmetric tensor, by Jacobi rotations.
pub(crate) fn eigen(t: [f32; 6]) -> ([f32; 3], [Vec3; 3]) {
    let mut a = [[t[0], t[3], t[4]], [t[3], t[1], t[5]], [t[4], t[5], t[2]]];
    let mut v = [[1.0f32, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let size: f32 = t.iter().map(|x| x.abs()).sum::<f32>();
    if size <= 0.0 || !size.is_finite() {
        return ([0.0; 3], [Vec3::X, Vec3::Y, Vec3::Z]);
    }
    for _ in 0..12 {
        let (p, q) = if a[0][1].abs() >= a[0][2].abs() && a[0][1].abs() >= a[1][2].abs() { (0, 1) } else if a[0][2].abs() >= a[1][2].abs() { (0, 2) } else { (1, 2) };
        if a[p][q].abs() < 1e-7 * size {
            break;
        }
        let th = 0.5 * (a[q][q] - a[p][p]) / a[p][q];
        let t = th.signum() / (th.abs() + (th * th + 1.0).sqrt());
        let c = 1.0 / (t * t + 1.0).sqrt();
        let s = t * c;
        for k in 0..3 {
            let (x, y) = (a[k][p], a[k][q]);
            a[k][p] = c * x - s * y;
            a[k][q] = s * x + c * y;
        }
        for k in 0..3 {
            let (x, y) = (a[p][k], a[q][k]);
            a[p][k] = c * x - s * y;
            a[q][k] = s * x + c * y;
        }
        for row in v.iter_mut() {
            let (x, y) = (row[p], row[q]);
            row[p] = c * x - s * y;
            row[q] = s * x + c * y;
        }
    }
    let mut o = [0usize, 1, 2];
    o.sort_by(|i, j| a[*j][*j].total_cmp(&a[*i][*i]));
    (o.map(|i| a[i][i]), o.map(|i| Vec3::new(v[0][i], v[1][i], v[2][i])))
}
