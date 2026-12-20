use frg_core::{Document, Joint, Node};
use glam::{Mat3, Mat4, Quat, Vec3};

use crate::apply::{ibm, pos_of, remove_nodes, rigid_bind};
use crate::orient::{world_rotations, RollMode};

fn skeleton_len(doc: &Document) -> usize {
    doc.skeleton.as_ref().map_or(0, |s| s.joints.len())
}

fn check(doc: &Document, index: usize) -> Result<(), String> {
    if index >= skeleton_len(doc) {
        return Err(format!("joint {index} does not exist"));
    }
    Ok(())
}

fn side_of(name: &str) -> Option<bool> {
    let lower = name.to_lowercase();
    if lower.starts_with("left") || lower.ends_with("_l") || lower.ends_with(".l") || lower.contains("left") {
        Some(true)
    } else if lower.starts_with("right") || lower.ends_with("_r") || lower.ends_with(".r") || lower.contains("right") {
        Some(false)
    } else {
        None
    }
}

fn mirror_name(name: &str) -> Option<String> {
    let swap = |s: &str, a: &str, b: &str| s.replacen(a, b, 1);
    for (a, b) in [("left", "right"), ("right", "left"), ("Left", "Right"), ("Right", "Left")] {
        if name.contains(a) {
            return Some(swap(name, a, b));
        }
    }
    for (a, b) in [("_l", "_r"), ("_r", "_l"), ("_L", "_R"), ("_R", "_L"), (".L", ".R"), (".R", ".L")] {
        if let Some(stem) = name.strip_suffix(a) {
            return Some(format!("{stem}{b}"));
        }
    }
    None
}

fn find(doc: &Document, name: &str) -> Option<usize> {
    doc.skeleton.as_ref()?.joints.iter().position(|j| j.name == name)
}

fn plane_x(doc: &Document, world: &[Mat4]) -> f32 {
    let Some(sk) = doc.skeleton.as_ref() else { return 0.0 };
    let mut sum = 0.0;
    let mut n = 0.0;
    for j in &sk.joints {
        if side_of(&j.name) == Some(true) {
            if let Some(m) = mirror_name(&j.name).and_then(|m| find(doc, &m)) {
                sum += (pos_of(&world[j.node]).x + pos_of(&world[sk.joints[m].node]).x) * 0.5;
                n += 1.0;
            }
        }
    }
    if n > 0.0 {
        sum / n
    } else {
        sk.joints.iter().find(|j| j.parent.is_none()).map_or(0.0, |j| pos_of(&world[j.node]).x)
    }
}

fn commit(doc: &mut Document, world: &[Mat4], changed: &[usize]) {
    let mut affected: Vec<usize> = Vec::new();
    for n in changed {
        affected.push(*n);
        affected.extend(doc.nodes[*n].children.iter().copied());
    }
    affected.sort_unstable();
    affected.dedup();
    for n in affected {
        let up = doc.nodes[n].parent.map_or(Mat4::IDENTITY, |p| world[p]);
        doc.nodes[n].set_matrix(up.inverse() * world[n]);
    }
    if let Some(sk) = doc.skeleton.as_mut() {
        for j in sk.joints.iter_mut() {
            if changed.contains(&j.node) {
                j.inverse_bind = ibm(&world[j.node]);
            }
        }
    }
}

fn relinear(m: Mat4, q: Quat, at: Vec3) -> Mat4 {
    let mut lin = m;
    lin.w_axis = glam::Vec4::new(0.0, 0.0, 0.0, 1.0);
    Mat4::from_translation(at) * Mat4::from_quat(q) * lin
}

fn first_child(doc: &Document, index: usize) -> Option<usize> {
    doc.skeleton.as_ref()?.joints.iter().position(|j| j.parent == Some(index))
}

fn move_one(doc: &mut Document, index: usize, to: Vec3) {
    let mut world = doc.world_matrices();
    let sk = doc.skeleton.as_ref().expect("skeleton");
    let node = sk.joints[index].node;
    let old = pos_of(&world[node]);
    let mut changed = vec![node];
    if let Some(pj) = sk.joints[index].parent {
        if first_child(doc, pj) == Some(index) {
            let pn = sk.joints[pj].node;
            let pp = pos_of(&world[pn]);
            if let (Some(a), Some(b)) = ((old - pp).try_normalize(), (to - pp).try_normalize()) {
                world[pn] = relinear(world[pn], Quat::from_rotation_arc(a, b), pp);
                changed.push(pn);
            }
        }
    }
    let kid = first_child(doc, index).map(|c| doc.skeleton.as_ref().expect("skeleton").joints[c].node);
    let q = kid
        .and_then(|k| {
            let kp = pos_of(&world[k]);
            Some(Quat::from_rotation_arc((kp - old).try_normalize()?, (kp - to).try_normalize()?))
        })
        .unwrap_or(Quat::IDENTITY);
    world[node] = relinear(world[node], q, to);
    commit(doc, &world, &changed);
}

fn finish(doc: &mut Document) {
    if doc.rig.provisional_skin {
        rigid_bind(doc);
    }
}

pub fn joint_move(doc: &mut Document, index: usize, to: [f32; 3], mirror: bool) -> Result<(), String> {
    check(doc, index)?;
    let to = Vec3::from(to);
    if mirror {
        let world = doc.world_matrices();
        let x0 = plane_x(doc, &world);
        let name = doc.skeleton.as_ref().expect("skeleton").joints[index].name.clone();
        if let Some(other) = mirror_name(&name).and_then(|m| find(doc, &m)).filter(|o| *o != index) {
            move_one(doc, other, Vec3::new(2.0 * x0 - to.x, to.y, to.z));
        }
    }
    move_one(doc, index, to);
    finish(doc);
    Ok(())
}

pub fn mirror_joints(doc: &mut Document, from_left: bool) -> Result<(), String> {
    if skeleton_len(doc) == 0 {
        return Err("there is no skeleton".into());
    }
    let world = doc.world_matrices();
    let x0 = plane_x(doc, &world);
    let pairs: Vec<(usize, usize)> = {
        let sk = doc.skeleton.as_ref().expect("skeleton");
        sk.joints
            .iter()
            .enumerate()
            .filter(|(_, j)| side_of(&j.name) == Some(from_left))
            .filter_map(|(i, j)| mirror_name(&j.name).and_then(|m| find(doc, &m)).map(|o| (i, o)))
            .collect()
    };
    if pairs.is_empty() {
        return Err("no joints with a mirror counterpart on that side".into());
    }
    for (src, dst) in pairs {
        let w = doc.world_matrices();
        let p = pos_of(&w[doc.skeleton.as_ref().expect("skeleton").joints[src].node]);
        move_one(doc, dst, Vec3::new(2.0 * x0 - p.x, p.y, p.z));
    }
    finish(doc);
    Ok(())
}

pub fn joint_add(doc: &mut Document, parent: usize, name: &str, position: [f32; 3]) -> Result<(), String> {
    check(doc, parent)?;
    let world = doc.world_matrices();
    let pj = &doc.skeleton.as_ref().expect("skeleton").joints[parent];
    let pn = pj.node;
    let pm = world[pn];
    let rot = Quat::from_mat3(&Mat3::from_cols(pm.x_axis.truncate().normalize_or_zero(), pm.y_axis.truncate().normalize_or_zero(), pm.z_axis.truncate().normalize_or_zero())).normalize();
    let w = Mat4::from_rotation_translation(rot, Vec3::from(position));
    let mut node = Node { name: name.to_string(), parent: Some(pn), ..Node::default() };
    node.set_matrix(pm.inverse() * w);
    doc.nodes.push(node);
    let idx = doc.nodes.len() - 1;
    doc.nodes[pn].children.push(idx);
    doc.skeleton.as_mut().expect("skeleton").joints.push(Joint { name: name.to_string(), node: idx, parent: Some(parent), inverse_bind: ibm(&w) });
    finish(doc);
    Ok(())
}

pub fn joint_remove(doc: &mut Document, index: usize) -> Result<(), String> {
    check(doc, index)?;
    if skeleton_len(doc) < 2 {
        return Err("the last joint cannot be removed".into());
    }
    let (parent, node, repl) = {
        let sk = doc.skeleton.as_ref().expect("skeleton");
        let parent = sk.joints[index].parent;
        let repl = parent.or_else(|| first_child(doc, index)).or_else(|| (0..sk.joints.len()).find(|i| *i != index)).unwrap_or(0);
        (parent, sk.joints[index].node, repl)
    };
    let new_index = |j: usize| if j > index { j - 1 } else { j };
    for mesh in doc.meshes.iter_mut() {
        for set in mesh.skin.iter_mut() {
            for js in set.joints.iter_mut() {
                for j in js.iter_mut() {
                    let target = if *j as usize == index { repl } else { *j as usize };
                    *j = new_index(target) as u16;
                }
            }
        }
    }
    {
        let sk = doc.skeleton.as_mut().expect("skeleton");
        for j in sk.joints.iter_mut() {
            if j.parent == Some(index) {
                j.parent = parent;
            }
            j.parent = j.parent.map(new_index);
        }
        sk.joints.remove(index);
    }
    let mut gone = vec![false; doc.nodes.len()];
    gone[node] = true;
    remove_nodes(doc, &gone);
    finish(doc);
    Ok(())
}

pub fn joint_rename(doc: &mut Document, index: usize, name: &str) -> Result<(), String> {
    check(doc, index)?;
    if name.trim().is_empty() {
        return Err("a joint name cannot be empty".into());
    }
    let sk = doc.skeleton.as_mut().expect("skeleton");
    sk.joints[index].name = name.to_string();
    let node = sk.joints[index].node;
    doc.nodes[node].name = name.to_string();
    Ok(())
}

pub fn joint_reparent(doc: &mut Document, index: usize, parent: usize) -> Result<(), String> {
    check(doc, index)?;
    check(doc, parent)?;
    {
        let sk = doc.skeleton.as_ref().expect("skeleton");
        let mut at = Some(parent);
        while let Some(p) = at {
            if p == index {
                return Err("a joint cannot be moved under itself or its own children".into());
            }
            at = sk.joints[p].parent;
        }
    }
    let world = doc.world_matrices();
    let sk = doc.skeleton.as_mut().expect("skeleton");
    let (node, pnode) = (sk.joints[index].node, sk.joints[parent].node);
    sk.joints[index].parent = Some(parent);
    if let Some(old) = doc.nodes[node].parent {
        doc.nodes[old].children.retain(|c| *c != node);
    }
    doc.nodes[node].parent = Some(pnode);
    doc.nodes[pnode].children.push(node);
    doc.nodes[node].set_matrix(world[pnode].inverse() * world[node]);
    finish(doc);
    Ok(())
}

pub fn roll(doc: &mut Document, mode: RollMode) -> Result<(), String> {
    if skeleton_len(doc) == 0 {
        return Err("there is no skeleton".into());
    }
    let mut world = doc.world_matrices();
    let sk = doc.skeleton.as_ref().expect("skeleton");
    let pos: Vec<Vec3> = sk.joints.iter().map(|j| pos_of(&world[j.node])).collect();
    let parent: Vec<Option<usize>> = sk.joints.iter().map(|j| j.parent).collect();
    let names: Vec<String> = sk.joints.iter().map(|j| j.name.clone()).collect();
    let nodes: Vec<usize> = sk.joints.iter().map(|j| j.node).collect();
    let rot = world_rotations(&pos, &parent, &names, mode);
    for (i, n) in nodes.iter().enumerate() {
        world[*n] = Mat4::from_rotation_translation(rot[i], pos[i]);
    }
    commit(doc, &world, &nodes);
    Ok(())
}
