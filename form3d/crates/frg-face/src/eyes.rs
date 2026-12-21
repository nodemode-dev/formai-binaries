use std::collections::VecDeque;

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// The twelve channels each eye drives, in this order. Look channels are 0..1 of the settings' range; the lid,
/// cheek and squint channels are 0..1 weights for a face rig.
pub const EYE_CHANNELS: [&str; 12] = [
    "look_left",
    "look_right",
    "look_up",
    "look_down",
    "lid_close",
    "lid_widen",
    "lid_relax",
    "lower_lid_up",
    "lower_lid_down",
    "cheek_lift",
    "squint_inner",
    "upper_lid_up",
];

const SACCADE_BASE_S: f64 = 0.025;
const SACCADE_PER_DEG_S: f64 = 0.0027;
const MICRO_RISE_S: f64 = 0.02;
const BLINK_DOWN_S: f64 = 0.09;
const BLINK_HOLD_S: f64 = 0.03;
const BLINK_UP_S: f64 = 0.22;
const LOWER_LID_LAG_S: f64 = 0.04;
const UPPER_FOLLOW_LAG_S: f64 = 0.02;
const LOWER_FOLLOW_LAG_S: f64 = 0.05;
const PURSUIT_TAU_S: f64 = 0.08;
const CATCH_UP_DEG: f32 = 1.5;
const GAZE_BLINK_DEG: f32 = 20.0;
const HISTORY_S: f64 = 1.0;
const PUPIL_RANGE: [f32; 2] = [0.85, 1.2];

/// The generator's settings. Angles are degrees (yaw toward the character's left, pitch up), times are seconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EyeSettings {
    pub direction: [f32; 2],
    pub range: [f32; 3],
    pub fixation: [f32; 2],
    pub look_away: [f32; 2],
    pub look_away_chance: f32,
    pub look_away_size: [f32; 2],
    pub scatter: f32,
    pub micro_interval: [f32; 2],
    pub micro_size: [f32; 2],
    pub micro_decay: f32,
    pub drift: f32,
    pub blink_gap: f32,
    pub blink_mean: f32,
    pub blink_max: f32,
    pub double_blink: f32,
    pub partial_blink: f32,
    pub gaze_blink: f32,
    pub widen: f32,
    pub relax: f32,
    pub squint: f32,
    pub cheek: f32,
    pub pupil: f32,
    pub hippus: f32,
}

impl Default for EyeSettings {
    fn default() -> Self {
        EyeSettings {
            direction: [0.0, 0.0],
            range: [35.0, 25.0, 30.0],
            fixation: [1.0, 3.2],
            look_away: [0.4, 1.4],
            look_away_chance: 0.25,
            look_away_size: [6.0, 18.0],
            scatter: 1.2,
            micro_interval: [0.3, 1.1],
            micro_size: [0.08, 0.35],
            micro_decay: 0.3,
            drift: 0.15,
            blink_gap: 1.8,
            blink_mean: 2.4,
            blink_max: 7.5,
            double_blink: 0.09,
            partial_blink: 0.2,
            gaze_blink: 0.45,
            widen: 0.0,
            relax: 0.1,
            squint: 0.0,
            cheek: 0.0,
            pupil: 1.0,
            hippus: 0.025,
        }
    }
}

/// One eye at one instant: its direction in degrees, its pupil scale (the eye material's dilation range) and its
/// twelve channels in `EYE_CHANNELS` order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct EyeState {
    pub yaw: f32,
    pub pitch: f32,
    pub pupil: f32,
    pub channels: [f32; 12],
}

impl EyeState {
    pub fn channel(&self, id: &str) -> Option<f32> {
        EYE_CHANNELS.iter().position(|c| *c == id).map(|k| self.channels[k])
    }
}

/// Both eyes at time `t` seconds since the generator started: index 0 is the left eye (+X), 1 the right.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct EyeFrame {
    pub t: f64,
    pub eyes: [EyeState; 2],
}

#[derive(Debug, Clone)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, r: [f32; 2]) -> f64 {
        r[0] as f64 + (r[1] - r[0]) as f64 * self.unit()
    }

    fn chance(&mut self, p: f32) -> bool {
        self.unit() < p as f64
    }

    fn exp(&mut self, mean: f64) -> f64 {
        -mean * (1.0 - self.unit()).max(1e-12).ln()
    }

    fn gauss(&mut self) -> f64 {
        let (u, v) = (self.unit().max(1e-12), self.unit());
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }

    fn angle(&mut self) -> f64 {
        std::f64::consts::TAU * self.unit()
    }
}

#[derive(Debug, Clone, Copy)]
struct Hold {
    start: f64,
    dur: f64,
    end: f64,
    from: Vec2,
    to: Vec2,
    away: bool,
}

#[derive(Debug, Clone, Copy)]
struct Blink {
    start: f64,
    depth: f32,
}

#[derive(Debug, Clone, Copy)]
struct Micro {
    at: f64,
    offset: Vec2,
}

#[derive(Debug, Clone, Copy)]
struct Wave {
    freq: f64,
    phase: f64,
    amp: f32,
}

#[derive(Debug, Clone, Copy)]
struct Saccade {
    start: f64,
    dur: f64,
    from: [Vec2; 2],
    to: [Vec2; 2],
}

#[derive(Debug, Clone)]
struct Follow {
    target: Vec3,
    eyes: [Vec3; 2],
    gaze: [Vec2; 2],
    saccade: Option<Saccade>,
    upper: f32,
    lower: f32,
    near: f32,
}

/// A seeded eye motion generator with no clock of its own: the caller advances it by elapsed seconds. In idle mode
/// it alternates fixations near the authored direction with look-aways, joined by saccades whose duration grows
/// with their amplitude; micro-saccades decay back, a slow drift wanders, a blink stream runs independently of the
/// gaze (double and partial blinks, a fast downstroke and a slower release), the lids follow the vertical gaze with
/// a lag, the lower lid's squeeze lags the blink, and the pupil oscillates. In follow mode the eyes track a target
/// point with catch-up saccades and smooth pursuit instead of fixations. The same seed and settings give the same
/// idle motion however the elapsed time is split into steps.
#[derive(Debug, Clone)]
pub struct EyeMotion {
    settings: EyeSettings,
    t: f64,
    gaze_rng: Rng,
    micro_rng: Rng,
    blink_rng: Rng,
    holds: VecDeque<Hold>,
    micros: VecDeque<Micro>,
    micro_next: f64,
    blinks: VecDeque<Blink>,
    blink_next: f64,
    drift: [[Wave; 3]; 2],
    wobble: [Wave; 4],
    hippus: [Wave; 2],
    follow: Option<Follow>,
}

fn profile(tau: f64, amplitude: f32) -> f32 {
    let tau = tau.clamp(0.0, 1.0);
    let k = 0.6 * (amplitude as f64 / 40.0).min(1.0);
    let s = 1.0 - (1.0 - tau).powf(1.0 + k);
    (s * s * s * (10.0 - 15.0 * s + 6.0 * s * s)) as f32
}

fn saccade_time(amplitude: f32) -> f64 {
    SACCADE_BASE_S + SACCADE_PER_DEG_S * amplitude as f64
}

fn blink_closure(s: f64) -> f32 {
    if s < 0.0 {
        0.0
    } else if s < BLINK_DOWN_S {
        let x = 1.0 - s / BLINK_DOWN_S;
        (1.0 - x * x) as f32
    } else if s < BLINK_DOWN_S + BLINK_HOLD_S {
        1.0
    } else {
        let r = (s - BLINK_DOWN_S - BLINK_HOLD_S) / BLINK_UP_S;
        if r >= 1.0 {
            0.0
        } else {
            (1.0 - r).powf(2.2) as f32
        }
    }
}

fn blink_length() -> f64 {
    BLINK_DOWN_S + BLINK_HOLD_S + BLINK_UP_S
}

fn waves(rng: &mut Rng, freq: [f32; 2], amps: &[f32]) -> Vec<Wave> {
    amps.iter().map(|a| Wave { freq: rng.range(freq), phase: rng.angle(), amp: *a }).collect()
}

fn sum(waves: &[Wave], t: f64) -> f32 {
    waves.iter().map(|w| w.amp * (std::f64::consts::TAU * w.freq * t + w.phase).sin() as f32).sum()
}

impl EyeMotion {
    pub fn new(seed: u64, settings: EyeSettings) -> EyeMotion {
        let mut setup = Rng::new(seed ^ 0x005E_ED0F_E7E5);
        let gaze_rng = Rng::new(setup.next());
        let micro_rng = Rng::new(setup.next());
        let mut blink_rng = Rng::new(setup.next());
        let d = settings.drift;
        let mut axis = || -> [Wave; 3] {
            let w = waves(&mut setup, [0.05, 0.5], &[0.5 * d, 0.3 * d, 0.2 * d]);
            [w[0], w[1], w[2]]
        };
        let drift = [axis(), axis()];
        let wb = waves(&mut setup, [0.03, 0.2], &[0.15, 0.15, 0.15, 0.15]);
        let hp = waves(&mut setup, [0.08, 0.4], &[1.0, 0.6]);
        let start = Vec2::from(settings.direction);
        let first_blink = blink_rng.range([0.4, settings.blink_gap.max(0.5)]);
        let mut out = EyeMotion {
            settings,
            t: 0.0,
            gaze_rng,
            micro_rng,
            blink_rng,
            holds: VecDeque::new(),
            micros: VecDeque::new(),
            micro_next: 0.0,
            blinks: VecDeque::new(),
            blink_next: first_blink,
            drift,
            wobble: [wb[0], wb[1], wb[2], wb[3]],
            hippus: [hp[0], hp[1]],
            follow: None,
        };
        let first = out.gaze_rng.range(out.settings.fixation);
        out.holds.push_back(Hold { start: 0.0, dur: 0.0, end: first, from: start, to: start, away: false });
        out.micro_next = out.micro_rng.range(out.settings.micro_interval);
        out
    }

    pub fn settings(&self) -> &EyeSettings {
        &self.settings
    }

    /// Changes the settings from now on; the authored direction takes effect at the next fixation.
    pub fn set_settings(&mut self, settings: EyeSettings) {
        self.settings = settings;
    }

    pub fn time(&self) -> f64 {
        self.t
    }

    /// Follow a target point in the head's frame (metres, X to the character's left, Y up, Z forward) from the two
    /// eye centres in the same frame. Call again whenever the target moves.
    pub fn follow(&mut self, target: [f32; 3], eyes: [[f32; 3]; 2]) {
        let gaze = match &self.follow {
            Some(f) => f.gaze,
            None => {
                let g = self.idle_gaze(self.t);
                [g, g]
            }
        };
        let old = self.follow.take();
        self.follow = Some(Follow {
            target: Vec3::from(target),
            eyes: [Vec3::from(eyes[0]), Vec3::from(eyes[1])],
            gaze,
            saccade: old.as_ref().and_then(|f| f.saccade),
            upper: old.as_ref().map_or(0.0, |f| f.upper),
            lower: old.as_ref().map_or(0.0, |f| f.lower),
            near: old.as_ref().map_or(0.0, |f| f.near),
        });
    }

    /// Back to idle fixations, starting from where the eyes look now.
    pub fn idle(&mut self) {
        let Some(f) = self.follow.take() else { return };
        let g = (f.gaze[0] + f.gaze[1]) * 0.5;
        self.holds.clear();
        let end = self.t + self.gaze_rng.range(self.settings.fixation);
        self.holds.push_back(Hold { start: self.t, dur: 0.0, end, from: g, to: g, away: false });
    }

    fn limit(&self, g: Vec2) -> Vec2 {
        let r = self.settings.range;
        Vec2::new(g.x.clamp(-r[0], r[0]), g.y.clamp(-r[2], r[1]))
    }

    fn add_blink(&mut self, start: f64, depth: f32) {
        let at = self.blinks.iter().position(|b| b.start > start).unwrap_or(self.blinks.len());
        self.blinks.insert(at, Blink { start, depth });
    }

    fn extend_holds(&mut self, until: f64) {
        while self.holds.back().is_some_and(|h| h.end <= until) {
            let last = *self.holds.back().unwrap();
            let s = self.settings;
            let base = Vec2::from(s.direction);
            let away = !last.away && self.gaze_rng.chance(s.look_away_chance);
            let to = if away {
                let a = self.gaze_rng.angle();
                let size = self.gaze_rng.range(s.look_away_size) as f32;
                base + Vec2::new(a.cos() as f32 * size, a.sin() as f32 * size * 0.6)
            } else {
                let sc = s.scatter as f64;
                base + Vec2::new((self.gaze_rng.gauss() * sc) as f32, (self.gaze_rng.gauss() * sc * 0.7) as f32)
            };
            let to = self.limit(to);
            let amplitude = last.to.distance(to);
            let dur = saccade_time(amplitude);
            let span = self.gaze_rng.range(if away { s.look_away } else { s.fixation });
            let start = last.end;
            if amplitude > GAZE_BLINK_DEG && self.gaze_rng.chance(s.gaze_blink) {
                self.add_blink(start - 0.01, 1.0);
            }
            self.holds.push_back(Hold { start, dur, end: start + dur + span, from: last.to, to, away });
        }
    }

    fn trim(&mut self, now: f64) {
        while self.holds.len() > 2 && self.holds[1].end < now - HISTORY_S {
            self.holds.pop_front();
        }
        let keep = 6.0 * self.settings.micro_decay.max(0.01) as f64;
        while self.micros.front().is_some_and(|m| m.at < now - keep) {
            self.micros.pop_front();
        }
        while self.blinks.front().is_some_and(|b| b.start + blink_length() + HISTORY_S < now) {
            self.blinks.pop_front();
        }
    }

    fn idle_gaze(&self, t: f64) -> Vec2 {
        let h = self.holds.iter().rev().find(|h| h.start <= t).or(self.holds.front());
        let Some(h) = h else { return Vec2::from(self.settings.direction) };
        if h.dur > 0.0 && t < h.start + h.dur {
            h.from + (h.to - h.from) * profile((t - h.start) / h.dur, h.from.distance(h.to))
        } else {
            h.to
        }
    }

    fn in_saccade(&self, t: f64) -> bool {
        if let Some(f) = &self.follow {
            return f.saccade.is_some_and(|s| t >= s.start && t < s.start + s.dur);
        }
        self.holds.iter().any(|h| h.dur > 0.0 && t >= h.start && t < h.start + h.dur)
    }

    fn extend_micros(&mut self, until: f64) {
        while self.micro_next <= until {
            let at = self.micro_next;
            self.micro_next += self.micro_rng.range(self.settings.micro_interval);
            if self.in_saccade(at) {
                continue;
            }
            let back = -self.micro_offset(at);
            let a = self.micro_rng.angle();
            let random = Vec2::new(a.cos() as f32, a.sin() as f32);
            let dir = (random + back.normalize_or_zero() * (back.length() * 4.0).min(1.0)).normalize_or_zero();
            let size = self.micro_rng.range(self.settings.micro_size) as f32;
            self.micros.push_back(Micro { at, offset: dir * size });
        }
    }

    fn micro_offset(&self, t: f64) -> Vec2 {
        let decay = self.settings.micro_decay.max(0.01) as f64;
        self.micros
            .iter()
            .filter(|m| m.at <= t && m.at >= t - 6.0 * decay)
            .map(|m| {
                let s = t - m.at;
                let k = if s < MICRO_RISE_S { s / MICRO_RISE_S } else { (-(s - MICRO_RISE_S) / decay).exp() };
                m.offset * k as f32
            })
            .sum()
    }

    fn extend_blinks(&mut self, until: f64) {
        while self.blink_next <= until {
            let s = self.settings;
            let start = self.blink_next;
            let depth = if self.blink_rng.chance(s.partial_blink) { self.blink_rng.range([0.45, 0.8]) as f32 } else { 1.0 };
            self.add_blink(start, depth);
            if self.blink_rng.chance(s.double_blink) {
                let gap = self.blink_rng.range([0.16, 0.28]);
                self.add_blink(start + gap, 1.0);
            }
            let wait = (s.blink_gap as f64 + self.blink_rng.exp(s.blink_mean as f64)).min(s.blink_max.max(s.blink_gap) as f64);
            self.blink_next = start + wait.max(0.3);
        }
    }

    fn closure(&self, t: f64) -> f32 {
        self.blinks.iter().map(|b| b.depth * blink_closure(t - b.start)).fold(0.0, f32::max)
    }

    fn drift(&self, t: f64) -> Vec2 {
        Vec2::new(sum(&self.drift[0], t), sum(&self.drift[1], t))
    }

    fn wobble(&self, k: usize, t: f64) -> f32 {
        1.0 + sum(&self.wobble[k..k + 1], t)
    }

    fn step_follow(&mut self, t0: f64, t1: f64) {
        let range = self.settings.range;
        let gaze_blink = self.settings.gaze_blink;
        let Some(f) = self.follow.as_mut() else { return };
        let mut desired = [Vec2::ZERO; 2];
        for (k, d) in desired.iter_mut().enumerate() {
            let v = f.target - f.eyes[k];
            let yaw = v.x.atan2(v.z).to_degrees();
            let pitch = v.y.atan2((v.x * v.x + v.z * v.z).sqrt()).to_degrees();
            *d = Vec2::new(yaw.clamp(-range[0], range[0]), pitch.clamp(-range[2], range[1]));
        }
        let mid = (f.eyes[0] + f.eyes[1]) * 0.5;
        let distance = (f.target - mid).length().max(0.05);
        f.near = (0.3 / distance).min(1.0);
        let mut t = t0;
        let mut blink_at: Option<f64> = None;
        if let Some(s) = f.saccade {
            if t1 < s.start + s.dur {
                let tau = (t1 - s.start) / s.dur;
                let a = s.from[0].distance(s.to[0]);
                f.gaze = [s.from[0] + (s.to[0] - s.from[0]) * profile(tau, a), s.from[1] + (s.to[1] - s.from[1]) * profile(tau, a)];
                return;
            }
            f.gaze = s.to;
            f.saccade = None;
            t = s.start + s.dur;
        }
        let error = f.gaze[0].distance(desired[0]).max(f.gaze[1].distance(desired[1]));
        if error > CATCH_UP_DEG {
            let amplitude = ((f.gaze[0].distance(desired[0]) + f.gaze[1].distance(desired[1])) * 0.5).max(error * 0.5);
            let s = Saccade { start: t, dur: saccade_time(amplitude), from: f.gaze, to: desired };
            if amplitude > GAZE_BLINK_DEG {
                blink_at = Some(t - 0.01);
            }
            f.saccade = Some(s);
            if t1 >= s.start + s.dur {
                f.gaze = desired;
                f.saccade = None;
            } else {
                let tau = (t1 - s.start) / s.dur;
                f.gaze = [s.from[0] + (s.to[0] - s.from[0]) * profile(tau, amplitude), s.from[1] + (s.to[1] - s.from[1]) * profile(tau, amplitude)];
            }
        } else {
            let k = 1.0 - (-(t1 - t).max(0.0) / PURSUIT_TAU_S).exp() as f32;
            for (g, d) in f.gaze.iter_mut().zip(desired) {
                *g += (d - *g) * k;
            }
        }
        if let Some(at) = blink_at {
            if self.gaze_rng.chance(gaze_blink) {
                self.add_blink(at, 1.0);
            }
        }
    }

    /// Advances the generator by `dt` seconds (negative or non-finite steps count as zero) and returns both eyes.
    pub fn advance(&mut self, dt: f64) -> EyeFrame {
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        let t0 = self.t;
        let t1 = t0 + dt;
        self.t = t1;
        if self.follow.is_some() {
            self.step_follow(t0, t1);
        } else {
            self.extend_holds(t1);
        }
        self.extend_blinks(t1);
        self.extend_micros(t1);
        let frame = self.frame(t1, dt);
        self.trim(t1);
        frame
    }

    fn frame(&mut self, t: f64, dt: f64) -> EyeFrame {
        let s = self.settings;
        let follow = self.follow.is_some();
        let small = if follow { 0.5 } else { 1.0 };
        let jitter = (self.micro_offset(t) + self.drift(t)) * small;
        let gaze = match &self.follow {
            Some(f) => [f.gaze[0] + jitter, f.gaze[1] + jitter],
            None => {
                let g = self.idle_gaze(t) + jitter;
                [g, g]
            }
        };
        let (upper, lower) = match self.follow.as_mut() {
            Some(f) => {
                let pitch = (f.gaze[0].y + f.gaze[1].y) * 0.5;
                f.upper += (pitch - f.upper) * (1.0 - (-dt / UPPER_FOLLOW_LAG_S).exp()) as f32;
                f.lower += (pitch - f.lower) * (1.0 - (-dt / LOWER_FOLLOW_LAG_S).exp()) as f32;
                (f.upper, f.lower)
            }
            None => (self.idle_gaze(t - UPPER_FOLLOW_LAG_S).y, self.idle_gaze(t - LOWER_FOLLOW_LAG_S).y),
        };
        let near = self.follow.as_ref().map_or(0.0, |f| f.near);
        let b = self.closure(t);
        let b_lag = self.closure(t - LOWER_LID_LAG_S);
        let r = s.range;
        let up = (upper.max(0.0) / r[1].max(1e-3)).min(1.0);
        let down = ((-upper).max(0.0) / r[2].max(1e-3)).min(1.0);
        let lower_up = (lower.max(0.0) / r[1].max(1e-3)).min(1.0);
        let lower_down = ((-lower).max(0.0) / r[2].max(1e-3)).min(1.0);
        let widen = s.widen * self.wobble(0, t);
        let relax = s.relax * self.wobble(1, t);
        let squint = s.squint * self.wobble(2, t);
        let cheek = s.cheek * self.wobble(3, t);
        let pupil = (s.pupil + s.hippus * sum(&self.hippus, t) / 1.6 - 0.06 * near).clamp(PUPIL_RANGE[0], PUPIL_RANGE[1]);
        let one = |g: Vec2| -> EyeState {
            let unit = |x: f32| x.clamp(0.0, 1.0);
            let channels = [
                unit(g.x.max(0.0) / r[0].max(1e-3)),
                unit((-g.x).max(0.0) / r[0].max(1e-3)),
                unit(g.y.max(0.0) / r[1].max(1e-3)),
                unit((-g.y).max(0.0) / r[2].max(1e-3)),
                unit(b + 0.3 * down * (1.0 - b)),
                unit(widen * (1.0 - b)),
                unit(relax * (1.0 - b)),
                unit(0.28 * b_lag + 0.5 * squint + 0.4 * cheek + 0.15 * lower_up),
                unit(0.35 * lower_down),
                unit(cheek),
                unit(squint),
                unit(0.55 * up * (1.0 - b)),
            ];
            EyeState { yaw: g.x, pitch: g.y, pupil, channels }
        };
        EyeFrame { t, eyes: [one(gaze[0]), one(gaze[1])] }
    }
}
