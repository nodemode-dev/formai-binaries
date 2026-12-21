use std::collections::BTreeMap;

use glam::Quat;
use serde::{Deserialize, Serialize};

use crate::limits::{from_degrees, to_degrees, to_degrees_near};
use crate::skeleton::Skeleton;
use crate::solve::PoseState;

/// Which way a pose is mirrored across the body's mid-plane (x = 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mirror {
    /// Left and right exchanged: the whole pose reflected.
    Swap,
    /// The left side copied onto the right, the centre made symmetric.
    LeftToRight,
    /// The right side copied onto the left, the centre made symmetric.
    RightToLeft,
}

/// Reflects a world rotation across the x = 0 plane: the quaternion's y and z negated.
pub fn reflect(q: Quat) -> Quat {
    Quat::from_xyzw(q.x, -q.y, -q.z, q.w)
}

/// The delta for joint `to` that mirrors the delta of joint `from`: the change is carried into world terms through
/// `from`'s rest frame, reflected, and carried back through `to`'s rest frame, so it is exact for any pair of joints
/// whose rest frames are mirror images, whatever their local axes.
/// Since 0.15.0 the result is on the Euler branch nearest zero, so a small mirrored turn reads small.
pub fn mirror_delta(rest_world: &[Quat], from: usize, to: usize, delta: [f32; 3]) -> [f32; 3] {
    let world = rest_world[from] * from_degrees(delta) * rest_world[from].inverse();
    let local = rest_world[to].inverse() * reflect(world) * rest_world[to];
    to_degrees_near(local.normalize(), [0.0; 3])
}

/// Live mirrored editing: joint `from`'s delta changed from `old` to `new`, and joint `to` (its partner) holds
/// `partner`. `frames` is every joint's current world frame before its own delta (its parent's posed world
/// rotation times its rest local rotation). The edit's change is taken in world terms through `from`'s frame,
/// reflected across x = 0, and applied on top of the partner's current delta through the partner's frame; the
/// partner's new delta is returned on the Euler branch nearest `partner`, so a slider never jumps by half a turn.
/// An edit that changes nothing returns `partner` unchanged.
pub fn mirror_edit(frames: &[Quat], from: usize, to: usize, old: [f32; 3], new: [f32; 3], partner: [f32; 3]) -> [f32; 3] {
    let f = frames[from];
    let change = f * from_degrees(new) * from_degrees(old).inverse() * f.inverse();
    let g = frames[to];
    let local = g.inverse() * reflect(change) * g * from_degrees(partner);
    to_degrees_near(local.normalize(), partner)
}

fn symmetric(q: Quat) -> Quat {
    let raw = Quat::from_xyzw(q.x, 0.0, 0.0, q.w);
    if raw.length_squared() > 1e-12 {
        raw.normalize()
    } else {
        Quat::IDENTITY
    }
}

impl PoseState {
    /// Mirrors the pose: the deltas (each pair's deltas reflected onto the other joint, centre joints reflected or
    /// made symmetric), the stance (the template mirrored and its offset swapped, or the offset copied side to side;
    /// a copy keeps an asymmetric template as it is) and the hand-placed offset.
    pub fn mirror(&mut self, skel: &Skeleton, mode: Mirror) {
        let rest_world = skel.world_rotations(&skel.rest_rotations());
        let side = |j: usize| skel.side_of(j);
        let mut out: BTreeMap<String, [f32; 3]> = BTreeMap::new();
        let delta_of = |j: usize| self.deltas.get(&skel.names[j]).copied();
        for j in 0..skel.len() {
            let m = skel.mirror[j];
            let s = side(j);
            let keep = |out: &mut BTreeMap<String, [f32; 3]>, e: [f32; 3]| {
                if e.iter().any(|x| x.abs() > 1e-4) {
                    out.insert(skel.names[j].clone(), e);
                }
            };
            if m == j {
                let Some(e) = delta_of(j) else { continue };
                let world = rest_world[j] * from_degrees(e) * rest_world[j].inverse();
                let w2 = match mode {
                    Mirror::Swap => reflect(world),
                    _ => symmetric(world),
                };
                keep(&mut out, to_degrees((rest_world[j].inverse() * w2 * rest_world[j]).normalize()));
                continue;
            }
            let source = match mode {
                Mirror::Swap => m,
                Mirror::LeftToRight => {
                    if s > 0.0 {
                        j
                    } else {
                        m
                    }
                }
                Mirror::RightToLeft => {
                    if s < 0.0 {
                        j
                    } else {
                        m
                    }
                }
            };
            if source == j {
                if let Some(e) = delta_of(j) {
                    keep(&mut out, e);
                }
            } else if let Some(e) = delta_of(source) {
                keep(&mut out, mirror_delta(&rest_world, source, j, e));
            }
        }
        self.deltas = out;
        if let Some(r) = self.stance.as_mut() {
            match mode {
                Mirror::Swap => {
                    r.mirrored = !r.mirrored;
                    r.offset = r.offset.mirrored();
                }
                Mirror::LeftToRight | Mirror::RightToLeft => {
                    let from_left = mode == Mirror::LeftToRight;
                    r.offset = r.offset.copied(from_left);
                }
            }
        }
        match mode {
            Mirror::Swap => self.offset[0] = -self.offset[0],
            _ => self.offset[0] = 0.0,
        }
    }
}
