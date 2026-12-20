use std::collections::HashMap;

use frg_core::{Document, Morph};
use glam::{Mat3, Mat4, Quat, Vec3};
use serde_json::json;

use crate::model::{self, Driver, Endpoint, MapSpec, MorphRef};
use crate::skel::Skel;
use crate::skin::{delta_mush, dqs, influences, lbs};

pub struct Spec {
    pub joint: usize,
    pub axis: String,
    pub angle_deg: f32,
    pub method: String,
    pub name: Option<String>,
    pub toward: Option<String>,
    pub iterations: usize,
}

pub struct MeshMorph {
    pub mesh: usize,
    pub morph: usize,
    pub max_delta: f32,
    pub affected: usize,
    pub singular: usize,
}

pub struct Generated {
    pub name: String,
    pub joint: String,
    pub morphs: Vec<MeshMorph>,
}

type Delta = (Vec<[f32; 3]>, f32, usize, usize);

fn goes_back(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("knee") || n.contains("shin") || n.contains("calf") || n.contains("lowerleg") || n.contains("lower_leg") || (n.contains("leg") && !n.contains("upleg") && !n.contains("upperleg") && !n.contains("upper_leg") && !n.contains("thigh"))
}

pub fn pose_rotation(skel: &Skel, j: usize, axis: &str, angle: f32, toward: Option<&str>) -> Result<Quat, String> {
    let rad = angle.to_radians();
    match axis {
        "x" => Ok(Quat::from_rotation_x(rad)),
        "y" => Ok(Quat::from_rotation_y(rad)),
        "z" => Ok(Quat::from_rotation_z(rad)),
        "swing" => {
            let p = skel.bind[j].w_axis.truncate();
            let child = skel.children[j].iter().copied().max_by(|a, b| skel.rest[*a].w_axis.truncate().length().total_cmp(&skel.rest[*b].w_axis.truncate().length()));
            let bone = match (child, skel.parent[j]) {
                (Some(c), _) => skel.bind[c].w_axis.truncate() - p,
                (None, Some(q)) => p - skel.bind[q].w_axis.truncate(),
                _ => return Err("the joint has no bone direction".into()),
            };
            let back = match toward {
                Some("back") => true,
                Some("forward") => false,
                _ => goes_back(&skel.names[j]),
            };
            let target = if back { -Vec3::Z } else { Vec3::Z };
            let mut hinge = bone.cross(target);
            if hinge.length() < 0.2 * bone.length() {
                hinge = bone.cross(Vec3::Y);
            }
            let hinge = hinge.try_normalize().ok_or("the joint has no bone direction")?;
            Ok(Quat::from_axis_angle((skel.frame(j).inverse() * hinge).normalize(), rad))
        }
        other => Err(format!("axis must be x, y, z or swing, got {other}")),
    }
}

fn segment_point(p: Vec3, a: Vec3, b: Vec3) -> (Vec3, f32) {
    let ab = b - a;
    let t = if ab.length_squared() > 1e-18 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    let c = a + ab * t;
    (c, p.distance(c))
}

fn nearest(p: Vec3, line: &[Vec3; 3]) -> (Vec3, f32) {
    let x = segment_point(p, line[0], line[1]);
    let y = segment_point(p, line[1], line[2]);
    if x.1 <= y.1 {
        x
    } else {
        y
    }
}

fn volume(doc: &Document, skel: &Skel, locals: &[Mat4], posed: &[Vec<[f32; 3]>], j: usize) -> Result<Vec<Vec<[f32; 3]>>, String> {
    let p = skel.parent[j].ok_or("a root joint has no segment to preserve")?;
    let child = skel.children[j].iter().copied().max_by(|a, b| skel.rest[*a].w_axis.truncate().length().total_cmp(&skel.rest[*b].w_axis.truncate().length()));
    let pos = |m: &Mat4| m.w_axis.truncate();
    let (a0, b0) = (pos(&skel.bind[p]), pos(&skel.bind[j]));
    let c0 = child.map_or(b0 + (b0 - a0) * 0.5, |c| pos(&skel.bind[c]));
    let w = skel.world(locals);
    let (a1, b1) = (pos(&w[p]), pos(&w[j]));
    let c1 = child.map_or(b1 + (b1 - a1) * 0.5, |c| pos(&w[c]));
    let (rest_line, pose_line) = ([a0, b0, c0], [a1, b1, c1]);
    let mut under = vec![false; skel.len()];
    let mut stack = vec![j];
    while let Some(k) = stack.pop() {
        under[k] = true;
        stack.extend(skel.children[k].iter().copied());
    }
    Ok(doc
        .meshes
        .iter()
        .enumerate()
        .map(|(mi, mesh)| {
            let cur = &posed[mi];
            if !mesh.skinned() {
                return cur.clone();
            }
            (0..cur.len())
                .map(|v| {
                    let (mut moving, mut anchor) = (0.0f32, 0.0f32);
                    for (k, wt) in influences(mesh, v, skel.len()) {
                        if under[k] {
                            moving += wt;
                        } else if k == p {
                            anchor += wt;
                        }
                    }
                    let share = moving + anchor;
                    if share < 1e-4 {
                        return cur[v];
                    }
                    let r = moving / share;
                    let s = 4.0 * r * (1.0 - r) * share.min(1.0);
                    let rest = Vec3::from(mesh.positions[v]);
                    let now = Vec3::from(cur[v]);
                    let (_, r_rest) = nearest(rest, &rest_line);
                    let (cp, r_now) = nearest(now, &pose_line);
                    let dir = (now - cp).try_normalize().unwrap_or(Vec3::ZERO);
                    (now + dir * (s * (r_rest - r_now))).to_array()
                })
                .collect()
        })
        .collect())
}

pub fn generate(doc: &mut Document, spec: &Spec) -> Result<Generated, String> {
    let skel = Skel::new(doc).ok_or("the model has no skeleton")?;
    let j = spec.joint;
    if j >= skel.len() {
        return Err("the joint index is outside the skeleton".into());
    }
    if !doc.meshes.iter().any(|m| m.skinned()) {
        return Err("no mesh carries skin weights; bind first".into());
    }
    if spec.angle_deg == 0.0 {
        return Err("the angle must not be zero".into());
    }
    let turn = pose_rotation(&skel, j, &spec.axis, spec.angle_deg, spec.toward.as_deref())?;
    let mut locals = skel.rest.clone();
    skel.rotate(&mut locals, j, turn);
    let skin = skel.skin(&locals);
    let linear = lbs(doc, &locals);
    let reference = match spec.method.as_str() {
        "dqs" => dqs(doc, &locals),
        "blended" => crate::skin::blended(doc, &locals),
        "deltamush" => delta_mush(doc, &locals, spec.iterations.max(1), 0.5),
        "volume" => volume(doc, &skel, &locals, &linear, j)?,
        other => return Err(format!("method must be dqs, blended, deltamush or volume, got {other}")),
    };
    let name = spec.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| format!("corr_{}_{}_{}", skel.names[j].replace(':', "_"), spec.axis, spec.angle_deg.round() as i32));
    let mut deltas: HashMap<usize, Delta> = HashMap::new();
    for (mi, mesh) in doc.meshes.iter().enumerate() {
        if !mesh.skinned() || reference[mi].len() != mesh.positions.len() {
            continue;
        }
        let mut out = vec![[0.0f32; 3]; mesh.positions.len()];
        let (mut top, mut count, mut singular) = (0.0f32, 0usize, 0usize);
        for v in 0..out.len() {
            let want = Vec3::from(reference[mi][v]) - Vec3::from(linear[mi][v]);
            if want.length_squared() < 1e-14 {
                continue;
            }
            let mut b = Mat4::ZERO;
            for (k, w) in influences(mesh, v, skin.len()) {
                b += skin[k] * w;
            }
            let m3 = Mat3::from_mat4(b);
            let size = (m3.x_axis.length_squared() + m3.y_axis.length_squared() + m3.z_axis.length_squared()).sqrt() / 3f32.sqrt();
            if size < 1e-12 || m3.determinant().abs() < 1e-3 * size * size * size {
                singular += 1;
                continue;
            }
            let d = m3.inverse() * want;
            top = top.max(d.length());
            count += 1;
            out[v] = d.to_array();
        }
        deltas.insert(mi, (out, top, count, singular));
    }
    let hit: Vec<usize> = deltas.iter().filter(|(_, d)| d.1 > 1e-5).map(|(m, _)| *m).collect();
    if hit.is_empty() {
        let refused: usize = deltas.values().map(|d| d.3).sum();
        let moved: usize = deltas.values().map(|d| d.2).sum();
        return Err(format!("the corrective changes nothing: the joint moves no vertex that the method displaces ({moved} usable, {refused} refused as singular)"));
    }
    let mut group: Vec<usize> = hit.clone();
    for node in &doc.nodes {
        if node.meshes.iter().any(|m| hit.contains(m)) {
            for m in &node.meshes {
                if !group.contains(m) {
                    group.push(*m);
                }
            }
        }
    }
    group.sort_unstable();
    let mut cfg = model::load(doc);
    let axis_channel = spec.axis.clone();
    let mut made = Vec::new();
    for mi in group {
        let n = doc.meshes[mi].positions.len();
        let (positions, top, count, singular) = deltas.remove(&mi).filter(|d| d.0.len() == n).unwrap_or((vec![[0.0; 3]; n], 0.0, 0, 0));
        let mesh = &mut doc.meshes[mi];
        let slot = match mesh.morphs.iter().position(|m| m.name == name) {
            Some(i) => {
                mesh.morphs[i].positions = positions;
                mesh.morphs[i].normals.clear();
                i
            }
            None => {
                mesh.morphs.push(Morph { name: name.clone(), positions, normals: Vec::new() });
                mesh.morphs.len() - 1
            }
        };
        mesh.morph_weights.resize(mesh.morphs.len(), 0.0);
        made.push(MeshMorph { mesh: mi, morph: slot, max_delta: top, affected: count, singular });
        let id = format!("corr:{name}:{mi}");
        let driver = Driver {
            id: id.clone(),
            group: "corrective".into(),
            kind: "joint_to_morph".into(),
            source: Endpoint { joint: Some(skel.names[j].clone()), channel: Some(axis_channel.clone()), frame: Some("parent".into()), ..Endpoint::default() },
            target: Endpoint { morph: Some(MorphRef { mesh: mi, name: name.clone() }), ..Endpoint::default() },
            map: MapSpec { kind: "linear".into(), input: [0.0, spec.angle_deg], out: [0.0, 1.0], points: Vec::new(), clamp: true },
            ..Driver::default()
        };
        match cfg.drivers.iter().position(|d| d.id == id) {
            Some(i) => cfg.drivers[i] = driver,
            None => cfg.drivers.push(driver),
        }
        cfg.correctives.retain(|c| !(c["name"] == json!(name) && c["mesh"] == json!(mi)));
        cfg.correctives.push(json!({"name": name, "mesh": mi, "morph": name, "morph_index": slot, "joint": skel.names[j], "axis": spec.axis, "angle_deg": spec.angle_deg, "method": spec.method}));
    }
    model::store(doc, &cfg);
    doc.dirty = true;
    Ok(Generated { name, joint: skel.names[j].clone(), morphs: made })
}

pub fn remove_corrective(doc: &mut Document, name: &str) -> bool {
    let mut cfg = model::load(doc);
    let known = cfg.correctives.iter().any(|c| c["name"] == json!(name));
    if !known {
        return false;
    }
    cfg.correctives.retain(|c| c["name"] != json!(name));
    cfg.drivers.retain(|d| !(d.group == "corrective" && d.target.morph.as_ref().is_some_and(|m| m.name == name)));
    for mi in 0..doc.meshes.len() {
        let Some(k) = doc.meshes[mi].morphs.iter().position(|m| m.name == name) else { continue };
        doc.meshes[mi].morphs.remove(k);
        if k < doc.meshes[mi].morph_weights.len() {
            doc.meshes[mi].morph_weights.remove(k);
        }
        for clip in doc.clips.iter_mut() {
            for t in clip.morphs.iter_mut().filter(|t| t.mesh == mi) {
                t.weights.iter_mut().for_each(|w| {
                    if k < w.len() {
                        w.remove(k);
                    }
                });
            }
        }
    }
    model::store(doc, &cfg);
    doc.dirty = true;
    true
}
