use std::collections::HashMap;

use glam::Vec3A;

const LEAF: usize = 6;
const LEAF_BIT: u32 = 0x8000_0000;
const DOUBT: f32 = 0.004;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Feature {
    Face,
    Corner(u8),
    Side(u8),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Near {
    pub tri: u32,
    pub point: Vec3A,
    pub bary: [f32; 3],
    pub dist2: f32,
    pub feature: Feature,
}

#[derive(Clone)]
pub(crate) struct Surface {
    pub pos: Vec<Vec3A>,
    pub from: Vec<Vec3A>,
    pub to: Vec<Vec3A>,
    pub tris: Vec<[u32; 3]>,
    pub source: Vec<u32>,
    ring_at: Vec<u32>,
    ring: Vec<u32>,
    link_at: Vec<u32>,
    link: Vec<u32>,
    lo: Vec<Vec3A>,
    hi: Vec<Vec3A>,
    kids: Vec<[u32; 2]>,
    leaf_at: Vec<u32>,
    leaf_points: Vec<u32>,
    leaf_tris: Vec<(u32, u32)>,
}

pub(crate) fn weld(points: &[[f32; 3]], tolerance: f32) -> (Vec<u32>, Vec<u32>) {
    let cell = tolerance * 8.0;
    let mut map: HashMap<[i32; 3], Vec<u32>> = HashMap::with_capacity(points.len());
    let mut to_weld = Vec::with_capacity(points.len());
    let mut first: Vec<u32> = Vec::new();
    for (i, p) in points.iter().enumerate() {
        let p = Vec3A::from_array(*p);
        let lo = ((p - tolerance) / cell).floor();
        let hi = ((p + tolerance) / cell).floor();
        let mut found = None;
        'cells: for x in lo.x as i32..=hi.x as i32 {
            for y in lo.y as i32..=hi.y as i32 {
                for z in lo.z as i32..=hi.z as i32 {
                    if let Some(list) = map.get(&[x, y, z]) {
                        for &w in list {
                            let q = Vec3A::from_array(points[first[w as usize] as usize]);
                            if q.distance_squared(p) <= tolerance * tolerance {
                                found = Some(w);
                                break 'cells;
                            }
                        }
                    }
                }
            }
        }
        let w = found.unwrap_or_else(|| {
            let w = first.len() as u32;
            first.push(i as u32);
            let key = (p / cell).floor();
            map.entry([key.x as i32, key.y as i32, key.z as i32]).or_default().push(w);
            w
        });
        to_weld.push(w);
    }
    (to_weld, first)
}

pub(crate) fn closest_on_triangle(p: Vec3A, a: Vec3A, b: Vec3A, c: Vec3A) -> ([f32; 3], Feature) {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return ([1.0, 0.0, 0.0], Feature::Corner(0));
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return ([0.0, 1.0, 0.0], Feature::Corner(1));
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3).max(1e-30);
        return ([1.0 - v, v, 0.0], Feature::Side(0));
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return ([0.0, 0.0, 1.0], Feature::Corner(2));
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6).max(1e-30);
        return ([1.0 - w, 0.0, w], Feature::Side(2));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-30);
        return ([0.0, 1.0 - w, w], Feature::Side(1));
    }
    let sum = va + vb + vc;
    if sum <= 1e-30 {
        return ([1.0, 0.0, 0.0], Feature::Corner(0));
    }
    let inv = 1.0 / sum;
    let v = vb * inv;
    let w = vc * inv;
    ([1.0 - v - w, v, w], Feature::Face)
}

fn split(order: &mut [u32], start: u32, middle: &[Vec3A], kids: &mut Vec<[u32; 2]>, leaves: &mut Vec<(u32, u32)>) -> u32 {
    let me = kids.len() as u32;
    if order.len() <= LEAF {
        kids.push([leaves.len() as u32 | LEAF_BIT, 0]);
        leaves.push((start, order.len() as u32));
        return me;
    }
    kids.push([0, 0]);
    let mut lo = Vec3A::splat(f32::MAX);
    let mut hi = Vec3A::splat(f32::MIN);
    for &t in order.iter() {
        lo = lo.min(middle[t as usize]);
        hi = hi.max(middle[t as usize]);
    }
    let size = hi - lo;
    let axis = if size.x >= size.y && size.x >= size.z {
        0
    } else if size.y >= size.z {
        1
    } else {
        2
    };
    let half = (order.len().div_ceil(LEAF) / 2) * LEAF;
    order.select_nth_unstable_by(half, |a, b| middle[*a as usize][axis].total_cmp(&middle[*b as usize][axis]).then(a.cmp(b)));
    let (left, right) = order.split_at_mut(half);
    let a = split(left, start, middle, kids, leaves);
    let b = split(right, start + half as u32, middle, kids, leaves);
    kids[me as usize] = [a, b];
    me
}

impl Surface {
    pub fn new(points: &[[f32; 3]], triangles: &[[u32; 3]]) -> Surface {
        let (to_weld, first) = weld(points, 2.0e-5);
        let mut tris: Vec<[u32; 3]> = Vec::with_capacity(triangles.len());
        for t in triangles {
            if t.iter().any(|&i| i as usize >= points.len()) {
                continue;
            }
            let w = [to_weld[t[0] as usize], to_weld[t[1] as usize], to_weld[t[2] as usize]];
            if w[0] != w[1] && w[1] != w[2] && w[2] != w[0] {
                tris.push(w);
            }
        }
        Surface::build(points, &first, &tris)
    }

    fn build(points: &[[f32; 3]], first: &[u32], tris: &[[u32; 3]]) -> Surface {
        let at = |v: u32| Vec3A::from_array(points[first[v as usize] as usize]);
        let middle: Vec<Vec3A> = tris.iter().map(|t| (at(t[0]) + at(t[1]) + at(t[2])) / 3.0).collect();
        let mut order: Vec<u32> = (0..tris.len() as u32).collect();
        let mut kids: Vec<[u32; 2]> = Vec::new();
        let mut leaves: Vec<(u32, u32)> = Vec::new();
        if !order.is_empty() {
            split(&mut order, 0, &middle, &mut kids, &mut leaves);
        }
        let mut renumber = vec![u32::MAX; first.len()];
        let mut source = Vec::with_capacity(first.len());
        let mut sorted = Vec::with_capacity(tris.len());
        for &t in &order {
            let mut n = [0u32; 3];
            for k in 0..3 {
                let v = tris[t as usize][k] as usize;
                if renumber[v] == u32::MAX {
                    renumber[v] = source.len() as u32;
                    source.push(first[v]);
                }
                n[k] = renumber[v];
            }
            sorted.push(n);
        }
        let mut leaf_at = vec![0u32];
        let mut leaf_points: Vec<u32> = Vec::new();
        for &(start, count) in &leaves {
            let begin = leaf_points.len();
            for t in &sorted[start as usize..(start + count) as usize] {
                for &v in t {
                    if !leaf_points[begin..].contains(&v) {
                        leaf_points.push(v);
                    }
                }
            }
            leaf_at.push(leaf_points.len() as u32);
        }
        let mut ring_at = vec![0u32; source.len() + 1];
        for t in &sorted {
            for &v in t {
                ring_at[v as usize + 1] += 1;
            }
        }
        for i in 0..source.len() {
            ring_at[i + 1] += ring_at[i];
        }
        let mut cursor = ring_at.clone();
        let mut ring = vec![0u32; sorted.len() * 3];
        for (k, t) in sorted.iter().enumerate() {
            for &v in t {
                ring[cursor[v as usize] as usize] = k as u32;
                cursor[v as usize] += 1;
            }
        }
        let mut link_at = vec![0u32];
        let mut link: Vec<u32> = Vec::with_capacity(sorted.len() * 4);
        for v in 0..source.len() {
            let begin = link.len();
            for &r in &ring[ring_at[v] as usize..ring_at[v + 1] as usize] {
                for &w in &sorted[r as usize] {
                    if w as usize != v && !link[begin..].contains(&w) {
                        link.push(w);
                    }
                }
            }
            link_at.push(link.len() as u32);
        }
        let pos: Vec<Vec3A> = source.iter().map(|&i| Vec3A::from_array(points[i as usize])).collect();
        let nodes = kids.len();
        let mut s = Surface {
            from: pos.clone(),
            to: pos.clone(),
            pos,
            tris: sorted,
            source,
            ring_at,
            ring,
            link_at,
            link,
            lo: vec![Vec3A::ZERO; nodes],
            hi: vec![Vec3A::ZERO; nodes],
            kids,
            leaf_at,
            leaf_points,
            leaf_tris: leaves,
        };
        s.fit();
        s
    }

    pub fn aim(&mut self, points: &[[f32; 3]]) {
        std::mem::swap(&mut self.from, &mut self.to);
        for (q, &i) in self.to.iter_mut().zip(&self.source) {
            *q = Vec3A::from_array(points[i as usize]);
        }
    }

    pub fn hold_still(&mut self) {
        self.from.copy_from_slice(&self.to);
    }

    pub fn fit(&mut self) {
        for n in (0..self.kids.len()).rev() {
            let [a, b] = self.kids[n];
            if a & LEAF_BIT != 0 {
                let leaf = (a & !LEAF_BIT) as usize;
                let mut lo = Vec3A::splat(f32::MAX);
                let mut hi = Vec3A::splat(f32::MIN);
                for &v in &self.leaf_points[self.leaf_at[leaf] as usize..self.leaf_at[leaf + 1] as usize] {
                    lo = lo.min(self.pos[v as usize]);
                    hi = hi.max(self.pos[v as usize]);
                }
                self.lo[n] = lo;
                self.hi[n] = hi;
            } else {
                self.lo[n] = self.lo[a as usize].min(self.lo[b as usize]);
                self.hi[n] = self.hi[a as usize].max(self.hi[b as usize]);
            }
        }
    }

    pub fn place(&mut self, points: &[Vec3A]) {
        for (q, &i) in self.pos.iter_mut().zip(&self.source) {
            *q = points[i as usize];
        }
        self.from.copy_from_slice(&self.pos);
        self.to.copy_from_slice(&self.pos);
        self.fit();
    }

    pub fn sweep(&mut self, t: f32) {
        if t >= 1.0 {
            self.pos.copy_from_slice(&self.to);
        } else {
            for ((p, a), b) in self.pos.iter_mut().zip(&self.from).zip(&self.to) {
                *p = *a + (*b - *a) * t;
            }
        }
        self.fit();
    }

    pub fn inside(&self, p: Vec3A) -> bool {
        [Vec3A::new(0.48, 0.60, 0.64), Vec3A::new(-0.64, 0.48, -0.60)].into_iter().any(|d| {
            let mut turns = 0;
            self.ray(p, d, 4.0, |t, _, _| turns += if self.face(t).dot(d) > 0.0 { 1 } else { -1 });
            turns > 0
        })
    }

    pub fn sure(&self, p: Vec3A, near: &Near) -> (f32, Vec3A) {
        let (sd, n) = self.signed(p, near);
        if sd < -DOUBT && !self.inside(p) {
            (-sd, -n)
        } else {
            (sd, n)
        }
    }

    pub fn travel_in(&self, lo: Vec3A, hi: Vec3A) -> f32 {
        let mut far = 0.0f32;
        for (a, b) in self.from.iter().zip(&self.to) {
            if b.cmpge(lo).all() && b.cmple(hi).all() {
                far = far.max(a.distance_squared(*b));
            }
        }
        far.sqrt()
    }

    #[inline]
    fn gap2(&self, n: u32, p: Vec3A) -> f32 {
        let n = n as usize;
        (self.lo[n] - p).max(p - self.hi[n]).max(Vec3A::ZERO).length_squared()
    }

    #[inline]
    fn test(&self, tri: u32, p: Vec3A, best: &mut Near) {
        let t = self.tris[tri as usize];
        let (a, b, c) = (self.pos[t[0] as usize], self.pos[t[1] as usize], self.pos[t[2] as usize]);
        let (w, feature) = closest_on_triangle(p, a, b, c);
        let q = a * w[0] + b * w[1] + c * w[2];
        let d = q.distance_squared(p);
        if d < best.dist2 {
            *best = Near { tri, point: q, bary: w, dist2: d, feature };
        }
    }

    pub fn nearest_from(&self, p: Vec3A, reach: f32, corner: u32, trust: f32) -> Option<Near> {
        let near = self.walk(p, corner)?;
        if near.dist2 < trust * trust {
            return Some(near);
        }
        self.nearest(p, reach, near.tri)
    }

    pub fn nearest(&self, p: Vec3A, reach: f32, hint: u32) -> Option<Near> {
        self.nearest_but(p, reach, hint, |_| false)
    }

    pub fn nearest_but(&self, p: Vec3A, reach: f32, hint: u32, skip: impl Fn(u32) -> bool) -> Option<Near> {
        if self.kids.is_empty() {
            return None;
        }
        let mut best = Near { tri: u32::MAX, point: p, bary: [1.0, 0.0, 0.0], dist2: reach * reach, feature: Feature::Face };
        if (hint as usize) < self.tris.len() {
            self.test(hint, p, &mut best);
        }
        let mut stack = [(0u32, 0.0f32); 64];
        let mut top = 1;
        stack[0] = (0, self.gap2(0, p));
        while top > 0 {
            top -= 1;
            let (n, d) = stack[top];
            if d >= best.dist2 {
                continue;
            }
            let [a, b] = self.kids[n as usize];
            if a & LEAF_BIT != 0 {
                let (start, count) = self.leaf_tris[(a & !LEAF_BIT) as usize];
                for t in start..start + count {
                    if !skip(t) {
                        self.test(t, p, &mut best);
                    }
                }
                continue;
            }
            let (da, db) = (self.gap2(a, p), self.gap2(b, p));
            let (close, far) = if da <= db { ((a, da), (b, db)) } else { ((b, db), (a, da)) };
            if far.1 < best.dist2 {
                stack[top] = far;
                top += 1;
            }
            if close.1 < best.dist2 {
                stack[top] = close;
                top += 1;
            }
        }
        (best.tri != u32::MAX).then_some(best)
    }

    pub fn corner_near(&self, near: &Near) -> u32 {
        let k = (0..3).max_by(|a, b| near.bary[*a].total_cmp(&near.bary[*b])).unwrap_or(0);
        self.tris[near.tri as usize][k]
    }

    pub fn climb(&self, p: Vec3A, from: u32) -> (u32, f32) {
        let mut at = from;
        let mut best = self.pos[at as usize].distance_squared(p);
        for _ in 0..24 {
            let here = at;
            for &w in &self.link[self.link_at[here as usize] as usize..self.link_at[here as usize + 1] as usize] {
                let d = self.pos[w as usize].distance_squared(p);
                if d < best {
                    best = d;
                    at = w;
                }
            }
            if at == here {
                break;
            }
        }
        (at, best)
    }

    pub fn above(&self, v: u32, p: Vec3A) -> f32 {
        let d = p - self.pos[v as usize];
        let mut least = f32::INFINITY;
        for &t in self.ring_of(v) {
            let n = self.face(t);
            let l = n.length();
            if l > 1e-12 {
                least = least.min(d.dot(n) / l);
            }
        }
        least
    }

    pub fn walk(&self, p: Vec3A, from: u32) -> Option<Near> {
        self.ring_near(p, self.climb(p, from).0)
    }

    pub fn ring_near(&self, p: Vec3A, v: u32) -> Option<Near> {
        let mut best = Near { tri: u32::MAX, point: p, bary: [1.0, 0.0, 0.0], dist2: f32::INFINITY, feature: Feature::Face };
        for &t in self.ring_of(v) {
            self.test(t, p, &mut best);
        }
        if best.tri == u32::MAX {
            return None;
        }
        let mut been = [v, u32::MAX, u32::MAX, u32::MAX, u32::MAX, u32::MAX];
        for k in 1..been.len() {
            let t = self.tris[best.tri as usize];
            let to = match best.feature {
                Feature::Face => break,
                Feature::Corner(c) => t[c as usize],
                Feature::Side(c) => {
                    let (a, b) = (t[c as usize], t[(c as usize + 1) % 3]);
                    if been.contains(&a) { b } else { a }
                }
            };
            if been.contains(&to) {
                break;
            }
            been[k] = to;
            for &r in self.ring_of(to) {
                self.test(r, p, &mut best);
            }
        }
        Some(best)
    }

    pub fn face(&self, tri: u32) -> Vec3A {
        let t = self.tris[tri as usize];
        let a = self.pos[t[0] as usize];
        (self.pos[t[1] as usize] - a).cross(self.pos[t[2] as usize] - a)
    }

    pub fn ring_of(&self, v: u32) -> &[u32] {
        &self.ring[self.ring_at[v as usize] as usize..self.ring_at[v as usize + 1] as usize]
    }

    pub fn corner_normal(&self, v: u32) -> Vec3A {
        let p = self.pos[v as usize];
        let mut sum = Vec3A::ZERO;
        for &r in self.ring_of(v) {
            let t = self.tris[r as usize];
            let k = t.iter().position(|&i| i == v).unwrap_or(0);
            let e1 = self.pos[t[(k + 1) % 3] as usize] - p;
            let e2 = self.pos[t[(k + 2) % 3] as usize] - p;
            let n = e1.cross(e2);
            let s = n.length();
            if s > 1e-20 {
                sum += n * (s.atan2(e1.dot(e2)) / s);
            }
        }
        sum.normalize_or_zero()
    }

    pub fn normal(&self, near: &Near) -> Vec3A {
        let face = self.face(near.tri).normalize_or_zero();
        let t = self.tris[near.tri as usize];
        let n = match near.feature {
            Feature::Face => face,
            Feature::Corner(k) => self.corner_normal(t[k as usize]),
            Feature::Side(k) => {
                let (a, b) = (t[k as usize], t[(k as usize + 1) % 3]);
                let mut sum = face;
                for &r in self.ring_of(a) {
                    if r != near.tri && self.tris[r as usize].contains(&b) {
                        sum += self.face(r).normalize_or_zero();
                    }
                }
                sum.normalize_or_zero()
            }
        };
        if n == Vec3A::ZERO {
            face
        } else {
            n
        }
    }

    pub fn signed(&self, p: Vec3A, near: &Near) -> (f32, Vec3A) {
        let d = near.dist2.sqrt();
        let out = p - near.point;
        if d < 2.0e-5 {
            let n = self.normal(near);
            return (out.dot(n), n);
        }
        let t = self.tris[near.tri as usize];
        let (v, other) = match near.feature {
            Feature::Face => {
                let side = if out.dot(self.face(near.tri)) >= 0.0 { 1.0 } else { -1.0 };
                return (d * side, out * (side / d));
            }
            Feature::Corner(k) => (t[k as usize], None),
            Feature::Side(k) => (t[k as usize], Some(t[(k as usize + 1) % 3])),
        };
        let (mut above, mut below) = (false, false);
        for &r in self.ring_of(v) {
            if other.is_none_or(|w| self.tris[r as usize].contains(&w)) {
                let s = out.dot(self.face(r));
                above |= s > 0.0;
                below |= s < 0.0;
            }
        }
        if above != below {
            let side = if above { 1.0 } else { -1.0 };
            return (d * side, out * (side / d));
        }
        let n = self.normal(near);
        if out.dot(n) >= 0.0 {
            (d, out / d)
        } else {
            (-d, -out / d)
        }
    }

    pub fn at_border(&self, near: &Near) -> bool {
        let t = self.tris[near.tri as usize];
        let open = |a: u32, b: u32| self.ring_of(a).iter().filter(|&&r| self.tris[r as usize].contains(&b)).count() < 2;
        match near.feature {
            Feature::Face => false,
            Feature::Side(k) => open(t[k as usize], t[(k as usize + 1) % 3]),
            Feature::Corner(k) => {
                let v = t[k as usize];
                self.ring_of(v).iter().any(|&r| self.tris[r as usize].iter().any(|&w| w != v && open(v, w)))
            }
        }
    }

    pub fn motion(&self, near: &Near) -> Vec3A {
        let t = self.tris[near.tri as usize];
        let d = |k: usize| (self.to[t[k] as usize] - self.from[t[k] as usize]) * near.bary[k];
        d(0) + d(1) + d(2)
    }

    pub fn ray(&self, o: Vec3A, d: Vec3A, reach: f32, mut hit: impl FnMut(u32, f32, [f32; 3])) {
        if self.kids.is_empty() {
            return;
        }
        let small = Vec3A::splat(1e-9);
        let inv = Vec3A::ONE / Vec3A::select(d.abs().cmplt(small), small, d);
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let n = stack[top] as usize;
            let t1 = (self.lo[n] - o) * inv;
            let t2 = (self.hi[n] - o) * inv;
            let enter = t1.min(t2).max_element().max(0.0);
            let leave = t1.max(t2).min_element().min(reach);
            if enter > leave + 1e-6 {
                continue;
            }
            let [a, b] = self.kids[n];
            if a & LEAF_BIT == 0 {
                stack[top] = b;
                stack[top + 1] = a;
                top += 2;
                continue;
            }
            let (start, count) = self.leaf_tris[(a & !LEAF_BIT) as usize];
            for k in start..start + count {
                let t = self.tris[k as usize];
                let p0 = self.pos[t[0] as usize];
                let e1 = self.pos[t[1] as usize] - p0;
                let e2 = self.pos[t[2] as usize] - p0;
                let p = d.cross(e2);
                let det = e1.dot(p);
                if det.abs() < 1e-16 {
                    continue;
                }
                let s = o - p0;
                let u = s.dot(p) / det;
                let q = s.cross(e1);
                let v = d.dot(q) / det;
                let far = e2.dot(q) / det;
                if u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001 && far >= 0.0 && far <= reach {
                    hit(k, far, [1.0 - u - v, u, v]);
                }
            }
        }
    }
}
