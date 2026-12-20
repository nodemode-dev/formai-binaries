use glam::{Quat, Vec3};

use crate::pose::Pose;

pub struct Finger {
    pub name: String,
    pub nodes: Vec<usize>,
    pub thumb: bool,
}

pub struct Drive {
    pub curl: f32,
    pub spread: f32,
    pub fist: f32,
}

fn profile(len: usize, thumb: bool) -> Vec<f32> {
    let full: &[f32] = if thumb { &[20.0, 45.0, 55.0] } else { &[75.0, 95.0, 65.0] };
    match len {
        0 => Vec::new(),
        1 => vec![90.0],
        2 => vec![85.0, 85.0],
        3 => full.to_vec(),
        n => {
            let mut v = full.to_vec();
            v.resize(n, 0.0);
            v
        }
    }
}

fn palm_normal(base: &Pose, hand: usize, fingers: &[Finger]) -> (Vec3, Vec3, f32) {
    let hp = base.pos(hand);
    let heads: Vec<(usize, Vec3)> = fingers.iter().enumerate().filter(|(_, f)| !f.thumb && !f.nodes.is_empty()).map(|(i, f)| (i, base.pos(f.nodes[0]))).collect();
    let mut mean = Vec3::ZERO;
    for f in fingers.iter().filter(|f| !f.thumb && f.nodes.len() >= 2) {
        mean += base.pos(f.nodes[f.nodes.len() - 1]) - base.pos(f.nodes[0]);
    }
    if mean.length() < 1e-6 {
        mean = heads.first().map(|h| h.1 - hp).unwrap_or(Vec3::X);
    }
    let mean = mean.normalize_or_zero();
    let (mut best, mut across, mut spacing) = (0.0f32, Vec3::ZERO, 0.02f32);
    for (i, a) in &heads {
        for (j, b) in &heads {
            if j > i && (*b - *a).length() > best {
                best = (*b - *a).length();
                across = *b - *a;
            }
        }
    }
    if heads.len() > 1 {
        spacing = best / (heads.len() as f32 - 1.0);
    }
    if across.length() < 1e-6 {
        across = mean.cross(Vec3::Y);
    }
    let mut n = across.normalize_or_zero().cross(mean).normalize_or_zero();
    if n == Vec3::ZERO {
        n = Vec3::NEG_Y;
    }
    if n.y.abs() > 0.3 {
        if n.y > 0.0 {
            n = -n;
        }
    } else {
        let toward = Vec3::new(-hp.x, 0.0, 0.0).normalize_or_zero();
        if toward != Vec3::ZERO && n.dot(toward) < 0.0 {
            n = -n;
        }
    }
    (n, mean, spacing.max(1e-4))
}

pub fn apply(cur: &mut Pose, base: &Pose, hand: usize, fingers: &[Finger], drive: &Drive, per: &dyn Fn(&str) -> f32, fk: &dyn Fn(usize) -> Quat) {
    if fingers.is_empty() {
        return;
    }
    let (normal, mean, spacing) = palm_normal(base, hand, fingers);
    let side = normal.cross(mean);
    let heads: Vec<Vec3> = fingers.iter().filter(|f| !f.thumb && !f.nodes.is_empty()).map(|f| base.pos(f.nodes[0])).collect();
    let center = if heads.is_empty() { Vec3::ZERO } else { heads.iter().copied().sum::<Vec3>() / heads.len() as f32 };
    for f in fingers {
        let total = (drive.curl + drive.fist + per(&f.name)).clamp(-0.4, 1.2);
        let prof = profile(f.nodes.len(), f.thumb);
        let factor = if f.thumb || f.nodes.is_empty() { 0.0 } else { (side.dot(base.pos(f.nodes[0]) - center) / spacing).clamp(-2.0, 2.0) };
        let spread_deg = drive.spread * 20.0 * factor;
        for (k, &node) in f.nodes.iter().enumerate() {
            let d = if k + 1 < f.nodes.len() { base.pos(f.nodes[k + 1]) - base.pos(node) } else if k > 0 { base.pos(node) - base.pos(f.nodes[k - 1]) } else { mean };
            let axis_w = d.normalize_or_zero().cross(normal).normalize_or_zero();
            let inv = base.wq[node].inverse();
            let curl = if axis_w == Vec3::ZERO { Quat::IDENTITY } else { Quat::from_axis_angle(inv * axis_w, (total * prof[k]).to_radians()) };
            let spread = if k == 0 && spread_deg != 0.0 { Quat::from_axis_angle(inv * normal, spread_deg.to_radians()) } else { Quat::IDENTITY };
            cur.q[node] = (base.q[node] * fk(node) * spread * curl).normalize();
        }
    }
}
