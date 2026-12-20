use std::collections::HashSet;

use frg_core::{Document, Side};
use frg_rig::{Limb, LimbKind};
use glam::{Mat4, Vec3};

use crate::model::{Attr, Control, EyeRanges, EyeRec, FingerRec, Layer, LimbRec, Options, PistonRec, Rig, Settings};

pub struct Build {
    pub rig: Rig,
    pub warnings: Vec<String>,
}

fn side_name(s: Side) -> &'static str {
    s.as_str()
}

fn suffix(s: Side) -> &'static str {
    match s {
        Side::Left => "_l",
        Side::Right => "_r",
        Side::Center => "",
    }
}

fn attr(name: &str, value: f32, min: f32, max: f32, toggle: bool, pose: bool) -> Attr {
    Attr { name: name.into(), value, min, max, default: value, toggle, pose }
}

struct Spec<'a> {
    name: &'a str,
    kind: &'a str,
    shape: &'a str,
    layer: &'a str,
    limb: &'a str,
    joint: &'a str,
    side: Side,
    size: f32,
    gizmo: &'a str,
}

fn control(s: Spec) -> Control {
    Control {
        name: s.name.into(),
        kind: s.kind.into(),
        shape: s.shape.into(),
        color: format!("ctl-{}", side_name(s.side)),
        side: side_name(s.side).into(),
        layer: s.layer.into(),
        limb: s.limb.into(),
        joint: s.joint.into(),
        index: 0,
        of: 0,
        size: s.size,
        gizmo: s.gizmo.into(),
        space: String::new(),
        default_space: String::new(),
        spaces: Vec::new(),
        t: [0.0; 3],
        r: [0.0, 0.0, 0.0, 1.0],
        attrs: Vec::new(),
        anchor: None,
        before_pin: None,
    }
}

fn spaces(c: &mut Control, list: &[&str], default: &str) {
    c.spaces = list.iter().map(|s| s.to_string()).collect();
    c.space = default.into();
    c.default_space = default.into();
}

fn unique(taken: &mut HashSet<String>, base: String) -> String {
    if taken.insert(base.clone()) {
        return base;
    }
    let mut n = 2;
    loop {
        let c = format!("{base}_{n}");
        if taken.insert(c.clone()) {
            return c;
        }
        n += 1;
    }
}

fn base_id(limb: &Limb) -> String {
    match limb.kind {
        LimbKind::Spine => "spine".into(),
        LimbKind::Neck => "neck".into(),
        LimbKind::Head => "head".into(),
        LimbKind::Arm => "arm".into(),
        LimbKind::Leg => "leg".into(),
        LimbKind::FrontLeg => "foreleg".into(),
        LimbKind::HindLeg => "hindleg".into(),
        LimbKind::Wing => "wing".into(),
        LimbKind::Tail => "tail".into(),
        LimbKind::Tentacle => "tentacle".into(),
        LimbKind::Jaw => "jaw".into(),
        LimbKind::Eye => "eye".into(),
        LimbKind::Ear => "ear".into(),
        LimbKind::Toe => "toes".into(),
        _ => {
            let n = limb.name.to_lowercase();
            if n.contains("shoulder") || n.contains("clavicle") {
                "clavicle".into()
            } else {
                n.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
            }
        }
    }
}

fn kind_name(k: LimbKind) -> &'static str {
    match k {
        LimbKind::Spine => "spine",
        LimbKind::Neck => "neck",
        LimbKind::Head => "head",
        LimbKind::Arm => "arm",
        LimbKind::Leg => "leg",
        LimbKind::FrontLeg => "foreleg",
        LimbKind::HindLeg => "hindleg",
        LimbKind::Wing => "wing",
        LimbKind::Tail => "tail",
        LimbKind::Tentacle => "tentacle",
        LimbKind::Jaw => "jaw",
        LimbKind::Eye => "eye",
        LimbKind::Ear => "ear",
        LimbKind::Toe => "toe",
        LimbKind::Finger => "finger",
        LimbKind::Thumb => "thumb",
        _ => "other",
    }
}

fn finger_name(limb: &Limb, n: usize) -> String {
    let lower = limb.name.to_lowercase();
    let stripped = lower.strip_prefix("left").or_else(|| lower.strip_prefix("right")).unwrap_or(&lower);
    if stripped.is_empty() {
        format!("finger{n}")
    } else {
        stripped.to_string()
    }
}

pub fn build(doc: &Document, options: Options, previous: Option<&Rig>) -> Result<Build, String> {
    let sk = doc.skeleton.as_ref().filter(|s| !s.joints.is_empty()).ok_or("the document has no skeleton to build controls on")?;
    let limbs = frg_rig::limbs(doc);
    let template = doc.rig.template.map(|t| t.kind);
    let world = doc.world_matrices();
    let name = |i: usize| sk.joints[i].name.clone();
    let mut warnings = Vec::new();
    let mut taken: HashSet<String> = HashSet::new();
    let mut controls: Vec<Control> = Vec::new();
    let mut recs: Vec<LimbRec> = Vec::new();

    let spine = limbs.iter().find(|l| l.kind == LimbKind::Spine);
    let hips = spine.and_then(|l| l.joints.first().copied());
    let head_limb = limbs.iter().find(|l| l.kind == LimbKind::Head);
    let top = sk.joints.iter().position(|j| j.parent.is_none());
    let root = top.filter(|t| Some(*t) != hips);
    let has_root = root.is_some();
    let root_or_master = if has_root { "root" } else { "master" };

    let mut master = control(Spec { name: "master", kind: "master", shape: "arrow", layer: "body", limb: "", joint: "", side: Side::Center, size: 4.0, gizmo: "translate" });
    spaces(&mut master, &[], "");
    taken.insert("master".into());
    controls.push(master);
    if let Some(r) = root {
        let mut c = control(Spec { name: "root", kind: "root", shape: "square", layer: "body", limb: "", joint: &name(r), side: Side::Center, size: 3.0, gizmo: "translate" });
        spaces(&mut c, &["master", "world"], "master");
        taken.insert("root".into());
        controls.push(c);
    }

    let mut fingers_of: Vec<Vec<usize>> = vec![Vec::new(); limbs.len()];
    let mut toes_of: Vec<Option<usize>> = vec![None; limbs.len()];
    let hands: Vec<usize> = (0..limbs.len()).filter(|i| matches!(limbs[*i].kind, LimbKind::Arm | LimbKind::FrontLeg | LimbKind::Wing)).collect();
    for (li, l) in limbs.iter().enumerate() {
        match l.kind {
            LimbKind::Finger | LimbKind::Thumb => {
                let parent = l.joints.first().and_then(|j| sk.joints[*j].parent);
                let owner = hands
                    .iter()
                    .copied()
                    .find(|h| parent.is_some() && limbs[*h].joints.last().copied() == parent)
                    .or_else(|| hands.iter().copied().find(|h| limbs[*h].side == l.side && limbs[*h].kind == LimbKind::Arm));
                if let Some(h) = owner {
                    fingers_of[h].push(li);
                }
            }
            LimbKind::Toe => {
                let parent = l.joints.first().and_then(|j| sk.joints[*j].parent);
                if let Some(o) = (0..limbs.len()).find(|i| matches!(limbs[*i].kind, LimbKind::Leg | LimbKind::HindLeg | LimbKind::FrontLeg) && limbs[*i].joints.last().copied() == parent) {
                    toes_of[o] = Some(li);
                }
            }
            _ => {}
        }
    }
    let claimed: HashSet<usize> = fingers_of.iter().flatten().copied().chain(toes_of.iter().flatten().copied()).collect();

    for (li, l) in limbs.iter().enumerate() {
        if claimed.contains(&li) || matches!(l.kind, LimbKind::Finger | LimbKind::Thumb) {
            continue;
        }
        let id = unique(&mut taken, format!("{}{}", base_id(l), suffix(l.side)));
        let sfx = suffix(l.side);
        let joints: Vec<String> = l.joints.iter().map(|j| name(*j)).collect();
        let mut rec = LimbRec { id: id.clone(), kind: kind_name(l.kind).into(), side: side_name(l.side).into(), name: l.name.clone(), joints: joints.clone(), fingers: Vec::new(), toes: None, tip: None, solver: String::new(), settings: Settings::default() };
        match l.kind {
            LimbKind::Spine => {
                if let Some(h) = l.joints.first() {
                    let mut c = control(Spec { name: "hips", kind: "hips", shape: "cube", layer: "body", limb: &id, joint: &name(*h), side: Side::Center, size: 1.7, gizmo: "translate" });
                    spaces(&mut c, if has_root { &["root", "master", "world"] } else { &["master", "world"] }, root_or_master);
                    taken.insert("hips".into());
                    controls.push(c);
                }
                if l.joints.len() >= 2 && options.spine != "fk" {
                    let tip = &joints[joints.len() - 1];
                    let mut c = control(Spec { name: "chest", kind: "chest", shape: "cube", layer: "body", limb: &id, joint: tip, side: Side::Center, size: 1.5, gizmo: "rotate" });
                    spaces(&mut c, if has_root { &["hips", "root", "master", "world"] } else { &["hips", "master", "world"] }, "hips");
                    taken.insert("chest".into());
                    controls.push(c);
                } else {
                    for (k, j) in joints.iter().enumerate().skip(1) {
                        let n = unique(&mut taken, format!("spine_fk_{k}"));
                        controls.push(control(Spec { name: &n, kind: "fk", shape: "circle", layer: "body", limb: &id, joint: j, side: Side::Center, size: 1.3, gizmo: "rotate" }));
                    }
                }
            }
            LimbKind::Neck => {
                for (k, j) in joints.iter().enumerate() {
                    let n = unique(&mut taken, format!("neck_{}", k + 1));
                    let mut c = control(Spec { name: &n, kind: "neck", shape: "circle", layer: "body", limb: &id, joint: j, side: Side::Center, size: 0.9, gizmo: "rotate" });
                    c.index = k as u32 + 1;
                    if k == 0 {
                        c.attrs.push(attr("follow", 1.0, 0.0, 1.0, false, false));
                    }
                    controls.push(c);
                }
                if options.spline_chains && frg_rig::uses_spline(l, template) {
                    rec.solver = "spline".into();
                    rec.settings.curve = default_curve(spline_count(joints.len())).into();
                    controls.extend(spline_controls(&rec, &mut taken));
                }
            }
            LimbKind::Head => {
                let mut c = control(Spec { name: "head", kind: "head", shape: "sphere", layer: "body", limb: &id, joint: &joints[0], side: Side::Center, size: 1.5, gizmo: "rotate" });
                c.attrs.push(attr("follow", 1.0, 0.0, 1.0, false, false));
                taken.insert("head".into());
                controls.push(c);
            }
            LimbKind::Arm | LimbKind::Leg | LimbKind::FrontLeg | LimbKind::HindLeg if joints.len() >= 2 => {
                let leg = !matches!(l.kind, LimbKind::Arm);
                let layer = if leg { "legs" } else { "arms" };
                for (k, j) in joints.iter().enumerate() {
                    let n = format!("{id}_fk_{}", k + 1);
                    taken.insert(n.clone());
                    controls.push(control(Spec { name: &n, kind: "fk", shape: "circle", layer, limb: &id, joint: j, side: l.side, size: 1.0, gizmo: "rotate" }));
                }
                let end = &joints[joints.len() - 1];
                if let Some(t) = toes_of[li] {
                    rec.toes = Some(name(limbs[t].joints[0]));
                    let child = sk.joints.iter().position(|j| j.parent == Some(limbs[t].joints[0]));
                    rec.tip = child.map(name);
                    let n = format!("{id}_toes");
                    taken.insert(n.clone());
                    controls.push(control(Spec { name: &n, kind: "toes", shape: "circle", layer, limb: &id, joint: rec.toes.as_deref().unwrap_or(""), side: l.side, size: 0.6, gizmo: "rotate" }));
                }
                let mut hand_fingers: Vec<(String, Vec<usize>, bool)> = Vec::new();
                for (n, &fi) in fingers_of[li].iter().enumerate() {
                    hand_fingers.push((finger_name(&limbs[fi], n), limbs[fi].joints.clone(), limbs[fi].kind == LimbKind::Thumb));
                }
                for (fname, js, thumb) in &hand_fingers {
                    rec.fingers.push(FingerRec { name: fname.clone(), joints: js.iter().map(|j| name(*j)).collect(), thumb: *thumb });
                    if options.finger_controls {
                        for (k, j) in js.iter().enumerate().take(3) {
                            let n = format!("finger_{fname}{sfx}_{}", k + 1);
                            taken.insert(n.clone());
                            controls.push(control(Spec { name: &n, kind: "finger", shape: "circle", layer: "fingers", limb: &id, joint: &name(*j), side: l.side, size: 0.3, gizmo: "rotate" }));
                        }
                    }
                }
                if options.ik && joints.len() >= 3 {
                    let ikn = format!("{id}_ik");
                    let mut ik = control(Spec { name: &ikn, kind: "ik", shape: "cube", layer, limb: &id, joint: end, side: l.side, size: 1.2, gizmo: "translate" });
                    let ikspaces: Vec<&str> = if leg {
                        let mut v = if has_root { vec!["root"] } else { vec![] };
                        v.extend(["master", "hips", "world"]);
                        v
                    } else {
                        let mut v = vec!["chest", "hips"];
                        if head_limb.is_some() {
                            v.push("head");
                        }
                        v.extend(["master", "world"]);
                        v
                    };
                    spaces(&mut ik, &ikspaces, if leg { root_or_master } else { "chest" });
                    ik.attrs.push(attr("pin", 0.0, 0.0, 1.0, true, false));
                    taken.insert(ikn.clone());
                    controls.push(ik);
                    let pn = format!("{id}_pole");
                    let mut pole = control(Spec { name: &pn, kind: "pole", shape: "sphere", layer, limb: &id, joint: &joints[1], side: l.side, size: 0.6, gizmo: "translate" });
                    let pspaces: Vec<&str> = if leg { vec!["ik", "root", "master", "hips", "world"] } else { vec!["chest", "ik", "master", "world"] };
                    spaces(&mut pole, &pspaces, if leg { "ik" } else { "chest" });
                    taken.insert(pn.clone());
                    controls.push(pole);
                    let props_n = format!("{id}_props");
                    let mut props = control(Spec { name: &props_n, kind: "props", shape: "gear", layer, limb: &id, joint: end, side: l.side, size: 0.7, gizmo: "rotate" });
                    props.attrs.push(attr("ik", if leg { 1.0 } else { 0.0 }, 0.0, 1.0, false, false));
                    props.attrs.push(attr("stretch", 0.0, 0.0, 1.0, false, false));
                    props.attrs.push(attr("soft", 0.0, 0.0, 0.5, false, false));
                    if rec.toes.is_some() {
                        props.attrs.push(attr("roll", 0.0, -45.0, 135.0, false, true));
                        props.attrs.push(attr("roll_break", 35.0, 5.0, 90.0, false, false));
                        props.attrs.push(attr("bank", 0.0, -45.0, 45.0, false, true));
                        props.attrs.push(attr("heel_twist", 0.0, -60.0, 60.0, false, true));
                        props.attrs.push(attr("toe_twist", 0.0, -60.0, 60.0, false, true));
                        props.attrs.push(attr("toe_bend", 0.0, -60.0, 90.0, false, true));
                    }
                    taken.insert(props_n);
                    controls.push(props);
                }
                if !rec.fingers.is_empty() && options.fingers {
                    let props_n = format!("{id}_props");
                    let idx = controls.iter().position(|c| c.name == props_n);
                    let at = match idx {
                        Some(i) => i,
                        None => {
                            let mut p = control(Spec { name: &props_n, kind: "props", shape: "gear", layer: "fingers", limb: &id, joint: end, side: l.side, size: 0.7, gizmo: "rotate" });
                            p.attrs.clear();
                            controls.push(p);
                            controls.len() - 1
                        }
                    };
                    let p = &mut controls[at];
                    p.attrs.push(attr("curl", 0.0, -0.4, 1.2, false, true));
                    p.attrs.push(attr("spread", 0.0, -1.0, 1.0, false, true));
                    p.attrs.push(attr("fist", 0.0, 0.0, 1.0, false, true));
                    for f in &rec.fingers {
                        p.attrs.push(attr(&format!("curl_{}", f.name), 0.0, -0.4, 1.2, false, true));
                    }
                }
            }
            LimbKind::Tail | LimbKind::Tentacle => {
                if options.spline_chains && frg_rig::uses_spline(l, template) {
                    rec.solver = "spline".into();
                    rec.settings.curve = default_curve(spline_count(joints.len())).into();
                    controls.extend(spline_controls(&rec, &mut taken));
                } else {
                    controls.extend(chain_controls(&rec, &mut taken));
                }
            }
            _ => {
                let layer = match l.kind {
                    LimbKind::Jaw | LimbKind::Eye | LimbKind::Ear => "face",
                    LimbKind::Wing => "arms",
                    _ if id.starts_with("clavicle") => "arms",
                    _ => "body",
                };
                for (k, j) in joints.iter().enumerate() {
                    let n = if joints.len() == 1 { id.clone() } else { format!("{id}_fk_{}", k + 1) };
                    taken.insert(n.clone());
                    controls.push(control(Spec { name: &n, kind: "fk", shape: "circle", layer, limb: &id, joint: j, side: l.side, size: if layer == "face" { 0.5 } else { 0.9 }, gizmo: "rotate" }));
                }
            }
        }
        if matches!(l.kind, LimbKind::Leg | LimbKind::HindLeg) && options.ik && frg_rig::uses_leg3(l, template, &options.digitigrade) {
            rec.solver = "leg3".into();
            let at = |i: usize| world.get(sk.joints[l.joints[i]].node).map_or(Vec3::ZERO, |m| m.w_axis.truncate());
            let n = l.joints.len();
            let lengths = [(at(1) - at(0)).length(), (at(2) - at(1)).length(), (at(n - 1) - at(2)).length()];
            rec.settings.coupling_k = frg_rig::coupling_preset(template, lengths);
        }
        rec.solver = rec.solver_name().to_string();
        recs.push(rec);
    }

    if limbs.is_empty() {
        warnings.push("no limbs were recognised, so every joint gets a forward kinematics control".into());
        for (i, j) in sk.joints.iter().enumerate() {
            if Some(i) == root || j.parent.is_none() {
                continue;
            }
            let n = unique(&mut taken, format!("{}_fk", j.name.replace([':', ' ', '.'], "_")));
            controls.push(control(Spec { name: &n, kind: "fk", shape: "circle", layer: "body", limb: "", joint: &j.name, side: Side::Center, size: 0.9, gizmo: "rotate" }));
        }
    } else if spine.is_none() {
        warnings.push("no spine was recognised, so there is no hips or chest control".into());
    }
    let layers = ["body", "arms", "legs", "fingers", "face", "tweaks"].iter().map(|n| Layer { name: n.to_string(), visible: true }).collect();
    let eyes = if options.eyes { eye_record(doc, &limbs, &world) } else { None };
    if eyes.is_some() {
        controls.push(eye_control(&mut taken));
    }
    let mut rig = Rig { version: 1, options, layers, limbs: recs, controls, eyes, pistons: Vec::new() };
    if let Some(old) = previous {
        for l in rig.limbs.iter_mut() {
            if let Some(o) = old.limb(&l.id) {
                l.settings = o.settings.clone();
            }
        }
        if let (Some(e), Some(o)) = (rig.eyes.as_mut(), old.eyes.as_ref()) {
            e.enabled = o.enabled;
            e.convergence = o.convergence;
            e.ranges = o.ranges.clone();
            e.head_follow = o.head_follow;
            e.distance = o.distance;
        }
        for p in old.pistons.iter().filter(|p| sk.joints.iter().any(|j| j.name == p.body) && sk.joints.iter().any(|j| j.name == p.rod)) {
            rig.pistons.push(p.clone());
            if let Some(c) = old.control(&p.name) {
                rig.controls.push(c.clone());
            }
        }
        for c in rig.controls.iter_mut() {
            if let Some(o) = old.control(&c.name) {
                c.t = o.t;
                c.r = o.r;
                for a in c.attrs.iter_mut() {
                    if let Some(v) = o.attr(&a.name) {
                        a.value = v;
                    }
                }
                if c.spaces.contains(&o.space) {
                    c.space = o.space.clone();
                }
            }
        }
        for l in rig.layers.iter_mut() {
            if let Some(o) = old.layers.iter().find(|x| x.name == l.name) {
                l.visible = o.visible;
            }
        }
    }
    Ok(Build { rig, warnings })
}

pub(crate) fn spline_count(joints: usize) -> usize {
    match joints {
        0..=7 => 4,
        8..=12 => 5,
        _ => 6,
    }
}

pub(crate) fn default_curve(count: usize) -> &'static str {
    if count == 4 {
        "bezier"
    } else {
        "catmull_rom"
    }
}

fn side_of(rec: &LimbRec) -> Side {
    Side::parse(&rec.side)
}

pub(crate) fn spline_controls(rec: &LimbRec, taken: &mut HashSet<String>) -> Vec<Control> {
    let count = spline_count(rec.joints.len());
    (0..count)
        .map(|k| {
            let n = unique(taken, format!("{}_curve_{}", rec.id, k + 1));
            let mut c = control(Spec { name: &n, kind: "spline_ctl", shape: "sphere", layer: "body", limb: &rec.id, joint: &rec.joints[0], side: side_of(rec), size: 0.9, gizmo: "translate" });
            c.index = k as u32;
            c.of = count as u32;
            c
        })
        .collect()
}

pub(crate) fn chain_controls(rec: &LimbRec, taken: &mut HashSet<String>) -> Vec<Control> {
    let joints = &rec.joints;
    let count = joints.len().min(3);
    let labels: &[&str] = match count {
        1 => &["base"],
        2 => &["base", "tip"],
        _ => &["base", "mid", "tip"],
    };
    let mut out = Vec::new();
    for (k, lab) in labels.iter().enumerate() {
        let u = if count == 1 { 0.0 } else { k as f32 / (count - 1) as f32 };
        let at = ((u * (joints.len() - 1) as f32).round() as usize).min(joints.len() - 1);
        let n = unique(taken, format!("{}_{lab}", rec.id));
        let mut c = control(Spec { name: &n, kind: "chain", shape: "circle", layer: "body", limb: &rec.id, joint: &joints[at], side: side_of(rec), size: 1.0, gizmo: "rotate" });
        c.index = k as u32;
        c.of = count as u32;
        out.push(c);
    }
    out
}

pub(crate) fn eye_control(taken: &mut HashSet<String>) -> Control {
    let n = unique(taken, "eye_target".into());
    let mut c = control(Spec { name: &n, kind: "eye_target", shape: "target", layer: "face", limb: "", joint: "", side: Side::Center, size: 1.2, gizmo: "translate" });
    spaces(&mut c, &["master", "head", "chest", "world"], "master");
    c
}

pub(crate) fn piston_control(name: &str, body: &str) -> Control {
    control(Spec { name, kind: "piston", shape: "piston", layer: "body", limb: "", joint: body, side: Side::Center, size: 1.0, gizmo: "none" })
}

pub(crate) fn piston_rec(name: &str, body: &str, rod: &str, rest: f32) -> PistonRec {
    PistonRec { name: name.into(), body: body.into(), rod: rod.into(), mode: "fixed".into(), stroke_min: rest * 0.5, stroke_max: rest * 1.5, max_aim: 35.0 }
}

fn eye_record(doc: &Document, limbs: &[Limb], world: &[Mat4]) -> Option<EyeRec> {
    let sk = doc.skeleton.as_ref()?;
    let eye = |side: Side| limbs.iter().find(|l| l.kind == LimbKind::Eye && l.side == side).and_then(|l| l.joints.first().copied());
    let (left, right) = (eye(Side::Left), eye(Side::Right));
    let any = left.or(right)?;
    let pos = |j: usize| world.get(sk.joints[j].node).map_or(Vec3::ZERO, |m| m.w_axis.truncate());
    let head = limbs.iter().find(|l| l.kind == LimbKind::Head).and_then(|l| l.joints.first().copied()).or(sk.joints[any].parent);
    let distance = match (left, right) {
        (Some(a), Some(b)) => 16.0 * (pos(a) - pos(b)).length(),
        _ => doc.bounds().map_or(1.0, |b| 0.6 * (b.max[1] - b.min[1])),
    };
    let name = |j: Option<usize>| j.map(|j| sk.joints[j].name.clone()).unwrap_or_default();
    Some(EyeRec {
        enabled: true,
        convergence: 1.0,
        ranges: EyeRanges { inner: 20.0, outer: 30.0, up: 20.0, down: 25.0 },
        head_follow: 0.0,
        distance: distance.max(1e-3),
        left: name(left),
        right: name(right),
        head: name(head),
    })
}
