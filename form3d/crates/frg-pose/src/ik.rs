use glam::{Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::skeleton::{rotate_world, set_world_rotation, Limb, Skeleton};

/// The plane a drag moves in: through the dragged point, facing the camera along `normal` (the view direction).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewPlane {
    pub normal: [f32; 3],
}

/// What a two-link solve reached: the end joint's distance to the target (0 when reached), and whether the reach
/// was clamped to the limb's length.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reach {
    pub miss: f32,
    pub clamped: bool,
}

/// Clamps a target to a chain's reach. Without a view plane, toward the chain's root; with one, onto the circle where
/// that plane (through the target) cuts the reach sphere, so the clamp never moves the target in camera depth.
pub fn clamp_reach(root: Vec3, target: Vec3, reach: f32, view: Option<ViewPlane>) -> (Vec3, bool) {
    let off = target - root;
    if off.length() <= reach {
        return (target, false);
    }
    let Some(n) = view.and_then(|v| Vec3::from(v.normal).try_normalize()) else {
        return (root + off.normalize_or_zero() * reach, true);
    };
    let centre = root + n * (target - root).dot(n);
    let h = (centre - root).length();
    if h >= reach {
        return (root + (centre - root).normalize_or_zero() * reach, true);
    }
    let radius = (reach * reach - h * h).sqrt();
    let dir = (target - centre).try_normalize().unwrap_or(Vec3::ZERO);
    (centre + dir * radius, true)
}

fn frame(x: Vec3, n: Vec3) -> Option<Mat3> {
    let x = x.try_normalize()?;
    let n = (n - x * x.dot(n)).try_normalize()?;
    Some(Mat3::from_cols(x, n, x.cross(n)))
}

/// Two-link analytic IK on a limb: the end joint goes to `target` (pre-placement world space) with the existing bend
/// plane carried along by the shortest arc from the old reach direction to the new one; a straight limb bends
/// about its hinge (elbows back, knees forward; the anatomical pole if it has none). Reach is clamped to the chain's length (onto the
/// view plane's circle when one is given). `keep_end` holds the end joint's world rotation (a planted foot, a hand
/// that keeps its angle).
pub fn two_link(skel: &Skeleton, locals: &mut [Quat], root: Vec3, limb: Limb, target: Vec3, view: Option<ViewPlane>, keep_end: bool) -> Option<Reach> {
    let [a, b, c] = skel.chain(limb)?;
    let w = skel.world(locals, root);
    let (pa, pb, pc) = (w[a].p, w[b].p, w[c].p);
    let (l1, l2) = ((pb - pa).length(), (pc - pb).length());
    if l1 <= 1e-6 || l2 <= 1e-6 {
        return None;
    }
    let reach = (l1 + l2) * 0.9999;
    let (goal, clamped) = clamp_reach(pa, target, reach, view);
    let end_rotation = w[c].r;
    let u = (pc - pa).try_normalize().or_else(|| (pb - pa).try_normalize())?;
    let mut k = (pb - pa) - u * u.dot(pb - pa);
    if k.length() < 1e-3 * l1 {
        let pole = skel.hinge(limb, &w).map_or(limb.pole(), |h| -h.cross(u));
        k = pole - u * u.dot(pole);
        if k.length() < 1e-6 {
            k = Vec3::Y - u * u.dot(Vec3::Y);
        }
    }
    let k = k.normalize();
    let u2 = (goal - pa).try_normalize()?;
    let k2 = Quat::from_rotation_arc(u, u2) * k;
    let k2 = (k2 - u2 * u2.dot(k2)).try_normalize()?;
    let d = (goal - pa).length().clamp((l1 - l2).abs() + 1e-6, reach);
    let cos = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
    let sin = (1.0 - cos * cos).max(0.0).sqrt();
    let nb = pa + (u2 * cos + k2 * sin) * l1;
    let nc = pa + u2 * d;
    let (Some(f1), Some(f2)) = (frame(pb - pa, u.cross(k)), frame(nb - pa, u2.cross(k2))) else { return None };
    let r1 = Quat::from_mat3(&(f2 * f1.transpose())).normalize();
    rotate_world(skel, locals, a, r1);
    let w = skel.world(locals, root);
    if let (Some(from), Some(to)) = ((w[c].p - w[b].p).try_normalize(), (nc - nb).try_normalize()) {
        rotate_world(skel, locals, b, Quat::from_rotation_arc(from, to));
    }
    if keep_end {
        set_world_rotation(skel, locals, c, end_rotation);
    }
    let w = skel.world(locals, root);
    Some(Reach { miss: (w[c].p - target).length(), clamped })
}

/// Rotates a chain of joints so `effector` (a function of the pose) moves toward `target`, each joint taking its
/// share of the rotation about its own pivot, repeated so the shared rotation converges.
pub(crate) fn shared(skel: &Skeleton, locals: &mut [Quat], root: Vec3, joints: &[(usize, f32)], effector: impl Fn(&[crate::skeleton::Frame]) -> Option<Vec3>, target: Vec3) {
    let pivot_of = |w: &[crate::skeleton::Frame]| joints.first().map(|(j, _)| w[*j].p);
    for _ in 0..6 {
        let w = skel.world(locals, root);
        let (Some(e), Some(pivot)) = (effector(&w), pivot_of(&w)) else { return };
        let (Some(from), Some(to)) = ((e - pivot).try_normalize(), (target - pivot).try_normalize()) else { return };
        let q = Quat::from_rotation_arc(from, to);
        if q.w.abs() > 1.0 - 1e-9 {
            return;
        }
        for (j, share) in joints {
            rotate_world(skel, locals, *j, Quat::IDENTITY.slerp(q, *share));
        }
    }
}
