use glam::{Mat3A, Vec3A};

use crate::grab::{fall, flood};
use crate::sheet::{Drawn, Sheet};
use crate::solve::Solver;
use crate::surface::{closest_on_triangle, Surface};
use crate::Fabric;

pub(crate) const CLEAR: f32 = 0.0005;
const LEAN: f32 = 0.02;
const REACH: f32 = 0.03;
const OVER: f32 = 0.012;
const OVER_GAP: f32 = 0.0003;
const FAR: f32 = 0.3;
const EASY: f32 = 0.0025;
const NEXT: f32 = 0.005;

pub(crate) struct Piece {
    pub sheet: Sheet,
    pub drawn: Drawn,
    pub fabric: Fabric,
    pub layer: u8,
    pub x: Vec<Vec3A>,
    pub v: Vec<Vec3A>,
    pub target: Vec<Vec3A>,
    pub target_from: Vec<Vec3A>,
    pub turn: Vec<Mat3A>,
    pub turn_from: Vec<Mat3A>,
    pub probe0: Vec<Mat3A>,
    pub n0: Vec<Vec3A>,
    pub normal: Vec<Vec3A>,
    pub gram: Vec<Mat3A>,
    pub size: Vec<f32>,
    pub frame: Vec<Mat3A>,
    pub ring_at: Vec<u32>,
    pub ring: Vec<u32>,
    pub full: Vec<Vec3A>,
    pub full_n: Vec<Vec3A>,
    pub lift: Vec<Vec3A>,
    pub hint: Vec<u32>,
    pub slack: Vec<f32>,
    pub last: Vec<Vec3A>,
    pub out: Vec<[f32; 3]>,
    pub out_n: Vec<[f32; 3]>,
}

fn basis(a: Vec3A, b: Vec3A, c: Vec3A) -> Option<Mat3A> {
    let t = (b - a).try_normalize()?;
    let n = t.cross(c - a).try_normalize()?;
    Some(Mat3A::from_cols(t, n.cross(t), n))
}

#[inline]
pub(crate) fn outer(a: Vec3A, b: Vec3A) -> Mat3A {
    Mat3A::from_cols(a * b.x, a * b.y, a * b.z)
}

impl Piece {
    pub fn new(sheet: Sheet, drawn: Drawn, fabric: Fabric, layer: u8) -> Piece {
        let n = sheet.rest.len();
        let mut ring_at = vec![0u32; n + 1];
        for e in &sheet.edges {
            ring_at[e[0] as usize + 1] += 1;
            ring_at[e[1] as usize + 1] += 1;
        }
        for i in 0..n {
            ring_at[i + 1] += ring_at[i];
        }
        let mut next = ring_at.clone();
        let mut ring = vec![0u32; sheet.edges.len() * 2];
        for e in &sheet.edges {
            for (a, b) in [(e[0], e[1]), (e[1], e[0])] {
                ring[next[a as usize] as usize] = b;
                next[a as usize] += 1;
            }
        }
        let rest_at = |i: u32| {
            let w = drawn.to_weld[i as usize];
            drawn.rest[w as usize]
        };
        let probe0 = sheet.probe.iter().map(|p| basis(rest_at(p[0]), rest_at(p[1]), rest_at(p[2])).unwrap_or(Mat3A::IDENTITY).transpose()).collect();
        let sources = drawn.to_weld.len();
        let mut p = Piece {
            x: sheet.rest.clone(),
            v: vec![Vec3A::ZERO; n],
            target: sheet.rest.clone(),
            target_from: sheet.rest.clone(),
            turn: vec![Mat3A::IDENTITY; n],
            turn_from: vec![Mat3A::IDENTITY; n],
            probe0,
            n0: vec![Vec3A::ZERO; n],
            normal: vec![Vec3A::ZERO; n],
            gram: vec![Mat3A::IDENTITY; n],
            size: vec![0.0; n],
            frame: vec![Mat3A::IDENTITY; n],
            ring_at,
            ring,
            full: drawn.rest.clone(),
            full_n: drawn.rest_n.clone(),
            lift: vec![Vec3A::ZERO; drawn.rest.len()],
            hint: vec![u32::MAX; drawn.rest.len()],
            slack: vec![0.0; drawn.rest.len()],
            last: vec![Vec3A::ZERO; drawn.rest.len()],
            out: vec![[0.0; 3]; sources],
            out_n: vec![[0.0; 3]; sources],
            sheet,
            drawn,
            fabric,
            layer,
        };
        p.face_normals();
        p.n0 = p.normal.clone();
        for i in 0..n {
            let mut g = Mat3A::ZERO;
            let mut l2 = 0.0f32;
            let ring = p.ring_of(i);
            for &j in ring {
                let e = p.sheet.rest[j as usize] - p.sheet.rest[i];
                g += outer(e, e);
                l2 += e.length_squared();
            }
            let s = (l2 / ring.len().max(1) as f32).max(1e-8);
            g += outer(p.n0[i], p.n0[i]) * s + Mat3A::IDENTITY * (s * LEAN);
            p.gram[i] = g.inverse();
            p.size[i] = s;
        }
        p.frames();
        p.embed(&[]);
        p.publish();
        p
    }

    pub fn ring_of(&self, i: usize) -> &[u32] {
        &self.ring[self.ring_at[i] as usize..self.ring_at[i + 1] as usize]
    }

    pub fn face_normals(&mut self) {
        self.normal.fill(Vec3A::ZERO);
        for t in &self.sheet.tris {
            let a = self.x[t[0] as usize];
            let n = (self.x[t[1] as usize] - a).cross(self.x[t[2] as usize] - a);
            for &i in t {
                self.normal[i as usize] += n;
            }
        }
        for (n, (r, n0)) in self.normal.iter_mut().zip(self.turn.iter().zip(&self.n0)) {
            *n = n.try_normalize().unwrap_or(*r * *n0);
        }
    }

    pub fn aim(&mut self, points: &[[f32; 3]]) {
        std::mem::swap(&mut self.target, &mut self.target_from);
        std::mem::swap(&mut self.turn, &mut self.turn_from);
        let at = |i: u32| Vec3A::from_array(points[i as usize]);
        for (i, p) in self.sheet.probe.iter().enumerate() {
            let (a, b, c) = (at(p[0]), at(p[1]), at(p[2]));
            self.target[i] = a;
            self.turn[i] = basis(a, b, c).map_or(self.turn_from[i], |f| f * self.probe0[i]);
        }
    }

    pub fn carry(&mut self, x: &[Vec3A]) {
        for i in 0..self.x.len() {
            self.x[i] = self.target[i] + self.turn[i] * (self.turn_from[i].transpose() * (x[i] - self.target_from[i]));
        }
        self.v.fill(Vec3A::ZERO);
    }

    pub fn jump(&self) -> f32 {
        self.target.iter().zip(&self.target_from).map(|(a, b)| a.distance_squared(*b)).fold(0.0, f32::max).sqrt()
    }

    pub fn still(&mut self) {
        self.target_from.copy_from_slice(&self.target);
        self.turn_from.copy_from_slice(&self.turn);
    }

    pub fn sound(&self) -> bool {
        self.x.iter().zip(&self.v).zip(&self.target).all(|((x, v), t)| x.is_finite() && v.is_finite() && x.distance_squared(*t) < 4.0)
    }

    pub fn frames(&mut self) {
        self.face_normals();
        for i in 0..self.x.len() {
            let s = self.size[i];
            let mut m = outer(self.normal[i], self.n0[i]) * s + self.turn[i] * (s * LEAN);
            for &j in &self.ring[self.ring_at[i] as usize..self.ring_at[i + 1] as usize] {
                m += outer(self.x[j as usize] - self.x[i], self.sheet.rest[j as usize] - self.sheet.rest[i]);
            }
            self.frame[i] = m * self.gram[i];
        }
    }

    pub fn embed(&mut self, goal: &[[f32; 3]]) {
        let shift: Vec<Vec3A> = self.x.iter().zip(&self.frame).zip(&self.sheet.rest).map(|((x, f), r)| *x - *f * *r).collect();
        let d = &self.drawn;
        for i in 0..d.rest.len() {
            let (b, w) = (d.bind[i], d.share[i]);
            let mut f = self.frame[b[0] as usize] * w[0];
            let mut t = shift[b[0] as usize] * w[0];
            for k in 1..3 {
                if w[k] > 0.0 {
                    f += self.frame[b[k] as usize] * w[k];
                    t += shift[b[k] as usize] * w[k];
                }
            }
            self.full[i] = f * d.rest[i] + t;
            self.full_n[i] = f * d.rest_n[i];
        }
        if goal.len() == d.to_weld.len() {
            for (i, h) in d.hold.iter().enumerate() {
                if *h > 0.9 {
                    let g = Vec3A::from_array(goal[d.first[i] as usize]);
                    self.full[i] = self.full[i].lerp(g, ((h - 0.9) * 10.0).min(1.0));
                }
            }
        }
    }

    pub fn clear(&mut self, body: &Surface, solver: &Solver, under: &[&Surface], ground: Option<f32>) -> (u32, f32) {
        self.lift.fill(Vec3A::ZERO);
        if !under.is_empty() {
            for &i in &self.drawn.tested {
                let i = i as usize;
                let b = self.drawn.bind[i][0] as usize;
                if solver.close[b] {
                    let (p, out) = (self.full[i], self.normal[b]);
                    let mut far = 0.0f32;
                    for s in under {
                        s.ray(p, out, OVER, |_, d, _| far = far.max(d));
                    }
                    if far > 0.0 {
                        self.lift[i] = out * (far + OVER_GAP);
                        self.full[i] += self.lift[i];
                    }
                }
            }
        }
        let (mut left, mut deepest) = (0, 0.0f32);
        let mut check = |p: &mut Piece, i: usize| {
            let under = p.clear_point(i, body, solver);
            if under > 0.0 {
                left += 1;
                deepest = deepest.max(under);
            }
        };
        for k in 0..self.drawn.tested.len() {
            check(self, self.drawn.tested[k] as usize);
        }
        for k in 0..self.drawn.riders.len() {
            let (i, c, w) = self.drawn.riders[k];
            let i = i as usize;
            let l = self.lift[c[0] as usize] * w[0] + self.lift[c[1] as usize] * w[1] + self.lift[c[2] as usize] * w[2];
            if l == Vec3A::ZERO && !self.drawn.bind[i].iter().any(|&b| solver.mixed[b as usize]) && c.iter().all(|&j| self.slack[j as usize] > EASY) {
                self.slack[i] = 0.0;
                continue;
            }
            self.full[i] += l;
            check(self, i);
            self.lift[i] += l;
        }
        if let Some(y) = ground {
            for p in &mut self.full {
                p.y = p.y.max(y);
            }
        }
        (left, deepest)
    }

    fn clear_point(&mut self, i: usize, body: &Surface, solver: &Solver) -> f32 {
        let p = self.full[i];
        let moved = p - self.last[i];
        self.last[i] = p;
        let hint = self.hint[i];
        crate::bench::tally(0);
        let mut tri = u32::MAX;
        let mut known = None;
        if (hint as usize) < body.pos.len() {
            let bind = self.drawn.bind[i];
            let t = &solver.touch[bind[0] as usize];
            let mixed = bind.iter().any(|&b| solver.mixed[b as usize]);
            let alone = |tri: u32| !mixed && (t.tri == u32::MAX || body.face(tri).dot(t.n) > 0.0);
            tri = body.ring_of(hint)[0];
            if self.slack[i] > 0.0 {
                self.slack[i] -= 1.3 * (moved - (body.to[hint as usize] - body.from[hint as usize])).length();
                if self.slack[i] > 0.0 && alone(tri) {
                    return 0.0;
                }
            }
            crate::bench::tally(1);
            if mixed {
                crate::bench::tally(2);
            }
            let (v, d2) = body.climb(p, hint);
            self.hint[i] = v;
            let high = body.above(v, p);
            let alone = alone(body.ring_of(v)[0]);
            if high > EASY && d2.sqrt() < high + EASY && alone {
                self.slack[i] = high - 0.5 * EASY;
                return 0.0;
            }
            let near = body.ring_near(p, v);
            tri = near.map_or(u32::MAX, |near| near.tri);
            known = near.filter(|near| alone && near.dist2 < NEXT * NEXT);
        }
        let Some(near) = known.or_else(|| body.nearest(p, REACH, tri)).or_else(|| body.nearest(p, FAR, tri)) else {
            self.slack[i] = 0.0;
            return 0.0;
        };
        self.hint[i] = body.corner_near(&near);
        crate::bench::tally(3);
        let (mut sd, mut n) = body.sure(p, &near);
        self.slack[i] = sd - CLEAR;
        if sd >= CLEAR {
            return 0.0;
        }
        crate::bench::tally(4);
        let mut best = (sd, p);
        let mut q = p;
        let mut tri = near.tri;
        for _ in 0..6 {
            q += n * (CLEAR - sd);
            let Some(near) = body.nearest(q, REACH, tri) else {
                best = (CLEAR, q);
                break;
            };
            (sd, n) = body.sure(q, &near);
            tri = near.tri;
            if sd > best.0 {
                best = (sd, q);
            }
            if sd >= CLEAR * 0.5 {
                break;
            }
        }
        self.lift[i] += best.1 - p;
        self.full[i] = best.1;
        (-best.0).max(0.0)
    }

    pub fn publish(&mut self) {
        for n in &mut self.full_n {
            *n = n.normalize_or(Vec3A::Y);
        }
        for ((o, n), &w) in self.out.iter_mut().zip(&mut self.out_n).zip(&self.drawn.to_weld) {
            *o = self.full[w as usize].to_array();
            *n = self.full_n[w as usize].to_array();
        }
    }
}

impl Piece {
    pub fn anchor(&self, triangle: usize, at: Vec3A) -> Option<([u32; 3], [f32; 3])> {
        let t = *self.drawn.corners.get(triangle)?;
        let (w, _) = closest_on_triangle(at, self.full[t[0] as usize], self.full[t[1] as usize], self.full[t[2] as usize]);
        let k = if w[0] >= w[1] && w[0] >= w[2] { 0 } else if w[1] >= w[2] { 1 } else { 2 };
        let i = t[k] as usize;
        let (mut b, mut s) = (self.drawn.bind[i], self.drawn.share[i]);
        let top = if s[0] >= s[1] && s[0] >= s[2] { 0 } else if s[1] >= s[2] { 1 } else { 2 };
        b.swap(0, top);
        s.swap(0, top);
        Some((b, s))
    }

    pub fn patch(&self, at: Vec3A, radius: f32) -> Vec<(u32, f32)> {
        let mut best = (f32::INFINITY, 0);
        for (i, p) in self.full.iter().enumerate() {
            let d = p.distance_squared(at);
            if d < best.0 {
                best = (d, i);
            }
        }
        if best.0.is_infinite() {
            return Vec::new();
        }
        let mut reached = vec![false; self.x.len()];
        for (i, _) in flood(self, self.drawn.bind[best.1], at, radius) {
            reached[i as usize] = true;
            for &j in self.ring_of(i as usize) {
                reached[j as usize] = true;
            }
        }
        let mut out = Vec::new();
        for (i, &w) in self.drawn.to_weld.iter().enumerate() {
            let d = self.full[w as usize].distance(at);
            if d < radius && self.drawn.bind[w as usize].iter().all(|&b| reached[b as usize]) {
                out.push((i as u32, fall(d, radius)));
            }
        }
        out
    }

    pub fn restore(&mut self, s: &[[f32; 3]]) {
        if s.iter().flatten().any(|v| !v.is_finite()) {
            return;
        }
        let n = self.x.len();
        if s.len() == n * 2 {
            for i in 0..n {
                self.x[i] = Vec3A::from_array(s[i]);
                self.v[i] = Vec3A::from_array(s[n + i]);
            }
        } else if s.len() == self.out.len() {
            for (i, p) in self.sheet.probe.iter().enumerate() {
                self.x[i] = Vec3A::from_array(s[p[0] as usize]);
                self.v[i] = Vec3A::ZERO;
            }
        } else {
            return;
        }
        self.frames();
        self.embed(&[]);
    }
}
