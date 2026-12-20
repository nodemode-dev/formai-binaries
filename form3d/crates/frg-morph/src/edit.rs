use frg_core::{Document, Mesh};
use glam::Vec3;
use serde_json::Value;

use crate::region::Region;
use crate::{graph, slot, store, Change, Fail};

pub(crate) fn apply(doc: &mut Document, mesh: usize, name: &str, f: impl FnOnce(&Mesh, usize, &mut Vec<[f32; 3]>) -> Result<(), Fail>) -> Result<Change, Fail> {
    let k = slot(doc, mesh, name)?;
    let m = &doc.meshes[mesh];
    let mut next = m.morphs[k].positions.clone();
    f(m, k, &mut next)?;
    let mut change = Change::default();
    for (a, b) in m.morphs[k].positions.iter().zip(next.iter()) {
        if a.map(f32::to_bits) != b.map(f32::to_bits) {
            change.changed += 1;
            change.max_change = change.max_change.max(Vec3::from(*a).distance(Vec3::from(*b)));
        }
    }
    if change.changed == 0 {
        return Ok(change);
    }
    store::ensure(doc, mesh, name);
    let target = &mut doc.meshes[mesh].morphs[k];
    target.positions = next;
    target.normals.clear();
    store::seal(doc, mesh, name);
    Ok(change)
}

pub fn scale(doc: &mut Document, mesh: usize, name: &str, factor: f32, region: Option<&Value>) -> Result<Change, Fail> {
    if !factor.is_finite() {
        return Err(Fail::new("bad_args", "factor must be a finite number"));
    }
    let region = Region::parse(region)?;
    apply(doc, mesh, name, |m, _, next| {
        let w = region.weights(m);
        for (p, w) in next.iter_mut().zip(w) {
            let f = if w >= 1.0 { factor } else { 1.0 + (factor - 1.0) * w };
            *p = [p[0] * f, p[1] * f, p[2] * f];
        }
        Ok(())
    })
}

pub fn smooth(doc: &mut Document, mesh: usize, name: &str, iterations: usize, region: Option<&Value>) -> Result<Change, Fail> {
    if iterations == 0 || iterations > 200 {
        return Err(Fail::new("bad_args", "iterations must be between 1 and 200"));
    }
    let region = Region::parse(region)?;
    apply(doc, mesh, name, |m, _, next| {
        let w = region.weights(m);
        let g = graph::welded(m);
        let groups = g.members.len();
        let mut val: Vec<Vec3> = Vec::with_capacity(groups);
        let mut gw = vec![0.0f32; groups];
        for (gi, members) in g.members.iter().enumerate() {
            let first = Vec3::from(next[members[0] as usize]);
            let same = members.iter().all(|v| next[*v as usize].map(f32::to_bits) == next[members[0] as usize].map(f32::to_bits));
            let v = if same {
                first
            } else {
                members.iter().map(|v| Vec3::from(next[*v as usize])).sum::<Vec3>() / members.len() as f32
            };
            val.push(v);
            gw[gi] = w[members[0] as usize];
        }
        let mut cur = val.clone();
        for _ in 0..iterations {
            let mut out = cur.clone();
            for gi in 0..groups {
                let nb = &g.nbr[gi];
                if gw[gi] <= 0.0 || nb.is_empty() {
                    continue;
                }
                let mean = nb.iter().map(|j| cur[*j as usize]).sum::<Vec3>() / nb.len() as f32;
                out[gi] = cur[gi] + (mean - cur[gi]) * (0.5 * gw[gi]);
            }
            cur = out;
        }
        for (gi, members) in g.members.iter().enumerate() {
            if gw[gi] <= 0.0 || g.nbr[gi].is_empty() {
                continue;
            }
            for v in members {
                next[*v as usize] = cur[gi].to_array();
            }
        }
        Ok(())
    })
}

pub fn reset(doc: &mut Document, mesh: usize, name: &str) -> Result<Change, Fail> {
    let k = slot(doc, mesh, name)?;
    let entry = store::fresh(doc, mesh, name).ok_or_else(|| Fail::new("not_edited", format!("{name} on mesh {mesh} has not been edited since it was generated")))?;
    let n = doc.meshes[mesh].positions.len();
    let (positions, normals) = store::original(&entry, n);
    let target = &mut doc.meshes[mesh].morphs[k];
    let mut change = Change::default();
    for (a, b) in target.positions.iter().zip(positions.iter()) {
        if a.map(f32::to_bits) != b.map(f32::to_bits) {
            change.changed += 1;
            change.max_change = change.max_change.max(Vec3::from(*a).distance(Vec3::from(*b)));
        }
    }
    target.positions = positions;
    target.normals = normals;
    store::forget(doc, mesh, name);
    Ok(change)
}
