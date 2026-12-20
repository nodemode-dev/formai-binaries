use glam::{Quat, Vec3};

use crate::pose::Pose;

#[derive(Clone, Copy)]
pub struct Params {
    pub stretch: f32,
    pub soft: f32,
}

pub fn two_bone(p: &mut Pose, chain: &[usize], target: Vec3, end_rot: Quat, pole: Vec3, par: Params) -> f32 {
    let (a, b, c) = (chain[0], chain[1], chain[chain.len() - 1]);
    let (pa, pb, pc) = (p.pos(a), p.pos(b), p.pos(c));
    let l1 = (pb - pa).length() as f64;
    let l2 = (pc - pb).length() as f64;
    let dv = target - pa;
    let d = dv.length() as f64;
    if l1 + l2 < 1e-9 || d < 1e-9 {
        p.set_world_rot(c, end_rot);
        p.fk();
        return 1.0;
    }
    let k = if par.stretch > 0.0 && d > l1 + l2 { 1.0 + (d / (l1 + l2) - 1.0) * par.stretch as f64 } else { 1.0 };
    let (l1, l2) = (l1 * k, l2 * k);
    let lt = l1 + l2;
    let mut reach = d;
    let ds = par.soft as f64 * lt;
    if ds > 1e-9 {
        let start = lt - ds;
        if d > start {
            reach = start + ds * (1.0 - (-(d - start) / ds).exp());
        }
    }
    reach = reach.min(lt).max((l1 - l2).abs() + 1e-9);
    if reach > lt * (1.0 - 2e-6) {
        reach = lt;
    }
    let dir = dv / d as f32;
    let x = (l1 * l1 + reach * reach - l2 * l2) / (2.0 * reach);
    let h = (l1 * l1 - x * x).max(0.0).sqrt();
    let pv = pole - pa;
    let mut perp = pv - dir * pv.dot(dir);
    if perp.length() < 1e-4 * lt as f32 {
        let ob = pb - pa;
        perp = ob - dir * ob.dot(dir);
    }
    if perp.length() < 1e-7 {
        perp = dir.any_orthonormal_vector();
    }
    let perp = perp.normalize();
    let b_new = pa + dir * x as f32 + perp * h as f32;
    let c_new = pa + dir * reach as f32;
    if k != 1.0 {
        for &i in &chain[1..] {
            p.t[i] *= k as f32;
        }
        p.fk();
    }
    let old = (p.pos(b) - pa).normalize_or_zero();
    let new = (b_new - pa).normalize_or_zero();
    if old != Vec3::ZERO && new != Vec3::ZERO {
        let ra = Quat::from_rotation_arc(old, new) * p.wq[a];
        p.set_world_rot(a, ra);
        p.fk();
    }
    let pbn = p.pos(b);
    let old = (p.pos(c) - pbn).normalize_or_zero();
    let new = (c_new - pbn).normalize_or_zero();
    if old != Vec3::ZERO && new != Vec3::ZERO {
        let rb = Quat::from_rotation_arc(old, new) * p.wq[b];
        p.set_world_rot(b, rb);
        p.fk();
    }
    p.set_world_rot(c, end_rot);
    p.fk();
    k as f32
}

pub fn bend_dir(a: Vec3, b: Vec3, c: Vec3, min_ratio: f32) -> Option<Vec3> {
    let line = c - a;
    let len = line.length();
    if len < 1e-6 {
        return None;
    }
    let dir = line / len;
    let off = (b - a) - dir * (b - a).dot(dir);
    if off.length() < min_ratio * len {
        None
    } else {
        Some(off.normalize())
    }
}
