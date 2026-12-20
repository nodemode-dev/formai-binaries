use frg_core::{Document, Mesh};
use glam::{Mat4, Quat, Vec3};

use crate::ddm::{self, PREVIEW_KEEP};
use crate::skel::{rot_of, Skel};
use crate::skin::{delta_mush_with_morphs, dqs_with_morphs, influences, lbs_with_morphs, morphed, ordered, topo};

pub struct Pack {
    pub welds: usize,
    pub rep: Vec<u32>,
    pub nbr_off: Vec<u32>,
    pub nbr: Vec<u32>,
    pub smoothed: Vec<f32>,
    pub delta: Vec<f32>,
    pub normal: Vec<f32>,
    pub keep: usize,
    pub rows: usize,
    pub omega: Vec<f32>,
}

pub struct Evaluated {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub engine_diff: Option<f32>,
    pub near_ties: Vec<u32>,
}

fn rest_normals(mesh: &Mesh) -> Vec<Vec3> {
    if mesh.normals.len() == mesh.positions.len() {
        return mesh.normals.iter().map(|n| Vec3::from(*n)).collect();
    }
    let mut copy = mesh.clone();
    copy.compute_normals();
    copy.normals.iter().map(|n| Vec3::from(*n)).collect()
}

fn morphed_normals(mesh: &Mesh, weights: &[f32]) -> Vec<Vec3> {
    let mut out = rest_normals(mesh);
    let mut touched = false;
    for (k, m) in mesh.morphs.iter().enumerate() {
        let w = weights.get(k).copied().unwrap_or(0.0);
        if w == 0.0 || m.normals.len() != out.len() {
            continue;
        }
        touched = true;
        for (o, d) in out.iter_mut().zip(&m.normals) {
            *o += Vec3::from(*d) * w;
        }
    }
    if touched {
        for o in out.iter_mut() {
            *o = o.try_normalize().unwrap_or(Vec3::Y);
        }
    }
    out
}

fn near_ties(mesh: &Mesh, skin: &[Mat4]) -> Vec<u32> {
    let duals: Vec<Quat> = skin.iter().map(rot_of).collect();
    (0..mesh.positions.len())
        .filter(|v| {
            let inf = ordered(mesh, *v, skin.len());
            let Some(lead) = inf.first() else { return false };
            let pivot = duals[lead.0];
            inf.iter().skip(1).any(|e| pivot.dot(duals[e.0]).abs() < 1e-4)
        })
        .map(|v| v as u32)
        .collect()
}

fn flat(v: &[Vec3]) -> Vec<f32> {
    v.iter().flat_map(|p| p.to_array()).collect()
}

pub fn pack(mesh: &Mesh, joints: usize, iterations: usize, step: f32) -> Pack {
    let t = topo(mesh);
    let n = mesh.positions.len();
    let d = ddm::build(mesh, joints, iterations, step, PREVIEW_KEEP);
    let mut nbr_off = Vec::with_capacity(n + 1);
    let mut nbr = Vec::new();
    for a in &t.adj {
        nbr_off.push(nbr.len() as u32);
        nbr.extend(a.iter().map(|k| *k as u32));
    }
    nbr_off.push(nbr.len() as u32);
    let delta: Vec<Vec3> = (0..n).map(|i| Vec3::from(mesh.positions[i]) - d.smoothed[i]).collect();
    let mut omega = Vec::new();
    let mut rows = 0;
    for (i, row) in d.rows.iter().enumerate() {
        if t.rep[i] != i {
            continue;
        }
        rows += 1;
        for k in 0..PREVIEW_KEEP {
            match row.get(k) {
                Some(s) => {
                    omega.push(s.bone as f32);
                    omega.extend_from_slice(&s.m);
                }
                None => omega.extend_from_slice(&[0.0; 11]),
            }
        }
    }
    Pack {
        welds: rows,
        rep: t.rep.iter().map(|r| *r as u32).collect(),
        nbr_off,
        nbr,
        smoothed: flat(&d.smoothed),
        delta: flat(&delta),
        normal: flat(&rest_normals(mesh)),
        keep: PREVIEW_KEEP,
        rows,
        omega,
    }
}

pub const PACK_MAGIC: u32 = 0x5044_5246;

pub fn pack_bytes(doc: &Document, mesh_index: usize, iterations: usize, step: f32) -> Result<Vec<u8>, String> {
    let mesh = doc.meshes.get(mesh_index).ok_or_else(|| format!("there is no mesh {mesh_index}"))?;
    if !mesh.skinned() {
        return Err(format!("mesh {mesh_index} carries no skin weights; bind first"));
    }
    if !(1..=60).contains(&iterations) {
        return Err("iterations must be between 1 and 60".into());
    }
    if !(step > 0.0 && step <= 1.0) {
        return Err("step must be above 0 and at most 1".into());
    }
    let joints = Skel::new(doc).map_or(usize::MAX, |k| k.len());
    let p = pack(mesh, joints, iterations, step);
    let ints: [&[u32]; 3] = [&p.rep, &p.nbr_off, &p.nbr];
    let floats: [&[f32]; 4] = [&p.smoothed, &p.delta, &p.normal, &p.omega];
    let head: [u32; 16] = [
        PACK_MAGIC,
        1,
        mesh_index as u32,
        mesh.positions.len() as u32,
        p.welds as u32,
        iterations as u32,
        step.to_bits(),
        p.keep as u32,
        p.rows as u32,
        ints[0].len() as u32,
        ints[1].len() as u32,
        ints[2].len() as u32,
        floats[0].len() as u32,
        floats[1].len() as u32,
        floats[2].len() as u32,
        floats[3].len() as u32,
    ];
    let total = 4 * (16 + ints.iter().map(|s| s.len()).sum::<usize>() + floats.iter().map(|s| s.len()).sum::<usize>());
    let mut out = Vec::with_capacity(total);
    out.extend(head.iter().flat_map(|w| w.to_le_bytes()));
    for s in ints {
        out.extend(s.iter().flat_map(|w| w.to_le_bytes()));
    }
    for s in floats {
        out.extend(s.iter().flat_map(|w| w.to_le_bytes()));
    }
    Ok(out)
}

fn dual(m: &Mat4) -> (Quat, Quat) {
    let q = rot_of(m);
    let t = m.w_axis.truncate();
    (q, Quat::from_xyzw(t.x, t.y, t.z, 0.0) * q * 0.5)
}

fn lbs_normals(mesh: &Mesh, nrm: &[Vec3], skin: &[Mat4]) -> Vec<[f32; 3]> {
    (0..nrm.len())
        .map(|v| {
            let mut acc = Vec3::ZERO;
            for (j, w) in influences(mesh, v, skin.len()) {
                acc += skin[j].transform_vector3(nrm[v]) * w;
            }
            acc.try_normalize().unwrap_or(nrm[v]).to_array()
        })
        .collect()
}

fn dqs_normals(mesh: &Mesh, nrm: &[Vec3], skin: &[Mat4]) -> Vec<[f32; 3]> {
    let duals: Vec<(Quat, Quat)> = skin.iter().map(dual).collect();
    (0..nrm.len())
        .map(|v| {
            let inf = ordered(mesh, v, skin.len());
            let Some(lead) = inf.first().copied() else { return nrm[v].to_array() };
            let pivot = duals[lead.0].0;
            let mut r = Quat::from_xyzw(0.0, 0.0, 0.0, 0.0);
            for (j, w) in inf {
                let qr = duals[j].0;
                r += qr * if pivot.dot(qr) < 0.0 { -w } else { w };
            }
            if r.length() < 1e-9 {
                return nrm[v].to_array();
            }
            (r.normalize() * nrm[v]).to_array()
        })
        .collect()
}

pub struct Request<'a> {
    pub mesh: usize,
    pub method: &'a str,
    pub iterations: usize,
    pub step: f32,
    pub compare: bool,
}

pub fn evaluate(doc: &Document, locals: &[Mat4], morph: &[f32], req: &Request) -> Result<Evaluated, String> {
    let Request { mesh: mesh_index, method, iterations, step, compare } = *req;
    let mesh = doc.meshes.get(mesh_index).ok_or_else(|| format!("there is no mesh {mesh_index}"))?;
    if !mesh.skinned() {
        return Err(format!("mesh {mesh_index} carries no skin weights"));
    }
    let skel = Skel::new(doc).ok_or("the model has no skeleton")?;
    let skin = skel.skin(locals);
    let mut weights: Vec<Vec<f32>> = vec![Vec::new(); doc.meshes.len()];
    weights[mesh_index] = morph.to_vec();
    let nrm = morphed_normals(mesh, morph);
    match method {
        "lbs" => {
            let positions = lbs_with_morphs(doc, locals, &weights).swap_remove(mesh_index);
            Ok(Evaluated { positions, normals: lbs_normals(mesh, &nrm, &skin), engine_diff: None, near_ties: Vec::new() })
        }
        "dqs" => {
            let positions = dqs_with_morphs(doc, locals, &weights).swap_remove(mesh_index);
            Ok(Evaluated { positions, normals: dqs_normals(mesh, &nrm, &skin), engine_diff: None, near_ties: near_ties(mesh, &skin) })
        }
        "blended" => {
            let mask = crate::dqmask::load(doc, mesh_index);
            let positions = crate::skin::blended_with_morphs(doc, locals, &weights).swap_remove(mesh_index);
            let (ln, dn) = (lbs_normals(mesh, &nrm, &skin), dqs_normals(mesh, &nrm, &skin));
            let normals = ln
                .iter()
                .zip(&dn)
                .enumerate()
                .map(|(v, (a, b))| match mask.as_ref().map_or(0.0, |m| m[v]) {
                    m if m <= 0.0 => *a,
                    m if m >= 1.0 => *b,
                    m => (Vec3::from(*a) * (1.0 - m) + Vec3::from(*b) * m).try_normalize().unwrap_or(Vec3::from(*a)).to_array(),
                })
                .collect();
            Ok(Evaluated { positions, normals, engine_diff: None, near_ties: near_ties(mesh, &skin) })
        }
        "delta_mush" => {
            let iterations = iterations.max(1);
            let rest = morphed(mesh, morph);
            let (positions, normals) = ddm::build(mesh, skin.len(), iterations, step, PREVIEW_KEEP).solve(&rest, &nrm, &skin);
            let engine_diff = compare.then(|| {
                let reference = &delta_mush_with_morphs(doc, locals, &weights, iterations, step)[mesh_index];
                reference.iter().zip(&positions).map(|(a, b)| (Vec3::from(*a) - Vec3::from(*b)).length()).fold(0.0f32, f32::max)
            });
            Ok(Evaluated { positions, normals, engine_diff, near_ties: Vec::new() })
        }
        other => Err(format!("method must be lbs, dqs, blended or delta_mush, got {other}")),
    }
}
