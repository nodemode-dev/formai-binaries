use glam::{DMat3, DMat4, DQuat, DVec3, Vec3};
use serde_json::Value;

use crate::gltf::{index, number, numbers, rows, text, Doc};
use crate::{material, vrm, Channel, Ease, FigMesh, FigMorph, FigTrack, Figure, Follow, Joint, JointLimits};

const SAME: f64 = 2e-3;
const MAX_JOINTS: usize = 65_000;
const MAX_INSTANCES: usize = 20_000;

pub(crate) struct Scene {
    pub joint_of: Vec<Option<usize>>,
    pub meshes_of_node: Vec<Vec<usize>>,
    pub meshes_of_source: Vec<Vec<usize>>,
    pub scale_of: Vec<f64>,
    fold: Vec<DMat4>,
    parent_scale: Vec<f64>,
    rest_size: Vec<DVec3>,
    unit: bool,
    posed: Vec<Option<(DVec3, DQuat)>>,
}

struct Skin {
    joints: Vec<usize>,
    bind: Option<Vec<DMat4>>,
}

fn local(n: &Value) -> DMat4 {
    if let Some(a) = n["matrix"].as_array().filter(|a| a.len() == 16) {
        let m: [f64; 16] = std::array::from_fn(|i| a[i].as_f64().filter(|v| v.is_finite()).unwrap_or(0.0));
        return DMat4::from_cols_array(&m);
    }
    let t: [f32; 3] = numbers(&n["translation"], [0.0; 3]);
    let r: [f32; 4] = numbers(&n["rotation"], [0.0, 0.0, 0.0, 1.0]);
    let s: [f32; 3] = numbers(&n["scale"], [1.0; 3]);
    let q = DQuat::from_xyzw(r[0] as f64, r[1] as f64, r[2] as f64, r[3] as f64);
    let q = if q.length_squared() > 1e-12 { q.normalize() } else { DQuat::IDENTITY };
    DMat4::from_scale_rotation_translation(Vec3::from(s).as_dvec3(), q, Vec3::from(t).as_dvec3())
}

pub(crate) fn parts(m: &DMat4) -> (DVec3, DQuat, DVec3) {
    let t = m.w_axis.truncate();
    let cols = [m.x_axis.truncate(), m.y_axis.truncate(), m.z_axis.truncate()];
    let mut s = DVec3::new(cols[0].length(), cols[1].length(), cols[2].length());
    if !t.is_finite() || !s.is_finite() {
        return (DVec3::ONE, DQuat::IDENTITY, DVec3::ZERO);
    }
    if s.min_element() < 1e-12 {
        return (s, DQuat::IDENTITY, t);
    }
    let x = cols[0] / s.x;
    let y = (cols[1] / s.y - x * x.dot(cols[1] / s.y)).normalize_or(x.any_orthonormal_vector());
    let mut z = x.cross(y);
    if z.dot(cols[2]) < 0.0 {
        s.x = -s.x;
        z = -z;
        return (s, DQuat::from_mat3(&DMat3::from_cols(-x, y, z)).normalize(), t);
    }
    (s, DQuat::from_mat3(&DMat3::from_cols(x, y, z)).normalize(), t)
}

fn even(m: &DMat4) -> Option<f64> {
    let c = [m.x_axis.truncate(), m.y_axis.truncate(), m.z_axis.truncate()];
    let l = c.map(|v| v.length());
    let s = (l[0] + l[1] + l[2]) / 3.0;
    let straight = c[0].dot(c[1]).abs() + c[1].dot(c[2]).abs() + c[0].dot(c[2]).abs() < 1e-2 * s * s;
    (s > 1e-9 && s.is_finite() && straight && l.iter().all(|x| (x - s).abs() < 1e-2 * s) && c[0].cross(c[1]).dot(c[2]) > 0.0).then_some(s)
}

fn invert(m: &DMat4) -> Option<DMat4> {
    let d = m.determinant();
    (d.is_finite() && d.abs() > 1e-30).then(|| m.inverse()).filter(DMat4::is_finite)
}

fn agree(list: &[DMat4], size: f64) -> bool {
    let Some(a) = list.first() else { return true };
    let wide = a.x_axis.truncate().length().max(1e-12);
    list.iter().all(|m| {
        (m.w_axis - a.w_axis).truncate().length() < SAME * size.max(1e-9)
            && (m.x_axis - a.x_axis).length().max((m.y_axis - a.y_axis).length()).max((m.z_axis - a.z_axis).length()) < 10.0 * SAME * wide
    })
}

fn read_skins(doc: &mut Doc, nodes: usize) -> Result<Vec<Skin>, String> {
    let mut out = Vec::new();
    for i in 0..rows(&doc.json, "skins").len() {
        let s = doc.at("skins", i).clone();
        let joints: Vec<usize> = rows(&s, "joints").iter().filter_map(index).collect();
        if joints.iter().any(|j| *j >= nodes) || joints.len() != rows(&s, "joints").len() {
            return Err("The file is damaged: its skeleton names joints that are not there.".into());
        }
        let mut bind = None;
        if let Some(a) = index(&s["inverseBindMatrices"]) {
            let m = doc.floats(a, 16)?;
            if m.len() < joints.len() * 16 {
                return Err("The file is damaged: its skeleton is missing some resting places.".into());
            }
            bind = Some(m.chunks_exact(16).take(joints.len()).map(|c| DMat4::from_cols_array(&std::array::from_fn(|k| c[k] as f64))).collect());
        }
        out.push(Skin { joints, bind });
    }
    Ok(out)
}

fn limits(v: &Value) -> Option<JointLimits> {
    if rows(v, "axes").len() != 3 || rows(v, "degrees").len() != 3 {
        return None;
    }
    Some(JointLimits {
        axes: std::array::from_fn(|k| numbers(&v["axes"][k], [0.0; 3])),
        degrees: std::array::from_fn(|k| numbers(&v["degrees"][k], [-180.0, 180.0])),
        order: std::array::from_fn(|k| text(&v["order"][k])),
        about: text(&v["about"]),
    })
}

fn blank(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    let stem = low.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '_' | '.' | ' ' | '-' | '#'));
    matches!(stem, "" | "object" | "node" | "mesh" | "geo" | "geometry" | "primitive" | "default" | "polysurface" | "group" | "merged" | "defaultmaterial" | "root")
}

pub(crate) fn scene(doc: &mut Doc, figure: &mut Figure) -> Result<Scene, String> {
    let nodes: Vec<Value> = rows(&doc.json, "nodes").to_vec();
    let n = nodes.len();
    let locals: Vec<DMat4> = nodes.iter().map(local).collect();
    let mut parent: Vec<Option<usize>> = vec![None; n];
    for (i, node) in nodes.iter().enumerate() {
        for c in rows(node, "children").iter().filter_map(index) {
            if c < n && c != i && parent[c].is_none() {
                parent[c] = Some(i);
            }
        }
    }
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, p) in parent.iter().enumerate() {
        if let Some(p) = p {
            children[*p].push(i);
        }
    }
    let mut order = Vec::with_capacity(n);
    let mut stack: Vec<usize> = (0..n).rev().filter(|i| parent[*i].is_none()).collect();
    while let Some(i) = stack.pop() {
        order.push(i);
        stack.extend(children[i].iter().rev());
    }
    if order.len() != n {
        return Err("The file is damaged: its objects contain each other in a circle.".into());
    }
    let mut world = vec![DMat4::IDENTITY; n];
    for &i in &order {
        world[i] = parent[i].map_or(locals[i], |p| world[p] * locals[i]);
    }
    let scene = index(&doc.json["scene"]).unwrap_or(0);
    let mut shown = vec![false; n];
    for r in rows(doc.at("scenes", scene), "nodes").iter().filter_map(index).filter(|r| *r < n) {
        shown[r] = true;
    }
    for &i in &order {
        shown[i] = shown[i] || parent[i].is_some_and(|p| shown[p]);
    }
    if !(0..n).any(|i| shown[i] && !nodes[i]["mesh"].is_null()) {
        shown.fill(true);
    }

    let skins = read_skins(doc, n)?;
    let mut skinned = vec![false; n];
    for s in &skins {
        for j in &s.joints {
            skinned[*j] = true;
        }
    }
    let mut kept = skinned.clone();
    for c in rows(&doc.json, "animations").iter().flat_map(|a| rows(a, "channels")) {
        if let Some(t) = index(&c["target"]["node"]).filter(|t| *t < n && c["target"]["path"] != "weights") {
            kept[t] = true;
        }
    }
    for i in vrm::nodes(&doc.json).into_iter().filter(|i| *i < n) {
        kept[i] = true;
    }
    for &i in &order {
        let leaf = !nodes[i]["mesh"].is_null() && children[i].is_empty();
        if !kept[i] && !leaf && nodes[i]["camera"].is_null() && parent[i].is_some_and(|p| kept[p]) {
            kept[i] = true;
        }
    }
    let list: Vec<usize> = order.iter().copied().filter(|i| kept[*i]).collect();
    if list.len() > MAX_JOINTS {
        return Err("This file has too many joints to open.".into());
    }
    let mut joint_of = vec![None; n];
    for (k, i) in list.iter().enumerate() {
        joint_of[*i] = Some(k);
    }
    let mut fold_node = vec![DMat4::IDENTITY; n];
    let mut above: Vec<Option<usize>> = vec![None; n];
    for &i in &order {
        if let Some(p) = parent[i] {
            if kept[p] {
                above[i] = joint_of[p];
            } else {
                above[i] = above[p];
                fold_node[i] = fold_node[p] * locals[p];
            }
        }
    }

    let mut rest: Vec<DMat4> = list.iter().map(|i| world[*i]).collect();
    let posed_world = rest.clone();
    let reach = {
        let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for m in &rest {
            lo = lo.min(m.w_axis.truncate());
            hi = hi.max(m.w_axis.truncate());
        }
        (hi - lo).max_element().max(1e-6)
    };
    let depth = |j: usize| {
        let (mut d, mut at) = (0usize, parent[list[j]]);
        while let Some(p) = at {
            d += 1;
            at = parent[p];
        }
        d
    };
    let places = |s: &Skin, rest: &[DMat4]| -> Vec<DMat4> {
        match &s.bind {
            Some(b) => s.joints.iter().zip(b).filter_map(|(j, b)| joint_of[*j].map(|k| rest[k] * *b)).collect(),
            None => Vec::new(),
        }
    };
    let mut rebound = false;
    if skins.iter().any(|s| !agree(&places(s, &rest), reach)) {
        let mut by_size: Vec<usize> = (0..skins.len()).collect();
        by_size.sort_by_key(|s| std::cmp::Reverse(skins[*s].joints.len()));
        let mut fixed = vec![false; list.len()];
        for s in by_size {
            let Some(bind) = &skins[s].bind else { continue };
            let pairs: Vec<(usize, DMat4, DMat4)> = skins[s].joints.iter().zip(bind).filter_map(|(j, b)| Some((joint_of[*j]?, *b, invert(b)?))).collect();
            if !agree(&places(&skins[s], &rest), reach) {
                let from = pairs.iter().filter(|p| fixed[p.0]).chain(pairs.iter()).min_by_key(|p| (!fixed[p.0], depth(p.0)));
                if let Some((k, b, _)) = from {
                    let whole = rest[*k] * *b;
                    for (j, _, back) in &pairs {
                        if !fixed[*j] {
                            rest[*j] = whole * *back;
                            rebound = true;
                        }
                    }
                }
            }
            for p in &pairs {
                fixed[p.0] = true;
            }
        }
        for k in 0..list.len() {
            if !fixed[k] {
                if let Some(p) = above[list[k]] {
                    if let Some(back) = invert(&posed_world[p]) {
                        rest[k] = rest[p] * (back * posed_world[k]);
                    }
                }
            }
        }
        if rebound {
            figure.note("The file was saved in a pose. Its skin's own resting pose is used instead.");
        }
    }

    let scales: Vec<Option<f64>> = rest.iter().map(even).collect();
    let posed_scales: Vec<Option<f64>> = posed_world.iter().map(even).collect();
    let unit = scales.iter().all(Option::is_some) && posed_scales.iter().all(Option::is_some);
    if !unit {
        figure.note("Some joints are stretched unevenly or mirrored. They are kept that way.");
    }
    let straight = |m: &DMat4| {
        let (_, q, t) = parts(m);
        DMat4::from_rotation_translation(q, t)
    };
    let step = |w: &[DMat4], k: usize| -> (DVec3, DQuat, DVec3) {
        let up = above[list[k]];
        if unit {
            let m = straight(&w[k]);
            let (_, q, t) = parts(&up.map_or(m, |p| straight(&w[p]).inverse() * m));
            (DVec3::ONE, q, t)
        } else {
            parts(&up.and_then(|p| invert(&w[p])).map_or(w[k], |b| b * w[k]))
        }
    };
    let mut posed = Vec::with_capacity(list.len());
    for (k, i) in list.iter().enumerate() {
        let node = &nodes[*i];
        let (s, q, t) = step(&rest, k);
        let name = text(&node["name"]);
        figure.joints.push(Joint {
            name: if name.is_empty() { format!("joint {}", k + 1) } else { name },
            parent: above[*i],
            translation: t.as_vec3().to_array(),
            rotation: q.as_quat().to_array(),
            scale: s.as_vec3().to_array(),
            skinned: skinned[*i],
            human: None,
            limits: limits(&node["extras"]["limits"]),
            follow: None,
            extras: node["extras"].clone(),
        });
        posed.push(rebound.then(|| {
            let (_, q, t) = step(&posed_world, k);
            (t, q)
        }));
    }
    for (k, i) in list.iter().enumerate() {
        let f = &nodes[*i]["extras"]["follow"];
        let from = index(&f["from"]).filter(|x| *x < n).and_then(|x| joint_of[x]).or_else(|| {
            let name = f["from"].as_str()?;
            figure.joints.iter().position(|j| j.name == name)
        });
        if let Some(from) = from {
            let axis = Vec3::from(numbers(&f["axis"], [0.0; 3])).normalize_or_zero();
            if axis != Vec3::ZERO {
                figure.joints[k].follow = Some(Follow { from, axis: axis.to_array(), share: number(&f["share"], 0.0) });
            }
        }
    }

    let mut out = Scene {
        fold: list.iter().map(|i| fold_node[*i]).collect(),
        parent_scale: list.iter().map(|i| if unit { above[*i].map_or(1.0, |p| posed_scales[p].unwrap_or(1.0)) } else { 1.0 }).collect(),
        scale_of: (0..list.len()).map(|k| if unit { scales[k].unwrap_or(1.0) } else { 1.0 }).collect(),
        rest_size: list.iter().map(|i| parts(&locals[*i]).0).collect(),
        unit,
        posed,
        joint_of: joint_of.clone(),
        meshes_of_node: vec![Vec::new(); n],
        meshes_of_source: vec![Vec::new(); rows(&doc.json, "meshes").len()],
    };

    let skin_places: Vec<(Option<DMat4>, Vec<DMat4>)> = skins
        .iter()
        .map(|s| {
            let all = match &s.bind {
                Some(_) => places(s, &rest),
                None => vec![DMat4::IDENTITY; s.joints.len()],
            };
            (if agree(&all, reach) { all.first().copied() } else { None }, all)
        })
        .collect();
    if skin_places.iter().any(|p| p.0.is_none() && !p.1.is_empty()) {
        figure.note("The parts of this file rest in different poses. They were brought to one pose, so check the seams.");
    }

    let mut made = 0;
    for &i in &order {
        let Some(source) = index(&nodes[i]["mesh"]).filter(|_| shown[i]) else { continue };
        let mesh = doc.at("meshes", source).clone();
        if mesh.is_null() {
            return Err("The file is damaged: it asks for a mesh that is not there.".into());
        }
        let skin = index(&nodes[i]["skin"]).filter(|s| *s < skins.len());
        let prims = rows(&mesh, "primitives").len();
        for p in 0..prims {
            made += 1;
            if made > MAX_INSTANCES {
                return Err("This file has too many separate meshes to open.".into());
            }
            let Some(mut m) = primitive(doc, &mesh, p, skin.map(|s| &skins[s]), &out, figure)? else { continue };
            let node_name = text(&nodes[i]["name"]);
            let group = text(&mesh["name"]);
            m.name = if !blank(&node_name) { node_name.clone() } else if !blank(&group) { group.clone() } else { String::new() };
            let material = m.material.and_then(|x| figure.materials.get(x)).map(|x| x.name.clone()).unwrap_or_default();
            if m.name.is_empty() {
                m.name = if blank(&material) || material.starts_with("Material ") { format!("Part {}", figure.meshes.len() + 1) } else { material };
            } else if prims > 1 && !material.is_empty() && material != m.name {
                m.name = format!("{} · {}", m.name, material);
            }
            m.node = node_name;
            m.group = group;
            m.source = source;
            m.tag = nodes[i]["extras"]["part"].as_str().or(mesh["extras"]["part"].as_str()).map(str::to_string);
            let given: Vec<f32> = [&nodes[i]["weights"], &mesh["weights"]].into_iter().find(|w| w.is_array()).and_then(Value::as_array).map(|a| a.iter().map(|w| number(w, 0.0)).collect()).unwrap_or_default();
            m.morph_rest = (0..m.morphs.len()).map(|k| given.get(k).copied().unwrap_or(0.0)).collect();
            if m.skinned() {
                let (whole, all) = &skin_places[skin.unwrap_or(0)];
                match whole {
                    Some(w) => place(&mut m, w),
                    None => blend(&mut m, all, &skins[skin.unwrap_or(0)], &out),
                }
            } else {
                let mut at = Some(i);
                while let Some(a) = at.filter(|a| out.joint_of[*a].is_none()) {
                    at = parent[a];
                }
                let held = at.and_then(|a| out.joint_of[a]);
                let w = held.and_then(|k| invert(&posed_world[k]).map(|b| rest[k] * (b * world[i]))).unwrap_or(world[i]);
                place(&mut m, &w);
                if let Some(k) = held {
                    m.joints = vec![[k as u16, 0, 0, 0]; m.positions.len()];
                    m.weights = vec![[1.0, 0.0, 0.0, 0.0]; m.positions.len()];
                }
            }
            tidy(&mut m, figure);
            out.meshes_of_node[i].push(figure.meshes.len());
            out.meshes_of_source[source].push(figure.meshes.len());
            figure.meshes.push(m);
        }
    }
    Ok(out)
}

fn place(m: &mut FigMesh, w: &DMat4) {
    if *w == DMat4::IDENTITY {
        return;
    }
    let linear = DMat3::from_mat4(*w);
    let det = linear.determinant();
    let turn = if det.abs() > 1e-30 { linear.inverse().transpose() } else { DMat3::IDENTITY };
    for p in &mut m.positions {
        *p = w.transform_point3(Vec3::from(*p).as_dvec3()).as_vec3().to_array();
    }
    for v in &mut m.normals {
        *v = (turn * Vec3::from(*v).as_dvec3()).as_vec3().normalize_or(Vec3::Y).to_array();
    }
    for v in &mut m.tangents {
        let t = (linear * DVec3::new(v[0] as f64, v[1] as f64, v[2] as f64)).as_vec3().normalize_or(Vec3::X);
        *v = [t.x, t.y, t.z, if det < 0.0 { -v[3] } else { v[3] }];
    }
    for morph in &mut m.morphs {
        for d in &mut morph.deltas {
            *d = (linear * Vec3::from(*d).as_dvec3()).as_vec3().to_array();
        }
        let size = det.abs().cbrt();
        for d in &mut morph.normals {
            *d = (turn * Vec3::from(*d).as_dvec3() * size).as_vec3().to_array();
        }
    }
    if det < 0.0 {
        for t in &mut m.triangles {
            t.swap(1, 2);
        }
    }
}

fn blend(m: &mut FigMesh, all: &[DMat4], skin: &Skin, scene: &Scene) {
    let mut by_joint = vec![DMat4::IDENTITY; scene.scale_of.len()];
    for (j, w) in skin.joints.iter().filter_map(|j| scene.joint_of[*j]).zip(all) {
        by_joint[j] = *w;
    }
    let mut at = vec![DMat4::IDENTITY; m.positions.len()];
    for (v, slot) in at.iter_mut().enumerate() {
        let (mut sum, mut total) = (DMat4::ZERO, 0.0);
        for (j, w) in m.influences(v) {
            sum += by_joint[j] * w as f64;
            total += w as f64;
        }
        if total > 1e-9 {
            *slot = sum * (1.0 / total);
        }
    }
    for (v, w) in at.iter().enumerate() {
        let linear = DMat3::from_mat4(*w);
        m.positions[v] = w.transform_point3(Vec3::from(m.positions[v]).as_dvec3()).as_vec3().to_array();
        if let Some(x) = m.normals.get_mut(v) {
            *x = (linear * Vec3::from(*x).as_dvec3()).as_vec3().normalize_or(Vec3::Y).to_array();
        }
    }
    for morph in &mut m.morphs {
        for (v, d) in morph.vertices.iter().zip(&mut morph.deltas) {
            *d = (DMat3::from_mat4(at[*v as usize]) * Vec3::from(*d).as_dvec3()).as_vec3().to_array();
        }
    }
    m.tangents.clear();
}

pub(crate) fn tidy(m: &mut FigMesh, figure: &mut Figure) {
    let mut lost = 0;
    let bad: Vec<bool> = m.positions.iter().map(|p| !p.iter().all(|x| x.is_finite() && x.abs() < 1e12)).collect();
    if bad.iter().any(|b| *b) {
        m.triangles.retain(|t| {
            let ok = t.iter().all(|i| !bad[*i as usize]);
            lost += usize::from(!ok);
            ok
        });
        figure.note(format!("Left out {} of \"{}\" with broken numbers.", crate::health::many(lost, "triangle", "triangles"), m.name));
    }
    for v in &mut m.normals {
        if !v.iter().all(|x| x.is_finite()) {
            *v = [0.0, 1.0, 0.0];
        }
    }
    for v in &mut m.uvs {
        *v = v.map(|x| if x.is_finite() { x } else { 0.0 });
    }
    m.drop_loose();
}

fn triples(v: &[f32]) -> Vec<[f32; 3]> {
    v.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
}

fn fours(v: &[f32]) -> Vec<[f32; 4]> {
    v.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect()
}

const UNEVEN: &str = "The file is damaged: two lists that belong together have different lengths.";

fn primitive(doc: &mut Doc, mesh: &Value, p: usize, skin: Option<&Skin>, scene: &Scene, figure: &mut Figure) -> Result<Option<FigMesh>, String> {
    let prim = &mesh["primitives"][p];
    let mode = prim["mode"].as_u64().unwrap_or(4);
    if !(4..=6).contains(&mode) {
        figure.note("Lines and loose points in the file are not shown.");
        return Ok(None);
    }
    let a = &prim["attributes"];
    let Some(pos) = index(&a["POSITION"]) else { return Ok(None) };
    let positions = triples(&doc.floats(pos, 3)?);
    let n = positions.len();
    doc.spend(n * 64)?;
    let mut m = FigMesh { positions, extras: mesh["extras"].clone(), ..FigMesh::default() };
    m.material = index(&prim["material"]).filter(|i| *i < figure.materials.len());
    let list = |doc: &mut Doc, name: &str, parts: usize| -> Result<Option<std::rc::Rc<Vec<f32>>>, String> {
        let Some(i) = index(&a[name]) else { return Ok(None) };
        if doc.count(i)? != n {
            return Err(UNEVEN.into());
        }
        doc.floats(i, parts).map(Some)
    };
    if let Some(v) = list(doc, "NORMAL", 3)? {
        m.normals = triples(&v);
        for x in &mut m.normals {
            *x = Vec3::from(*x).normalize_or(Vec3::Y).to_array();
        }
    }
    if let Some(v) = list(doc, "TANGENT", 4)? {
        m.tangents = fours(&v);
    }
    for (name, to) in [("TEXCOORD_0", &mut m.uvs), ("TEXCOORD_1", &mut m.uvs1)] {
        if let Some(v) = list(doc, name, 2)? {
            *to = v.chunks_exact(2).map(|c| [c[0], c[1]]).collect();
        }
    }
    if let Some(i) = index(&a["COLOR_0"]) {
        let parts = doc.parts(i)?;
        if let Some(v) = list(doc, "COLOR_0", parts)?.filter(|_| parts == 3 || parts == 4) {
            let top = v.iter().copied().fold(0.0f32, f32::max);
            let k = if top > 256.0 { 1.0 / 65535.0 } else if top > 16.0 { 1.0 / 255.0 } else { 1.0 };
            m.colours = v.chunks_exact(parts).map(|c| [c[0] * k, c[1] * k, c[2] * k, if parts == 4 { c[3] * k } else { 1.0 }]).collect();
        }
    }
    if let Some(s) = skin {
        weights(doc, a, s, scene, &mut m, figure)?;
    }

    let corners = match index(&prim["indices"]) {
        Some(i) => doc.whole_numbers(i, 1)?,
        None => (0..n as u32).collect(),
    };
    if corners.iter().any(|c| *c as usize >= n) {
        return Err("The file is damaged: some triangles use points that are not there.".into());
    }
    m.triangles = match mode {
        4 => corners.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(),
        5 => corners.windows(3).enumerate().map(|(k, c)| if k % 2 == 0 { [c[0], c[1], c[2]] } else { [c[1], c[0], c[2]] }).filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]).collect(),
        _ => corners.windows(2).skip(1).map(|c| [corners[0], c[0], c[1]]).collect(),
    };
    morphs(doc, mesh, p, n, &mut m)?;
    Ok(Some(m))
}

fn weights(doc: &mut Doc, a: &Value, skin: &Skin, scene: &Scene, m: &mut FigMesh, figure: &mut Figure) -> Result<(), String> {
    let n = m.positions.len();
    let mut sets = Vec::new();
    for k in 0..16 {
        let (Some(j), Some(w)) = (index(&a[format!("JOINTS_{k}").as_str()]), index(&a[format!("WEIGHTS_{k}").as_str()])) else { break };
        if doc.count(j)? != n || doc.count(w)? != n {
            return Err(UNEVEN.into());
        }
        sets.push((doc.whole_numbers(j, 4)?, doc.floats(w, 4)?));
    }
    if sets.is_empty() {
        return Ok(());
    }
    let map: Vec<Option<u16>> = skin.joints.iter().map(|j| scene.joint_of[*j].map(|k| k as u16)).collect();
    m.joints = vec![[0; 4]; n];
    m.weights = vec![[0.0; 4]; n];
    let mut more = (vec![[0u16; 4]; if sets.len() > 1 { n } else { 0 }], vec![[0.0f32; 4]; if sets.len() > 1 { n } else { 0 }]);
    let (mut strays, mut dropped, mut extra) = (0usize, false, false);
    let mut row: Vec<(u16, f32)> = Vec::with_capacity(16);
    for v in 0..n {
        row.clear();
        for (j, w) in &sets {
            for k in 0..4 {
                let weight = w[v * 4 + k];
                if weight.is_nan() || weight <= 0.0 || weight.is_infinite() {
                    continue;
                }
                match map.get(j[v * 4 + k] as usize).copied().flatten() {
                    Some(to) => match row.iter_mut().find(|r| r.0 == to) {
                        Some(r) => r.1 += weight,
                        None => row.push((to, weight)),
                    },
                    None => strays += 1,
                }
            }
        }
        if row.len() > 4 {
            row.sort_by(|a, b| b.1.total_cmp(&a.1));
            if row.len() > 8 {
                let lost: f32 = row[8..].iter().map(|r| r.1).sum();
                let held: f32 = row[..8].iter().map(|r| r.1).sum();
                row.truncate(8);
                for r in &mut row {
                    r.1 *= (held + lost) / held;
                }
                dropped = true;
            }
            extra = true;
        }
        for (k, (j, w)) in row.iter().enumerate() {
            if k < 4 {
                m.joints[v][k] = *j;
                m.weights[v][k] = *w;
            } else {
                more.0[v][k - 4] = *j;
                more.1[v][k - 4] = *w;
            }
        }
    }
    if extra {
        m.more = Some(more);
    }
    if dropped {
        figure.note("Some skin is held by more than eight joints. The eight strongest are kept.");
    }
    if strays > 0 {
        figure.note(format!("{strays} skin weights name joints that are not there. They were left out."));
    }
    Ok(())
}

fn morphs(doc: &mut Doc, mesh: &Value, p: usize, n: usize, m: &mut FigMesh) -> Result<(), String> {
    let prim = &mesh["primitives"][p];
    let targets = rows(prim, "targets");
    if targets.is_empty() {
        return Ok(());
    }
    let names = [&mesh["extras"]["targetNames"], &prim["extras"]["targetNames"], &mesh["primitives"][0]["extras"]["targetNames"]].into_iter().find(|v| v.is_array()).cloned().unwrap_or(Value::Null);
    let mut at = vec![[[0.0f32; 3]; 2]; n];
    let mut seen = vec![false; n];
    for (t, target) in targets.iter().enumerate() {
        let mut touched: Vec<u32> = Vec::new();
        let mut with_normals = false;
        for (slot, key) in ["POSITION", "NORMAL"].into_iter().enumerate() {
            let Some(i) = index(&target[key]) else { continue };
            with_normals |= slot == 1;
            let mut put = |v: u32, d: [f32; 3]| {
                if d != [0.0; 3] && d.iter().all(|x| x.is_finite()) {
                    if !seen[v as usize] {
                        seen[v as usize] = true;
                        touched.push(v);
                    }
                    at[v as usize][slot] = d;
                }
            };
            match doc.only_sparse(i, 3, n)? {
                Some(s) => s.at.iter().zip(s.values.chunks_exact(3)).for_each(|(v, d)| put(*v, [d[0], d[1], d[2]])),
                None => doc.floats(i, 3)?.chunks_exact(3).enumerate().for_each(|(v, d)| put(v as u32, [d[0], d[1], d[2]])),
            }
        }
        touched.sort_unstable();
        doc.spend(touched.len() * 28)?;
        let name = text(&names[t]);
        let accessor = index(&target["POSITION"]).map(|i| text(&doc.at("accessors", i)["name"])).unwrap_or_default();
        m.morphs.push(FigMorph {
            name: if !name.is_empty() { name } else if !accessor.is_empty() { accessor } else { format!("shape {}", t + 1) },
            deltas: touched.iter().map(|v| at[*v as usize][0]).collect(),
            normals: if with_normals { touched.iter().map(|v| at[*v as usize][1]).collect() } else { Vec::new() },
            vertices: touched.clone(),
        });
        for v in touched {
            at[v as usize] = [[0.0; 3]; 2];
            seen[v as usize] = false;
        }
    }
    Ok(())
}

impl Scene {
    pub fn track(&self, joint: usize, channel: Channel, ease: Ease, values: &mut [[f32; 4]]) {
        let fold = &self.fold[joint];
        let (size, turn, _) = parts(fold);
        let tangent = |k: usize| ease == Ease::Cubic && k % 3 != 1;
        for (k, v) in values.iter_mut().enumerate() {
            match channel {
                Channel::Move => {
                    let p = DVec3::new(v[0] as f64, v[1] as f64, v[2] as f64);
                    let moved = if tangent(k) { fold.transform_vector3(p) } else { fold.transform_point3(p) };
                    let p = (moved * self.parent_scale[joint]).as_vec3();
                    *v = [p.x, p.y, p.z, 0.0];
                }
                Channel::Turn => {
                    let q = DQuat::from_xyzw(v[0] as f64, v[1] as f64, v[2] as f64, v[3] as f64);
                    let q = if tangent(k) { q } else if q.length_squared() > 1e-12 { q.normalize() } else { DQuat::IDENTITY };
                    *v = (turn * q).as_quat().to_array();
                }
                Channel::Size => {
                    let own = if self.unit { self.rest_size[joint] } else { DVec3::ONE / size };
                    for (x, o) in v.iter_mut().zip(own.to_array()) {
                        *x = if o.abs() > 1e-9 { (*x as f64 / o) as f32 } else { *x };
                    }
                }
            }
        }
    }

    pub fn finish(self, figure: &mut Figure) {
        material::bake_transforms(figure);
        for clip in &mut figure.clips {
            for (joint, pose) in self.posed.iter().enumerate() {
                let Some((t, q)) = pose else { continue };
                let rest = &figure.joints[joint];
                let has = |c: Channel| clip.tracks.iter().any(|t| t.joint == joint && t.channel == c);
                let (move_it, turn_it) = (!has(Channel::Move), !has(Channel::Turn));
                let t = t.as_vec3();
                let q = q.as_quat();
                if move_it && (t - Vec3::from(rest.translation)).length() > 1e-5 {
                    clip.tracks.push(FigTrack { joint, channel: Channel::Move, ease: Ease::Step, times: vec![0.0], values: vec![[t.x, t.y, t.z, 0.0]] });
                }
                if turn_it && q.dot(glam::Quat::from_array(rest.rotation)).abs() < 1.0 - 1e-7 {
                    clip.tracks.push(FigTrack { joint, channel: Channel::Turn, ease: Ease::Step, times: vec![0.0], values: vec![q.to_array()] });
                }
            }
        }
    }
}
