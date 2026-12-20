use glam::{Quat, Vec3};

use crate::model::PistonRec;
use crate::pose::Pose;

fn swing(p: &mut Pose, node: usize, mount: Quat, axis_local: Vec3, toward: Vec3, max_deg: f32) {
    let from = (mount * axis_local).normalize_or_zero();
    let want = toward.normalize_or_zero();
    if from == Vec3::ZERO || want == Vec3::ZERO {
        return;
    }
    let ang = from.dot(want).clamp(-1.0, 1.0).acos();
    let limit = max_deg.to_radians();
    let d = glam::DQuat::from_rotation_arc(from.as_dvec3(), want.as_dvec3());
    let mut q = Quat::from_xyzw(d.x as f32, d.y as f32, d.z as f32, d.w as f32);
    if ang > limit && ang > 1e-6 {
        q = Quat::IDENTITY.slerp(q, limit / ang);
    }
    p.set_world_rot(node, (q * mount).normalize());
    p.fk();
}

pub fn solve(p: &mut Pose, base: &Pose, body: usize, rod: usize, rec: &PistonRec) {
    let (a0, b0) = (base.pos(body), base.pos(rod));
    let rest = (b0 - a0).length();
    let axis = (b0 - a0).normalize_or_zero();
    let body_local = base.wq[body].inverse() * axis;
    let rod_local = base.wq[rod].inverse() * -axis;
    let (mount_body, mount_rod) = (p.wq[body], p.wq[rod]);
    for _ in 0..8 {
        let (a, b) = (p.pos(body), p.pos(rod));
        swing(p, body, mount_body, body_local, b - a, rec.max_aim);
        let (a, b) = (p.pos(body), p.pos(rod));
        swing(p, rod, mount_rod, rod_local, a - b, rec.max_aim);
    }
    if rec.mode == "stretch" && rest > 1e-9 {
        let distance = (p.pos(rod) - p.pos(body)).length();
        let s = distance.clamp(rec.stroke_min, rec.stroke_max.max(rec.stroke_min)) / rest;
        let local = body_local.abs();
        let k = if local.x >= local.y && local.x >= local.z {
            0
        } else if local.y >= local.z {
            1
        } else {
            2
        };
        p.s[body][k] = base.s[body][k] * s;
        p.fk();
    }
}
