use serde_json::Value;

use crate::build::Scene;
use crate::gltf::{index, number, numbers, rows, text, Doc};
use crate::joints::HUMAN;
use crate::{Expression, ExpressionBind, Figure, Follow, Spring, SpringCollider, SpringJoint, SpringShape};

fn old_name(bone: &str) -> String {
    if let Some(side) = bone.strip_suffix("ThumbProximal") {
        return format!("{side}ThumbMetacarpal");
    }
    if let Some(side) = bone.strip_suffix("ThumbIntermediate") {
        return format!("{side}ThumbProximal");
    }
    bone.to_string()
}

fn bones(json: &Value) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    if let Some(map) = json["extensions"]["VRMC_vrm"]["humanoid"]["humanBones"].as_object() {
        out.extend(map.iter().filter_map(|(k, v)| Some((k.clone(), index(&v["node"])?))));
    }
    if out.is_empty() {
        for b in rows(&json["extensions"]["VRM"]["humanoid"], "humanBones") {
            if let (Some(name), Some(node)) = (b["bone"].as_str(), index(&b["node"])) {
                out.push((old_name(name), node));
            }
        }
    }
    out
}

pub(crate) fn nodes(json: &Value) -> Vec<usize> {
    let mut out: Vec<usize> = bones(json).into_iter().map(|b| b.1).collect();
    let new = &json["extensions"]["VRMC_springBone"];
    out.extend(rows(new, "springs").iter().flat_map(|s| rows(s, "joints")).chain(rows(new, "colliders")).filter_map(|j| index(&j["node"])));
    let old = &json["extensions"]["VRM"]["secondaryAnimation"];
    out.extend(rows(old, "boneGroups").iter().flat_map(|g| rows(g, "bones")).filter_map(index));
    out.extend(rows(old, "colliderGroups").iter().filter_map(|g| index(&g["node"])));
    out
}

pub(crate) fn read(doc: &Doc, scene: &Scene, figure: &mut Figure) {
    let joint = |v: &Value| index(v).and_then(|n| scene.joint_of.get(n).copied().flatten());
    let json = &doc.json;
    for (name, node) in bones(json) {
        if let (Some(j), true) = (scene.joint_of.get(node).copied().flatten(), HUMAN.contains(&name.as_str())) {
            figure.joints[j].human = Some(name);
        }
    }
    new_springs(json, scene, figure, &joint);
    old_springs(json, scene, figure, &joint);
    twists(json, figure, &joint);
    expressions(json, scene, figure);
    meta(json, figure);
}

fn shape(s: &Value, k: f32) -> Option<SpringShape> {
    let p = |v: &Value| numbers::<3>(v, [0.0; 3]).map(|x| x * k);
    for (key, tail) in [("sphere", false), ("capsule", true)] {
        let v = &s[key];
        if v.is_object() {
            let (offset, radius, inside) = (p(&v["offset"]), number(&v["radius"], 0.0).max(0.0) * k, v["inside"].as_bool().unwrap_or(false));
            return Some(if tail { SpringShape::Capsule { offset, tail: p(&v["tail"]), radius, inside } } else { SpringShape::Sphere { offset, radius, inside } });
        }
    }
    s["plane"].is_object().then(|| SpringShape::Plane { offset: p(&s["plane"]["offset"]), normal: numbers(&s["plane"]["normal"], [0.0, 0.0, 1.0]) })
}

fn new_springs(json: &Value, scene: &Scene, figure: &mut Figure, joint: &dyn Fn(&Value) -> Option<usize>) {
    let ext = &json["extensions"]["VRMC_springBone"];
    if !ext.is_object() {
        return;
    }
    let base = figure.colliders.len();
    let mut at = Vec::new();
    for c in rows(ext, "colliders") {
        let more = &c["extensions"]["VRMC_springBone_extended_collider"]["shape"];
        let found = joint(&c["node"]).and_then(|j| {
            let k = scene.scale_of[j] as f32;
            shape(more, k).or_else(|| shape(&c["shape"], k)).map(|shape| SpringCollider { joint: j, shape })
        });
        at.push(found.map(|c| {
            figure.colliders.push(c);
            figure.colliders.len() - 1
        }));
    }
    let groups: Vec<Vec<usize>> = rows(ext, "colliderGroups").iter().map(|g| rows(g, "colliders").iter().filter_map(index).filter_map(|i| at.get(i).copied().flatten()).collect()).collect();
    for (i, s) in rows(ext, "springs").iter().enumerate() {
        let joints: Vec<SpringJoint> = rows(s, "joints")
            .iter()
            .filter_map(|v| {
                let j = joint(&v["node"])?;
                let dir = numbers::<3>(&v["gravityDir"], [0.0, -1.0, 0.0]);
                let power = number(&v["gravityPower"], 0.0);
                Some(SpringJoint { joint: j, stiffness: number(&v["stiffness"], 1.0), drag: number(&v["dragForce"], 0.5), gravity: dir.map(|d| d * power), radius: number(&v["hitRadius"], 0.0) * scene.scale_of[j] as f32 })
            })
            .collect();
        if joints.is_empty() {
            continue;
        }
        let name = text(&s["name"]);
        let mut colliders: Vec<usize> = rows(s, "colliderGroups").iter().filter_map(index).filter_map(|g| groups.get(g)).flatten().copied().collect();
        colliders.sort_unstable();
        colliders.dedup();
        debug_assert!(colliders.iter().all(|c| *c >= base));
        figure.springs.push(Spring { name: if name.is_empty() { format!("spring {}", i + 1) } else { name }, joints, colliders, centre: joint(&s["center"]) });
    }
}

fn old_springs(json: &Value, scene: &Scene, figure: &mut Figure, joint: &dyn Fn(&Value) -> Option<usize>) {
    let ext = &json["extensions"]["VRM"]["secondaryAnimation"];
    if !ext.is_object() {
        return;
    }
    let xyz = |v: &Value| [number(&v["x"], 0.0), number(&v["y"], 0.0), number(&v["z"], 0.0)];
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for g in rows(ext, "colliderGroups") {
        let mut list = Vec::new();
        if let Some(j) = joint(&g["node"]) {
            let k = scene.scale_of[j] as f32;
            for c in rows(g, "colliders") {
                let o = xyz(&c["offset"]);
                list.push(figure.colliders.len());
                figure.colliders.push(SpringCollider { joint: j, shape: SpringShape::Sphere { offset: [o[0] * k, o[1] * k, -o[2] * k], radius: number(&c["radius"], 0.0).max(0.0) * k, inside: false } });
            }
        }
        groups.push(list);
    }
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); figure.joints.len()];
    for (i, j) in figure.joints.iter().enumerate() {
        if let Some(p) = j.parent {
            children[p].push(i);
        }
    }
    let mut taken = vec![false; figure.joints.len()];
    for g in rows(ext, "boneGroups") {
        let dir = if g["gravityDir"].is_object() { xyz(&g["gravityDir"]) } else { [0.0, -1.0, 0.0] };
        let power = number(&g["gravityPower"], 0.0);
        let mut colliders: Vec<usize> = rows(g, "colliderGroups").iter().filter_map(index).filter_map(|i| groups.get(i)).flatten().copied().collect();
        colliders.sort_unstable();
        colliders.dedup();
        let label = text(&g["comment"]);
        let mut starts: Vec<usize> = rows(g, "bones").iter().filter_map(joint).collect();
        starts.reverse();
        while let Some(start) = starts.pop() {
            let (mut chain, mut at) = (Vec::new(), Some(start));
            while let Some(j) = at.filter(|j| !taken[*j]) {
                taken[j] = true;
                chain.push(SpringJoint {
                    joint: j,
                    stiffness: number(&g["stiffiness"], number(&g["stiffness"], 1.0)),
                    drag: number(&g["dragForce"], 0.5),
                    gravity: dir.map(|d| d * power),
                    radius: number(&g["hitRadius"], 0.0) * scene.scale_of[j] as f32,
                });
                starts.extend(children[j].iter().skip(1).rev());
                at = children[j].first().copied();
            }
            if !chain.is_empty() {
                let name = if label.is_empty() { figure.joints[chain[0].joint].name.clone() } else { format!("{label} {}", figure.joints[chain[0].joint].name) };
                figure.springs.push(Spring { name, joints: chain, colliders: colliders.clone(), centre: joint(&g["center"]) });
            }
        }
    }
}

fn twists(json: &Value, figure: &mut Figure, joint: &dyn Fn(&Value) -> Option<usize>) {
    for (i, n) in rows(json, "nodes").iter().enumerate() {
        let roll = &n["extensions"]["VRMC_node_constraint"]["constraint"]["roll"];
        let (Some(to), Some(from)) = (joint(&Value::from(i)), joint(&roll["source"])) else { continue };
        let axis = match roll["rollAxis"].as_str() {
            Some("X") => [1.0, 0.0, 0.0],
            Some("Y") => [0.0, 1.0, 0.0],
            Some("Z") => [0.0, 0.0, 1.0],
            _ => continue,
        };
        if figure.joints[to].follow.is_none() {
            figure.joints[to].follow = Some(Follow { from, axis, share: number(&roll["weight"], 1.0) });
        }
    }
}

fn expressions(json: &Value, scene: &Scene, figure: &mut Figure) {
    let list = &json["extensions"]["VRMC_vrm"]["expressions"];
    for group in ["preset", "custom"] {
        for (name, e) in list[group].as_object().into_iter().flatten() {
            let mut binds = Vec::new();
            for b in rows(e, "morphTargetBinds") {
                let Some(morph) = index(&b["index"]) else { continue };
                for mesh in index(&b["node"]).and_then(|n| scene.meshes_of_node.get(n)).into_iter().flatten() {
                    if morph < figure.meshes[*mesh].morphs.len() {
                        binds.push(ExpressionBind { mesh: *mesh, morph, weight: number(&b["weight"], 1.0) });
                    }
                }
            }
            figure.expressions.push(Expression { name: name.chars().take(80).collect(), binds });
        }
    }
    for g in rows(&json["extensions"]["VRM"]["blendShapeMaster"], "blendShapeGroups") {
        let mut binds = Vec::new();
        for b in rows(g, "binds") {
            let Some(morph) = index(&b["index"]) else { continue };
            for mesh in index(&b["mesh"]).and_then(|n| scene.meshes_of_source.get(n)).into_iter().flatten() {
                if morph < figure.meshes[*mesh].morphs.len() {
                    binds.push(ExpressionBind { mesh: *mesh, morph, weight: number(&b["weight"], 100.0) / 100.0 });
                }
            }
        }
        let preset = text(&g["presetName"]);
        let name = match preset.to_ascii_lowercase().as_str() {
            "" | "unknown" => text(&g["name"]),
            "a" => "aa".into(),
            "i" => "ih".into(),
            "u" => "ou".into(),
            "e" => "ee".into(),
            "o" => "oh".into(),
            "joy" => "happy".into(),
            "sorrow" => "sad".into(),
            "fun" => "relaxed".into(),
            "blink_l" => "blinkLeft".into(),
            "blink_r" => "blinkRight".into(),
            "lookup" => "lookUp".into(),
            "lookdown" => "lookDown".into(),
            "lookleft" => "lookLeft".into(),
            "lookright" => "lookRight".into(),
            other => other.to_string(),
        };
        figure.expressions.push(Expression { name, binds });
    }
}

fn meta(json: &Value, figure: &mut Figure) {
    let (new, old) = (&json["extensions"]["VRMC_vrm"]["meta"], &json["extensions"]["VRM"]["meta"]);
    let (by, licence) = if new.is_object() {
        let people: Vec<String> = rows(new, "authors").iter().map(text).filter(|a| !a.is_empty()).collect();
        (people.join(", "), [&new["otherLicenseUrl"], &new["licenseUrl"]].into_iter().map(text).find(|t| !t.is_empty()).unwrap_or_default())
    } else if old.is_object() {
        (text(&old["author"]), [&old["otherLicenseUrl"], &old["licenseName"]].into_iter().map(text).find(|t| !t.is_empty()).unwrap_or_default())
    } else {
        return;
    };
    let mut line = figure.name.clone();
    if !by.is_empty() {
        line = if line.is_empty() { format!("By {by}") } else { format!("{line} by {by}") };
    }
    if !licence.is_empty() {
        line = format!("{line}. Licence: {licence}");
    }
    if !line.is_empty() {
        figure.credit = if figure.credit.is_empty() || line.contains(&figure.credit) { line } else { format!("{line}. {}", figure.credit) };
    }
}
