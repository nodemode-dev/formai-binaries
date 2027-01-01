use glam::Vec3A;

use crate::piece::Piece;

const HAND_SPEED: f32 = 4.0;
const HOLD_ON: f32 = 0.25;
const HOLD_NEAR: f32 = 0.07;
const HOLD_REACH: f32 = 0.15;

pub(crate) struct Grab {
    pub id: u32,
    pub piece: usize,
    pub start: [u32; 3],
    pub share: [f32; 3],
    pub to: Vec3A,
    pub hand: Vec3A,
    pub speed: Vec3A,
    pub over: bool,
    pub radius: f32,
    pub patch: Vec<(u32, f32, Vec3A)>,
    pub pinned: Option<(u32, Vec3A)>,
    pub strain: f32,
}

pub(crate) fn fall(d: f32, r: f32) -> f32 {
    let t = (1.0 - (d / r.max(1e-4)).powi(2)).max(0.0);
    t * t
}

pub(crate) fn flood(p: &Piece, start: [u32; 3], at: Vec3A, radius: f32) -> Vec<(u32, f32)> {
    let edge = p.size[start[0] as usize].sqrt();
    let r = radius.max(edge * 1.1);
    let mut seen = vec![false; p.x.len()];
    let mut queue: Vec<u32> = Vec::new();
    for s in start {
        if !seen[s as usize] {
            seen[s as usize] = true;
            queue.push(s);
        }
    }
    let mut out = Vec::new();
    let mut k = 0;
    while k < queue.len() {
        let i = queue[k];
        k += 1;
        let d = p.x[i as usize].distance(at);
        let w = fall(d, r);
        if w > 0.0 || k <= 3 {
            out.push((i, w.max(0.02)));
        }
        for &j in p.ring_of(i as usize) {
            if !seen[j as usize] && p.x[j as usize].distance(at) < r {
                seen[j as usize] = true;
                queue.push(j);
            }
        }
    }
    out
}

impl Grab {
    pub fn place(&self, p: &Piece) -> Vec3A {
        (0..3).map(|k| p.x[self.start[k] as usize] * self.share[k]).sum()
    }

    pub fn reach(&mut self, p: &Piece, t: f32, h: f32) {
        if let Some((i, off)) = self.pinned {
            let i = i as usize;
            self.to = p.target_from[i].lerp(p.target[i], t) + (p.turn_from[i] * (1.0 - t) + p.turn[i] * t) * off;
        }
        let d = self.to - self.hand;
        let go = d * (HAND_SPEED * h / d.length().max(1e-9)).min(1.0);
        self.hand += go;
        self.speed = go / h;
    }

    pub fn pulled(&self, p: &Piece) -> f32 {
        let mut most = 0.0f32;
        for &(i, _, _) in &self.patch {
            let i = i as usize;
            for &j in p.ring_of(i) {
                let j = j as usize;
                let rest = p.sheet.rest[i].distance(p.sheet.rest[j]).max(0.3 * p.size[i].sqrt());
                most = most.max(p.x[i].distance(p.x[j]) / rest - 1.0);
            }
        }
        most
    }

    pub fn slips(&mut self, p: &Piece, dt: f32) -> bool {
        let off = self.place(p).distance(self.hand);
        self.strain = if self.over && off > HOLD_NEAR { self.strain + dt } else { (self.strain - 2.0 * dt).max(0.0) };
        self.pinned.is_none() && self.over && (self.strain > HOLD_ON || off > HOLD_REACH)
    }

    pub fn gather(&mut self, p: &Piece) {
        let at = self.place(p);
        self.patch = flood(p, self.start, at, self.radius).into_iter().map(|(i, w)| (i, w, p.x[i as usize] - at)).collect();
    }
}
