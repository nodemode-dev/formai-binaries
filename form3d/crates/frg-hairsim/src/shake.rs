use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::sim::{Colliders, HeadPose, Report, Sim, DT};

fn d_amplitude() -> f32 {
    30.0
}
fn d_frequency() -> f32 {
    1.6
}
fn d_duration() -> f32 {
    1.5
}
fn d_axis() -> [f32; 3] {
    [0.0, 1.0, 0.0]
}
fn d_settle() -> f32 {
    2.0
}

/// The shake test: the head turns back and forth about `axis` (head frame) by `amplitude` degrees at
/// `frequency` Hz with `sway` metres of side-to-side travel, under a smooth envelope for `duration` seconds,
/// then holds still for `settle` seconds. The hair sees it as a scripted inertial force over time.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Shake {
    #[serde(default = "d_amplitude")]
    pub amplitude: f32,
    #[serde(default = "d_frequency")]
    pub frequency: f32,
    #[serde(default = "d_duration")]
    pub duration: f32,
    #[serde(default = "d_axis")]
    pub axis: [f32; 3],
    #[serde(default)]
    pub sway: f32,
    #[serde(default = "d_settle")]
    pub settle: f32,
}

impl Default for Shake {
    fn default() -> Self {
        Shake { amplitude: d_amplitude(), frequency: d_frequency(), duration: d_duration(), axis: d_axis(), sway: 0.0, settle: d_settle() }
    }
}

impl Shake {
    /// The head at time `t` seconds, from `base`.
    pub fn pose_at(&self, base: &HeadPose, t: f32) -> HeadPose {
        let env = if t <= 0.0 || t >= self.duration { 0.0 } else { (std::f32::consts::PI * t / self.duration).sin().powi(2) };
        let wave = (std::f32::consts::TAU * self.frequency * t).sin() * env;
        let axis = Vec3::from(self.axis).try_normalize().unwrap_or(Vec3::Y);
        let turn = Quat::from_axis_angle(axis, self.amplitude.to_radians() * wave);
        let q = base.q() * turn;
        HeadPose::new(q, base.t() + base.q() * Vec3::X * (self.sway * wave))
    }

    /// Runs the whole test on `sim` from rest and returns every step's report.
    pub fn run(&self, sim: &mut Sim, base: &HeadPose, colliders: &Colliders) -> Vec<Report> {
        sim.reset();
        let steps = ((self.duration + self.settle) / DT).ceil() as usize;
        (0..steps).map(|k| sim.step(self.pose_at(base, k as f32 * DT), colliders, Vec3::ZERO)).collect()
    }
}
