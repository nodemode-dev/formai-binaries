use glam::{Quat, Vec3};

use crate::pose::Pose;

pub fn spline(cur: &mut Pose, base: &Pose, hips: usize, chain: &[usize], tip_pos: Vec3, tip_rot: Quat) {
    let n = chain.len();
    if n == 0 {
        return;
    }
    let tip = chain[n - 1];
    let mut acc = Quat::IDENTITY;
    for it in 0..5 {
        for &j in chain {
            cur.q[j] = base.q[j];
        }
        cur.fk();
        let anchor = cur.pos(hips);
        let fk_rot = cur.wq[tip];
        let fk_pos = cur.pos(tip);
        let vt = tip_pos - anchor;
        if it == 0 {
            let va = fk_pos - anchor;
            if va.length() > 1e-6 && vt.length() > 1e-6 {
                acc = Quat::from_rotation_arc(va.normalize(), vt.normalize());
            }
        }
        let corr = (tip_rot * (acc * fk_rot).inverse()).normalize();
        let share = 1.0 / n as f32;
        let step = Quat::IDENTITY.slerp(corr, share) * Quat::IDENTITY.slerp(acc, share);
        for &j in chain {
            let par = cur.parent[j].map(|p| cur.wq[p]).unwrap_or(Quat::IDENTITY);
            cur.set_world_rot(j, (step * (par * cur.q[j])).normalize());
        }
        cur.fk();
        let miss = tip_pos - cur.pos(tip);
        if miss.length() < 1e-5 {
            break;
        }
        let now = cur.pos(tip) - anchor;
        if now.length() > 1e-6 && vt.length() > 1e-6 {
            acc = Quat::from_rotation_arc(now.normalize(), vt.normalize()) * acc;
        }
    }
    cur.set_world_rot(tip, tip_rot);
    cur.fk();
}

pub fn spread(cur: &mut Pose, base: &Pose, nodes: &[usize], rots: &[(f32, Quat)]) {
    let n = nodes.len();
    if n == 0 {
        return;
    }
    for &node in nodes {
        cur.q[node] = base.q[node];
    }
    let hat = |c: f32, u: f32| (1.0 - (u - c).abs() / 0.5).max(0.0);
    let us: Vec<f32> = (0..n).map(|k| if n == 1 { 0.5 } else { k as f32 / (n - 1) as f32 }).collect();
    for (c, r) in rots {
        let total: f32 = us.iter().map(|u| hat(*c, *u)).sum();
        if total <= 1e-6 {
            continue;
        }
        for (k, &node) in nodes.iter().enumerate() {
            let f = hat(*c, us[k]) / total;
            if f > 0.0 {
                cur.q[node] = (cur.q[node] * Quat::IDENTITY.slerp(*r, f)).normalize();
            }
        }
    }
}
