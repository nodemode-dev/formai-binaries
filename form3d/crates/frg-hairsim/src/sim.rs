use frg_groom::{arc_lengths, hash, Capsule, Field, Groom, Rng, SAMPLES};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::band::Band;

/// The fixed step: 1/120 s.
pub const DT: f32 = 1.0 / 120.0;

const SPANS: [usize; 3] = [1, 2, 4];
const K_STRETCH: f32 = 1.8e7;
const K_BEND: f32 = 2.4;
const K_TARGET: f32 = 900.0;
const K_TARGET_FLOOR: f32 = 1.5;
const K_BALANCE: f32 = 700.0;
const MASS_RAMP: f32 = 0.15;
const RIGID_LENGTH: f32 = 0.06;
const FREE_LENGTH: f32 = 0.09;
const WIND_ACCEL: f32 = 6.0;
const MARGIN: f32 = 0.0015;
const MAX_PUSH: f32 = 4.0;
const GUARD_DEPTH: f32 = 0.004;
const CONTACT_PASSES: usize = 2;
const REACH: f32 = 0.8;
const K_STRETCH_DAMP: f32 = 1.0e4;
const MAX_SUBSTEPS: usize = 16;
const SUBSTEP_TRAVEL: f32 = 0.004;
const SUBSTEP_SPAN: f32 = 0.4;
const CONTACT_RADIUS: f32 = 0.006;
const K_CONTACT: f32 = 1.0e6;
const FRICTION_DAMP: f32 = 60.0;

fn d_inertia() -> f32 {
    1.15
}
fn d_stiffness() -> f32 {
    0.68
}
fn d_damping() -> f32 {
    0.055
}
fn d_wind_direction() -> [f32; 3] {
    [1.0, 0.0, 0.35]
}
fn d_wind_frequency() -> f32 {
    0.6
}
fn d_gravity() -> [f32; 3] {
    [0.0, -9.81, 0.0]
}
fn d_friction() -> f32 {
    0.3
}
fn d_contact() -> f32 {
    0.4
}

/// Dynamics settings, the spec's ranges: inertia 0 to 2.5 (how strongly head motion throws the hair; 0 carries
/// it rigidly), stiffness 0 to 1, damping 0.01 to 0.3, wind 0 to 1.5 with its world direction and gust
/// frequency (Hz), world gravity (m/s^2), balance pins 0 to 1 (support near the head, ends left free), friction
/// against colliders and hair-to-hair contact strength (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Params {
    #[serde(default = "d_inertia")]
    pub inertia: f32,
    #[serde(default = "d_stiffness")]
    pub stiffness: f32,
    #[serde(default = "d_damping")]
    pub damping: f32,
    #[serde(default)]
    pub wind: f32,
    #[serde(default = "d_wind_direction")]
    pub wind_direction: [f32; 3],
    #[serde(default = "d_wind_frequency")]
    pub wind_frequency: f32,
    #[serde(default = "d_gravity")]
    pub gravity: [f32; 3],
    #[serde(default)]
    pub balance: f32,
    #[serde(default = "d_friction")]
    pub friction: f32,
    #[serde(default = "d_contact")]
    pub contact: f32,
}

impl Default for Params {
    fn default() -> Self {
        Params { inertia: d_inertia(), stiffness: d_stiffness(), damping: d_damping(), wind: 0.0, wind_direction: d_wind_direction(), wind_frequency: d_wind_frequency(), gravity: d_gravity(), balance: 0.0, friction: d_friction(), contact: d_contact() }
    }
}

impl Params {
    /// The settings held to the spec's ranges.
    pub fn clamped(&self) -> Params {
        Params {
            inertia: self.inertia.clamp(0.0, 2.5),
            stiffness: self.stiffness.clamp(0.0, 1.0),
            damping: self.damping.clamp(0.01, 0.3),
            wind: self.wind.clamp(0.0, 1.5),
            balance: self.balance.clamp(0.0, 1.0),
            friction: self.friction.clamp(0.0, 1.0),
            contact: self.contact.clamp(0.0, 1.0),
            ..*self
        }
    }
}

/// Where the head is: the rotation and translation from the head frame to the world.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HeadPose {
    pub rotation: [f32; 4],
    pub translation: [f32; 3],
}

impl Default for HeadPose {
    fn default() -> Self {
        HeadPose { rotation: [0.0, 0.0, 0.0, 1.0], translation: [0.0; 3] }
    }
}

impl HeadPose {
    pub fn new(rotation: Quat, translation: Vec3) -> HeadPose {
        HeadPose { rotation: rotation.normalize().to_array(), translation: translation.to_array() }
    }

    pub fn q(&self) -> Quat {
        Quat::from_array(self.rotation).normalize()
    }

    pub fn t(&self) -> Vec3 {
        Vec3::from(self.translation)
    }

    pub fn to_world(&self, p: Vec3) -> Vec3 {
        self.q() * p + self.t()
    }

    pub fn to_head(&self, p: Vec3) -> Vec3 {
        self.q().inverse() * (p - self.t())
    }
}

/// What one step measured: the largest stretch of a span-1 spring (length over rest), the deepest penetration
/// into a collider beyond where the authored groom already sits (m), the mean speed of the tips relative to the head (m/s) and the mean distance of the tips
/// from their authored place (m).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Report {
    pub time: f32,
    pub stretch: f32,
    pub penetration: f32,
    pub tip_speed: f32,
    pub tip_offset: f32,
}

/// What the hair collides with: the head's distance field (head frame, as frg-groom's `Head::field`), the upper
/// body's (world, measured from the place the head frame had at rest, as `Head::body`), and body capsules
/// (world), which are used only when there is no body field. Either field is used only inside its own grid.
#[derive(Debug, Clone, Copy, Default)]
pub struct Colliders<'a> {
    pub head: Option<&'a Field>,
    pub body: Option<&'a Field>,
    pub capsules: &'a [Capsule],
}

/// Every collider within 2 cm of `x` (head frame): its signed distance, its outward direction (head frame), the
/// same distance at the authored station `rest` (no lower than -5 mm, so a station authored inside a rough
/// collider does not carry that allowance wherever it swings; for the body no more than `reach`, how far off it the
/// strand can bring the station), and the collider's own velocity in the head frame
/// at `x`: zero for the head, `moving(x)` for the body and capsules, which stay in the world while the head turns.
/// The head field (carried with the head; frg-groom's `Head::field` holds the head alone) and the body field (the
/// neck, shoulders and back where they are in the world; `Head::body` holds the body without the head) each count
/// wherever their grid holds the point, so the jaw and chin, which sit well below the head joint on some bodies,
/// collide with the head as it turns and the body field has no head left behind in it. Capsules stand in for the
/// body only where no body field is given: their surface is not the field's, so a tip leaving the field's grid for
/// a capsule found itself centimetres inside it and was thrown.
fn touching(c: &Colliders, pose: &HeadPose, caps: &[Capsule], x: Vec3, rest: Vec3, reach: f32, moving: &dyn Fn(Vec3) -> Vec3) -> Vec<(f32, Vec3, f32, Vec3)> {
    let mut out = Vec::new();
    let mut in_field = false;
    if let Some(f) = c.head.filter(|f| f.contains(x)) {
        in_field = true;
        let d = f.distance(x);
        if d < 0.02 {
            out.push((d, f.gradient(x), f.distance(rest).max(-0.005), Vec3::ZERO));
        }
    }
    if let Some(f) = c.body {
        let w = pose.to_world(x);
        if f.contains(w) {
            let d = f.distance(w);
            if d < 0.02 {
                out.push((d, pose.q().inverse() * f.gradient(w), f.distance(rest).max(-0.005).min(reach), moving(x)));
            }
        }
    }
    if in_field || c.body.is_some() {
        return out;
    }
    for cap in caps {
        let (d, n) = cap.distance(x);
        if d < 0.02 {
            out.push((d, n, cap.distance(rest).0.max(-0.005).min(reach), moving(x)));
        }
    }
    out
}

struct Strand {
    rest: Vec<Vec3>,
    x: Vec<Vec3>,
    v: Vec<Vec3>,
    fixed: usize,
    held: usize,
    own: usize,
    length: f32,
    mass: Vec<f32>,
    target: Vec<f32>,
    springs: Vec<(usize, usize, f32, f32)>,
    phase: f32,
    pin: f32,
    t: Vec<f32>,
}

impl Strand {
    fn weigh(&mut self) {
        let hold = if self.fixed > 0 { self.t[self.fixed - 1] } else { 0.0 };
        self.mass = self.t.iter().map(|t| 1.0 / ((t - hold) / MASS_RAMP).clamp(0.05, 1.0)).collect();
    }
}

/// How far the body is from `x` (head frame) now, infinite where it has no measure.
fn clearance(c: &Colliders, pose: &HeadPose, caps: &[Capsule], x: Vec3) -> f32 {
    match c.body {
        Some(f) => Some(pose.to_world(x)).filter(|w| f.contains(*w)).map_or(f32::INFINITY, |w| f.distance(w)),
        None => caps.iter().map(|cap| cap.distance(x).0).fold(f32::INFINITY, f32::min),
    }
}

/// Whether the body has come to a station that rides with the head, authored at `rest`.
fn reached(c: &Colliders, pose: &HeadPose, caps: &[Capsule], rest: Vec3) -> bool {
    let now = clearance(c, pose, caps, rest);
    now < MARGIN && now < clearance(c, &HeadPose::default(), c.capsules, rest).max(-0.005) - 0.0005
}

/// Guide dynamics on the CPU at 1/120 s, in the head frame. Each guide is a chain of particles: the stations up
/// to its hold move rigidly with the head, the rest carry mass that ramps in from the hold point. A guide up to
/// 6 cm long is held whole and costs nothing, since hair that short moves with the head; from there to 9 cm the
/// hold draws back to the guide's own, decided guide by guide so a mixed cut has no seam. A guide whose held part
/// the body comes to (the neck, when the head tips back) lets go there until `reset`, unless it is so short, about
/// 3.5 cm, that its stations sit closer than the contact margin; and no station is asked to stand further off the
/// body than its strand can reach from where it is held. Forces are
/// springs at spans 1, 2 and 4 (stretch and bending), a zero-length pull to the authored station that rises
/// with stiffness and toward the root (plus balance support near the head), gravity, a gusting wind and the
/// head's inertial forces (scaled by inertia). Each step is one linearised backward Euler solve per guide for
/// the new velocities (Baraff and Witkin 1998), with compressed springs' transverse stiffness dropped so the
/// system stays positive definite (Choi and Ko 2002), solved exactly by a banded Cholesky factor. Contact with
/// the colliders is a normal penalty spring with viscous tangential friction inside that same solve, for particles
/// within the margin and for those whose velocity would carry them inside it within the step (the solve is done
/// again once if the solved velocities bring new ones), with a velocity guard after it only against tunnelling
/// deeper than 4 mm; hair-to-hair contact removes approaching velocity between close particles of different guides
/// before the solve, so the springs answer it in the same step. Positions then advance by the new velocity; no
/// position is ever corrected by a constraint projection, and a station's authored clearance is always a valid
/// place for it.
pub struct Sim {
    strands: Vec<Strand>,
    params: Params,
    time: f64,
    pose: Option<(HeadPose, Vec3, Vec3)>,
    band: Band,
    substeps: usize,
    seed: u64,
}

fn spring_hessian(d: Vec3, l: f32, k: f32) -> [[f32; 3]; 3] {
    let len = d.length().max(1e-9);
    let u = d / len;
    let s = (1.0 - l / len).max(0.0);
    let mut h = [[0.0f32; 3]; 3];
    for (r, row) in h.iter_mut().enumerate() {
        for (c, x) in row.iter_mut().enumerate() {
            let uu = u[r] * u[c];
            let id = if r == c { 1.0 } else { 0.0 };
            *x = k * (uu + s * (id - uu));
        }
    }
    h
}

impl Sim {
    /// A simulation of `groom`'s guides at rest where they were authored.
    pub fn new(groom: &Groom, params: Params) -> Sim {
        let mut sim = Sim { strands: Vec::new(), params: params.clamped(), time: 0.0, pose: None, band: Band::new(SAMPLES * 3, 14), substeps: 1, seed: groom.seed };
        sim.set_rest(groom);
        sim
    }

    pub fn params(&self) -> Params {
        self.params
    }

    pub fn set_params(&mut self, params: Params) {
        let old = self.params;
        self.params = params.clamped();
        if old.stiffness != self.params.stiffness || old.balance != self.params.balance {
            self.rebuild();
        }
    }

    /// Takes new authored guides (after an edit); particles keep their state where the guide count is unchanged.
    pub fn set_rest(&mut self, groom: &Groom) {
        let keep = self.strands.len() == groom.guides.len();
        let old = std::mem::take(&mut self.strands);
        for (i, g) in groom.guides.iter().enumerate() {
            let rest = g.stations();
            let cum = arc_lengths(&rest);
            let len = cum.last().copied().unwrap_or(0.0).max(1e-6);
            let t: Vec<f32> = cum.iter().map(|c| c / len).collect();
            let grown = ((len - RIGID_LENGTH) / (FREE_LENGTH - RIGID_LENGTH)).clamp(0.0, 1.0);
            let count = |hold: f32| t.iter().take_while(|x| **x <= hold.clamp(0.0, 1.0) + 1e-6).count().max(1);
            let own = count(g.hold.max(0.6 * g.pin));
            let held = count(g.hold.max(0.6 * g.pin).max(1.0 - grown));
            let fixed = if keep && old[i].fixed < old[i].held { old[i].fixed.min(held) } else { held };
            let (x, v) = if keep && old[i].x.len() == rest.len() { (old[i].x.clone(), old[i].v.clone()) } else { (rest.clone(), vec![Vec3::ZERO; rest.len()]) };
            let phase = Rng::derive(hash(self.seed, 0x1D), i as u64).unit();
            let pin = 1.0 + 4.0 * g.pin.clamp(0.0, 1.0);
            let mut s = Strand { rest, x, v, fixed, held, own, length: len, mass: Vec::new(), target: Vec::new(), springs: Vec::new(), phase, pin, t };
            for k in 0..s.fixed.min(s.x.len()) {
                s.x[k] = s.rest[k];
                s.v[k] = Vec3::ZERO;
            }
            self.strands.push(s);
        }
        self.rebuild();
    }

    fn rebuild(&mut self) {
        let p = self.params;
        let bend = K_BEND / ((1.0 - p.stiffness) * 0.18 + 0.002);
        for s in self.strands.iter_mut() {
            let n = s.rest.len();
            s.weigh();
            s.springs.clear();
            for span in SPANS {
                for i in 0..n.saturating_sub(span) {
                    let l = s.rest[i].distance(s.rest[i + span]);
                    let k = if span == 1 { K_STRETCH } else { bend / span as f32 };
                    s.springs.push((i, i + span, l, k));
                }
            }
        }
        let balance = p.balance;
        for s in self.strands.iter_mut() {
            let pin = s.pin;
            s.target = s
                .t
                .iter()
                .map(|t| {
                    let root = (1.0 - t).powi(2);
                    let support = if *t < 0.45 { (1.0 - t / 0.45).powi(2) } else { 0.0 };
                    pin * (K_TARGET * p.stiffness * root + K_TARGET_FLOOR) + K_BALANCE * balance * support
                })
                .collect();
        }
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    /// Puts every guide back where it was authored, at rest.
    pub fn reset(&mut self) {
        for s in self.strands.iter_mut() {
            s.x = s.rest.clone();
            s.v = vec![Vec3::ZERO; s.rest.len()];
            s.fixed = s.held;
            s.weigh();
        }
        self.pose = None;
        self.substeps = 1;
        self.time = 0.0;
    }

    /// Advances one step of 1/120 s with the head now at `pose`, against `colliders`; `extra` is an extra world
    /// acceleration on every particle (a scripted force). A fast head (over 3 rad/s or 0.6 m/s), hair that moved
    /// faster than 4 mm (or two fifths of its own span, where that is less) a substep in the last step, or a step that stretched the hair more than 3 % splits the
    /// step into up to sixteen substeps along the head's path (its rotation interpolated on the sphere), since the
    /// linearised implicit step stretches springs that turn fast; a calm step takes one.
    pub fn step(&mut self, pose: HeadPose, colliders: &Colliders, extra: Vec3) -> Report {
        let start = self.pose.map(|p| p.0);
        let speed = start.map_or(0.0, |s| {
            let (_, angle) = (s.q().inverse() * pose.q()).to_axis_angle();
            let angle = if angle > std::f32::consts::PI { std::f32::consts::TAU - angle } else { angle };
            (angle / DT / 3.0).max(s.t().distance(pose.t()) / DT / 0.6)
        });
        let wanted = if speed > 2.0 { 4 } else if speed > 1.0 { 2 } else { 1 };
        let n = wanted.max(self.substeps).clamp(1, MAX_SUBSTEPS);
        let from = start.unwrap_or(pose);
        let mut report = Report::default();
        for k in 1..=n {
            let f = k as f32 / n as f32;
            let at = if n == 1 { pose } else { HeadPose::new(from.q().slerp(pose.q(), f), from.t().lerp(pose.t(), f)) };
            let r = self.advance(at, colliders, extra, DT / n as f32);
            report = Report { time: r.time, stretch: report.stretch.max(r.stretch), penetration: report.penetration.max(r.penetration), tip_speed: r.tip_speed, tip_offset: r.tip_offset };
        }
        let travelled = self
            .strands
            .iter()
            .filter(|s| s.fixed < s.x.len())
            .map(|s| {
                let span = s.rest[s.fixed].distance(s.rest[s.fixed - 1]);
                s.v.iter().map(|v| v.length()).fold(0.0f32, f32::max) * DT / SUBSTEP_TRAVEL.min(SUBSTEP_SPAN * span).max(1e-4)
            })
            .fold(0.0f32, f32::max);
        let by_speed = (travelled.ceil() as usize).clamp(1, MAX_SUBSTEPS);
        self.substeps = if report.stretch > 1.03 { (n * 2).min(MAX_SUBSTEPS) } else { by_speed };
        report
    }

    fn advance(&mut self, pose: HeadPose, colliders: &Colliders, extra: Vec3, h: f32) -> Report {
        let p = self.params;
        let q = pose.q();
        let inv = q.inverse();
        let (omega, alpha, accel) = match self.pose {
            None => (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO),
            Some((prev, prev_omega, prev_vel)) => {
                let rel = prev.q().inverse() * q;
                let (axis, angle) = rel.to_axis_angle();
                let angle = if angle > std::f32::consts::PI { angle - std::f32::consts::TAU } else { angle };
                let omega = axis * (angle / h);
                let vel = (pose.t() - prev.t()) / h;
                (omega, (omega - prev_omega) / h, inv * ((vel - prev_vel) / h))
            }
        };
        let vel_world = self.pose.map_or(Vec3::ZERO, |(prev, _, _)| (pose.t() - prev.t()) / h);
        self.pose = Some((pose, omega, vel_world));
        let gravity = inv * Vec3::from(p.gravity);
        let extra = inv * extra;
        let wind_dir = inv * Vec3::from(p.wind_direction).normalize_or_zero();
        let local_caps: Vec<Capsule> = colliders.capsules.iter().map(|c| c.transformed(|x| pose.to_head(x))).collect();
        let head_vel = inv * vel_world;
        let moving = move |x: Vec3| -(omega.cross(x)) - head_vel;
        let touching = |x: Vec3, rest: Vec3, reach: f32| touching(colliders, &pose, &local_caps, x, rest, reach, &moving);
        let damping = -(1.0 - p.damping).ln() / DT;
        let tau = self.time as f32;
        let mut report = Report { time: tau + h, ..Default::default() };
        let (mut tip_speed, mut tip_offset) = (0.0f32, 0.0f32);
        if p.contact > 0.0 {
            self.hair_contact();
        }
        for s in self.strands.iter_mut() {
            let n = s.x.len();
            if s.length > MARGIN * n.saturating_sub(1) as f32 {
                let free_from = if s.pin > 1.0 { s.own } else { 1 };
                if let Some(k) = (free_from..s.fixed).find(|k| reached(colliders, &pose, &local_caps, s.rest[*k])) {
                    s.fixed = s.own.min(k);
                    s.weigh();
                }
            }
            let m = n - s.fixed.min(n);
            if m == 0 {
                continue;
            }
            let end = s.fixed - 1;
            let end_depth = clearance(colliders, &pose, &local_caps, s.rest[end]);
            let reach: Vec<f32> = s.t.iter().map(|t| end_depth + REACH * (t - s.t[end]) * s.length).collect();
            let gust = 0.65 + 0.35 * (std::f32::consts::TAU * (p.wind_frequency * tau + s.phase)).sin() + 0.12 * (std::f32::consts::TAU * (2.7 * p.wind_frequency * tau + 1.7 * s.phase)).sin();
            let mut base = vec![Vec3::ZERO; n];
            for i in s.fixed..n {
                let r = s.x[i];
                let v = s.v[i];
                let fict = -(accel + alpha.cross(r) + 2.0 * omega.cross(v) + omega.cross(omega.cross(r))) * p.inertia;
                let wind = wind_dir * (p.wind * WIND_ACCEL * gust * (0.4 + 0.6 * s.t[i]));
                base[i] = (gravity + extra + fict + wind) * s.mass[i] - s.target[i] * (r - s.rest[i]) - damping * s.mass[i] * v;
            }
            let mut contacts: Vec<(usize, Vec3, Vec3, f32)> = Vec::new();
            for i in s.fixed..n {
                for (d, nrm, at_rest, vc) in touching(s.x[i], s.rest[i], reach[i]) {
                    let margin = MARGIN.min(at_rest - 0.0005);
                    if d < margin || d + h * (s.v[i] - vc).dot(nrm) < margin {
                        contacts.push((i, nrm, vc, margin - d));
                    }
                }
            }
            let mut vnew: Vec<Vec3> = s.v.clone();
            let mut solved = false;
            for pass in 0..CONTACT_PASSES {
                let mut force = base.clone();
                for &(i, nrm, _, depth) in &contacts {
                    force[i] += nrm * (K_CONTACT * s.mass[i] * depth);
                }
                self.band.clear(3 * m);
                let at = |i: usize| (i - s.fixed) * 3;
                for i in s.fixed..n {
                    let d = s.mass[i] * (1.0 + h * damping) + h * h * s.target[i];
                    for a in 0..3 {
                        self.band.add(at(i) + a, at(i) + a, d as f64);
                    }
                }
                let mut rhs = vec![0.0f64; 3 * m];
                let mut hv = vec![Vec3::ZERO; n];
                let friction = FRICTION_DAMP * p.friction;
                for &(i, nrm, vc, _) in &contacts {
                    let (kc, cf) = (K_CONTACT * s.mass[i], friction * s.mass[i]);
                    let v = s.v[i] - vc;
                    hv[i] += nrm * (kc * nrm.dot(v));
                    force[i] -= (v - nrm * nrm.dot(v)) * cf;
                    for r in 0..3 {
                        for c in 0..=r {
                            let nn = nrm[r] * nrm[c];
                            let id = if r == c { 1.0 } else { 0.0 };
                            self.band.add(at(i) + r, at(i) + c, (h * h * kc * nn + h * cf * (id - nn)) as f64);
                        }
                    }
                }
                for &(i, j, l, k) in &s.springs {
                    let d = s.x[i] - s.x[j];
                    let len = d.length().max(1e-9);
                    let f = d / len * (-k * (len - l));
                    force[i] += f;
                    force[j] -= f;
                    let hm = spring_hessian(d, l, k);
                    let mul = |m3: &[[f32; 3]; 3], v: Vec3| Vec3::new(m3[0][0] * v.x + m3[0][1] * v.y + m3[0][2] * v.z, m3[1][0] * v.x + m3[1][1] * v.y + m3[1][2] * v.z, m3[2][0] * v.x + m3[2][1] * v.y + m3[2][2] * v.z);
                    let dv = s.v[i] - s.v[j];
                    hv[i] += mul(&hm, dv);
                    hv[j] -= mul(&hm, dv);
                    let u = d / len;
                    let axial = if j == i + 1 { K_STRETCH_DAMP } else { 0.0 };
                    let fd = u * (axial * dv.dot(u));
                    force[i] -= fd;
                    force[j] += fd;
                    let free_i = i >= s.fixed;
                    let free_j = j >= s.fixed;
                    for r in 0..3 {
                        for c in 0..3 {
                            let e = (h * h * hm[r][c] + h * axial * u[r] * u[c]) as f64;
                            if free_i {
                                self.band.add(at(i) + r, at(i) + c, if r >= c { e } else { 0.0 });
                            }
                            if free_j {
                                self.band.add(at(j) + r, at(j) + c, if r >= c { e } else { 0.0 });
                            }
                            if free_i && free_j {
                                let (hi, lo) = if at(i) > at(j) { (at(i) + r, at(j) + c) } else { (at(j) + r, at(i) + c) };
                                self.band.add(hi, lo, -e);
                            }
                        }
                    }
                }
                for i in s.fixed..n {
                    let b = (force[i] - hv[i] * h - s.target[i] * s.v[i] * h) * h;
                    for a in 0..3 {
                        rhs[at(i) + a] = b[a] as f64;
                    }
                }
                if !self.band.factor() {
                    break;
                }
                self.band.solve(&mut rhs);
                for i in s.fixed..n {
                    vnew[i] = s.v[i] + Vec3::new(rhs[at(i)] as f32, rhs[at(i) + 1] as f32, rhs[at(i) + 2] as f32);
                }
                solved = true;
                if pass + 1 == CONTACT_PASSES {
                    break;
                }
                let before = contacts.len();
                for i in s.fixed..n {
                    for (d, nrm, at_rest, vc) in touching(s.x[i], s.rest[i], reach[i]) {
                        let margin = MARGIN.min(at_rest - 0.0005);
                        if d >= margin && d + h * (vnew[i] - vc).dot(nrm) < margin && !contacts.iter().any(|c| c.0 == i && c.1.dot(nrm) > 0.999) {
                            contacts.push((i, nrm, vc, margin - d));
                        }
                    }
                }
                if contacts.len() == before {
                    break;
                }
            }
            if !solved {
                continue;
            }
            for i in s.fixed..n {
                let mut v = vnew[i];
                for (d, nrm, at_rest, vc) in touching(s.x[i], s.rest[i], reach[i]) {
                    let margin = MARGIN.min(at_rest - 0.0005);
                    let floor = if margin > 0.0 { 0.5 * margin } else { margin } - GUARD_DEPTH;
                    let vn = (v - vc).dot(nrm);
                    if d + h * vn < floor && vn < 0.0 {
                        let need = ((floor - d) / h).min(MAX_PUSH);
                        if vn < need {
                            v += nrm * (need - vn);
                        }
                    }
                }
                vnew[i] = v;
            }
            s.v[s.fixed..n].copy_from_slice(&vnew[s.fixed..n]);
        }
        for s in self.strands.iter_mut() {
            let n = s.x.len();
            for i in s.fixed..n {
                s.x[i] += s.v[i] * h;
            }
            for &(i, j, l, _) in s.springs.iter().filter(|sp| sp.1 == sp.0 + 1) {
                if l > 0.0 {
                    report.stretch = report.stretch.max(s.x[i].distance(s.x[j]) / l);
                }
            }
            for (x, r) in s.x[s.fixed..].iter().zip(&s.rest[s.fixed..]) {
                for (d, _, at_rest, _) in touching(*x, *r, f32::INFINITY) {
                    report.penetration = report.penetration.max(at_rest.min(0.0) - d);
                }
            }
            tip_speed += s.v[n - 1].length();
            tip_offset += s.x[n - 1].distance(s.rest[n - 1]);
        }
        let count = self.strands.len().max(1) as f32;
        report.tip_speed = tip_speed / count;
        report.tip_offset = tip_offset / count;
        self.time += h as f64;
        report
    }

    fn hair_contact(&mut self) {
        let strength = self.params.contact;
        let mut pairs: Vec<Vec<u32>> = self.strands.iter().map(|s| vec![0; s.x.len()]).collect();
        let mut cells: std::collections::BTreeMap<(i32, i32, i32), Vec<(u32, u32)>> = std::collections::BTreeMap::new();
        let key = |x: Vec3| ((x.x / CONTACT_RADIUS).floor() as i32, (x.y / CONTACT_RADIUS).floor() as i32, (x.z / CONTACT_RADIUS).floor() as i32);
        for (g, s) in self.strands.iter().enumerate() {
            for i in s.fixed..s.x.len() {
                cells.entry(key(s.x[i])).or_default().push((g as u32, i as u32));
            }
        }
        let mut dv: Vec<Vec<Vec3>> = self.strands.iter().map(|s| vec![Vec3::ZERO; s.x.len()]).collect();
        for (g, s) in self.strands.iter().enumerate() {
            for i in s.fixed..s.x.len() {
                let x = s.x[i];
                let c = key(x);
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            let Some(list) = cells.get(&(c.0 + dx, c.1 + dy, c.2 + dz)) else { continue };
                            for &(og, oi) in list {
                                if og as usize <= g {
                                    continue;
                                }
                                let o = &self.strands[og as usize];
                                let d = x - o.x[oi as usize];
                                let len = d.length();
                                if len >= CONTACT_RADIUS || len < 1e-9 {
                                    continue;
                                }
                                let nrm = d / len;
                                let closing = (s.v[i] - o.v[oi as usize]).dot(nrm);
                                let want = -closing.min(0.0) * strength * (1.0 - len / CONTACT_RADIUS);
                                if want > 0.0 {
                                    dv[g][i] += nrm * (0.5 * want);
                                    dv[og as usize][oi as usize] -= nrm * (0.5 * want);
                                    pairs[g][i] += 1;
                                    pairs[og as usize][oi as usize] += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        for ((s, d), c) in self.strands.iter_mut().zip(dv).zip(pairs) {
            for ((v, e), n) in s.v.iter_mut().zip(d).zip(c) {
                *v += e / n.max(1) as f32;
            }
        }
    }

    /// The guides now, in the head frame.
    pub fn guides(&self) -> Vec<Vec<Vec3>> {
        self.strands.iter().map(|s| s.x.clone()).collect()
    }

    /// The guides now, in the world, for the head at `pose`.
    pub fn world(&self, pose: &HeadPose) -> Vec<Vec<[f32; 3]>> {
        self.strands.iter().map(|s| s.x.iter().map(|x| pose.to_world(*x).to_array()).collect()).collect()
    }

    /// `groom` with its guide stations replaced by the simulated ones, so followers can be made from it.
    pub fn posed(&self, groom: &Groom) -> Groom {
        let mut g = groom.clone();
        for (gd, s) in g.guides.iter_mut().zip(&self.strands) {
            gd.set_stations(&s.x);
        }
        g
    }
}
