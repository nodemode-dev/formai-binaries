use std::collections::BTreeMap;

use frg_core::{Document, Morph};
use glam::Vec3;
use serde_json::Value;

use crate::sym::{Sym, NONE};
use crate::{add_zero, group, links, mesh_of, slot, store, Fail};

#[derive(Debug, Clone)]
pub struct MorphInfo {
    pub name: String,
    pub index: usize,
    pub weight: f32,
    pub max_delta: f32,
    pub moved: usize,
    pub edited: bool,
}

#[derive(Debug, Clone)]
pub struct MeshInfo {
    pub mesh: usize,
    pub name: String,
    pub vertices: usize,
    pub morphs: Vec<MorphInfo>,
}

pub fn list(doc: &Document, mesh: Option<usize>) -> Result<Vec<MeshInfo>, Fail> {
    if let Some(m) = mesh {
        mesh_of(doc, m)?;
    }
    let mut out = Vec::new();
    for (mi, m) in doc.meshes.iter().enumerate() {
        if mesh.is_some_and(|x| x != mi) || m.morphs.is_empty() {
            continue;
        }
        let morphs = m
            .morphs
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let lens: Vec<f32> = x.positions.iter().map(|p| Vec3::from(*p).length()).collect();
                MorphInfo {
                    name: x.name.clone(),
                    index: i,
                    weight: m.morph_weights.get(i).copied().unwrap_or(0.0),
                    max_delta: lens.iter().copied().fold(0.0, f32::max),
                    moved: lens.iter().filter(|l| **l > 0.0).count(),
                    edited: store::edited(doc, mi, &x.name),
                }
            })
            .collect();
        out.push(MeshInfo { mesh: mi, name: m.name.clone(), vertices: m.positions.len(), morphs });
    }
    Ok(out)
}

fn find_token(name: &str, tok: &str, bounded: bool) -> Option<usize> {
    let mut start = 0;
    while let Some(i) = name[start..].find(tok) {
        let at = start + i;
        let end = at + tok.len();
        if !bounded || name[end..].chars().next().is_none_or(|c| !c.is_ascii_alphabetic()) {
            return Some(at);
        }
        start = end;
    }
    None
}

const SIDES: [(&str, &str, bool); 7] = [("Left", "Right", false), ("left", "right", false), ("LEFT", "RIGHT", false), ("_L", "_R", true), ("_l", "_r", true), (".L", ".R", true), (".l", ".r", true)];

fn swap_side(name: &str, from_left: bool) -> Result<String, Fail> {
    for (l, r, bounded) in SIDES {
        let (here, there) = if from_left { (l, r) } else { (r, l) };
        if let Some(at) = find_token(name, here, bounded) {
            return Ok(format!("{}{}{}", &name[..at], there, &name[at + here.len()..]));
        }
    }
    for (l, r, bounded) in SIDES {
        let other = if from_left { r } else { l };
        if find_token(name, other, bounded).is_some() {
            return Err(Fail::new("bad_args", format!("{name} names the other side; check from, or pass to")));
        }
    }
    Err(Fail::new("bad_args", format!("{name} has no left or right token; pass to")))
}

#[derive(Debug, Clone)]
pub struct MirrorStats {
    pub to: String,
    pub plane: f32,
    pub spatial: usize,
    pub topological: usize,
    pub on_plane: usize,
    pub unmatched: usize,
    pub symmetry_error: f32,
    pub moved: usize,
    pub max_delta: f32,
}

#[derive(Debug, Clone, Default)]
pub struct MirrorSpec {
    pub from_left: bool,
    pub to: Option<String>,
    pub plane: Option<f32>,
    pub side_only: bool,
    pub replace: bool,
}

pub fn mirror(doc: &mut Document, mesh: usize, name: &str, spec: &MirrorSpec) -> Result<MirrorStats, Fail> {
    let MirrorSpec { from_left, plane, side_only, replace, .. } = *spec;
    let k = slot(doc, mesh, name)?;
    let target = match spec.to.as_deref() {
        Some(t) => t.to_string(),
        None => swap_side(name, from_left)?,
    };
    if target.is_empty() || target == name {
        return Err(Fail::new("bad_args", "the mirrored morph needs a name different from the source"));
    }
    let existing = doc.meshes[mesh].morphs.iter().position(|m| m.name == target);
    if existing.is_some() && !replace {
        return Err(Fail::new("exists", format!("mesh {mesh} already has a morph named {target}; pass replace to overwrite it")));
    }
    let m = &doc.meshes[mesh];
    let sym = Sym::build(m, plane);
    let src = &m.morphs[k];
    let n = m.positions.len();
    let sign = if from_left { 1.0 } else { -1.0 };
    let tol = sym.diag * 1e-4;
    let keep = |u: usize| !side_only || sign * (m.positions[u][0] - sym.plane) >= -tol;
    let mut pos = vec![[0.0f32; 3]; n];
    let mut nor: Vec<[f32; 3]> = if src.normals.is_empty() { Vec::new() } else { vec![[0.0; 3]; n] };
    for v in 0..n {
        let p = sym.partner[v];
        if p == NONE || !keep(p as usize) {
            continue;
        }
        let d = src.positions[p as usize];
        pos[v] = [0.0 - d[0], d[1], d[2]];
        if !nor.is_empty() {
            let d = src.normals[p as usize];
            nor[v] = [0.0 - d[0], d[1], d[2]];
        }
    }
    let lens: Vec<f32> = pos.iter().map(|p| Vec3::from(*p).length()).collect();
    let stats = MirrorStats {
        to: target.clone(),
        plane: sym.plane,
        spatial: sym.spatial,
        topological: sym.topological,
        on_plane: sym.on_plane,
        unmatched: sym.unmatched,
        symmetry_error: sym.error,
        moved: lens.iter().filter(|l| **l > 0.0).count(),
        max_delta: lens.iter().copied().fold(0.0, f32::max),
    };
    if let Some(i) = existing {
        let t = &mut doc.meshes[mesh].morphs[i];
        t.positions = pos;
        t.normals = nor;
        store::forget(doc, mesh, &target);
    } else {
        let t = &mut doc.meshes[mesh];
        t.morphs.push(Morph { name: target.clone(), positions: pos, normals: nor });
        t.morph_weights.resize(t.morphs.len(), 0.0);
        for g in group(doc, mesh) {
            add_zero(doc, g, &target);
        }
    }
    Ok(stats)
}

fn holders(doc: &Document, mesh: Option<usize>, name: &str) -> Result<Vec<usize>, Fail> {
    let has = |mi: usize| doc.meshes[mi].morphs.iter().any(|m| m.name == name);
    let out: Vec<usize> = match mesh {
        Some(m) => {
            slot(doc, m, name)?;
            group(doc, m).into_iter().filter(|g| has(*g)).collect()
        }
        None => (0..doc.meshes.len()).filter(|m| has(*m)).collect(),
    };
    if out.is_empty() {
        return Err(Fail::new("no_morph", format!("no mesh has a morph named {name}")));
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct Removed {
    pub meshes: Vec<usize>,
    pub drivers: usize,
}

fn remove_one(doc: &mut Document, mi: usize, name: &str) -> usize {
    let Some(k) = doc.meshes[mi].morphs.iter().position(|m| m.name == name) else { return 0 };
    doc.meshes[mi].morphs.remove(k);
    if k < doc.meshes[mi].morph_weights.len() {
        doc.meshes[mi].morph_weights.remove(k);
    }
    for clip in doc.clips.iter_mut() {
        for t in clip.morphs.iter_mut().filter(|t| t.mesh == mi) {
            for w in t.weights.iter_mut() {
                if k < w.len() {
                    w.remove(k);
                }
            }
        }
    }
    store::forget(doc, mi, name);
    links::remove(doc, mi, k, name)
}

pub fn remove(doc: &mut Document, mesh: Option<usize>, name: &str) -> Result<Removed, Fail> {
    let meshes = holders(doc, mesh, name)?;
    let mut drivers = 0;
    for mi in &meshes {
        drivers += remove_one(doc, *mi, name);
    }
    Ok(Removed { meshes, drivers })
}

pub fn rename(doc: &mut Document, mesh: Option<usize>, name: &str, to: &str, replace: bool) -> Result<Removed, Fail> {
    if to.is_empty() || to == name {
        return Err(Fail::new("bad_args", "the new name must be non-empty and different"));
    }
    let meshes = holders(doc, mesh, name)?;
    let clash: Vec<usize> = meshes.iter().copied().filter(|m| doc.meshes[*m].morphs.iter().any(|x| x.name == to)).collect();
    if !clash.is_empty() && !replace {
        return Err(Fail::new("exists", format!("a morph named {to} already exists; pass replace to overwrite it")));
    }
    let mut drivers = 0;
    for mi in &meshes {
        if clash.contains(mi) {
            drivers += remove_one(doc, *mi, to);
        }
        let k = slot(doc, *mi, name)?;
        doc.meshes[*mi].morphs[k].name = to.to_string();
        store::rename(doc, *mi, name, to);
        links::rename(doc, *mi, name, to);
    }
    Ok(Removed { meshes, drivers })
}

#[derive(Debug, Clone)]
pub struct Copied {
    pub meshes: Vec<usize>,
}

pub fn duplicate(doc: &mut Document, mesh: Option<usize>, name: &str, to: &str, replace: bool) -> Result<Copied, Fail> {
    if to.is_empty() || to == name {
        return Err(Fail::new("bad_args", "the copy needs a non-empty name different from the source"));
    }
    let meshes = holders(doc, mesh, name)?;
    if !replace && meshes.iter().any(|m| doc.meshes[*m].morphs.iter().any(|x| x.name == to)) {
        return Err(Fail::new("exists", format!("a morph named {to} already exists; pass replace to overwrite it")));
    }
    for mi in &meshes {
        let k = slot(doc, *mi, name)?;
        let mut copy = doc.meshes[*mi].morphs[k].clone();
        copy.name = to.to_string();
        match doc.meshes[*mi].morphs.iter().position(|x| x.name == to) {
            Some(i) => {
                doc.meshes[*mi].morphs[i] = copy;
                store::forget(doc, *mi, to);
            }
            None => {
                let m = &mut doc.meshes[*mi];
                m.morphs.push(copy);
                m.morph_weights.resize(m.morphs.len(), 0.0);
            }
        }
        for g in group(doc, *mi) {
            add_zero(doc, g, to);
        }
    }
    Ok(Copied { meshes })
}

#[derive(Debug, Clone)]
pub struct Baked {
    pub meshes: Vec<usize>,
    pub missing: Vec<String>,
    pub joints_skipped: usize,
    pub max_delta: f32,
}

pub fn from_expression(doc: &mut Document, expression: &str, name: &str, replace: bool) -> Result<Baked, Fail> {
    if name.is_empty() {
        return Err(Fail::new("bad_args", "name must not be empty"));
    }
    let list = doc.ext.get("expressions").and_then(Value::as_array).ok_or_else(|| Fail::new("no_expression", "the document has no expressions"))?;
    let e = list.iter().find(|e| e.get("name").and_then(Value::as_str) == Some(expression)).ok_or_else(|| Fail::new("no_expression", format!("no expression named {expression}")))?;
    let joints_skipped = e.get("joints").and_then(Value::as_array).map_or(0, Vec::len);
    let refs: Vec<(usize, String, f64)> = e
        .get("morphs")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|r| Some((r.get("mesh")?.as_u64()? as usize, r.get("name")?.as_str()?.to_string(), r.get("weight").and_then(Value::as_f64).unwrap_or(1.0)))).collect())
        .unwrap_or_default();
    let mut sums: BTreeMap<usize, Vec<[f64; 3]>> = BTreeMap::new();
    let mut missing = Vec::new();
    for (mi, mn, w) in refs {
        let Some(src) = doc.meshes.get(mi).and_then(|m| m.morphs.iter().find(|x| x.name == mn)) else {
            missing.push(format!("{mi}:{mn}"));
            continue;
        };
        let acc = sums.entry(mi).or_insert_with(|| vec![[0.0; 3]; src.positions.len()]);
        for (a, p) in acc.iter_mut().zip(src.positions.iter()) {
            for c in 0..3 {
                a[c] += w * p[c] as f64;
            }
        }
    }
    if sums.is_empty() {
        return Err(Fail::new("empty", format!("expression {expression} has no morphs that exist")));
    }
    if !replace && sums.keys().any(|m| doc.meshes[*m].morphs.iter().any(|x| x.name == name)) {
        return Err(Fail::new("exists", format!("a morph named {name} already exists; pass replace to overwrite it")));
    }
    let mut top = 0.0f32;
    let meshes: Vec<usize> = sums.keys().copied().collect();
    for (mi, acc) in sums {
        let positions: Vec<[f32; 3]> = acc.iter().map(|a| [a[0] as f32, a[1] as f32, a[2] as f32]).collect();
        top = top.max(positions.iter().map(|p| Vec3::from(*p).length()).fold(0.0, f32::max));
        match doc.meshes[mi].morphs.iter().position(|x| x.name == name) {
            Some(i) => {
                let t = &mut doc.meshes[mi].morphs[i];
                t.positions = positions;
                t.normals.clear();
                store::forget(doc, mi, name);
            }
            None => {
                let m = &mut doc.meshes[mi];
                m.morphs.push(Morph { name: name.to_string(), positions, normals: Vec::new() });
                m.morph_weights.resize(m.morphs.len(), 0.0);
            }
        }
        for g in group(doc, mi) {
            add_zero(doc, g, name);
        }
    }
    Ok(Baked { meshes, missing, joints_skipped, max_delta: top })
}
