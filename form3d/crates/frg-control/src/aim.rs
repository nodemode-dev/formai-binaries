use glam::Vec3;

use crate::model::EyeRanges;

#[derive(Clone, Copy)]
pub struct Basis {
    pub l: Vec3,
    pub u: Vec3,
    pub f: Vec3,
}

pub const KNEE: f32 = 0.15;

pub fn soft(v: f32, lim: f32) -> f32 {
    if lim <= 1e-6 {
        return 0.0;
    }
    let a = v.abs();
    let start = lim * (1.0 - KNEE);
    if a <= start {
        return v;
    }
    let w = lim * KNEE;
    v.signum() * (start + w * ((a - start) / w).tanh())
}

pub fn angles(dir: Vec3, b: &Basis) -> (f32, f32) {
    let (x, y, z) = (dir.dot(b.l), dir.dot(b.u), dir.dot(b.f));
    let yaw = x.atan2(z).to_degrees();
    let pitch = (-y).atan2((x * x + z * z).sqrt()).to_degrees();
    (yaw, pitch)
}

pub fn direction(yaw: f32, pitch: f32, b: &Basis) -> Vec3 {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    (b.l * y.sin() * p.cos() + b.f * y.cos() * p.cos() - b.u * p.sin()).normalize_or_zero()
}

pub fn limit(dir: Vec3, b: &Basis, left_eye: bool, r: &EyeRanges) -> (Vec3, f32, f32) {
    let (yaw, pitch) = angles(dir, b);
    let toward_left = yaw > 0.0;
    let ylim = if toward_left == left_eye { r.outer } else { r.inner };
    let plim = if pitch > 0.0 { r.down } else { r.up };
    let (y, p) = (soft(yaw, ylim), soft(pitch, plim));
    (direction(y, p, b), y, p)
}

pub fn gaze(eye: Vec3, mid: Vec3, target: Vec3, convergence: f32, min_dist: f32) -> Vec3 {
    let centre = (target - mid).normalize_or_zero();
    let dist = (target - mid).length().max(min_dist);
    let t = mid + centre * dist;
    let own = (t - eye).normalize_or_zero();
    let k = convergence.clamp(0.0, 1.0);
    (centre * (1.0 - k) + own * k).normalize_or_zero()
}
