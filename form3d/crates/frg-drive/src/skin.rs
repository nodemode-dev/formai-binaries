use std::collections::HashMap;

use frg_core::{Document, Mesh};
use glam::{Mat4, Quat, Vec3};

use crate::skel::{rot_of, Skel};

pub fn morphed(mesh: &Mesh, weights: &[f32]) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = mesh.positions.iter().map(|p| Vec3::from(*p)).collect();
    for (k, m) in mesh.morphs.iter().enumerate() {
        let w = weights.get(k).copied().unwrap_or(0.0);
        if w == 0.0 {
            continue;
        }
        for (o, d) in out.iter_mut().zip(&m.positions) {
            *o += Vec3::from(*d) * w;
        }
    }
    out
}

pub fn influences(mesh: &Mesh, v: usize, limit: usize) -> impl Iterator<Item = (usize, f32)> + '_ {
    mesh.skin.iter().flat_map(move |s| {
        let (j, w) = (s.joints.get(v).copied().unwrap_or([0; 4]), s.weights.get(v).copied().unwrap_or([0.0; 4]));
        (0..4).filter(move |k| w[*k] > 0.0 && (j[*k] as usize) < limit).map(move |k| (j[k] as usize, w[k]))
    })
}

pub fn ordered(mesh: &Mesh, v: usize, limit: usize) -> Vec<(usize, f32)> {
    let mut out: Vec<(usize, f32)> = Vec::with_capacity(4);
    for (j, w) in influences(mesh, v, limit) {
        match out.iter_mut().find(|e| e.0 == j) {
            Some(e) => e.1 += w,
            None => out.push((j, w)),
        }
    }
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    out
}

pub fn lbs_with_morphs(doc: &Document, locals: &[Mat4], weights: &[Vec<f32>]) -> Vec<Vec<[f32; 3]>> {
    let skel = Skel::new(doc);
    let skin = skel.as_ref().map(|s| s.skin(locals));
    doc.meshes
        .iter()
        .enumerate()
        .map(|(mi, mesh)| {
            let base = morphed(mesh, weights.get(mi).map_or(&[][..], |w| w.as_slice()));
            let Some(skin) = skin.as_ref().filter(|_| mesh.skinned()) else { return base.iter().map(|p| p.to_array()).collect() };
            base.iter()
                .enumerate()
                .map(|(v, p)| {
                    let mut acc = Vec3::ZERO;
                    let mut total = 0.0;
                    for (j, w) in influences(mesh, v, skin.len()) {
                        acc += skin[j].transform_point3(*p) * w;
                        total += w;
                    }
                    if total <= 1e-9 {
                        p.to_array()
                    } else {
                        acc.to_array()
                    }
                })
                .collect()
        })
        .collect()
}

pub fn lbs(doc: &Document, locals: &[Mat4]) -> Vec<Vec<[f32; 3]>> {
    lbs_with_morphs(doc, locals, &[])
}

fn dual(m: &Mat4) -> (Quat, Quat) {
    let q = rot_of(m);
    let t = m.w_axis.truncate();
    let qe = Quat::from_xyzw(t.x, t.y, t.z, 0.0) * q * 0.5;
    (q, qe)
}

pub fn dqs_with_morphs(doc: &Document, locals: &[Mat4], weights: &[Vec<f32>]) -> Vec<Vec<[f32; 3]>> {
    let skel = Skel::new(doc);
    let skin = skel.as_ref().map(|s| s.skin(locals));
    let duals: Option<Vec<(Quat, Quat)>> = skin.as_ref().map(|s| s.iter().map(dual).collect());
    doc.meshes
        .iter()
        .enumerate()
        .map(|(mi, mesh)| {
            let base = morphed(mesh, weights.get(mi).map_or(&[][..], |w| w.as_slice()));
            let (Some(skin), Some(duals)) = (skin.as_ref().filter(|_| mesh.skinned()), duals.as_ref()) else { return base.iter().map(|p| p.to_array()).collect() };
            base.iter()
                .enumerate()
                .map(|(v, p)| {
                    let inf = ordered(mesh, v, skin.len());
                    let Some(lead) = inf.first().copied() else { return p.to_array() };
                    let pivot = duals[lead.0].0;
                    let (mut r, mut d) = (Quat::from_xyzw(0.0, 0.0, 0.0, 0.0), Quat::from_xyzw(0.0, 0.0, 0.0, 0.0));
                    for (j, w) in inf {
                        let (qr, qd) = duals[j];
                        let sign = if pivot.dot(qr) < 0.0 { -w } else { w };
                        r += qr * sign;
                        d += qd * sign;
                    }
                    let n = r.length();
                    if n < 1e-9 {
                        return p.to_array();
                    }
                    let (r, d) = (r / n, d / n);
                    let t = d * r.conjugate() * 2.0;
                    (r * *p + Vec3::new(t.x, t.y, t.z)).to_array()
                })
                .collect()
        })
        .collect()
}

pub fn dqs(doc: &Document, locals: &[Mat4]) -> Vec<Vec<[f32; 3]>> {
    dqs_with_morphs(doc, locals, &[])
}

// Patent guardrail (law 13): a painted per-vertex scalar mixes two independent evaluations of the same rest vertex. No joint classification, no phases, no mask derived from weights.
pub fn mix_by_mask(linear: &[[f32; 3]], dual: &[[f32; 3]], mask: Option<&[f32]>) -> Vec<[f32; 3]> {
    linear
        .iter()
        .zip(dual)
        .enumerate()
        .map(|(v, (a, b))| match mask.and_then(|m| m.get(v)).copied().unwrap_or(0.0) {
            m if m <= 0.0 => *a,
            m if m >= 1.0 => *b,
            m => [a[0] * (1.0 - m) + b[0] * m, a[1] * (1.0 - m) + b[1] * m, a[2] * (1.0 - m) + b[2] * m],
        })
        .collect()
}

pub fn blended_with_morphs(doc: &Document, locals: &[Mat4], weights: &[Vec<f32>]) -> Vec<Vec<[f32; 3]>> {
    let linear = lbs_with_morphs(doc, locals, weights);
    let dual = dqs_with_morphs(doc, locals, weights);
    linear.iter().zip(&dual).enumerate().map(|(mi, (a, b))| mix_by_mask(a, b, crate::dqmask::load(doc, mi).as_deref())).collect()
}

pub fn blended(doc: &Document, locals: &[Mat4]) -> Vec<Vec<[f32; 3]>> {
    blended_with_morphs(doc, locals, &[])
}

pub struct Topo {
    pub rep: Vec<usize>,
    pub adj: Vec<Vec<usize>>,
}

pub fn topo(mesh: &Mesh) -> Topo {
    let n = mesh.positions.len();
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for p in &mesh.positions {
        lo = lo.min(Vec3::from(*p));
        hi = hi.max(Vec3::from(*p));
    }
    let q = ((hi - lo).length() * 1e-5).max(1e-9);
    let mut seen: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let mut rep = vec![0usize; n];
    for (i, p) in mesh.positions.iter().enumerate() {
        let key = ((p[0] / q).round() as i64, (p[1] / q).round() as i64, (p[2] / q).round() as i64);
        rep[i] = *seen.entry(key).or_insert(i);
    }
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for t in mesh.indices.as_chunks::<3>().0 {
        let r = [rep[t[0] as usize], rep[t[1] as usize], rep[t[2] as usize]];
        for k in 0..3 {
            let (a, b) = (r[k], r[(k + 1) % 3]);
            if a != b {
                adj[a].push(b);
                adj[b].push(a);
            }
        }
    }
    for a in adj.iter_mut() {
        a.sort_unstable();
        a.dedup();
    }
    Topo { rep, adj }
}

pub fn delta_mush_with_morphs(doc: &Document, locals: &[Mat4], weights: &[Vec<f32>], iterations: usize, step: f32) -> Vec<Vec<[f32; 3]>> {
    let linear = lbs_with_morphs(doc, locals, weights);
    let Some(skin) = Skel::new(doc).map(|s| s.skin(locals)) else { return linear };
    doc.meshes
        .iter()
        .enumerate()
        .zip(linear)
        .map(|((mi, mesh), pose)| {
            if !mesh.skinned() || iterations == 0 {
                return pose;
            }
            let rest = morphed(mesh, weights.get(mi).map_or(&[][..], |w| w.as_slice()));
            crate::ddm::build(mesh, skin.len(), iterations, step, usize::MAX).solve(&rest, &[], &skin).0
        })
        .collect()
}

pub fn delta_mush(doc: &Document, locals: &[Mat4], iterations: usize, step: f32) -> Vec<Vec<[f32; 3]>> {
    delta_mush_with_morphs(doc, locals, &[], iterations, step)
}
