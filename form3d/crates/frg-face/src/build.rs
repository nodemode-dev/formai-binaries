use frg_core::Document;
use glam::{Quat, Vec3};
use serde_json::{json, Value};

use crate::geom::{joint_pos, mesh_world, smooth};
use crate::joints::{blend_in, ensure_skinned, insert, move_weight, reparent_weights, rigid, weights_of};
use crate::landmarks::midline;
use crate::parts::run as classify_parts;
use crate::state::{components, find_joint, head_region, state, store, FaceState, Part};

pub const DRIVER_GROUP: &str = "face";

fn lm(s: &FaceState, name: &str) -> Option<Vec3> {
    s.landmarks.get(name).map(|l| Vec3::from(l.p))
}

fn part_verts(doc: &Document, p: &Part) -> Vec<usize> {
    let ids = components(&doc.meshes[p.mesh]);
    (0..ids.len()).filter(|v| ids[*v] != u32::MAX && p.component.is_none_or(|c| ids[*v] as usize == c)).collect()
}

fn centroid_of(doc: &Document, mi: usize, verts: &[usize]) -> Option<(Vec3, Vec3, Vec3)> {
    if verts.is_empty() {
        return None;
    }
    let pos = mesh_world(doc, mi);
    let mut mn = Vec3::splat(f32::INFINITY);
    let mut mx = Vec3::splat(f32::NEG_INFINITY);
    let mut sum = Vec3::ZERO;
    for v in verts {
        mn = mn.min(pos[*v]);
        mx = mx.max(pos[*v]);
        sum += pos[*v];
    }
    Some((sum / verts.len() as f32, mn, mx))
}

pub fn build(doc: &mut Document, tier: &str) -> Result<Value, String> {
    build_with(doc, tier, &crate::landmarks::Options::default())
}

pub fn build_with(doc: &mut Document, tier: &str, opts: &crate::landmarks::Options) -> Result<Value, String> {
    let level = match tier {
        "core" => 0,
        "standard" => 1,
        "rich" => 2,
        _ => return Err("tier must be core, standard or rich".into()),
    };
    if doc.skeleton.as_ref().is_none_or(|k| k.joints.is_empty()) {
        return Err("build or import a skeleton first".into());
    }
    let head = find_joint(doc, "head").ok_or("no head joint was found in the skeleton")?;
    if state(doc).tier.is_some() {
        remove(doc)?;
    }
    classify_parts(doc)?;
    let s0 = state(doc);
    if !s0.parts.iter().any(|p| p.role == "skin") {
        return Err("no face skin part was found; set one with face.part.set".into());
    }
    for mi in s0.parts.iter().map(|p| p.mesh).collect::<std::collections::BTreeSet<_>>() {
        ensure_skinned(doc, mi, head as u16);
    }
    let needed = ["eye_l_center", "eye_r_center", "mouth_center", "chin", "nose_tip", "nose_base", "mouth_l", "mouth_r"];
    if needed.iter().any(|n| !state(doc).landmarks.contains_key(*n)) {
        crate::landmarks::apply_with(doc, opts)?;
    }
    let s = state(doc);
    let g = |n: &str| lm(&s, n).ok_or_else(|| format!("landmark {n} is missing"));
    let (el, er) = (g("eye_l_center")?, g("eye_r_center")?);
    let ipd = el.distance(er);
    let x0 = midline(&s);
    let (seam, chin, nose_base) = (g("mouth_center")?, g("chin")?, g("nose_base")?);
    let jaw_at = match (lm(&s, "jaw_pivot_l"), lm(&s, "jaw_pivot_r")) {
        (Some(a), Some(b)) => Vec3::new(x0, (a.y + b.y) * 0.5, (a.z + b.z) * 0.5),
        _ => Vec3::new(x0, seam.y + 0.4 * ipd, seam.z - 1.6 * ipd),
    };
    let region = head_region(doc).ok_or("the face skin has no vertices near the head joint")?;
    let before: Vec<_> = doc.meshes.iter().map(|m| m.skin.clone()).collect();
    let mut touched: Vec<Vec<bool>> = doc.meshes.iter().map(|m| vec![false; m.positions.len()]).collect();

    let mut made: Vec<(String, usize)> = Vec::new();
    let mut reused: Vec<String> = Vec::new();
    let mut add = |doc: &mut Document, name: &str, parent: usize, at: Vec3| -> Result<usize, String> {
        if let Some(i) = doc.skeleton.as_ref().and_then(|k| k.joints.iter().position(|j| j.name == name)) {
            reused.push(name.to_string());
            return Ok(i);
        }
        let j = insert(doc, name, parent, at)?;
        made.push((name.to_string(), j));
        Ok(j)
    };
    let jaw = add(doc, "jaw", head, jaw_at)?;
    let eye_j = [add(doc, "leftEye", head, el)?, add(doc, "rightEye", head, er)?];
    let r_eye = match (lm(&s, "eye_l_inner"), lm(&s, "eye_l_outer")) {
        (Some(a), Some(b)) => ((a.x - b.x).abs() / 2.5).max(1e-4),
        _ => 0.19 * ipd,
    };
    let mut lids: Vec<(usize, Vec3, bool)> = Vec::new();
    let mut teeth_up = head;
    let mut teeth_lo = jaw;
    let mut tongue: Vec<usize> = Vec::new();
    let mut tongue_pts: Vec<Vec3> = Vec::new();
    if level >= 1 {
        for (side, c) in [("l", el), ("r", er)] {
            let u = add(doc, &format!("eyelid_upper_{side}"), head, c)?;
            let l = add(doc, &format!("eyelid_lower_{side}"), head, c)?;
            lids.push((u, c, true));
            lids.push((l, c, false));
        }
        let tp = s.parts.iter().find(|p| p.role == "tongue").and_then(|p| centroid_of(doc, p.mesh, &part_verts(doc, p)));
        let (back, front) = match tp {
            Some((c, mn, mx)) => (Vec3::new(c.x, c.y, mn.z + 0.12 * (mx.z - mn.z)), Vec3::new(c.x, c.y, mx.z - 0.12 * (mx.z - mn.z))),
            None => (Vec3::new(x0, seam.y - 0.12 * ipd, seam.z - 0.95 * ipd), Vec3::new(x0, seam.y - 0.12 * ipd, seam.z - 0.2 * ipd)),
        };
        for k in 0..4 {
            let at = back.lerp(front, k as f32 / 3.0);
            let parent = if k == 0 { jaw } else { tongue[k - 1] };
            tongue.push(add(doc, &format!("tongue_0{}", k + 1), parent, at)?);
            tongue_pts.push(at);
        }
        let up_at = s.parts.iter().find(|p| p.role == "teeth_upper").and_then(|p| centroid_of(doc, p.mesh, &part_verts(doc, p))).map_or(Vec3::new(x0, seam.y + 0.12 * ipd, seam.z - 0.3 * ipd), |c| c.0);
        let lo_at = s.parts.iter().find(|p| p.role == "teeth_lower").and_then(|p| centroid_of(doc, p.mesh, &part_verts(doc, p))).map_or(Vec3::new(x0, seam.y - 0.15 * ipd, seam.z - 0.3 * ipd), |c| c.0);
        teeth_up = add(doc, "teeth_upper", head, up_at)?;
        teeth_lo = add(doc, "teeth_lower", jaw, lo_at)?;
    }
    let mut rich: Vec<(usize, Vec3, f32)> = Vec::new();
    if level >= 2 {
        let spec: [(&str, &str, bool, f32); 5] = [("lip_upper_", "lip_upper_", false, 0.30), ("lip_lower_", "lip_lower_", true, 0.30), ("mouth_corner_", "mouth_", true, 0.30), ("cheek_", "cheek_", false, 0.45), ("nostril_", "nostril_", false, 0.16)];
        for (jn, ln, under_jaw, radius) in spec {
            for suffix in ["mid", "l", "r"] {
                if suffix == "mid" && jn != "lip_upper_" && jn != "lip_lower_" {
                    continue;
                }
                if suffix != "mid" && (jn == "lip_upper_" || jn == "lip_lower_") && lm(&s, &format!("{ln}{suffix}")).is_none() {
                    continue;
                }
                let Some(p) = lm(&s, &format!("{ln}{suffix}")) else { continue };
                let parent = if under_jaw { jaw } else { head };
                let j = add(doc, &format!("{jn}{suffix}"), parent, p)?;
                rich.push((j, p, radius * ipd));
            }
        }
        for side in ["l", "r"] {
            for part in ["inner", "mid", "outer"] {
                if let Some(p) = lm(&s, &format!("brow_{side}_{part}")) {
                    let j = add(doc, &format!("brow_{side}_{part}"), head, p)?;
                    rich.push((j, p, 0.22 * ipd));
                }
            }
        }
    }

    let (head_u, jaw_u) = (head as u16, jaw as u16);
    let lip_h = lm(&s, "lip_upper_mid").zip(lm(&s, "lip_lower_mid")).map_or(0.12 * ipd, |(a, b)| (a.y - b.y).abs().max(0.04 * ipd));
    let half_mouth = lm(&s, "mouth_l").zip(lm(&s, "mouth_r")).map_or(0.4 * ipd, |(a, b)| (a.x - b.x).abs() * 0.5);
    let front_z = chin.z.max(seam.z);
    let mut jaw_report = 0usize;
    for (k, mi) in region.meshes.iter().enumerate() {
        let pos = mesh_world(doc, *mi);
        for v in 0..pos.len() {
            if !region.masks[k][v] {
                continue;
            }
            touched[*mi][v] = true;
            let p = pos[v];
            let dx = (p.x - x0).abs();
            let e = (0.05 * lip_h).max(0.3 * (dx - half_mouth).max(0.0));
            let wy = smooth((seam.y + e - p.y) / (2.0 * e).max(1e-6));
            let wz = smooth((p.z - jaw_at.z) / (0.55 * (front_z - jaw_at.z)).max(1e-6));
            let w = wy * wz;
            if w > 0.0 {
                move_weight(&mut doc.meshes[*mi], v, head_u, jaw_u, w);
                jaw_report += 1;
            }
            if level >= 1 {
                for (lj, c, upper) in &lids {
                    let q = p - *c;
                    if q.z < -0.6 * r_eye || q.length() > 3.2 * r_eye {
                        continue;
                    }
                    let fx = smooth(1.0 - (q.x.abs() / (1.75 * r_eye)).min(1.0));
                    if (q.y >= 0.0) != *upper {
                        continue;
                    }
                    let fy = if *upper { smooth(1.0 - ((q.y - 0.85 * r_eye).max(0.0) / (1.2 * r_eye)).min(1.0)) } else { smooth(1.0 - ((-q.y - 0.8 * r_eye).max(0.0) / (1.0 * r_eye)).min(1.0)) };
                    let amount = fx * fy * 0.95;
                    if amount > 0.0 {
                        blend_in(&mut doc.meshes[*mi], v, *lj as u16, amount);
                    }
                }
            }
            for (rj, c, radius) in &rich {
                let d = p.distance(*c);
                if d < *radius {
                    let a = 0.9 * smooth(1.0 - d / radius);
                    blend_in(&mut doc.meshes[*mi], v, *rj as u16, a);
                }
            }
        }
    }

    let mut bound: Vec<Value> = Vec::new();
    let skin_snapshot: Vec<(usize, Vec<Vec3>)> = region.meshes.iter().map(|mi| (*mi, mesh_world(doc, *mi))).collect();
    for p in &s.parts {
        let verts = part_verts(doc, p);
        let mi = p.mesh;
        let target = match p.role.as_str() {
            "eyeball_l" => Some(eye_j[0]),
            "eyeball_r" => Some(eye_j[1]),
            "teeth_upper" => Some(teeth_up),
            "teeth_lower" => Some(teeth_lo),
            "tongue" if level == 0 => Some(jaw),
            _ => None,
        };
        if let Some(t) = target {
            ensure_skinned(doc, mi, head as u16);
            for v in &verts {
                rigid(&mut doc.meshes[mi], *v, t as u16);
                touched[mi][*v] = true;
            }
            bound.push(json!({"mesh": mi, "role": p.role, "vertices": verts.len(), "joint": doc.skeleton.as_ref().map(|k| k.joints[t].name.clone())}));
        } else if p.role == "tongue" {
            ensure_skinned(doc, mi, head as u16);
            let pos = mesh_world(doc, mi);
            let axis = tongue_pts[3] - tongue_pts[0];
            let len2 = axis.length_squared().max(1e-12);
            for v in &verts {
                let t = ((pos[*v] - tongue_pts[0]).dot(axis) / len2 * 3.0).clamp(0.0, 3.0);
                let a = (t.floor() as usize).min(2);
                let f = t - a as f32;
                let list: Vec<(u16, f32)> = if f <= 0.0 { vec![(tongue[a] as u16, 1.0)] } else { vec![(tongue[a] as u16, 1.0 - f), (tongue[a + 1] as u16, f)] };
                crate::joints::write_weights(&mut doc.meshes[mi], *v, &list);
                touched[mi][*v] = true;
            }
            bound.push(json!({"mesh": mi, "role": "tongue", "vertices": verts.len(), "chain": 4}));
        } else if p.role == "lashes" || p.role == "brows" {
            ensure_skinned(doc, mi, head as u16);
            let pos = mesh_world(doc, mi);
            for v in &verts {
                let mut best: Option<(f32, usize, usize)> = None;
                for (sm, spos) in &skin_snapshot {
                    for (k, q) in spos.iter().enumerate() {
                        if !region.masks[region.meshes.iter().position(|x| x == sm).unwrap_or(0)][k] {
                            continue;
                        }
                        let d = q.distance_squared(pos[*v]);
                        if best.is_none_or(|b| d < b.0) {
                            best = Some((d, *sm, k));
                        }
                    }
                }
                if let Some((_, sm, k)) = best {
                    let w = weights_of(&doc.meshes[sm], k);
                    crate::joints::write_weights(&mut doc.meshes[mi], *v, &w);
                    touched[mi][*v] = true;
                }
            }
            bound.push(json!({"mesh": mi, "role": p.role, "vertices": verts.len(), "from": "nearest skin vertex"}));
        }
    }

    if level >= 1 {
        let mut drivers = Vec::new();
        for (side, eye) in [("l", "leftEye"), ("r", "rightEye")] {
            for (kind, f) in [("upper", 0.5f32), ("lower", 0.15)] {
                drivers.push(json!({
                    "id": format!("face.lid.{kind}.{side}"),
                    "group": DRIVER_GROUP,
                    "kind": "copy_rotation",
                    "source": {"joint": eye, "channel": "x"},
                    "target": {"joint": format!("eyelid_{kind}_{side}")},
                    "fraction": f
                }));
            }
        }
        frg_drive::add_drivers(doc, drivers)?;
    }

    let mut max_sum_err = 0.0f32;
    let mut max_influences = 0usize;
    let mut outside_changed = 0usize;
    for (mi, mesh) in doc.meshes.iter().enumerate() {
        for (v, was_touched) in touched[mi].iter().enumerate() {
            if !mesh.skinned() {
                break;
            }
            let t: f32 = weights_of(mesh, v).iter().map(|x| x.1).sum();
            if t > 0.0 {
                max_sum_err = max_sum_err.max((t - 1.0).abs());
            }
            max_influences = max_influences.max(weights_of(mesh, v).len());
            if !*was_touched && before[mi].len() == mesh.skin.len() {
                let same = mesh.skin.iter().zip(&before[mi]).all(|(a, b)| a.joints[v] == b.joints[v] && a.weights[v] == b.weights[v]);
                if !same {
                    outside_changed += 1;
                }
            }
        }
    }

    let mut s = state(doc);
    s.tier = Some(tier.to_string());
    s.joints = made.iter().map(|(n, _)| n.clone()).collect();
    if s.lookat.range.is_none() {
        s.lookat.range = Some(json!({"yaw": 35.0, "up": 25.0, "down": 30.0}));
    }
    store(doc, &s);
    doc.dirty = true;
    Ok(json!({
        "tier": tier,
        "joints": made.iter().map(|(n, i)| json!({"name": n, "index": i})).collect::<Vec<_>>(),
        "bound": bound,
        "reused_existing": reused,
        "jaw_weighted_vertices": jaw_report,
        "max_weight_sum_error": max_sum_err,
        "max_influences": max_influences,
        "vertices_changed_outside_face": outside_changed,
        "eye_radius": r_eye,
        "ipd": ipd,
        "jaw_pivot": jaw_at.to_array(),
        "nose_base_y": nose_base.y,
    }))
}

pub fn remove(doc: &mut Document) -> Result<Value, String> {
    let mut s = state(doc);
    if s.tier.is_none() {
        return Err("there is no face rig to remove".into());
    }
    let Some(sk) = doc.skeleton.as_ref() else { return Err("the model has no skeleton".into()) };
    let gone: Vec<bool> = sk.joints.iter().map(|j| s.joints.contains(&j.name)).collect();
    let count = gone.iter().filter(|g| **g).count();
    reparent_weights(doc, &gone);
    let names: Vec<String> = s.joints.clone();
    for clip in doc.clips.iter_mut() {
        clip.tracks.retain(|t| !names.contains(&t.joint));
    }
    crate::joints::drop(doc, &gone);
    frg_drive::remove_group(doc, DRIVER_GROUP, "face.");
    s.tier = None;
    s.joints.clear();
    s.lookat.target = None;
    store(doc, &s);
    doc.dirty = true;
    Ok(json!({"removed": count}))
}

pub fn lookat(doc: &mut Document, target: Option<[f32; 3]>) -> Result<Value, String> {
    let sk = doc.skeleton.as_ref().ok_or("the model has no skeleton")?;
    let find = |n: &str| sk.joints.iter().position(|j| j.name == n);
    let (Some(l), Some(r)) = (find("leftEye"), find("rightEye")) else { return Err("build the face rig first (face.build)".into()) };
    let mut s = state(doc);
    let range = s.lookat.range.clone().unwrap_or(json!({}));
    let lim = |k: &str, d: f64| range.get(k).and_then(Value::as_f64).unwrap_or(d) as f32;
    let (yaw_max, up_max, down_max) = (lim("yaw", 35.0), lim("up", 25.0), lim("down", 30.0));
    let world = doc.world_matrices();
    let mut out = serde_json::Map::new();
    let mut angles = serde_json::Map::new();
    for (name, j) in [("leftEye", l), ("rightEye", r)] {
        let node = doc.skeleton.as_ref().map(|k| k.joints[j].node).unwrap_or(0);
        let parent_rot = doc.nodes[node].parent.map_or(Quat::IDENTITY, |p| world[p].to_scale_rotation_translation().1);
        let rest = Quat::from_array(doc.nodes[node].rotation);
        let (local, yaw, pitch) = match target {
            None => (rest, 0.0, 0.0),
            Some(t) => {
                let at = joint_pos(doc, j).unwrap_or(Vec3::ZERO);
                let d = (Vec3::from(t) - at).try_normalize().ok_or("the target is at the eye")?;
                let yaw = d.x.atan2((d.y * d.y + d.z * d.z).sqrt()).to_degrees().clamp(-yaw_max, yaw_max);
                let pitch = (-d.y).atan2(d.z).to_degrees().clamp(-up_max, down_max);
                let q = Quat::from_rotation_x(pitch.to_radians()) * Quat::from_rotation_y(yaw.to_radians());
                (parent_rot.inverse() * q, yaw, pitch)
            }
        };
        out.insert(j.to_string(), json!({"r": local.to_array()}));
        angles.insert(name.to_string(), json!({"yaw_deg": yaw, "pitch_down_deg": pitch}));
    }
    s.lookat.target = target;
    store(doc, &s);
    Ok(json!({"joints": out, "angles": angles, "target": target}))
}
