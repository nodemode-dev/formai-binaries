use glam::Vec3;

use crate::groom::Groom;
use crate::head::Head;

const REACH: f32 = 0.03;
const NEAREST: usize = 4;
const DEEPEST: f32 = 0.9;
const FULL_LENGTH: f32 = 0.0035;

/// How hair darkens the skin it grows from: for each of `points` (a skin mesh's vertices in the body's space, as
/// `Head::origin` is), the linear colour to multiply the skin's by, white where no hair grows. It stands for the
/// roots under the skin and the light the hair keeps off it, which a renderer that draws only strands leaves out:
/// without it the scalp shines between the strands of a clipped side or a fade. It follows the hairline's density,
/// deepens with the hair's length near each point (stubble a little, 1 cm and longer fully) and leans to the
/// hair's own colour.
pub fn scalp_shade(groom: &Groom, head: &Head, points: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let mut out = vec![[1.0f32; 3]; points.len()];
    if groom.guides.is_empty() {
        return out;
    }
    let scalp = &head.scalp;
    let hair = groom.pigment.colour().map(|c| c.clamp(0.0, 1.0));
    let roots: Vec<(Vec3, f32)> = groom.guides.iter().enumerate().map(|(i, g)| (g.root_point(), if groom.is_gone(i) { 0.0 } else { g.length() * g.end })).collect();
    let growth = |v: usize| if groom.growth.len() == scalp.positions.len() { groom.growth[v].clamp(0.0, 1.0) } else { 1.0 };
    let grown: Vec<usize> = (0..scalp.positions.len()).filter(|v| scalp.density[*v] > 0.0).collect();
    let sigma = groom.spacing().max(0.004);
    let depth_of = |p: Vec3| -> f32 {
        let (mut l, mut w) = (0.0f32, 1e-9f32);
        for (r, len) in &roots {
            let k = (-r.distance_squared(p) / (sigma * sigma)).exp();
            l += k * len;
            w += k;
        }
        DEEPEST * (1.0 - (-(l / w) / FULL_LENGTH).exp())
    };
    let shade: Vec<f32> = grown.iter().map(|v| (scalp.density[*v] * growth(*v)).sqrt() * depth_of(scalp.positions[*v])).collect();
    let lo = grown.iter().fold(Vec3::splat(f32::INFINITY), |m, v| m.min(scalp.positions[*v])) - Vec3::splat(REACH);
    let hi = grown.iter().fold(Vec3::splat(f32::NEG_INFINITY), |m, v| m.max(scalp.positions[*v])) + Vec3::splat(REACH);
    let all = scalp.positions.iter().zip(&scalp.density).enumerate().filter(|(_, (p, _))| p.cmpge(lo).all() && p.cmple(hi).all());
    let skin: Vec<(Vec3, f32)> = {
        let mut by = vec![0.0f32; scalp.positions.len()];
        for (v, s) in grown.iter().zip(&shade) {
            by[*v] = *s;
        }
        all.map(|(i, (p, _))| (*p, by[i])).collect()
    };
    for (c, p) in out.iter_mut().zip(points) {
        let q = Vec3::from(*p) - head.origin;
        if q.cmplt(lo).any() || q.cmpgt(hi).any() {
            continue;
        }
        let mut near = [(f32::INFINITY, 0.0f32); NEAREST];
        for (s, k) in &skin {
            let d = s.distance_squared(q);
            if d < near[NEAREST - 1].0 {
                near[NEAREST - 1] = (d, *k);
                near.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
        }
        if near[0].0 > REACH * REACH {
            continue;
        }
        let (mut s, mut w) = (0.0f32, 0.0f32);
        for (d, k) in near.iter().filter(|n| n.0.is_finite()) {
            let u = 1.0 / (d + 1e-10);
            s += k * u;
            w += u;
        }
        let k = s / w;
        *c = hair.map(|h| 1.0 - k * (1.0 - h));
    }
    out
}
