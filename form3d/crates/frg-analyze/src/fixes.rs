use std::collections::HashMap;

use frg_core::{Document, Mesh};
use glam::{Mat3, Mat4, Quat, Vec3};

use crate::geom::{self, WELD};
use crate::{check, Facing, Up};

#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub code: &'static str,
    pub message: String,
}

impl Problem {
    fn new(code: &'static str, message: impl Into<String>) -> Problem {
        Problem { code, message: message.into() }
    }
}

pub fn unit_factor(unit: &str) -> Option<f32> {
    match unit {
        "m" => Some(1.0),
        "cm" => Some(0.01),
        "mm" => Some(0.001),
        "in" => Some(0.0254),
        _ => None,
    }
}

pub(crate) fn dedupe(mesh: &Mesh, ids: &[u32]) -> (Vec<u32>, usize) {
    let mut seen: HashMap<Vec<u32>, u32> = HashMap::with_capacity(ids.len());
    let mut remap = Vec::with_capacity(ids.len());
    for (v, id) in ids.iter().enumerate() {
        let mut key = vec![*id];
        if let Some(uv) = mesh.uvs.get(v) {
            key.extend(uv.iter().map(|x| x.to_bits()));
        }
        for set in &mesh.skin {
            if let (Some(j), Some(w)) = (set.joints.get(v), set.weights.get(v)) {
                key.extend(j.iter().map(|x| *x as u32));
                key.extend(w.iter().map(|x| x.to_bits()));
            }
        }
        for morph in &mesh.morphs {
            if let Some(p) = morph.positions.get(v) {
                key.extend(p.iter().map(|x| x.to_bits()));
            }
        }
        let next = seen.len() as u32;
        remap.push(*seen.entry(key).or_insert(next));
    }
    (remap, seen.len())
}

pub(crate) fn mesh_ids(mesh: &Mesh) -> Vec<u32> {
    let points = geom::local_points(mesh);
    geom::weld(&points, WELD * geom::diagonal(&points))
}

fn pick<T: Copy>(v: &[T], first: &[usize]) -> Vec<T> {
    if v.is_empty() {
        return Vec::new();
    }
    first.iter().map(|i| v[*i]).collect()
}

fn merged(mesh: &Mesh) -> Option<Mesh> {
    let ids = mesh_ids(mesh);
    let (remap, count) = dedupe(mesh, &ids);
    if count == mesh.positions.len() {
        return None;
    }
    let mut first = vec![usize::MAX; count];
    for (v, nv) in remap.iter().enumerate() {
        if first[*nv as usize] == usize::MAX {
            first[*nv as usize] = v;
        }
    }
    let mut out = mesh.clone();
    out.positions = pick(&mesh.positions, &first);
    out.uvs = pick(&mesh.uvs, &first);
    if !mesh.normals.is_empty() {
        let mut acc = vec![Vec3::ZERO; count];
        for (v, nv) in remap.iter().enumerate() {
            acc[*nv as usize] += Vec3::from(mesh.normals[v]);
        }
        out.normals = acc.into_iter().map(|n| n.try_normalize().unwrap_or(Vec3::Y).to_array()).collect();
    }
    for (set, src) in out.skin.iter_mut().zip(&mesh.skin) {
        set.joints = pick(&src.joints, &first);
        set.weights = pick(&src.weights, &first);
    }
    for (morph, src) in out.morphs.iter_mut().zip(&mesh.morphs) {
        morph.positions = pick(&src.positions, &first);
        morph.normals = pick(&src.normals, &first);
    }
    out.indices = mesh.indices.iter().map(|i| remap[*i as usize]).collect();
    Some(out)
}

pub fn fix_merge(doc: &Document) -> Result<Document, Problem> {
    let mut out = doc.clone();
    let mut changed = false;
    for mesh in out.meshes.iter_mut() {
        if let Some(next) = merged(mesh) {
            *mesh = next;
            changed = true;
        }
    }
    if changed {
        Ok(out)
    } else {
        Err(Problem::new("no_change", "no duplicate vertices to merge"))
    }
}

pub fn fix_degenerate(doc: &Document) -> Result<Document, Problem> {
    let mut out = doc.clone();
    let mut changed = false;
    for mesh in out.meshes.iter_mut() {
        let points = geom::local_points(mesh);
        let diag = geom::diagonal(&points);
        let ids = geom::weld(&points, WELD * diag);
        let floor = geom::area_floor(diag);
        let kept: Vec<u32> = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|t| t.iter().all(|i| (*i as usize) < points.len()) && !geom::is_degenerate(&points, &ids, &t[..], floor))
            .flatten()
            .copied()
            .collect();
        if kept.len() != mesh.indices.len() {
            mesh.indices = kept;
            changed = true;
        }
    }
    if changed {
        Ok(out)
    } else {
        Err(Problem::new("no_change", "no degenerate triangles"))
    }
}

fn transformed(doc: &Document, t: Mat4) -> Document {
    let mut out = doc.clone();
    let linear = Mat3::from_mat4(t);
    let dir = |v: [f32; 3]| (linear * Vec3::from(v)).normalize_or_zero().to_array();
    let referenced: Vec<bool> = (0..doc.meshes.len()).map(|mi| doc.nodes.iter().any(|n| n.meshes.contains(&mi))).collect();
    for (mi, mesh) in out.meshes.iter_mut().enumerate() {
        if !mesh.skinned() && referenced[mi] {
            continue;
        }
        for p in mesh.positions.iter_mut() {
            *p = t.transform_point3(Vec3::from(*p)).to_array();
        }
        for n in mesh.normals.iter_mut() {
            *n = dir(*n);
        }
        for morph in mesh.morphs.iter_mut() {
            for p in morph.positions.iter_mut() {
                *p = (linear * Vec3::from(*p)).to_array();
            }
            for n in morph.normals.iter_mut() {
                *n = dir(*n);
            }
        }
    }
    let (grow, turn, _) = t.to_scale_rotation_translation();
    let moved = |p: [f32; 3]| t.transform_point3(Vec3::from(p)).to_array();
    let turned = |q: [f32; 4]| {
        let q = Quat::from_array(q);
        let next = if q.length_squared() > 0.0 { (turn * q).normalize() } else { turn };
        next.to_array()
    };
    let grown = |s: [f32; 3]| (grow * Vec3::from(s)).to_array();
    for root in doc.roots() {
        let node = &mut out.nodes[root];
        node.translation = moved(node.translation);
        node.rotation = turned(node.rotation);
        node.scale = grown(node.scale);
    }
    let on_root = |name: &str| {
        let joint = doc.skeleton.as_ref().and_then(|s| s.joints.iter().find(|j| j.name == name));
        joint.and_then(|j| doc.nodes.get(j.node)).is_some_and(|n| n.parent.is_none())
    };
    for clip in out.clips.iter_mut() {
        for track in clip.tracks.iter_mut().filter(|k| on_root(&k.joint)) {
            track.rotations.iter_mut().for_each(|q| *q = turned(*q));
            track.translations.iter_mut().for_each(|p| *p = moved(*p));
        }
        for track in clip.scales.iter_mut().filter(|k| on_root(&k.joint)) {
            track.scales.iter_mut().for_each(|s| *s = grown(*s));
        }
    }
    for marker in out.rig.markers.iter_mut() {
        marker.position = marker.position.map(moved);
    }
    if let Some(landmarks) = out.ext.get_mut("face").and_then(|f| f.get_mut("landmarks")).and_then(|l| l.as_object_mut()) {
        for p in landmarks.values_mut().filter_map(|l| l.get_mut("p")).filter_map(|p| p.as_array_mut()) {
            let at: Vec<f32> = p.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect();
            if let [x, y, z] = at[..] {
                *p = moved([x, y, z]).into_iter().map(Into::into).collect();
            }
        }
    }
    if let Some(skeleton) = out.skeleton.as_mut() {
        let back = t.inverse();
        for joint in skeleton.joints.iter_mut() {
            joint.inverse_bind = (Mat4::from_cols_array(&joint.inverse_bind) * back).to_cols_array();
        }
    }
    out
}

fn needs_y_up(doc: &Document) -> Result<(), Problem> {
    if check(doc).up == Up::Z {
        return Err(Problem::new("needs_up", "the model is Z up: fix up first"));
    }
    Ok(())
}

pub fn fix_up(doc: &Document) -> Result<Document, Problem> {
    if check(doc).up != Up::Z {
        return Err(Problem::new("no_change", "the model is already Y up"));
    }
    Ok(transformed(doc, Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2)))
}

pub fn fix_scale(doc: &Document, factor: Option<f32>) -> Result<Document, Problem> {
    let factor = match factor {
        Some(f) => f,
        None => unit_factor(check(doc).unit_hint).unwrap_or(1.0),
    };
    if !factor.is_finite() || factor <= 0.0 {
        return Err(Problem::new("bad_args", "the scale must be a positive number"));
    }
    if (factor - 1.0).abs() < 1e-9 {
        return Err(Problem::new("no_change", "the model is already in metres"));
    }
    Ok(transformed(doc, Mat4::from_scale(Vec3::splat(factor))))
}

pub fn fix_origin(doc: &Document) -> Result<Document, Problem> {
    needs_y_up(doc)?;
    let report = check(doc);
    let o = Vec3::from(report.origin_offset);
    if o.length() <= 1e-6 * report.height_m.max(1.0) {
        return Err(Problem::new("no_change", "the origin is already at the feet"));
    }
    Ok(transformed(doc, Mat4::from_translation(-o)))
}

pub fn fix_facing(doc: &Document) -> Result<Document, Problem> {
    needs_y_up(doc)?;
    let report = check(doc);
    let angle = match report.facing {
        Facing::PlusZ => return Err(Problem::new("no_change", "the model already faces +z")),
        Facing::MinusZ => std::f32::consts::PI,
        Facing::PlusX => -std::f32::consts::FRAC_PI_2,
        Facing::MinusX => std::f32::consts::FRAC_PI_2,
        Facing::Unknown => return Err(Problem::new("facing_unknown", "could not tell which way the model faces")),
    };
    let o = Vec3::from(report.origin_offset);
    let pivot = Vec3::new(o.x, 0.0, o.z);
    let t = Mat4::from_translation(pivot) * Mat4::from_rotation_y(angle) * Mat4::from_translation(-pivot);
    Ok(transformed(doc, t))
}
