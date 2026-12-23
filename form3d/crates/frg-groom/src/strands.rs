use glam::Vec3;

use crate::curve;
use crate::fibre::Fibres;
use crate::head::Head;
use crate::scalp::Binding;

const TAPER_FROM: f32 = 0.5;

/// Short hairs (brows, lashes) as fibres for a strand renderer: each hair resampled along its spline to `samples`
/// points, its root radius held over the first half and tapering to 15 % at the tip, one colour per hair.
pub(crate) fn short_fibres(hairs: &[Vec<[f32; 3]>], radius: &[f32], colour: &[[f32; 3]], samples: usize) -> Fibres {
    let samples = samples.max(4);
    let mut out = Fibres { samples, ..Default::default() };
    for (i, h) in hairs.iter().enumerate() {
        if h.len() < 2 {
            continue;
        }
        let pts: Vec<Vec3> = h.iter().map(|p| Vec3::from(*p)).collect();
        let smooth = curve::smooth_resample(&pts, samples);
        let r = radius.get(i).copied().unwrap_or(4e-5);
        let c = colour.get(i).copied().or_else(|| colour.first().copied()).unwrap_or([0.05, 0.04, 0.03]);
        for (k, p) in smooth.iter().enumerate() {
            let t = k as f32 / (samples - 1) as f32;
            out.points.push(p.to_array());
            let tip = ((t - TAPER_FROM) / (1.0 - TAPER_FROM)).clamp(0.0, 1.0);
            out.radius.push(r * (1.0 - 0.85 * tip * tip));
            out.colour.push(c);
        }
        out.root_uv.push([0.0, 0.0]);
        out.lock.push(0);
        out.guide.push(i as u32);
        out.id.push(i as u32);
        out.end.push(1.0);
        out.is_guide.push(false);
    }
    out
}

fn frame(skin: &[Vec3], t: [u32; 3], bary: [f32; 3]) -> (Vec3, Vec3, Vec3, Vec3) {
    let (a, b, c) = (skin[t[0] as usize], skin[t[1] as usize], skin[t[2] as usize]);
    let o = a * bary[0] + b * bary[1] + c * bary[2];
    let u = (b - a).normalize_or_zero();
    let n = (b - a).cross(c - a).normalize_or_zero();
    (o, u, n.cross(u), n)
}

/// Hairs bound to head skin triangles carried from one shape of a head to another of the same body model (the
/// same skin vertices, as `Head::from_body` makes them): each point keeps its coordinates in its root triangle's
/// frame (origin at the root, first edge, normal), so the hairs ride a reshaped brow or a photo fit.
pub(crate) fn carry(hairs: &[Vec<[f32; 3]>], bindings: &[Binding], before: &Head, after: &Head) -> Vec<Vec<[f32; 3]>> {
    hairs
        .iter()
        .zip(bindings)
        .map(|(h, b)| {
            let Some(t) = before.skin_triangles.get(b.triangle as usize).copied() else { return h.clone() };
            if after.skin.len() != before.skin.len() || t.iter().any(|v| *v as usize >= before.skin.len()) {
                return h.clone();
            }
            let (o0, u0, v0, n0) = frame(&before.skin, t, b.bary);
            let (o1, u1, v1, n1) = frame(&after.skin, t, b.bary);
            h.iter()
                .map(|p| {
                    let d = Vec3::from(*p) - o0;
                    (o1 + u1 * d.dot(u0) + v1 * d.dot(v0) + n1 * d.dot(n0)).to_array()
                })
                .collect()
        })
        .collect()
}
