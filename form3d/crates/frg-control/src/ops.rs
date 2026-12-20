use std::collections::HashMap;

use frg_core::{Clip, Document, ScaleTrack, Track};
use glam::{Quat, Vec3};
use serde_json::{json, Value};

use crate::model::{self, Anchor, Control, Rig};
use crate::pose::{motion, quat_of, rigid, rot_of, Pose};
use crate::solve::{solve, Input, Solved};

fn attr_json(a: &model::Attr) -> Value {
    let value = if a.toggle { Value::Bool(a.value > 0.5) } else { json!(a.value) };
    json!({"name": a.name, "value": value, "min": a.min, "max": a.max, "default": a.default, "pose": a.pose})
}

pub fn control_json(c: &Control) -> Value {
    json!({
        "name": c.name, "kind": c.kind, "shape": c.shape, "color": c.color, "side": c.side, "layer": c.layer,
        "limb": c.limb, "joint": c.joint, "index": c.index, "of": c.of, "size": c.size, "gizmo": c.gizmo, "space": c.space, "spaces": c.spaces,
        "default_space": c.default_space, "t": c.t, "r": c.r, "pinned": c.anchor.is_some(),
        "attrs": c.attrs.iter().map(attr_json).collect::<Vec<_>>(),
    })
}

fn piston_extra(rig: &Rig, c: &Control) -> Value {
    let mut v = control_json(c);
    if c.kind == "piston" {
        if let Some(p) = rig.pistons.iter().find(|p| p.name == c.name) {
            v["rod"] = json!(p.rod);
            v["mode"] = json!(p.mode);
        }
    }
    v
}

pub fn state(doc: &Document) -> Value {
    match model::load(doc) {
        None => json!({"exists": false, "controls": [], "layers": [], "limbs": []}),
        Some(rig) => json!({
            "exists": !rig.controls.is_empty(),
            "options": rig.options,
            "layers": rig.layers,
            "limbs": rig.limbs.iter().map(crate::advanced::limb_json).collect::<Vec<_>>(),
            "eyes": rig.eyes,
            "pistons": rig.pistons,
            "controls": rig.controls.iter().map(|c| piston_extra(&rig, c)).collect::<Vec<_>>(),
        }),
    }
}

fn no_over() -> HashMap<String, crate::solve::Over> {
    HashMap::new()
}

fn current(doc: &Document, rig: &Rig, clip: Option<(&Clip, f32)>) -> Result<Solved, String> {
    let over = no_over();
    solve(doc, Some(rig), &Input { over: &over, clip, joints: &[] })
}

pub fn set(rig: &mut Rig, name: &str, t: Option<[f32; 3]>, r: Option<[f32; 4]>, attrs: &[(String, f32)]) -> Result<(), String> {
    let limb = rig.control(name).ok_or_else(|| format!("there is no control named {name}"))?.limb.clone();
    if let Some(c) = rig.control_mut(name) {
        if let Some(t) = t {
            c.t = t;
        }
        if let Some(r) = r {
            let q = quat_of(r);
            c.r = q.to_array();
        }
    }
    for (key, value) in attrs {
        let own = rig.control(name).is_some_and(|c| c.attrs.iter().any(|a| a.name == *key));
        let target = if own {
            name.to_string()
        } else {
            rig.controls.iter().find(|c| c.limb == limb && c.kind == "props" && c.attrs.iter().any(|a| a.name == *key)).map(|c| c.name.clone()).ok_or_else(|| format!("control {name} has no attribute {key}"))?
        };
        if let Some(a) = rig.control_mut(&target).and_then(|c| c.attrs.iter_mut().find(|a| a.name == *key)) {
            a.value = value.clamp(a.min, a.max);
        }
    }
    Ok(())
}

pub fn reset(rig: &mut Rig, names: Option<&[String]>) -> Result<usize, String> {
    if let Some(list) = names {
        for n in list {
            rig.control(n).ok_or_else(|| format!("there is no control named {n}"))?;
        }
    }
    let mut count = 0;
    for c in rig.controls.iter_mut() {
        if names.is_some_and(|l| !l.contains(&c.name)) {
            continue;
        }
        c.t = [0.0; 3];
        c.r = [0.0, 0.0, 0.0, 1.0];
        for a in c.attrs.iter_mut().filter(|a| a.pose) {
            a.value = a.default;
        }
        count += 1;
    }
    Ok(count)
}

pub fn set_layer(rig: &mut Rig, layer: &str, visible: bool) -> Result<(), String> {
    let l = rig.layers.iter_mut().find(|l| l.name == layer).ok_or_else(|| format!("there is no layer named {layer}"))?;
    l.visible = visible;
    Ok(())
}

pub fn set_space(doc: &Document, rig: &mut Rig, name: &str, space: &str, clip: Option<(&Clip, f32)>) -> Result<(), String> {
    let c = rig.control(name).ok_or_else(|| format!("there is no control named {name}"))?.clone();
    if !c.is_placed() {
        return Err(format!("control {name} has no spaces"));
    }
    if !c.spaces.iter().any(|s| s == space) {
        return Err(format!("{space} is not a space of {name}; choose one of {}", c.spaces.join(", ")));
    }
    let before = current(doc, rig, clip)?;
    let d = before.detail.get(name).ok_or("the control has no solved state")?.clone();
    let t_old = Vec3::from(c.t);
    let r_old = quat_of(c.r);
    let pole = c.is_point();
    let world_old = d.space_m.transform_point3(d.p + t_old);
    let x_old = motion(d.space_m, d.p, t_old, r_old);
    let mut trial = rig.clone();
    if let Some(tc) = trial.control_mut(name) {
        tc.space = space.to_string();
        tc.anchor = None;
        tc.t = [0.0; 3];
        tc.r = [0.0, 0.0, 0.0, 1.0];
    }
    let after = current(doc, &trial, clip)?;
    let d2 = after.detail.get(name).ok_or("the control has no solved state")?.clone();
    let inv = d2.space_m.inverse();
    let (t_new, r_new) = if pole {
        ((inv.transform_point3(world_old) - d2.p).to_array(), [0.0, 0.0, 0.0, 1.0])
    } else {
        let y = inv * x_old;
        let r = rot_of(&y);
        let t = y.w_axis.truncate() - d2.p + r * d2.p;
        (t.to_array(), r.to_array())
    };
    if let Some(tc) = rig.control_mut(name) {
        tc.space = space.to_string();
        tc.t = t_new;
        tc.r = r_new;
        tc.anchor = if space == "world" { Some(Anchor { p: d2.p.to_array(), pos: d2.base_pos.to_array(), rot: d2.base_rot.to_array() }) } else { None };
    }
    Ok(())
}

pub fn set_pin(doc: &Document, rig: &mut Rig, name: &str, on: bool, clip: Option<(&Clip, f32)>) -> Result<(), String> {
    let c = rig.control(name).ok_or_else(|| format!("there is no control named {name}"))?.clone();
    if c.kind != "ik" {
        return Err(format!("only IK controls can be pinned; {name} is {}", c.kind));
    }
    if on {
        let back = c.space.clone();
        set_space(doc, rig, name, "world", clip)?;
        if let Some(tc) = rig.control_mut(name) {
            tc.before_pin = if back == "world" { tc.before_pin.clone() } else { Some(back) };
            if let Some(a) = tc.attrs.iter_mut().find(|a| a.name == "pin") {
                a.value = 1.0;
            }
        }
    } else {
        let to = c.before_pin.clone().filter(|s| c.spaces.contains(s)).unwrap_or(c.default_space.clone());
        set_space(doc, rig, name, &to, clip)?;
        if let Some(tc) = rig.control_mut(name) {
            tc.before_pin = None;
            if let Some(a) = tc.attrs.iter_mut().find(|a| a.name == "pin") {
                a.value = 0.0;
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Snap {
    Ik,
    Fk,
}

fn node_of(doc: &Document, name: &str) -> Option<usize> {
    doc.skeleton.as_ref()?.joints.iter().find(|j| j.name == name).map(|j| j.node)
}

fn max_delta(a: &Pose, b: &Pose, nodes: &[usize]) -> f32 {
    nodes.iter().map(|n| (a.pos(*n) - b.pos(*n)).length()).fold(0.0, f32::max)
}

pub fn snap(doc: &Document, rig: &mut Rig, limb: &str, to: Snap, clip: Option<(&Clip, f32)>) -> Result<f32, String> {
    let rec = rig.limb(limb).ok_or_else(|| format!("there is no limb named {limb}"))?.clone();
    let props_name = rig.of_limb(limb, "props").next().map(|c| c.name.clone());
    let ik_name = rig.of_limb(limb, "ik").next().map(|c| c.name.clone()).ok_or_else(|| format!("limb {limb} has no IK"))?;
    let pole_name = rig.of_limb(limb, "pole").next().map(|c| c.name.clone());
    let before = current(doc, rig, clip)?;
    let nodes: Vec<usize> = rec.joints.iter().filter_map(|n| node_of(doc, n)).collect();
    if nodes.len() < 3 {
        return Err(format!("limb {limb} has fewer than three joints"));
    }
    let end = nodes[nodes.len() - 1];
    match to {
        Snap::Ik => {
            let d = before.detail.get(&ik_name).ok_or("the IK control has no solved state")?.clone();
            let visual = rigid(before.pose.pos(end), before.pose.wq[end]);
            let rolled = d.foot * rigid(d.base_pos, d.base_rot);
            let x = visual * rolled.inverse();
            let y = d.space_m.inverse() * x;
            let r = rot_of(&y);
            let t = y.w_axis.truncate() - d.p + r * d.p;
            if let Some(c) = rig.control_mut(&ik_name) {
                c.t = t.to_array();
                c.r = r.to_array();
            }
            if let Some(pn) = pole_name {
                let dp = before.detail.get(&pn).ok_or("the pole has no solved state")?.clone();
                let (a, b, c) = (before.pose.pos(nodes[0]), before.pose.pos(nodes[1]), before.pose.pos(end));
                let pole_space = rig.control(&pn).map(|p| p.space.clone()).unwrap_or_default();
                if let Some(dir) = crate::ik::bend_dir(a, b, c, 1e-5) {
                    let dist = (dp.p - before.base.pos(nodes[1])).length();
                    let world = b + dir * dist;
                    let sm = if pole_space == "ik" { x } else { dp.space_m };
                    let t = sm.inverse().transform_point3(world) - dp.p;
                    if let Some(pc) = rig.control_mut(&pn) {
                        pc.t = t.to_array();
                    }
                }
            }
            if let Some(p) = props_name.and_then(|n| rig.control_mut(&n)) {
                if let Some(a) = p.attrs.iter_mut().find(|a| a.name == "ik") {
                    a.value = 1.0;
                }
            }
        }
        Snap::Fk => {
            let fk: Vec<(String, usize)> = rig.controls.iter().filter(|c| c.limb == limb && (c.kind == "fk" || c.kind == "toes")).filter_map(|c| node_of(doc, &c.joint).map(|n| (c.name.clone(), n))).collect();
            for (cname, n) in fk {
                let r: Quat = (before.base.q[n].inverse() * before.pose.q[n]).normalize();
                if let Some(c) = rig.control_mut(&cname) {
                    c.r = r.to_array();
                }
            }
            if let Some(p) = props_name.and_then(|n| rig.control_mut(&n)) {
                if let Some(a) = p.attrs.iter_mut().find(|a| a.name == "ik") {
                    a.value = 0.0;
                }
            }
        }
    }
    let after = current(doc, rig, clip)?;
    let all: Vec<usize> = before.nodes.clone();
    Ok(max_delta(&before.pose, &after.pose, &all))
}

pub struct KeyArgs {
    pub clip: Option<usize>,
    pub name: Option<String>,
    pub time: f32,
    pub reset: bool,
}

fn unique(doc: &Document, name: &str) -> String {
    if !doc.clips.iter().any(|c| c.name == name) {
        return name.to_string();
    }
    (2..).map(|n| format!("{name} {n}")).find(|c| !doc.clips.iter().any(|x| x.name == *c)).unwrap_or_else(|| name.to_string())
}

pub fn key(doc: &mut Document, a: &KeyArgs) -> Result<(usize, usize), String> {
    let rig = model::load(doc);
    let existing = match (&a.name, a.clip) {
        (Some(_), _) => None,
        (None, Some(i)) if i < doc.clips.len() => Some(i),
        (None, Some(i)) => return Err(format!("there is no clip {i}")),
        (None, None) => doc.clips.len().checked_sub(1),
    };
    if existing.is_none() && a.name.is_none() {
        return Err("there is no clip to key into; pass a name to create one".into());
    }
    let sample = existing.map(|i| (doc.clips[i].clone(), a.time));
    let over = no_over();
    let solved = solve(doc, rig.as_ref(), &Input { over: &over, clip: sample.as_ref().map(|(c, t)| (c, *t)), joints: &[] })?;
    let rest = Pose::new(doc);
    let idx = match existing {
        Some(i) => i,
        None => {
            let name = unique(doc, a.name.as_deref().unwrap_or("Pose"));
            doc.clips.push(Clip { name, source: "control".into(), fps: 30.0, duration: 0.0, tracks: Vec::new(), ..Clip::default() });
            doc.clips.len() - 1
        }
    };
    let sk = doc.skeleton.as_ref().ok_or("the document has no skeleton")?;
    let joints: Vec<(String, usize)> = sk.joints.iter().map(|j| (j.name.clone(), j.node)).collect();
    let clip = &mut doc.clips[idx];
    for (jname, node) in &joints {
        let q = solved.pose.q[*node];
        let t = solved.pose.t[*node];
        let rest_t = rest.t[*node];
        let rest_q = rest.q[*node];
        let ti = match clip.tracks.iter().position(|tr| tr.joint == *jname) {
            Some(i) => i,
            None => {
                clip.tracks.push(Track { joint: jname.clone(), ..Default::default() });
                clip.tracks.len() - 1
            }
        };
        let track = &mut clip.tracks[ti];
        if track.times.is_empty() && a.time > 1e-4 {
            track.times.push(0.0);
            track.rotations.push(rest_q.to_array());
        }
        let moved = (t - rest_t).length() > 1e-6;
        let wants_t = !track.translations.is_empty() || moved;
        if wants_t && track.translations.len() != track.times.len() {
            track.translations.resize(track.times.len(), rest_t.to_array());
        }
        let at = track.times.iter().position(|x| (x - a.time).abs() < 1e-4);
        match at {
            Some(i) => {
                track.rotations[i] = q.to_array();
                if wants_t {
                    track.translations[i] = t.to_array();
                }
            }
            None => {
                let pos = track.times.partition_point(|x| *x < a.time);
                track.times.insert(pos, a.time);
                track.rotations.insert(pos, q.to_array());
                if wants_t {
                    track.translations.insert(pos, t.to_array());
                }
            }
        }
        for i in 1..track.rotations.len() {
            let prev = Quat::from_array(track.rotations[i - 1]);
            let cur = Quat::from_array(track.rotations[i]);
            if prev.dot(cur) < 0.0 {
                track.rotations[i] = (-cur).to_array();
            }
        }
        let (s, rest_s) = (solved.pose.s[*node], rest.s[*node]);
        let slot = clip.scales.iter().position(|x| x.joint == *jname);
        if (s - rest_s).abs().max_element() > 1e-6 || slot.is_some() {
            let si = match slot {
                Some(i) => i,
                None => {
                    let mut fresh = ScaleTrack { joint: jname.clone(), ..Default::default() };
                    if a.time > 1e-4 {
                        fresh.times.push(0.0);
                        fresh.scales.push(rest_s.to_array());
                    }
                    clip.scales.push(fresh);
                    clip.scales.len() - 1
                }
            };
            let st = &mut clip.scales[si];
            match st.times.iter().position(|x| (x - a.time).abs() < 1e-4) {
                Some(i) => st.scales[i] = s.to_array(),
                None => {
                    let pos = st.times.partition_point(|x| *x < a.time);
                    st.times.insert(pos, a.time);
                    st.scales.insert(pos, s.to_array());
                }
            }
        }
    }
    clip.duration = clip.tracks.iter().filter_map(|t| t.times.last().copied()).chain(clip.scales.iter().filter_map(|t| t.times.last().copied())).fold(0.0, f32::max);
    if a.reset {
        if let Some(mut rig) = rig {
            for c in rig.controls.iter_mut().filter(|c| c.anchor.is_none()) {
                c.t = [0.0; 3];
                c.r = [0.0, 0.0, 0.0, 1.0];
                for at in c.attrs.iter_mut().filter(|x| x.pose) {
                    at.value = at.default;
                }
            }
            model::store(doc, &rig);
        }
    }
    Ok((idx, joints.len()))
}
