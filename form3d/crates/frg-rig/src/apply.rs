use frg_core::{Document, Joint, Node, Skeleton, SkinSet, Stage};
use glam::{Mat3, Mat4, Quat, Vec3};

use crate::orient::{world_rotations, RollMode};
use crate::skel::joints;

pub struct JointExtra {
    pub roll: f32,
    pub length: f32,
}

pub(crate) fn ibm(m: &Mat4) -> [f32; 16] {
    let mut a = m.inverse().to_cols_array();
    a[3] = 0.0;
    a[7] = 0.0;
    a[11] = 0.0;
    a[15] = 1.0;
    a
}

pub(crate) fn pos_of(m: &Mat4) -> Vec3 {
    m.w_axis.truncate()
}

pub(crate) fn remove_nodes(doc: &mut Document, gone: &[bool]) {
    let world = doc.world_matrices();
    let n = doc.nodes.len();
    let mut map = vec![usize::MAX; n];
    let mut k = 0;
    for i in 0..n {
        if !gone[i] {
            map[i] = k;
            k += 1;
        }
    }
    let ancestor = |i: usize| -> Option<usize> {
        let mut p = doc.nodes[i].parent;
        while let Some(q) = p {
            if !gone[q] {
                return Some(q);
            }
            p = doc.nodes[q].parent;
        }
        None
    };
    let ancs: Vec<Option<usize>> = (0..n).map(ancestor).collect();
    let mut next: Vec<Node> = Vec::with_capacity(k);
    for i in 0..n {
        if gone[i] {
            continue;
        }
        let mut node = doc.nodes[i].clone();
        if ancs[i] != doc.nodes[i].parent {
            let pw = ancs[i].map_or(Mat4::IDENTITY, |p| world[p]);
            node.set_matrix(pw.inverse() * world[i]);
        }
        node.parent = ancs[i].map(|p| map[p]);
        node.children.clear();
        next.push(node);
    }
    for i in 0..next.len() {
        if let Some(p) = next[i].parent {
            next[p].children.push(i);
        }
    }
    doc.nodes = next;
    if let Some(sk) = doc.skeleton.as_mut() {
        for j in sk.joints.iter_mut() {
            j.node = map[j.node];
        }
    }
}

fn flatten_meshes(doc: &mut Document) {
    doc.separate_meshes();
    let world = doc.world_matrices();
    let mut done = vec![false; doc.meshes.len()];
    for (ni, m) in world.iter().copied().enumerate() {
        if doc.nodes[ni].meshes.is_empty() {
            continue;
        }
        for mi in doc.nodes[ni].meshes.clone() {
            if done[mi] {
                continue;
            }
            done[mi] = true;
            if doc.meshes[mi].skinned() {
                continue;
            }
            let normal = Mat3::from_mat4(m).inverse().transpose();
            let lin = Mat3::from_mat4(m);
            let mesh = &mut doc.meshes[mi];
            for p in mesh.positions.iter_mut() {
                *p = m.transform_point3(Vec3::from(*p)).to_array();
            }
            for v in mesh.normals.iter_mut() {
                *v = (normal * Vec3::from(*v)).normalize_or_zero().to_array();
            }
            for morph in mesh.morphs.iter_mut() {
                for p in morph.positions.iter_mut() {
                    *p = (lin * Vec3::from(*p)).to_array();
                }
                for v in morph.normals.iter_mut() {
                    *v = (normal * Vec3::from(*v)).normalize_or_zero().to_array();
                }
            }
            if lin.determinant() < 0.0 {
                for t in mesh.indices.as_chunks_mut::<3>().0 {
                    t.swap(1, 2);
                }
            }
        }
        let node = &mut doc.nodes[ni];
        node.translation = [0.0; 3];
        node.rotation = [0.0, 0.0, 0.0, 1.0];
        node.scale = [1.0; 3];
        if let Some(p) = node.parent.take() {
            doc.nodes[p].children.retain(|c| *c != ni);
        }
    }
}

pub fn rigid_bind(doc: &mut Document) {
    let Some(sk) = doc.skeleton.as_ref() else { return };
    let world = doc.world_matrices();
    let pos: Vec<Vec3> = sk.joints.iter().map(|j| pos_of(&world[j.node])).collect();
    let mut segs: Vec<(Vec3, Vec3, u16)> = Vec::new();
    let only_root = sk.joints.len() == 1;
    for (i, j) in sk.joints.iter().enumerate() {
        if j.name == "root" && !only_root {
            continue;
        }
        let kids: Vec<usize> = sk.joints.iter().enumerate().filter(|(_, c)| c.parent == Some(i)).map(|(k, _)| k).collect();
        if kids.is_empty() {
            let tail = match j.parent {
                Some(p) => pos[i] + (pos[i] - pos[p]) * 0.5,
                None => pos[i] + Vec3::Y * 0.05,
            };
            segs.push((pos[i], tail, i as u16));
        }
        for k in kids {
            if sk.joints[k].name == "root" {
                continue;
            }
            segs.push((pos[i], pos[k], i as u16));
        }
    }
    if segs.is_empty() {
        return;
    }
    for mesh in doc.meshes.iter_mut() {
        let mut set = SkinSet { joints: Vec::with_capacity(mesh.positions.len()), weights: Vec::with_capacity(mesh.positions.len()) };
        for p in &mesh.positions {
            let p = Vec3::from(*p);
            let mut best = (f32::INFINITY, 0u16);
            for (a, b, j) in &segs {
                let ab = *b - *a;
                let len2 = ab.length_squared();
                let t = if len2 > 1e-12 { ((p - *a).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
                let d = (p - (*a + ab * t)).length_squared();
                if d < best.0 {
                    best = (d, *j);
                }
            }
            set.joints.push([best.1, 0, 0, 0]);
            set.weights.push([1.0, 0.0, 0.0, 0.0]);
        }
        mesh.skin = vec![set];
    }
    for node in doc.nodes.iter_mut() {
        node.skinned = !node.meshes.is_empty();
    }
}

pub fn build(doc: &mut Document, provisional: bool, replace_skin: bool) -> Result<(), (&'static str, String)> {
    let missing: Vec<&str> = doc.rig.markers.iter().filter(|m| m.required && !m.skip && m.position.is_none()).map(|m| m.id.as_str()).collect();
    if doc.rig.template.is_none() {
        return Err(("no_template", "choose a template first".into()));
    }
    if !missing.is_empty() {
        return Err(("missing_markers", format!("place these markers first: {}", missing.join(", "))));
    }
    let skinned = doc.meshes.iter().any(|m| m.skinned());
    if skinned && !doc.rig.provisional_skin && !replace_skin {
        return Err(("has_skin", "the mesh already has a skin; pass replace_skin to replace it".into()));
    }
    let defs = joints(&doc.rig).map_err(|e| ("build_failed", e))?;
    let had_skeleton = doc.skeleton.as_ref().is_some_and(|s| !s.joints.is_empty());
    if provisional || skinned || had_skeleton {
        flatten_meshes(doc);
    }
    if let Some(old) = doc.skeleton.take() {
        let mut gone = vec![false; doc.nodes.len()];
        for j in &old.joints {
            if let Some(g) = gone.get_mut(j.node) {
                *g = true;
            }
        }
        remove_nodes(doc, &gone);
    }
    for mesh in doc.meshes.iter_mut() {
        mesh.skin.clear();
    }
    for node in doc.nodes.iter_mut() {
        node.skinned = false;
    }
    let pos: Vec<Vec3> = defs.iter().map(|d| d.pos).collect();
    let parent: Vec<Option<usize>> = defs.iter().map(|d| d.parent).collect();
    let names: Vec<String> = defs.iter().map(|d| d.name.clone()).collect();
    let rot = world_rotations(&pos, &parent, &names, RollMode::Auto);
    let base = doc.nodes.len();
    let mut world: Vec<Mat4> = Vec::with_capacity(defs.len());
    let mut skeleton = Skeleton::default();
    for (i, d) in defs.iter().enumerate() {
        let w = Mat4::from_rotation_translation(rot[i], d.pos);
        let up = d.parent.map_or(Mat4::IDENTITY, |p| world[p]);
        let mut node = Node { name: d.name.clone(), parent: d.parent.map(|p| base + p), ..Node::default() };
        node.set_matrix(up.inverse() * w);
        doc.nodes.push(node);
        if let Some(p) = d.parent {
            doc.nodes[base + p].children.push(base + i);
        }
        skeleton.joints.push(Joint { name: d.name.clone(), node: base + i, parent: d.parent, inverse_bind: ibm(&w) });
        world.push(w);
    }
    doc.skeleton = Some(skeleton);
    if provisional {
        rigid_bind(doc);
    }
    doc.rig.stage = Stage::Skeleton;
    doc.rig.provisional_skin = provisional;
    Ok(())
}

pub fn joint_extras(doc: &Document) -> Vec<JointExtra> {
    let Some(sk) = doc.skeleton.as_ref() else { return Vec::new() };
    let world = doc.world_matrices();
    let n = sk.joints.len();
    let pos: Vec<Vec3> = sk.joints.iter().map(|j| world.get(j.node).map_or(Vec3::ZERO, pos_of)).collect();
    let mut first: Vec<Option<usize>> = vec![None; n];
    for (i, j) in sk.joints.iter().enumerate() {
        if let Some(p) = j.parent {
            if p < n {
                first[p].get_or_insert(i);
            }
        }
    }
    let mut dir: Vec<Option<Vec3>> = (0..n).map(|i| first[i].and_then(|c| (pos[c] - pos[i]).try_normalize())).collect();
    for i in 0..n {
        let mut at = sk.joints[i].parent;
        let mut guard = 0;
        while dir[i].is_none() && guard < n {
            match at {
                Some(p) if p < n => {
                    dir[i] = dir[p];
                    at = sk.joints[p].parent;
                }
                _ => break,
            }
            guard += 1;
        }
    }
    (0..n)
        .map(|i| {
            let w = world.get(sk.joints[i].node).copied().unwrap_or(Mat4::IDENTITY);
            let d = dir[i].unwrap_or(Vec3::Y);
            let m = Mat3::from_cols(w.x_axis.truncate().normalize_or_zero(), w.y_axis.truncate().normalize_or_zero(), w.z_axis.truncate().normalize_or_zero());
            let q = Quat::from_mat3(&m).normalize();
            let rel = Quat::from_rotation_arc(Vec3::Y, d).inverse() * q;
            let roll = 2.0 * rel.y.atan2(rel.w);
            let roll = if roll > std::f32::consts::PI { roll - std::f32::consts::TAU } else if roll < -std::f32::consts::PI { roll + std::f32::consts::TAU } else { roll };
            let length = first[i].map_or(0.0, |c| (pos[c] - pos[i]).length());
            JointExtra { roll: if roll.is_finite() { roll } else { 0.0 }, length }
        })
        .collect()
}
