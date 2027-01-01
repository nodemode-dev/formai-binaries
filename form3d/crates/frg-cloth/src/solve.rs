use glam::{Mat3A, Vec3A};

use crate::grab::Grab;
use crate::piece::{outer, Piece, CLEAR};
use crate::surface::Surface;

const PIN: f32 = 0.98;
const STIFF_MAX: f32 = 1200.0;
const STIFF_MIN: f32 = 120.0;
const LIMIT_STIFF: f32 = 5000.0;
const BUCKLE: f32 = 0.25;
const BEND_COARSE: f32 = 10.0;
const BEND_FLOOR: f32 = 1.5e-4;
const LAPLACE: f32 = 0.577 * 6.0;
const HOME: f32 = 9.0;
const HOME_HELD: f32 = 60.0;
const SETTLED: f32 = 0.85;
const DRAG: f32 = 11.0;
const LOOK: f32 = 0.03;
const SLACK: f32 = 0.006;
const CONTACT: f32 = 30.0;
const CONTACT_STIFF: f32 = 4000.0;
const CUT: f32 = 0.9;
const LONG: f32 = 0.004;
const STRANGE: f32 = 0.15;
const THROUGH: f32 = 0.008;
const THROUGH_LOOK: f32 = 0.06;
const MEET: f32 = 0.03;
const TRUST: f32 = 0.020;
const LOST: f32 = 0.03;
const MEET_NEAR: f32 = 0.022;
const FACING: f32 = 0.03;
const OTHER: f32 = 0.10;
const LAYER_CUT: f32 = 0.4;
const CREEP: f32 = 0.0002;
const LAYER_LOOK: f32 = 0.02;
const LAYER_GAP: f32 = 0.0003;
const FOLD_LOOK: f32 = 0.01;
const PUSH_MAX: f32 = 0.004;
const STAY: f32 = 0.0003;
const CUSHION: f32 = 0.0025;
const CUSHION_RATE: f32 = 3.0;
const GRIP: f32 = 150.0;
const GRIP_MAX: f32 = 40.0;
const STILL: f32 = 0.003;


pub(crate) struct Spring {
    pub a: u32,
    pub b: u32,
    pub rest: f32,
    pub k: f32,
    pub give: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct Touch {
    pub n: Vec3A,
    pub vel: Vec3A,
    pub sd: f32,
    pub want: f32,
    pub tri: u32,
    pub corner: u32,
    pub on: bool,
    pub seen: bool,
}

const AWAY: Touch = Touch { n: Vec3A::ZERO, vel: Vec3A::ZERO, sd: LOOK, want: 0.0, tri: u32::MAX, corner: 0, on: false, seen: false };

pub(crate) struct Solver {
    pub springs: Vec<Spring>,
    pub mass: Vec<f32>,
    pub gap: Vec<f32>,
    pub pinned: Vec<bool>,
    pub touch: Vec<Touch>,
    pub close: Vec<bool>,
    pub mixed: Vec<bool>,
    pub free: Vec<f32>,
    lost: Vec<u32>,
    beat: u32,
    own: Vec<u32>,
    bend: Vec<f32>,
    lap: Vec<f32>,
    lap0: Vec<Vec3A>,
    home: Vec<f32>,
    t0: Vec<Mat3A>,
    load: Vec<f32>,
    skip: Vec<f32>,
    hints: Vec<u32>,
    room: Vec<(f32, Vec3A, Vec3A)>,
    kb: Vec<f32>,
    pull: Vec<(f32, Vec3A)>,
    diag: Vec<Mat3A>,
    pre: Vec<Mat3A>,
    dv: Vec<Vec3A>,
    r: Vec<Vec3A>,
    z: Vec<Vec3A>,
    p: Vec<Vec3A>,
    q: Vec<Vec3A>,
    s: Vec<Vec3A>,
}

pub(crate) struct Step<'a> {
    pub body: &'a Surface,
    pub h: f32,
    pub to: f32,
    pub frame: f32,
    pub travel: f32,
    pub gravity: Vec3A,
    pub wind: Vec3A,
    pub iterations: u32,
    pub ground: Option<f32>,
    pub self_contact: bool,
    pub rest: &'a [Vec3A],
}

pub(crate) struct Other {
    pub layer: u8,
    pub surface: Surface,
    pub sheet: Vec<u32>,
    pub depth: Vec<f32>,
    pub held: Vec<bool>,
    pub v: Vec<Vec3A>,
    pub friction: f32,
}

fn rotation(f: &Mat3A, n: Vec3A, t0: &Mat3A) -> Mat3A {
    let t = *f * t0.x_axis;
    let t = (t - n * n.dot(t)).try_normalize().unwrap_or_else(|| n.any_orthonormal_vector());
    Mat3A::from_cols(t, n.cross(t), n) * t0.transpose()
}

impl Solver {
    pub fn new(p: &Piece, body: &Surface) -> Solver {
        let n = p.x.len();
        let s = &p.sheet;
        let warp: Vec<Vec3A> = p.n0.iter().map(|n| (Vec3A::Y - *n * n.y).try_normalize().unwrap_or_else(|| n.any_orthonormal_vector())).collect();
        let springs = s
            .edges
            .iter()
            .map(|e| {
                let (a, b) = (e[0] as usize, e[1] as usize);
                let d = s.rest[b] - s.rest[a];
                let rest = d.length().max(1e-5);
                let along = (d / rest).dot((warp[a] + warp[b]).try_normalize().unwrap_or(Vec3A::Y));
                let bias = 4.0 * along * along * (1.0 - along * along).max(0.0);
                let k = p.fabric.stretch.min(STIFF_MAX) * (1.0 - bias) + (4.0 * p.fabric.shear).min(STIFF_MAX) * bias;
                Spring { a: e[0], b: e[1], rest, k: k.max(STIFF_MIN), give: p.fabric.give() * (1.0 + bias) }
            })
            .collect();
        let stiff = p.fabric.bend * 1e-6 * BEND_COARSE + BEND_FLOOR;
        let lap: Vec<f32> = (0..n).map(|i| LAPLACE / p.ring_of(i).len().max(1) as f32).collect();
        let lap0 = (0..n).map(|i| p.ring_of(i).iter().map(|&j| s.rest[j as usize] - s.rest[i]).sum::<Vec3A>() * lap[i]).collect();
        let gap = (0..n)
            .map(|i| {
                let most = s.depth[i] + 2.0 * CLEAR + p.size[i] * 2.0;
                match body.nearest(s.rest[i], LOOK, u32::MAX) {
                    Some(near) => body.signed(s.rest[i], &near).0.clamp(2.0 * CLEAR, most),
                    None => most,
                }
            })
            .collect();
        Solver {
            springs,
            mass: s.area.iter().map(|a| a * p.fabric.gsm * 0.001).collect(),
            bend: s.area.iter().map(|a| stiff / a).collect(),
            lap,
            lap0,
            gap,
            pinned: s.hold.iter().map(|h| *h >= PIN).collect(),
            home: s.hold.iter().map(|h| HOME + HOME_HELD * h / (1.02 - h)).collect(),
            t0: (0..n).map(|i| Mat3A::from_cols(warp[i], p.n0[i].cross(warp[i]), p.n0[i])).collect(),
            touch: vec![AWAY; n],
            close: vec![false; n],
            mixed: vec![false; n],
            free: vec![0.0; n],
            lost: Vec::new(),
            beat: 0,
            own: s.rest.iter().map(|q| body.nearest(*q, 1.0, 0).map_or(0, |near| body.corner_near(&near))).collect(),
            load: vec![0.0; n],
            skip: vec![0.0; n],
            hints: vec![u32::MAX; n],
            room: vec![(LOOK, Vec3A::ZERO, Vec3A::ZERO); n],
            kb: vec![0.0; n],
            pull: vec![(0.0, Vec3A::ZERO); s.edges.len()],
            diag: vec![Mat3A::ZERO; n],
            pre: vec![Mat3A::ZERO; n],
            dv: vec![Vec3A::ZERO; n],
            r: vec![Vec3A::ZERO; n],
            z: vec![Vec3A::ZERO; n],
            p: vec![Vec3A::ZERO; n],
            q: vec![Vec3A::ZERO; n],
            s: vec![Vec3A::ZERO; n],
        }
    }

    pub fn forget(&mut self) {
        self.skip.fill(0.0);
        self.free.fill(0.0);
        self.load.fill(0.0);
        self.touch.fill(AWAY);
    }

    pub fn lift(&mut self, x: &mut [Vec3A], body: &Surface) {
        for (i, x) in x.iter_mut().enumerate() {
            for _ in 0..3 {
                let Some(near) = body.nearest(*x, LOOK, self.touch[i].tri) else { break };
                let (sd, n) = body.signed(*x, &near);
                self.touch[i].tri = near.tri;
                self.touch[i].corner = body.corner_near(&near);
                if sd >= self.gap[i] {
                    break;
                }
                *x += n * (self.gap[i] - sd);
            }
        }
    }

    pub fn measure(&mut self, p: &Piece, body: &Surface) {
        for (i, x) in p.x.iter().enumerate() {
            let hint = if self.touch[i].tri == u32::MAX { u32::MAX } else { body.walk(*x, self.touch[i].corner).map_or(u32::MAX, |near| near.tri) };
            self.free[i] = match body.nearest(*x, TRUST, hint) {
                Some(near) => {
                    self.touch[i].tri = near.tri;
                    self.touch[i].corner = body.corner_near(&near);
                    let (sd, n, clear) = body.sure(*x, &near);
                    self.touch[i].n = n;
                    if clear { sd } else { 0.0 }
                }
                None if body.inside(*x) => 0.0,
                None => TRUST,
            };
        }
    }

    pub fn slide(&self, p: &Piece, body: &Surface) -> f32 {
        let mut far = 0.0f32;
        for (i, t) in self.touch.iter().enumerate() {
            if t.tri != u32::MAX {
                let c = t.corner as usize;
                far = far.max((body.to[c] - body.from[c]).distance_squared(p.target[i] - p.target_from[i]));
            }
        }
        far.sqrt()
    }

    pub fn meet(&mut self, p: &Piece, body: &Surface, rest: &[Vec3A], rest_n: &[Vec3A]) {
        self.mixed.fill(false);
        let there: Vec<Vec3A> = p.x.iter().zip(p.target.iter().zip(&p.target_from)).map(|(x, (to, from))| *x + (*to - *from)).collect();
        let (mut lo, mut hi) = (Vec3A::splat(f32::MAX), Vec3A::splat(f32::MIN));
        for q in &there {
            lo = lo.min(*q);
            hi = hi.max(*q);
        }
        lo -= MEET;
        hi += MEET;
        let size = ((hi - lo) / MEET).floor().min(Vec3A::splat(127.0));
        let (nx, ny, nz) = (size.x as usize + 1, size.y as usize + 1, size.z as usize + 1);
        let cell = |q: Vec3A| {
            let c = ((q - lo) / MEET).floor().clamp(Vec3A::ZERO, size);
            (c.x as usize, c.y as usize, c.z as usize)
        };
        let mut head = vec![u32::MAX; nx * ny * nz];
        let mut next = vec![u32::MAX; p.x.len()];
        for (i, q) in there.iter().enumerate() {
            let (x, y, z) = cell(*q);
            let c = x + nx * (y + ny * z);
            next[i] = head[c];
            head[c] = i as u32;
        }
        for v in (0..body.to.len()).step_by(3) {
            let q = body.to[v];
            if !(q.cmpge(lo).all() && q.cmple(hi).all()) {
                continue;
            }
            let (cx, cy, cz) = cell(q);
            for z in cz.saturating_sub(1)..=(cz + 1).min(nz - 1) {
                for y in cy.saturating_sub(1)..=(cy + 1).min(ny - 1) {
                    for x in cx.saturating_sub(1)..=(cx + 1).min(nx - 1) {
                        let mut i = head[x + nx * (y + ny * z)];
                        while i != u32::MAX {
                            let k = i as usize;
                            i = next[k];
                            if self.mixed[k] || there[k].distance_squared(q) > MEET_NEAR * MEET_NEAR {
                                continue;
                            }
                            let own = self.own[k] as usize;
                            let apart = rest[v].distance_squared(rest[own]);
                            self.mixed[k] = apart > OTHER * OTHER || (apart > FACING * FACING && (rest_n[v].dot(rest_n[own]) < 0.2 || body.face(body.ring_of(v as u32)[0]).dot(self.touch[k].n) < 0.0));
                        }
                    }
                }
            }
        }
    }

    fn strange(&self, i: usize, corner: u32, rest: &[Vec3A]) -> bool {
        rest[corner as usize].distance_squared(rest[self.own[i] as usize]) > STRANGE * STRANGE
    }

    fn look(&mut self, p: &Piece, st: &Step) {
        let rate = 1.0 / st.frame;
        self.beat = self.beat.wrapping_add(1);
        for (i, x) in p.x.iter().enumerate() {
            self.skip[i] -= st.travel;
            self.free[i] -= st.travel;
            self.touch[i].on = false;
            if self.skip[i] > 0.0 && st.to < 1.0 {
                self.touch[i].seen = false;
                continue;
            }
            let t = self.touch[i];
            let mut free = LOOK;
            let mut near = if t.tri == u32::MAX {
                st.body.nearest(*x, LOOK, t.tri)
            } else {
                let near = st.body.walk(*x, t.corner);
                if self.mixed[i] || st.to >= 1.0 {
                    free = if self.mixed[i] { TRUST } else { 0.6 * TRUST };
                    st.body.nearest(*x, free, near.map_or(u32::MAX, |near| near.tri)).or(near)
                } else if near.is_none_or(|near| near.dist2 > LOOK * LOOK) {
                    st.body.nearest(*x, LOOK, u32::MAX)
                } else {
                    free = 0.0;
                    near
                }
            };
            if let Some(hit) = near.filter(|hit| self.strange(i, st.body.corner_near(hit), st.rest)) {
                let goal = p.target_from[i].lerp(p.target[i], st.to);
                let through = st.body.nearest(goal, THROUGH_LOOK, hit.tri).is_some_and(|g| self.strange(i, st.body.corner_near(&g), st.rest) && st.body.signed(goal, &g).0 < -THROUGH);
                if through {
                    near = st.body.walk(*x, self.own[i]);
                    free = 0.0;
                }
            }
            let t = &mut self.touch[i];
            match near {
                Some(near) => {
                    let (sd, n, clear) = st.body.sure(*x, &near);
                    *t = Touch { n, vel: st.body.motion(&near) * rate, sd, want: 0.0, tri: near.tri, corner: st.body.corner_near(&near), on: false, seen: true };
                    self.skip[i] = sd - self.gap[i] - SLACK;
                    self.free[i] = if clear { free.min(sd) } else { 0.0 };
                    if sd < -LOST {
                        self.lost.push(i as u32);
                    }
                }
                None => {
                    *t = AWAY;
                    self.skip[i] = LOOK - self.gap[i] - SLACK;
                    self.free[i] = LOOK;
                    if (i as u32 + self.beat).is_multiple_of(6) && st.body.inside(*x) {
                        self.lost.push(i as u32);
                    }
                }
            }
        }
    }

    fn multiply(&mut self, edges: &[[u32; 2]]) {
        for ((q, s), (d, p)) in self.q.iter_mut().zip(&mut self.s).zip(self.diag.iter().zip(&self.p)) {
            *q = *d * *p;
            *s = Vec3A::ZERO;
        }
        for (&[a, b], (k, pull)) in edges.iter().zip(&self.pull) {
            let (a, b) = (a as usize, b as usize);
            let e = self.p[a] - self.p[b];
            let f = e * *k + *pull * pull.dot(e);
            self.q[a] += f;
            self.q[b] -= f;
            self.s[a] -= e;
            self.s[b] += e;
        }
        for (s, k) in self.s.iter_mut().zip(&self.kb) {
            *s *= *k;
        }
        for &[a, b] in edges {
            let (a, b) = (a as usize, b as usize);
            let f = self.s[b] - self.s[a];
            self.q[a] += f;
            self.q[b] -= f;
        }
    }

    pub fn run(&mut self, p: &mut Piece, st: &Step, others: &[Other], me: usize, grabs: &mut [&mut Grab]) -> u32 {
        let n = p.x.len();
        let h = st.h;
        let h2 = h * h;
        self.look(p, st);
        while let Some(i) = self.lost.pop() {
            let i = i as usize;
            p.x[i] = p.target_from[i].lerp(p.target[i], st.to);
            p.v[i] = (p.target[i] - p.target_from[i]) / st.frame;
            self.skip[i] = 0.0;
            self.free[i] = 0.0;
        }
        p.frames();
        for (d, (m, r)) in self.diag.iter_mut().zip(self.mass.iter().zip(&mut self.r)) {
            *d = Mat3A::from_diagonal(glam::Vec3::splat(*m));
            *r = Vec3A::ZERO;
        }
        let rate = 1.0 / st.frame;
        let drag = DRAG + 6.0 * p.fabric.damping;
        for i in 0..n {
            let goal = p.target_from[i].lerp(p.target[i], st.to);
            let speed = (p.target[i] - p.target_from[i]) * rate;
            if self.pinned[i] {
                let mut to = goal;
                let t = &self.touch[i];
                if t.seen {
                    let d = t.sd + (to - p.x[i]).dot(t.n);
                    if d < self.gap[i] {
                        to += t.n * (self.gap[i] - d);
                    }
                }
                p.v[i] = (to - p.x[i]) / h;
                continue;
            }
            let m = self.mass[i];
            let ahead = p.x[i] + p.v[i] * h;
            let w2 = self.home[i] * self.home[i];
            let turned = p.turn_from[i] * (1.0 - st.to) + p.turn[i] * st.to;
            let weight = st.gravity - turned * st.gravity * SETTLED;
            let mut f = weight * m + (goal - ahead) * (m * w2) - (p.v[i] - speed) * (m * drag);
            if st.wind != Vec3A::ZERO {
                let rel = st.wind - p.v[i];
                let nrm = p.normal[i];
                f += nrm * (nrm.dot(rel) * rel.length() * 0.6 * p.sheet.area[i]);
            }
            let mut a = h2 * m * w2 + h * m * drag;
            let t = &mut self.touch[i];
            if t.seen {
                let near = 1.0 - ((t.sd - self.gap[i]) / CUSHION).clamp(0.0, 1.0);
                if near > 0.0 {
                    let c = near * CUSHION_RATE * m / h;
                    f -= t.n * (c * (p.v[i] - t.vel).dot(t.n));
                    self.diag[i] += outer(t.n, t.n) * (h * c);
                }
                let reach = self.gap[i] + if self.load[i] > 0.0 { STAY } else { 0.0 };
                if t.sd < reach {
                    t.on = true;
                    let kc = CONTACT * m / h2 + CONTACT_STIFF;
                    t.want = self.gap[i].min(t.sd + 2.0 * PUSH_MAX);
                    f += t.n * (kc * (t.want - t.sd - h * p.v[i].dot(t.n)));
                    self.diag[i] += outer(t.n, t.n) * (h2 * kc);
                    let slide = p.v[i] - t.vel;
                    let slide = slide - t.n * slide.dot(t.n);
                    let cf = (p.fabric.friction * self.load[i] / slide.length().max(0.004)).min(20.0 * m / h);
                    f -= slide * cf;
                    self.diag[i] += (Mat3A::IDENTITY - outer(t.n, t.n)) * (h * cf);
                }
            }
            if let Some(y) = st.ground {
                let d = p.x[i].y - y - CLEAR - p.sheet.depth[i];
                if d < 0.0 {
                    let kc = CONTACT * m / h2 + CONTACT_STIFF;
                    f.y -= kc * (d.max(-PUSH_MAX) + h * p.v[i].y);
                    f -= Vec3A::new(p.v[i].x, 0.0, p.v[i].z) * (10.0 * m / h);
                    self.diag[i] += outer(Vec3A::Y, Vec3A::Y) * (h2 * kc);
                    a += 10.0 * m;
                }
            }
            self.diag[i] += Mat3A::from_diagonal(glam::Vec3::splat(a));
            self.r[i] += f * h;
        }
        self.layers(p, st, others, me);
        if st.self_contact {
            self.folds(p, st, &others[me]);
        }
        for g in grabs.iter_mut() {
            let total: f32 = g.patch.iter().map(|&(i, w, o)| GRIP * w * (g.hand + o - p.x[i as usize]).length()).sum();
            let limit = 2.0 * p.fabric.give() + 0.05;
            let pulled = g.pulled(p);
            let top = GRIP_MAX * ((limit - pulled) / (0.4 * limit)).clamp(0.05, 1.0);
            let soft = (top / total.max(1e-6)).min(1.0);
            g.over = total > top;
            for &(i, w, o) in &g.patch {
                let i = i as usize;
                if self.pinned[i] {
                    continue;
                }
                let k = GRIP * w * soft;
                let c = 2.0 * (k * self.mass[i]).sqrt();
                let to = g.hand + o;
                self.r[i] += (to - p.x[i] - p.v[i] * h) * (k * h) + (g.speed - p.v[i]) * (c * h);
                self.diag[i] += Mat3A::from_diagonal(glam::Vec3::splat(h2 * k + h * c));
            }
        }
        for i in 0..n {
            self.pre[i] = self.diag[i];
        }
        for (s, pull) in self.springs.iter().zip(&mut self.pull) {
            let (a, b) = (s.a as usize, s.b as usize);
            let e = p.x[b] - p.x[a];
            let len = e.length().max(1e-7);
            let dir = e / len;
            if len > s.rest * 4.0 + 0.02 && p.target[a].distance(p.target[b]) > s.rest * 2.0 + 0.01 {
                *pull = (0.0, Vec3A::ZERO);
                continue;
            }
            let over = len - s.rest;
            let limit = s.rest * s.give;
            let (force, tangent, side) = if over > limit {
                let f = s.k * over + LIMIT_STIFF * (over - limit);
                (f, s.k + LIMIT_STIFF, f / len)
            } else if over > 0.0 {
                let f = s.k * over;
                (f, s.k, f / len)
            } else {
                (s.k * BUCKLE * over, s.k * BUCKLE, 0.0)
            };
            let damp = 0.01 * p.fabric.damping * s.k;
            let along = (h2 * (tangent - side).max(0.0) + h * damp).sqrt();
            *pull = (h2 * side, dir * along);
            let ev = p.v[b] - p.v[a];
            let f = dir * (force * h + (along * along) * dir.dot(ev)) + ev * (h2 * side);
            self.r[a] += f;
            self.r[b] -= f;
            let d = outer(pull.1, pull.1) + Mat3A::from_diagonal(glam::Vec3::splat(pull.0));
            self.pre[a] += d;
            self.pre[b] += d;
        }
        for i in 0..n {
            let list = p.ring_of(i);
            let mut l = Vec3A::ZERO;
            for &j in list {
                let j = j as usize;
                l += (p.x[j] + p.v[j] * h) - (p.x[i] + p.v[i] * h);
            }
            let spin = rotation(&p.frame[i], p.normal[i], &self.t0[i]);
            let k = self.bend[i] * self.lap[i];
            self.kb[i] = h2 * k * self.lap[i];
            self.s[i] = (l * self.lap[i] - spin * self.lap0[i]) * (k * h);
        }
        for i in 0..n {
            let list = p.ring_of(i);
            let deg = list.len() as f32;
            let mut f = self.s[i] * deg;
            let mut d = self.kb[i] * deg * deg;
            for &j in list {
                f -= self.s[j as usize];
                d += self.kb[j as usize];
            }
            self.r[i] += f;
            self.pre[i] = (self.pre[i] + Mat3A::from_diagonal(glam::Vec3::splat(d))).inverse();
        }
        let most = st.iterations as f32 * (n as f32 / 1200.0).sqrt().max(1.0);
        let used = self.conjugate(p, most as u32);
        self.advance(p, st);
        used
    }

    fn conjugate(&mut self, p: &Piece, most: u32) -> u32 {
        let n = p.x.len();
        self.dv.fill(Vec3A::ZERO);
        let mut stop = 0.0f32;
        for i in 0..n {
            if self.pinned[i] {
                self.pre[i] = Mat3A::ZERO;
            }
            self.z[i] = self.pre[i] * self.r[i];
            self.p[i] = self.z[i];
            stop += self.mass[i];
        }
        stop *= STILL * STILL;
        let dot = |a: &[Vec3A], b: &[Vec3A]| a.iter().zip(b).map(|(x, y)| *x * *y).sum::<Vec3A>().element_sum();
        let mut rz = dot(&self.r, &self.z);
        for round in 0..most {
            if rz <= stop || !rz.is_finite() {
                return round;
            }
            self.multiply(&p.sheet.edges);
            let pq = dot(&self.p, &self.q);
            if pq <= 0.0 {
                return round;
            }
            let a = rz / pq;
            let mut sum = Vec3A::ZERO;
            let vectors = self.dv.iter_mut().zip(&self.p).zip(self.r.iter_mut().zip(&self.q)).zip(self.z.iter_mut().zip(&self.pre));
            for (((dv, p), (r, q)), (z, pre)) in vectors {
                *dv += *p * a;
                *r -= *q * a;
                *z = *pre * *r;
                sum += *r * *z;
            }
            let next = sum.element_sum();
            let b = next / rz;
            rz = next;
            for (p, z) in self.p.iter_mut().zip(&self.z) {
                *p = *z + *p * b;
            }
        }
        most
    }

    fn advance(&mut self, p: &mut Piece, st: &Step) {
        let h = st.h;
        for i in 0..p.x.len() {
            let from = p.x[i];
            if self.pinned[i] {
                p.x[i] += p.v[i] * h;
                self.skip[i] -= p.v[i].length() * h;
                self.free[i] -= p.v[i].length() * h;
                self.load[i] = 0.0;
                continue;
            }
            let mut v = p.v[i] + self.dv[i];
            let mut step = v * h;
            let (room, vel, n) = self.room[i];
            if room < LAYER_LOOK {
                let along = (p.target[i] - p.target_from[i]) * (h / st.frame);
                let rel = step - along;
                let most = (LAYER_CUT * room).max(CREEP);
                let len = rel.length();
                if len > most {
                    step = along + rel * (most / len);
                    let into = (v - vel).dot(n);
                    if into < 0.0 {
                        v -= n * into;
                    }
                }
            }
            let t = self.touch[i];
            let far = step.length();
            self.skip[i] -= far;
            let mut to = from + step;
            if t.seen {
                let floor = (self.gap[i] - 0.001).max(CLEAR);
                if far > (CUT * t.sd).min(t.sd - floor) {
                    let (end, n) = self.cut(st.body, from, step, t.vel * h, t, floor);
                    to = end;
                    if let Some(n) = n {
                        let into = (v - t.vel).dot(n);
                        if into < 0.0 {
                            v -= n * into;
                        }
                    }
                }
                if t.on {
                    let kc = CONTACT * self.mass[i] / (h * h) + CONTACT_STIFF;
                    self.load[i] = (kc * (t.want - t.sd - h * v.dot(t.n))).clamp(0.0, 2.0);
                    let away = (v - t.vel).dot(t.n);
                    if self.load[i] > 0.0 && away > 0.0 {
                        v -= t.n * away;
                    }
                } else {
                    self.load[i] = 0.0;
                }
            } else {
                self.load[i] = 0.0;
            }
            self.free[i] -= to.distance(from);
            p.v[i] = v;
            p.x[i] = to;
        }
    }

    fn cut(&self, body: &Surface, from: Vec3A, step: Vec3A, ride: Vec3A, t: Touch, floor: f32) -> (Vec3A, Option<Vec3A>) {
        let mut at = from + ride;
        let mut left = step - ride;
        let Some(near) = body.walk(at, t.corner) else { return (from + step, None) };
        let (mut sd, mut n) = body.signed(at, &near);
        let mut corner = body.corner_near(&near);
        if sd < floor {
            at += n * (floor - sd);
            sd = floor;
            let into = left.dot(n);
            if into < 0.0 {
                left -= n * into;
            }
        }
        for _ in 0..6 {
            let len = left.length();
            if len < 1e-7 {
                break;
            }
            let go = if sd > 0.0 { (CUT * sd).max(CLEAR).min(len) } else { len };
            at += left * (go / len);
            left *= 1.0 - go / len;
            let near = if len > LONG { body.nearest(at, LOOK, body.ring_of(corner)[0]) } else { body.walk(at, corner) };
            let Some(near) = near else { return (at + left, None) };
            (sd, n) = body.signed(at, &near);
            corner = body.corner_near(&near);
            if sd < floor {
                at += n * (floor - sd);
                let into = left.dot(n);
                if into < 0.0 {
                    left -= n * into;
                }
                sd = floor;
            }
        }
        (at, (sd <= floor * 1.01).then_some(n))
    }

    fn layers(&mut self, p: &Piece, st: &Step, others: &[Other], me: usize) {
        self.room.fill((LAYER_LOOK, Vec3A::ZERO, Vec3A::ZERO));
        self.close.fill(false);
        let h = st.h;
        for (k, o) in others.iter().enumerate() {
            if k == me || o.layer == p.layer {
                continue;
            }
            let above = p.layer > o.layer;
            for i in 0..p.x.len() {
                let Some(near) = o.surface.nearest(p.x[i], LAYER_LOOK, self.hints[i]) else { continue };
                self.close[i] |= above;
                if self.pinned[i] {
                    continue;
                }
                let t = o.surface.tris[near.tri as usize].map(|v| o.sheet[v as usize] as usize);
                let n = o.surface.normal(&near);
                let d = (p.x[i] - near.point).dot(n);
                let vel = o.v[t[0]] * near.bary[0] + o.v[t[1]] * near.bary[1] + o.v[t[2]] * near.bary[2];
                let border = o.surface.at_border(&near);
                let far = near.dist2.sqrt();
                if (border || (d > 0.0) == above) && far > CLEAR && far < self.room[i].0 {
                    self.room[i] = (far, vel, (p.x[i] - near.point) / far);
                }
                if border {
                    continue;
                }
                let depth = if above { p.sheet.depth[i] } else { o.depth[t[0]] * near.bary[0] + o.depth[t[1]] * near.bary[1] + o.depth[t[2]] * near.bary[2] };
                let (n, d) = if above { (n, d) } else { (-n, -d) };
                let want = depth + LAYER_GAP;
                if d >= want {
                    continue;
                }
                let held = (0..3).any(|k| o.held[t[k]]);
                let half = if held { 1.0 } else { 0.5 };
                let m = self.mass[i];
                let kc = 0.3 * (CONTACT * m / (h * h) + CONTACT_STIFF);
                let push = (want - d).min(PUSH_MAX) * half - h * (p.v[i] - vel).dot(n);
                self.r[i] += n * (kc * push * h);
                self.diag[i] += outer(n, n) * (h * h * kc);
                let slide = p.v[i] - vel;
                let slide = slide - n * slide.dot(n);
                let cf = 2.0 * (p.fabric.friction * o.friction).sqrt() * m / h;
                self.r[i] -= slide * (cf * h);
                self.diag[i] += (Mat3A::IDENTITY - outer(n, n)) * (h * cf);
            }
        }
    }

    fn folds(&mut self, p: &Piece, st: &Step, own: &Other) {
        let h = st.h;
        for i in 0..p.x.len() {
            if self.pinned[i] {
                continue;
            }
            let rest = &p.sheet.rest;
            let apart = p.size[i] * 6.0;
            let linked = |t: u32| own.surface.tris[t as usize].iter().any(|&v| rest[own.sheet[v as usize] as usize].distance_squared(rest[i]) < apart);
            let Some(near) = own.surface.nearest_but(p.x[i], FOLD_LOOK, u32::MAX, linked) else { continue };
            let d = near.dist2.sqrt();
            if d < 1e-6 {
                continue;
            }
            let t = own.surface.tris[near.tri as usize].map(|v| own.sheet[v as usize] as usize);
            let n = (p.x[i] - near.point) / d;
            let vel = own.v[t[0]] * near.bary[0] + own.v[t[1]] * near.bary[1] + own.v[t[2]] * near.bary[2];
            if d < self.room[i].0 {
                self.room[i] = (d, vel, n);
            }
            let want = p.sheet.depth[i].max(p.fabric.thickness_m) + LAYER_GAP;
            if d < want {
                let m = self.mass[i];
                let kc = 0.3 * (CONTACT * m / (h * h) + CONTACT_STIFF);
                self.r[i] += n * (kc * (0.5 * (want - d).min(PUSH_MAX) - h * (p.v[i] - vel).dot(n)) * h);
                self.diag[i] += outer(n, n) * (h * h * kc);
            }
        }
    }
}
