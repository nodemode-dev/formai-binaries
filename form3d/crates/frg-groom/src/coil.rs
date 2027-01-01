use glam::Vec3;

use crate::curve::{self, Frame};
use crate::groom::{Curl, CurlShape};

const STEPS_PER_TURN: f32 = 36.0;
const MAX_STEPS: usize = 6000;

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-9)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

struct Axis<'a> {
    p: &'a [Vec3],
    f: &'a [Frame],
    cum: Vec<f32>,
}

impl<'a> Axis<'a> {
    /// The place and frame `u` along. `from` is the span the last place was in, for places asked root first.
    fn at(&self, u: f32, from: &mut usize) -> (Vec3, Vec3, Vec3, Vec3) {
        let n = self.p.len();
        let total = *self.cum.last().unwrap_or(&0.0);
        if n < 2 || total <= 0.0 {
            let f = self.f.first().copied().unwrap_or(Frame { t: Vec3::NEG_Y, n: Vec3::Z, b: Vec3::X });
            return (self.p.first().copied().unwrap_or(Vec3::ZERO), f.t, f.n, f.b);
        }
        let u = u.clamp(0.0, total);
        let mut k = *from;
        while k < n - 1 && self.cum[k] <= u {
            k += 1;
        }
        *from = k;
        let span = (self.cum[k] - self.cum[k - 1]).max(1e-12);
        let a = (u - self.cum[k - 1]) / span;
        let (f0, f1) = (self.f[k - 1], self.f[k]);
        let t = f0.t.lerp(f1.t, a).try_normalize().unwrap_or(f0.t);
        let nn = f0.n.lerp(f1.n, a);
        let nn = (nn - t * nn.dot(t)).try_normalize().unwrap_or(f0.n);
        (self.p[k - 1].lerp(self.p[k], a), t, nn, t.cross(nn))
    }
}

/// The amplitude of `curl` at hair length `s` of `len`: none before the start, growing in over the ramp, then
/// scaled toward `tip` at the end.
pub(crate) fn amplitude(curl: &Curl, shape: &CurlShape, s: f32, len: f32) -> f32 {
    let start = shape.start.clamp(0.0, 0.98) * len;
    if s <= start {
        return 0.0;
    }
    let grown = smoothstep(0.0, curl.ramp.max(1e-4), s - start);
    let along = ((s - start) / (len - start).max(1e-6)).clamp(0.0, 1.0);
    curl.radius.max(0.0) * grown * (1.0 + (shape.tip - 1.0) * along)
}

fn offset(shape: &CurlShape, a: f32, (sin, cos): (f32, f32), n: Vec3, b: Vec3) -> Vec3 {
    let hand = if shape.left { -1.0 } else { 1.0 };
    let flat = shape.flatness.clamp(0.0, 1.0);
    (n * cos + b * (sin * hand * (1.0 - flat))) * a
}

/// `axis` (root first, with its rotation-minimising `frames`) curled by `curl` into `n` points at equal arc
/// length. With `keep_length` the hair is walked by its own length: each step of length ds turns the helix by
/// 2 pi f ds and advances along the axis only as far as the step has length left after the helix's own motion, so
/// the curled hair is as long as the axis and ends higher; a curl too tight to fit its turns coils in place.
/// Without it the offset is added at each axis point (the axis keeps its hang and the hair grows longer).
pub fn curl_path(axis: &[Vec3], frames: &[Frame], curl: &Curl, shape: &CurlShape, n: usize) -> Vec<Vec3> {
    let n = n.max(2);
    if axis.len() < 2 || curl.is_none() {
        return curve::resample(axis, n);
    }
    let ax = Axis { p: axis, f: frames, cum: curve::arc_lengths(axis) };
    let len = *ax.cum.last().unwrap_or(&0.0);
    if len <= 0.0 {
        return curve::resample(axis, n);
    }
    let start = shape.start.clamp(0.0, 0.98) * len;
    let turn = |s: f32| std::f32::consts::TAU * (curl.frequency * (s - start).max(0.0) + curl.phase);
    let ds = (len / 400.0).min(1.0 / (curl.frequency.max(1e-3) * STEPS_PER_TURN)).max(len / MAX_STEPS as f32);
    let steps = ((len / ds).ceil() as usize).clamp(2, MAX_STEPS);
    let ds = len / steps as f32;
    let mut out = Vec::with_capacity(steps + 1);
    let mut span = 1;
    if !shape.keep_length {
        for i in 0..=steps {
            let s = i as f32 * ds;
            let (p, _, nn, b) = ax.at(s, &mut span);
            out.push(p + offset(shape, amplitude(curl, shape, s, len), turn(s).sin_cos(), nn, b));
        }
        return curve::resample(&out, n);
    }
    let mut u = 0.0f32;
    let (p0, mut t, mut nn, mut b) = ax.at(0.0, &mut span);
    let mut o = offset(shape, amplitude(curl, shape, 0.0, len), turn(0.0).sin_cos(), nn, b);
    let mut x = p0 + o;
    out.push(x);
    for i in 1..=steps {
        let s = i as f32 * ds;
        let (wide, turned) = (amplitude(curl, shape, s, len), turn(s).sin_cos());
        let o_next = offset(shape, wide, turned, nn, b);
        let d = o_next - o;
        let td = t.dot(d);
        let disc = td * td - d.length_squared() + ds * ds;
        let du = if disc > 0.0 { (-td + disc.sqrt()).max(0.0) } else { 0.0 };
        u = (u + du).min(len);
        let p;
        (p, t, nn, b) = ax.at(u, &mut span);
        o = offset(shape, wide, turned, nn, b);
        let target = p + o;
        let step = target - x;
        let l = step.length();
        x += if l > ds && l > 0.0 { step * (ds / l) } else { step };
        out.push(x);
    }
    curve::resample(&out, n)
}

/// `path` (with its frames) woven as strand `plait.strand` of a three-strand plait after the start: across by
/// half the width times sin(a) and through by a third of the width times sin(2a), a = 2 pi s / period plus a
/// third of a turn per strand (the three strands' figure-of-eight paths interleave), grown in over 2 cm; the woven
/// hair is then cut back to the length it had, so plaiting shortens the hang as it does in real hair.
pub(crate) fn plait_path(path: &[Vec3], frames: &[Frame], plait: &crate::groom::Plait) -> Vec<Vec3> {
    let n = path.len();
    if n < 2 || plait.width <= 0.0 || plait.period <= 0.0 {
        return path.to_vec();
    }
    let cum = curve::arc_lengths(path);
    let len = *cum.last().unwrap_or(&0.0);
    let start = plait.start.clamp(0.0, 0.98) * len;
    let dense_n = (n * 6).max(64);
    let dense = curve::resample(path, dense_n);
    let dense_frames = curve::frames(&dense, frames.first().map_or(Vec3::Z, |f| f.n));
    let dcum = curve::arc_lengths(&dense);
    let phase = (plait.strand % 3) as f32 / 3.0;
    let woven: Vec<Vec3> = dense
        .iter()
        .zip(&dense_frames)
        .zip(&dcum)
        .map(|((p, f), s)| {
            if *s <= start {
                return *p;
            }
            let grow = smoothstep(0.0, 0.02, s - start);
            let a = std::f32::consts::TAU * ((s - start) / plait.period + phase);
            *p + (f.b * (0.5 * plait.width * a.sin()) + f.n * (0.33 * plait.width * (2.0 * a).sin())) * grow
        })
        .collect();
    let ratio = len / curve::length(&woven).max(1e-9);
    curve::resample(&curve::truncate(&woven, ratio.min(1.0)), n)
}

/// The arc length of a curled hair against its axis (1 when the length is kept).
pub fn length_ratio(axis: &[Vec3], curled: &[Vec3]) -> f32 {
    curve::length(curled) / curve::length(axis).max(1e-9)
}
