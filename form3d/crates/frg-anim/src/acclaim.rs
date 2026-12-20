use std::collections::HashMap;

use glam::{Quat, Vec3};

use crate::motion::{Motion, SrcJoint};

const INCH: f32 = 0.0254;
const MAX_FRAMES: usize = 1_000_000;

#[derive(Clone, Copy, PartialEq)]
enum Channel {
    Pos(usize),
    Rot(usize),
    Skip,
}

struct Bone {
    name: String,
    direction: Vec3,
    length: f32,
    axis_angles: [f32; 3],
    axis_order: Vec<usize>,
    channels: Vec<Channel>,
}

impl Bone {
    fn blank() -> Bone {
        Bone { name: String::new(), direction: Vec3::ZERO, length: 0.0, axis_angles: [0.0; 3], axis_order: vec![0, 1, 2], channels: Vec::new() }
    }
}

struct Skeleton {
    bones: Vec<Bone>,
    order: Vec<usize>,
    parent: Vec<Option<usize>>,
    scale: f32,
    degrees: bool,
    root_position: Vec3,
}

fn channel_of(token: &str) -> Option<Channel> {
    Some(match token.to_ascii_lowercase().as_str() {
        "tx" => Channel::Pos(0),
        "ty" => Channel::Pos(1),
        "tz" => Channel::Pos(2),
        "rx" => Channel::Rot(0),
        "ry" => Channel::Rot(1),
        "rz" => Channel::Rot(2),
        "l" => Channel::Skip,
        _ => return None,
    })
}

fn axis_index(c: char) -> Option<usize> {
    match c.to_ascii_uppercase() {
        'X' => Some(0),
        'Y' => Some(1),
        'Z' => Some(2),
        _ => None,
    }
}

fn axis_quat(axis: usize, radians: f32) -> Quat {
    match axis {
        0 => Quat::from_rotation_x(radians),
        1 => Quat::from_rotation_y(radians),
        _ => Quat::from_rotation_z(radians),
    }
}

fn numbers(vals: &[&str], what: &str) -> Result<Vec<f32>, String> {
    vals.iter().map(|v| v.parse::<f32>().ok().filter(|x| x.is_finite()).ok_or_else(|| format!("bad number {v} in the ASF {what}"))).collect()
}

fn vec3(vals: &[&str], what: &str) -> Result<[f32; 3], String> {
    let n = numbers(vals.get(..3).ok_or_else(|| format!("the ASF {what} needs three numbers"))?, what)?;
    Ok([n[0], n[1], n[2]])
}

fn read_asf(text: &str) -> Result<Skeleton, String> {
    let mut section = String::new();
    let mut length_unit = 1.0f32;
    let mut degrees = true;
    let mut root = Bone::blank();
    root.name = "root".into();
    root.channels = ["TX", "TY", "TZ", "RX", "RY", "RZ"].iter().filter_map(|t| channel_of(t)).collect();
    let mut root_position = [0.0f32; 3];
    let mut bones: Vec<Bone> = vec![root];
    let mut current: Option<Bone> = None;
    let mut hierarchy: Vec<(String, Vec<String>)> = Vec::new();
    let mut saw_bonedata = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('(') {
            continue;
        }
        if let Some(rest) = line.strip_prefix(':') {
            section = rest.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
            saw_bonedata |= section == "bonedata";
            continue;
        }
        let mut it = line.split_whitespace();
        let key = it.next().unwrap_or("").to_ascii_lowercase();
        let vals: Vec<&str> = it.collect();
        match section.as_str() {
            "units" => match key.as_str() {
                "length" => length_unit = numbers(&vals[..vals.len().min(1)], "length unit")?.first().copied().filter(|x| *x > 0.0).ok_or("the ASF length unit must be positive")?,
                "angle" => degrees = !vals.first().is_some_and(|v| v.to_ascii_lowercase().starts_with("rad")),
                _ => {}
            },
            "root" => match key.as_str() {
                "order" => {
                    bones[0].channels = vals.iter().map(|v| channel_of(v).ok_or_else(|| format!("unknown ASF root channel {v}"))).collect::<Result<_, _>>()?;
                }
                "axis" => {
                    bones[0].axis_order = vals.first().map(|v| v.chars().filter_map(axis_index).collect()).unwrap_or_default();
                }
                "position" => root_position = vec3(&vals, "root position")?,
                "orientation" => bones[0].axis_angles = vec3(&vals, "root orientation")?,
                _ => {}
            },
            "bonedata" => match key.as_str() {
                "begin" => current = Some(Bone::blank()),
                "end" => {
                    if let Some(b) = current.take() {
                        if b.name.is_empty() {
                            return Err("an ASF bone has no name".into());
                        }
                        bones.push(b);
                    }
                }
                _ => {
                    if let Some(b) = current.as_mut() {
                        match key.as_str() {
                            "name" => b.name = vals.first().ok_or("an ASF bone has an empty name")?.to_string(),
                            "direction" => b.direction = Vec3::from(vec3(&vals, "direction")?),
                            "length" => b.length = numbers(&vals[..vals.len().min(1)], "length")?.first().copied().ok_or("the ASF bone length is missing")?,
                            "axis" => {
                                b.axis_angles = vec3(&vals, "axis")?;
                                if let Some(order) = vals.get(3) {
                                    b.axis_order = order.chars().filter_map(axis_index).collect();
                                }
                            }
                            "dof" => b.channels = vals.iter().map(|v| channel_of(v).ok_or_else(|| format!("unknown ASF dof {v}"))).collect::<Result<_, _>>()?,
                            _ => {}
                        }
                    }
                }
            },
            "hierarchy" if key != "begin" && key != "end" => {
                let parent = line.split_whitespace().next().unwrap_or("").to_string();
                hierarchy.push((parent, vals.iter().map(|v| v.to_string()).collect()));
            }
            _ => {}
        }
    }
    if !saw_bonedata || bones.len() < 2 {
        return Err("not an ASF file (no :bonedata bones)".into());
    }
    let index: HashMap<String, usize> = bones.iter().enumerate().map(|(i, b)| (b.name.clone(), i)).collect();
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    for (parent, kids) in &hierarchy {
        let Some(&p) = index.get(parent) else { return Err(format!("the ASF hierarchy names an unknown bone {parent}")) };
        for kid in kids {
            let Some(&k) = index.get(kid) else { return Err(format!("the ASF hierarchy names an unknown bone {kid}")) };
            children.entry(p).or_default().push(k);
        }
    }
    let mut order = vec![0usize];
    let mut parent: Vec<Option<usize>> = vec![None];
    let mut at = 0;
    while at < order.len() {
        let bone = order[at];
        for &kid in children.get(&bone).map(Vec::as_slice).unwrap_or(&[]) {
            if order.contains(&kid) {
                return Err(format!("the ASF bone {} has two parents", bones[kid].name));
            }
            order.push(kid);
            parent.push(Some(at));
        }
        at += 1;
    }
    if order.len() < 2 {
        return Err("the ASF hierarchy has no bone below the root".into());
    }
    Ok(Skeleton { bones, order, parent, scale: INCH / length_unit, degrees, root_position: Vec3::from(root_position) })
}

fn frame_rotation(bone: &Bone, c: Quat, vals: &[f32], radians: impl Fn(f32) -> f32) -> Quat {
    let mut m = Quat::IDENTITY;
    for (channel, v) in bone.channels.iter().zip(vals) {
        if let Channel::Rot(a) = channel {
            m = axis_quat(*a, radians(*v)) * m;
        }
    }
    (c * m * c.inverse()).normalize()
}

fn lerp_frames(a: &[Quat], b: &[Quat], s: f32) -> Vec<Quat> {
    a.iter().zip(b).map(|(x, y)| x.slerp(*y, s).normalize()).collect()
}

pub fn parse(asf: &str, amc: &str, name: &str, source: &str, src_fps: f32, out_fps: f32) -> Result<Motion, String> {
    if !(src_fps > 0.0 && out_fps > 0.0) {
        return Err("the frame rates must be positive".into());
    }
    let sk = read_asf(asf)?;
    let n = sk.order.len();
    let mut offset = vec![0usize; n];
    let mut total = 0;
    for (j, b) in sk.order.iter().enumerate() {
        offset[j] = total;
        total += sk.bones[*b].channels.len();
    }
    let by_name: HashMap<&str, usize> = sk.order.iter().enumerate().map(|(j, b)| (sk.bones[*b].name.as_str(), j)).collect();

    let mut amc_degrees = true;
    let mut raw: Vec<Vec<f32>> = Vec::new();
    for line in amc.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix(':') {
            match rest.trim().to_ascii_lowercase().as_str() {
                "degrees" => amc_degrees = true,
                "radians" => amc_degrees = false,
                _ => {}
            }
            continue;
        }
        let mut it = line.split_whitespace();
        let head = it.next().unwrap_or("");
        let rest: Vec<&str> = it.collect();
        if rest.is_empty() && head.bytes().all(|b| b.is_ascii_digit()) {
            if raw.len() >= MAX_FRAMES {
                return Err("the AMC file has more than a million frames".into());
            }
            raw.push(vec![0.0; total]);
            continue;
        }
        let (Some(&j), Some(frame)) = (by_name.get(head), raw.last_mut()) else { continue };
        let count = sk.bones[sk.order[j]].channels.len();
        let vals = rest.iter().map(|v| v.parse::<f32>().ok().filter(|x| x.is_finite())).collect::<Option<Vec<f32>>>().ok_or_else(|| format!("bad number in the AMC line for {head}"))?;
        if vals.len() != count {
            return Err(format!("the AMC line for {head} has {} values, the ASF lists {count}", vals.len()));
        }
        frame[offset[j]..offset[j] + count].copy_from_slice(&vals);
    }
    if raw.is_empty() {
        return Err("the AMC file has no frames".into());
    }

    let asf_rad = |v: f32| if sk.degrees { v.to_radians() } else { v };
    let amc_rad = |v: f32| if amc_degrees { v.to_radians() } else { v };
    let axis_of = |bone: &Bone| {
        let mut q = Quat::IDENTITY;
        for a in &bone.axis_order {
            q = axis_quat(*a, asf_rad(bone.axis_angles[*a])) * q;
        }
        q
    };
    let scale = sk.scale;
    let mut joints: Vec<SrcJoint> = Vec::with_capacity(n);
    for (j, b) in sk.order.iter().enumerate() {
        let bone = &sk.bones[*b];
        let rest_t = match sk.parent[j] {
            None => sk.root_position * scale,
            Some(p) => {
                let pb = &sk.bones[sk.order[p]];
                pb.direction * pb.length * scale
            }
        };
        joints.push(SrcJoint { name: bone.name.clone(), parent: sk.parent[j], rest_t: rest_t.to_array(), rest_q: [0.0, 0.0, 0.0, 1.0], rest_s: [1.0; 3] });
    }

    let has_rot: Vec<bool> = sk.order.iter().map(|b| sk.bones[*b].channels.iter().any(|c| matches!(c, Channel::Rot(_)))).collect();
    let has_pos: Vec<bool> = sk.order.iter().map(|b| sk.bones[*b].channels.iter().any(|c| matches!(c, Channel::Pos(_)))).collect();
    let axes: Vec<Quat> = sk.order.iter().map(|b| axis_of(&sk.bones[*b])).collect();

    let mut rots: Vec<Vec<Quat>> = Vec::with_capacity(raw.len());
    let mut poss: Vec<Vec<Vec3>> = Vec::with_capacity(raw.len());
    for (f, row) in raw.iter().enumerate() {
        let mut q_row = Vec::with_capacity(n);
        let mut t_row = Vec::with_capacity(n);
        for j in 0..n {
            let bone = &sk.bones[sk.order[j]];
            let vals = &row[offset[j]..offset[j] + bone.channels.len()];
            let mut q = if has_rot[j] { frame_rotation(bone, axes[j], vals, amc_rad) } else { Quat::IDENTITY };
            if f > 0 && rots[f - 1][j].dot(q) < 0.0 {
                q = -q;
            }
            q_row.push(q);
            let mut t = Vec3::from(joints[j].rest_t);
            for (channel, v) in bone.channels.iter().zip(vals) {
                if let Channel::Pos(a) = channel {
                    t[*a] += v * scale;
                }
            }
            t_row.push(t);
        }
        rots.push(q_row);
        poss.push(t_row);
    }

    let src_frames = raw.len();
    let (frames, fps) = if out_fps < src_fps { ((((src_frames - 1) as f32 / src_fps) * out_fps).floor() as usize + 1, out_fps) } else { (src_frames, src_fps) };
    let mut motion = Motion::new(name, source, fps, joints, frames);
    for j in 0..n {
        if has_rot[j] {
            motion.rotations[j] = Vec::with_capacity(frames);
        }
        if has_pos[j] {
            motion.translations[j] = Vec::with_capacity(frames);
        }
    }
    for k in 0..frames {
        let at = k as f32 * src_fps / fps;
        let lo = (at.floor() as usize).min(src_frames - 1);
        let hi = (lo + 1).min(src_frames - 1);
        let s = at - lo as f32;
        let q_row = if s > 0.0 { lerp_frames(&rots[lo], &rots[hi], s) } else { rots[lo].clone() };
        for j in 0..n {
            if has_rot[j] {
                motion.rotations[j].push(q_row[j].to_array());
            }
            if has_pos[j] {
                motion.translations[j].push(poss[lo][j].lerp(poss[hi][j], s).to_array());
            }
        }
    }
    fold_upper_neck(&mut motion);
    settle(&mut motion);
    Ok(motion)
}

fn fold_upper_neck(motion: &mut Motion) {
    let find = |n: &str| motion.joints.iter().position(|j| j.name.eq_ignore_ascii_case(n));
    let (Some(a), Some(b), Some(h)) = (find("lowerneck"), find("upperneck"), find("head")) else { return };
    if motion.joints[b].parent != Some(a) || motion.joints[h].parent != Some(b) || motion.rotations[a].len() != motion.frames || motion.rotations[b].len() != motion.frames {
        return;
    }
    let first = Quat::from_array(motion.rotations[b][0]);
    let sum: glam::Vec4 = motion.rotations[b].iter().map(|q| if Quat::from_array(*q).dot(first) < 0.0 { -glam::Vec4::from(*q) } else { glam::Vec4::from(*q) }).sum();
    let mean = Quat::from_vec4(sum).normalize();
    let mut prev: Option<(Quat, Quat)> = None;
    for f in 0..motion.frames {
        let q1 = Quat::from_array(motion.rotations[a][f]);
        let q2 = Quat::from_array(motion.rotations[b][f]);
        let half = Quat::IDENTITY.slerp(mean.inverse() * q2, 0.5);
        let (mut lower, mut upper) = ((q1 * half).normalize(), (half.inverse() * q2).normalize());
        if let Some((pl, pu)) = prev {
            if pl.dot(lower) < 0.0 {
                lower = -lower;
            }
            if pu.dot(upper) < 0.0 {
                upper = -upper;
            }
        }
        prev = Some((lower, upper));
        motion.rotations[a][f] = lower.to_array();
        motion.rotations[b][f] = upper.to_array();
    }
}

fn settle(motion: &mut Motion) {
    if motion.translations[0].is_empty() {
        return;
    }
    let low: Vec<usize> = {
        let named = |key: &str| (0..motion.joints.len()).filter(|j| motion.joints[*j].name.to_ascii_lowercase().contains(key)).collect::<Vec<_>>();
        let toes = named("toe");
        if toes.is_empty() { named("foot") } else { toes }
    };
    let mut floor = f32::INFINITY;
    if !low.is_empty() {
        for f in 0..motion.frames {
            let w = motion.world(Some(f));
            for j in &low {
                floor = floor.min(w.mat[*j].w_axis.y);
            }
        }
    }
    let first = motion.translations[0][0];
    let drop = if floor.is_finite() { floor } else { 0.0 };
    for t in &mut motion.translations[0] {
        t[0] -= first[0];
        t[2] -= first[2];
        t[1] -= drop;
    }
}
