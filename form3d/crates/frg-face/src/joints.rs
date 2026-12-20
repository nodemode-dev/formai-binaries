use frg_core::{Document, Joint, Mesh, Node};
use glam::{Mat4, Vec3};

pub fn insert(doc: &mut Document, name: &str, parent: usize, at: Vec3) -> Result<usize, String> {
    let sk = doc.skeleton.as_ref().ok_or("the model has no skeleton")?;
    if sk.joints.iter().any(|j| j.name == name) {
        return Err(format!("a joint named {name} already exists"));
    }
    let pj = sk.joints.get(parent).ok_or("the parent joint does not exist")?;
    let bind_parent = Mat4::from_cols_array(&pj.inverse_bind).inverse();
    let pnode = pj.node;
    let h = Mat4::from_translation(at);
    let ni = doc.nodes.len();
    let mut node = Node { name: name.to_string(), parent: Some(pnode), ..Node::default() };
    node.set_matrix(bind_parent.inverse() * h);
    doc.nodes.push(node);
    doc.nodes[pnode].children.push(ni);
    let sk = doc.skeleton.as_mut().ok_or("the model has no skeleton")?;
    let mut ibm = h.inverse().to_cols_array();
    ibm[3] = 0.0;
    ibm[7] = 0.0;
    ibm[11] = 0.0;
    ibm[15] = 1.0;
    let index = sk.joints.len();
    sk.joints.push(Joint { name: name.to_string(), node: ni, parent: Some(parent), inverse_bind: ibm });
    Ok(index)
}

pub fn weights_of(mesh: &Mesh, v: usize) -> Vec<(u16, f32)> {
    let mut out: Vec<(u16, f32)> = Vec::new();
    for set in &mesh.skin {
        for k in 0..4 {
            let w = set.weights[v][k];
            if w > 0.0 {
                match out.iter_mut().find(|(j, _)| *j == set.joints[v][k]) {
                    Some(e) => e.1 += w,
                    None => out.push((set.joints[v][k], w)),
                }
            }
        }
    }
    out
}

pub fn write_weights(mesh: &mut Mesh, v: usize, list: &[(u16, f32)]) {
    let cap = mesh.skin.len() * 4;
    let mut sorted: Vec<(u16, f32)> = list.iter().copied().filter(|(_, w)| *w > 0.0).collect();
    sorted.sort_by(|a, b| b.1.total_cmp(&a.1));
    if sorted.len() > cap {
        let dropped: f32 = sorted[cap..].iter().map(|x| x.1).sum();
        sorted.truncate(cap);
        sorted[0].1 += dropped;
    }
    let total: f32 = sorted.iter().map(|x| x.1).sum();
    if total > 0.0 {
        sorted.iter_mut().for_each(|x| x.1 /= total);
    }
    for (si, set) in mesh.skin.iter_mut().enumerate() {
        for k in 0..4 {
            match sorted.get(si * 4 + k) {
                Some((j, w)) => {
                    set.joints[v][k] = *j;
                    set.weights[v][k] = *w;
                }
                None => {
                    set.joints[v][k] = 0;
                    set.weights[v][k] = 0.0;
                }
            }
        }
    }
}

pub fn blend_in(mesh: &mut Mesh, v: usize, joint: u16, amount: f32) {
    let amount = amount.clamp(0.0, 1.0);
    if amount <= 0.0 {
        return;
    }
    let mut list = weights_of(mesh, v);
    let cap = mesh.skin.len() * 4;
    list.iter_mut().for_each(|e| e.1 *= 1.0 - amount);
    match list.iter_mut().find(|e| e.0 == joint) {
        Some(e) => e.1 += amount,
        None => {
            if list.len() >= cap {
                let (at, _) = list.iter().enumerate().min_by(|a, b| a.1 .1.total_cmp(&b.1 .1)).map(|(i, e)| (i, e.1)).unwrap_or((0, 0.0));
                let gone = list.remove(at);
                list.push((joint, amount + gone.1));
            } else {
                list.push((joint, amount));
            }
        }
    }
    write_weights(mesh, v, &list);
}

pub fn move_weight(mesh: &mut Mesh, v: usize, from: u16, to: u16, fraction: f32) {
    let have = weights_of(mesh, v).iter().find(|e| e.0 == from).map_or(0.0, |e| e.1);
    if have <= 0.0 || fraction <= 0.0 {
        return;
    }
    let mut list = weights_of(mesh, v);
    let take = have * fraction.clamp(0.0, 1.0);
    for e in list.iter_mut() {
        if e.0 == from {
            e.1 -= take;
        }
    }
    match list.iter_mut().find(|e| e.0 == to) {
        Some(e) => e.1 += take,
        None => list.push((to, take)),
    }
    write_weights(mesh, v, &list);
}

pub fn rigid(mesh: &mut Mesh, v: usize, joint: u16) {
    write_weights(mesh, v, &[(joint, 1.0)]);
}

pub fn ensure_skinned(doc: &mut Document, mi: usize, joint: u16) {
    if doc.meshes[mi].skinned() {
        return;
    }
    let world = doc.world_matrices();
    let carriers: Vec<usize> = doc.nodes.iter().enumerate().filter(|(_, n)| n.meshes.contains(&mi)).map(|(i, _)| i).collect();
    let m = carriers.first().map_or(Mat4::IDENTITY, |i| world[*i]);
    let normal = glam::Mat3::from_mat4(m).inverse().transpose();
    let mesh = &mut doc.meshes[mi];
    for p in mesh.positions.iter_mut() {
        *p = m.transform_point3(Vec3::from(*p)).to_array();
    }
    for n in mesh.normals.iter_mut() {
        *n = (normal * Vec3::from(*n)).normalize_or_zero().to_array();
    }
    let count = mesh.positions.len();
    mesh.skin.push(frg_core::SkinSet { joints: vec![[joint, 0, 0, 0]; count], weights: vec![[1.0, 0.0, 0.0, 0.0]; count] });
    for c in carriers {
        let parent_world = doc.nodes[c].parent.map_or(Mat4::IDENTITY, |p| world[p]);
        doc.nodes[c].set_matrix(parent_world.inverse());
        doc.nodes[c].skinned = true;
    }
}

pub fn reparent_weights(doc: &mut Document, gone: &[bool]) {
    let Some(sk) = doc.skeleton.as_ref() else { return };
    let n = sk.joints.len();
    let alive: Vec<u16> = (0..n)
        .map(|j| {
            let mut at = j;
            let mut guard = 0;
            while gone[at] && guard <= n {
                match sk.joints[at].parent {
                    Some(p) => at = p,
                    None => break,
                }
                guard += 1;
            }
            at as u16
        })
        .collect();
    for mesh in doc.meshes.iter_mut() {
        if !mesh.skinned() {
            continue;
        }
        for v in 0..mesh.positions.len() {
            let list = weights_of(mesh, v);
            if !list.iter().any(|(j, _)| gone.get(*j as usize).copied().unwrap_or(false)) {
                continue;
            }
            let mut next: Vec<(u16, f32)> = Vec::new();
            for (j, w) in list {
                let t = alive.get(j as usize).copied().unwrap_or(j);
                match next.iter_mut().find(|e| e.0 == t) {
                    Some(e) => e.1 += w,
                    None => next.push((t, w)),
                }
            }
            write_weights(mesh, v, &next);
        }
    }
}

pub fn drop(doc: &mut Document, gone: &[bool]) {
    let Some(sk) = doc.skeleton.as_mut() else { return };
    let n = sk.joints.len();
    let mut map = vec![usize::MAX; n];
    let mut k = 0;
    for i in 0..n {
        if !gone[i] {
            map[i] = k;
            k += 1;
        }
    }
    let alive_parent = |sk: &frg_core::Skeleton, mut p: Option<usize>| -> Option<usize> {
        while let Some(q) = p {
            if !gone[q] {
                return Some(q);
            }
            p = sk.joints[q].parent;
        }
        None
    };
    let parents: Vec<Option<usize>> = (0..n).map(|i| alive_parent(sk, sk.joints[i].parent)).collect();
    let dead: Vec<usize> = (0..n).filter(|i| gone[*i]).map(|i| sk.joints[i].node).collect();
    let old = std::mem::take(&mut sk.joints);
    for (i, mut j) in old.into_iter().enumerate() {
        if !gone[i] {
            j.parent = parents[i].map(|p| map[p]);
            sk.joints.push(j);
        }
    }
    for mesh in doc.meshes.iter_mut() {
        for set in mesh.skin.iter_mut() {
            for (js, ws) in set.joints.iter_mut().zip(set.weights.iter_mut()) {
                for (jk, wk) in js.iter_mut().zip(ws.iter_mut()) {
                    let j = *jk as usize;
                    if j < n {
                        if gone[j] {
                            *jk = 0;
                            *wk = 0.0;
                        } else {
                            *jk = map[j] as u16;
                        }
                    }
                }
            }
        }
    }
    doc.skin_locks = doc.skin_locks.iter().filter(|j| **j < n && !gone[**j]).map(|j| map[*j]).collect();
    let count = doc.nodes.len();
    let mut kill = vec![false; count];
    for d in dead {
        kill[d] = true;
    }
    let mut nmap = vec![usize::MAX; count];
    let mut c = 0;
    for i in 0..count {
        if !kill[i] {
            nmap[i] = c;
            c += 1;
        }
    }
    let world = doc.world_matrices();
    let up = |i: usize, nodes: &[Node]| -> Option<usize> {
        let mut p = nodes[i].parent;
        while let Some(q) = p {
            if !kill[q] {
                return Some(q);
            }
            p = nodes[q].parent;
        }
        None
    };
    let ancestors: Vec<Option<usize>> = (0..count).map(|i| up(i, &doc.nodes)).collect();
    let mut next: Vec<Node> = Vec::with_capacity(c);
    for i in 0..count {
        if kill[i] {
            continue;
        }
        let mut node = doc.nodes[i].clone();
        if ancestors[i] != doc.nodes[i].parent {
            let pw = ancestors[i].map_or(Mat4::IDENTITY, |p| world[p]);
            node.set_matrix(pw.inverse() * world[i]);
        }
        node.parent = ancestors[i].map(|p| nmap[p]);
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
            j.node = nmap[j.node];
        }
    }
}
