use frg_core::{Rig, Template, TemplateKind};
use glam::Vec3;

pub struct JointDef {
    pub name: String,
    pub parent: Option<usize>,
    pub pos: Vec3,
}

struct B {
    out: Vec<JointDef>,
}

impl B {
    fn add(&mut self, name: impl Into<String>, parent: Option<usize>, pos: Vec3) -> usize {
        self.out.push(JointDef { name: name.into(), parent, pos });
        self.out.len() - 1
    }
}

fn get(rig: &Rig, id: &str) -> Result<Vec3, String> {
    rig.position(id).map(Vec3::from).ok_or_else(|| format!("marker {id} has no position"))
}

fn chain(b: &mut B, prefix: &str, parent: usize, from: Vec3, to: Vec3, count: usize, first_at_from: bool) -> usize {
    let mut last = parent;
    for k in 0..count {
        let t = if first_at_from { k as f32 / count as f32 } else { (k + 1) as f32 / (count + 1) as f32 };
        last = b.add(format!("{prefix}_{:02}", k + 1), Some(last), from.lerp(to, t));
    }
    last
}

pub fn joints(rig: &Rig) -> Result<Vec<JointDef>, String> {
    let t = rig.template.ok_or("no template")?;
    let mut b = B { out: Vec::new() };
    match t.kind {
        TemplateKind::Humanoid => humanoid(rig, &t, &mut b)?,
        TemplateKind::Quadruped => quadruped(rig, &t, &mut b)?,
        TemplateKind::Bird => bird(rig, &t, &mut b)?,
        TemplateKind::Multileg => multileg(rig, &t, &mut b)?,
        TemplateKind::Tentacle => tentacle(rig, &t, &mut b)?,
        TemplateKind::Mechanical => mechanical(rig, &t, &mut b)?,
        TemplateKind::Prop => prop(rig, &t, &mut b)?,
    }
    Ok(b.out)
}

fn skipped(rig: &Rig, ids: &[String]) -> bool {
    ids.iter().any(|id| rig.marker(id).is_some_and(|m| m.skip))
}

fn pt(rig: &Rig, id: &str, fallback: Vec3) -> Vec3 {
    rig.position(id).map_or(fallback, Vec3::from)
}

fn spine_names(n: usize) -> Vec<String> {
    match n {
        1 => vec!["spine".into()],
        2 => vec!["spine".into(), "chest".into()],
        _ => {
            let mut v = vec!["spine".to_string(), "chest".to_string()];
            for k in 4..=n {
                v.push(format!("spine_{k:02}"));
            }
            v.push("upperChest".into());
            v
        }
    }
}

fn humanoid(rig: &Rig, t: &Template, b: &mut B) -> Result<(), String> {
    let p = get(rig, "pelvis")?;
    let neck = get(rig, "neck")?;
    let chest = get(rig, "chest")?;
    let top = get(rig, "head_top")?;
    let both = |id: &str| -> Result<[Vec3; 2], String> {
        let one = |sfx: &str| {
            let key = format!("{id}_{sfx}");
            if skipped(rig, std::slice::from_ref(&key)) {
                Ok(rig.position(&key).map_or(Vec3::ZERO, Vec3::from))
            } else {
                get(rig, &key)
            }
        };
        Ok([one("l")?, one("r")?])
    };
    let sh = both("shoulder")?;
    let el = both("elbow")?;
    let wr = both("wrist")?;
    let hip = both("hip")?;
    let knee = both("knee")?;
    let ank = both("ankle")?;
    let toe = both("toe")?;
    let off = |ids: &[&str], i: usize| skipped(rig, &ids.iter().map(|id| format!("{id}_{}", ["l", "r"][i])).collect::<Vec<_>>());
    let floor_pts: Vec<f32> = (0..2).filter(|i| !off(&["toe"], *i) && !off(&["hip", "knee", "ankle"], *i)).map(|i| toe[i].y).collect();
    let floor = floor_pts.iter().copied().fold(f32::INFINITY, f32::min);
    let floor = if floor.is_finite() { floor } else { p.y - 0.5 };
    let height = (top.y - floor).max(0.1);
    let left = Vec3::new(hip[0].x - hip[1].x, 0.0, hip[0].z - hip[1].z).try_normalize().unwrap_or(Vec3::X);
    let left = if off(&["shoulder"], 0) || off(&["shoulder"], 1) { left } else { Vec3::new(sh[0].x - sh[1].x, 0.0, sh[0].z - sh[1].z).try_normalize().unwrap_or(left) };
    let fwd = {
        let f = (0..2).filter(|i| !off(&["ankle", "toe"], *i)).fold(Vec3::ZERO, |a, i| a + toe[i] - ank[i]);
        let f = Vec3::new(f.x, 0.0, f.z);
        f.try_normalize().unwrap_or_else(|| left.cross(Vec3::Y))
    };

    let root = b.add("root", None, Vec3::new(p.x, floor, p.z));
    let hips = b.add("hips", Some(root), p);
    let n = t.spine as usize;
    let names = spine_names(n);
    let tc = ((chest.y - p.y) / (neck.y - p.y).abs().max(1e-6)).clamp(0.3, 0.9);
    let mut top_spine = hips;
    let p1 = neck;
    for (k, name) in names.iter().enumerate() {
        let s = if n == 1 { 0.5 * tc } else { tc * (k + 1) as f32 / n as f32 };
        let pos = quad3(p, chest, p1, tc, s);
        top_spine = b.add(name.clone(), Some(top_spine), pos);
    }
    let head_pos = neck.lerp(top, 0.32);
    let m = t.neck as usize;
    let mut nk = top_spine;
    for k in 0..m {
        let name = if k == 0 { "neck".to_string() } else { format!("neck_{:02}", k + 1) };
        nk = b.add(name, Some(nk), neck.lerp(head_pos, k as f32 / m as f32));
    }
    let head = b.add("head", Some(nk), head_pos);
    let span = (top.y - head_pos.y).max(1e-3);
    if t.face {
        for (side, sx, sfx) in [("left", 1.0f32, "l"), ("right", -1.0, "r")] {
            let pos = rig.position(&format!("eye_{sfx}")).map(Vec3::from).unwrap_or(head_pos + left * (0.1 * span * sx) + Vec3::Y * (0.45 * span) + fwd * (0.45 * span));
            b.add(format!("{side}Eye"), Some(head), pos);
        }
        let jaw = rig.position("jaw").map(Vec3::from).unwrap_or(head_pos + Vec3::Y * (0.2 * span) - fwd * (0.05 * span));
        b.add("jaw", Some(head), jaw);
    }
    if t.tail > 0 {
        for k in 0..t.tail as usize {
            b.add(format!("tail_{:02}", k + 1), Some(hips), p - fwd * (0.03 * height * (k + 1) as f32) - Vec3::Y * (0.02 * height * (k + 1) as f32));
        }
    }
    for (i, (side, sfx)) in [("left", "l"), ("right", "r")].into_iter().enumerate() {
        if off(&["shoulder", "elbow"], i) {
            continue;
        }
        let cl = Vec3::new(neck.x, sh[i].y, neck.z).lerp(sh[i], 0.3);
        let c = b.add(format!("{side}Shoulder"), Some(top_spine), cl);
        let ua = b.add(format!("{side}UpperArm"), Some(c), sh[i]);
        let la = b.add(format!("{side}LowerArm"), Some(ua), el[i]);
        if off(&["wrist"], i) {
            continue;
        }
        let hand = b.add(format!("{side}Hand"), Some(la), wr[i]);
        if t.fingers > 0 && !off(&["thumb", "fingers"], i) {
            let dir = wr[i] - sh[i];
            let tip = rig.position(&format!("fingers_{sfx}")).map(Vec3::from).unwrap_or(wr[i] + dir.normalize_or_zero() * (0.106 * height));
            let thumb = rig.position(&format!("thumb_{sfx}")).map(Vec3::from).unwrap_or(wr[i] + (tip - wr[i]) * 0.7 + fwd * (0.04 * height));
            fingers(b, hand, side, t.fingers, wr[i], tip, thumb, fwd);
        }
    }
    for (i, side) in ["left", "right"].into_iter().enumerate() {
        if off(&["hip", "knee"], i) {
            continue;
        }
        let ul = b.add(format!("{side}UpperLeg"), Some(hips), hip[i]);
        let ll = b.add(format!("{side}LowerLeg"), Some(ul), knee[i]);
        if off(&["ankle"], i) {
            continue;
        }
        let ft = b.add(format!("{side}Foot"), Some(ll), ank[i]);
        if !off(&["toe"], i) {
            b.add(format!("{side}Toes"), Some(ft), toe[i]);
        }
    }
    Ok(())
}

fn quad3(a: Vec3, c: Vec3, e: Vec3, tc: f32, t: f32) -> Vec3 {
    let l0 = (t - tc) * (t - 1.0) / ((0.0 - tc) * (0.0 - 1.0));
    let l1 = (t - 0.0) * (t - 1.0) / ((tc - 0.0) * (tc - 1.0));
    let l2 = (t - 0.0) * (t - tc) / ((1.0 - 0.0) * (1.0 - tc));
    a * l0 + c * l1 + e * l2
}

#[allow(clippy::too_many_arguments)]
fn fingers(b: &mut B, hand: usize, side: &str, lod: u8, w: Vec3, tip: Vec3, thumb: Vec3, fwd: Vec3) {
    let dm = tip - w;
    let hl = dm.length().max(1e-4);
    let d = dm / hl;
    let s = (thumb - tip - d * (thumb - tip).dot(d)).try_normalize().unwrap_or(fwd);
    let finger = |b: &mut B, name: &str, offset: f32, k: f32| {
        let base = w + s * (offset * hl);
        let fr = [0.43f32, 0.68, 0.85];
        let p = b.add(format!("{side}{name}Proximal"), Some(hand), base + d * (hl * fr[0] * k));
        let i = b.add(format!("{side}{name}Intermediate"), Some(p), base + d * (hl * fr[1] * k));
        b.add(format!("{side}{name}Distal"), Some(i), base + d * (hl * fr[2] * k));
    };
    if lod == 1 {
        b.add(format!("{side}MiddleProximal"), Some(hand), w + d * (hl * 0.43));
        return;
    }
    let b0 = w + d * (0.1 * hl) + s * (0.12 * hl);
    let m = b.add(format!("{side}ThumbMetacarpal"), Some(hand), b0);
    let pr = b.add(format!("{side}ThumbProximal"), Some(m), b0.lerp(thumb, 0.4));
    b.add(format!("{side}ThumbDistal"), Some(pr), b0.lerp(thumb, 0.72));
    finger(b, "Index", 0.14, 0.95);
    finger(b, "Middle", 0.0, 1.0);
    if lod >= 5 {
        finger(b, "Ring", -0.12, 0.93);
        finger(b, "Little", -0.24, 0.78);
    }
}

fn spine_chain(b: &mut B, pelvis_j: usize, p: Vec3, c: Vec3, n: usize) -> usize {
    let mut last = pelvis_j;
    for k in 0..n {
        last = b.add(format!("spine_{:02}", k + 1), Some(last), p.lerp(c, (k + 1) as f32 / n as f32));
    }
    last
}

fn neck_head(rig: &Rig, t: &Template, b: &mut B, last_spine: usize) -> Result<usize, String> {
    let neck = get(rig, "neck")?;
    let head = get(rig, "head")?;
    let m = t.neck as usize;
    let mut nk = last_spine;
    for k in 0..m {
        let at = if k == 0 { neck } else { pt(rig, &format!("neck_mid_{k:02}"), neck.lerp(head, k as f32 / m as f32)) };
        nk = b.add(format!("neck_{:02}", k + 1), Some(nk), at);
    }
    Ok(b.add("head", Some(nk), head))
}

fn face_parts(rig: &Rig, t: &Template, b: &mut B, head: usize, snout: Vec3) {
    let hp = b.out[head].pos;
    if t.jaw && !skipped(rig, &["jaw".to_string()]) {
        b.add("jaw", Some(head), pt(rig, "jaw", hp.lerp(snout, 0.25)));
    }
    if t.ears {
        for sfx in ["l", "r"] {
            if skipped(rig, &[format!("ear_base_{sfx}"), format!("ear_tip_{sfx}")]) {
                continue;
            }
            let sx = if sfx == "l" { 1.0 } else { -1.0 };
            let base = pt(rig, &format!("ear_base_{sfx}"), hp + Vec3::new(0.0, 0.0, 0.0));
            let tip = pt(rig, &format!("ear_tip_{sfx}"), base + Vec3::new(0.02 * sx, 0.06, 0.0));
            let e = b.add(format!("ear_01_{sfx}"), Some(head), base);
            b.add(format!("ear_02_{sfx}"), Some(e), tip);
        }
    }
}

fn quadruped(rig: &Rig, t: &Template, b: &mut B) -> Result<(), String> {
    let p = get(rig, "pelvis")?;
    let c = get(rig, "chest")?;
    let floor = ["front_toe_l", "front_toe_r", "hind_toe_l", "hind_toe_r"].iter().filter_map(|id| rig.position(id)).map(|v| v[1]).fold(p.y, f32::min);
    let root = b.add("root", None, Vec3::new(p.x, floor, p.z));
    let pelvis = b.add("pelvis", Some(root), p);
    let last = spine_chain(b, pelvis, p, c, t.spine as usize);
    let head = neck_head(rig, t, b, last)?;
    let snout = get(rig, "snout")?;
    if !skipped(rig, &["snout".to_string()]) {
        b.add("snout", Some(head), snout);
    }
    face_parts(rig, t, b, head, snout);
    if t.tail > 0 && !skipped(rig, &["tail_tip".to_string()]) {
        chain(b, "tail", pelvis, p, get(rig, "tail_tip")?, t.tail as usize, false);
    }
    for sfx in ["l", "r"] {
        let g = |id: &str| get(rig, &format!("{id}_{sfx}"));
        let off = |ids: &[&str]| skipped(rig, &ids.iter().map(|id| format!("{id}_{sfx}")).collect::<Vec<_>>());
        if !off(&["shoulder", "elbow"]) {
            let a = b.add(format!("front_upperleg_{sfx}"), Some(last), g("shoulder")?);
            let a = b.add(format!("front_lowerleg_{sfx}"), Some(a), g("elbow")?);
            if !off(&["front_ankle"]) {
                let a = b.add(format!("front_foot_{sfx}"), Some(a), g("front_ankle")?);
                if !off(&["front_toe"]) {
                    b.add(format!("front_toes_{sfx}"), Some(a), g("front_toe")?);
                }
            }
        }
        if !off(&["hip", "stifle"]) {
            let h = b.add(format!("hind_upperleg_{sfx}"), Some(pelvis), g("hip")?);
            let h = b.add(format!("hind_lowerleg_{sfx}"), Some(h), g("stifle")?);
            if !off(&["hock"]) {
                let h = b.add(format!("hind_foot_{sfx}"), Some(h), g("hock")?);
                if !off(&["hind_toe"]) {
                    b.add(format!("hind_toes_{sfx}"), Some(h), g("hind_toe")?);
                }
            }
        }
    }
    Ok(())
}

fn bird(rig: &Rig, t: &Template, b: &mut B) -> Result<(), String> {
    let p = get(rig, "pelvis")?;
    let c = get(rig, "chest")?;
    let floor = ["toe_l", "toe_r"].iter().filter_map(|id| rig.position(id)).map(|v| v[1]).fold(p.y, f32::min);
    let root = b.add("root", None, Vec3::new(p.x, floor, p.z));
    let pelvis = b.add("pelvis", Some(root), p);
    let last = spine_chain(b, pelvis, p, c, t.spine as usize);
    let head = neck_head(rig, t, b, last)?;
    let beak = get(rig, "beak")?;
    if !skipped(rig, &["beak".to_string()]) {
        b.add("beak", Some(head), beak);
    }
    face_parts(rig, t, b, head, beak);
    if !skipped(rig, &["tail_tip".to_string()]) {
        let tail_n = if t.tail > 0 { t.tail as usize } else { 1 };
        chain(b, "tail", pelvis, p, get(rig, "tail_tip")?, tail_n, false);
    }
    for sfx in ["l", "r"] {
        let g = |id: &str| get(rig, &format!("{id}_{sfx}"));
        let off = |ids: &[&str]| skipped(rig, &ids.iter().map(|id| format!("{id}_{sfx}")).collect::<Vec<_>>());
        if !off(&["wing_root", "wing_elbow"]) {
            let w = b.add(format!("wing_01_{sfx}"), Some(last), g("wing_root")?);
            let w = b.add(format!("wing_02_{sfx}"), Some(w), g("wing_elbow")?);
            if !off(&["wing_wrist"]) {
                let w = b.add(format!("wing_03_{sfx}"), Some(w), g("wing_wrist")?);
                if !off(&["wing_tip"]) {
                    b.add(format!("wing_04_{sfx}"), Some(w), g("wing_tip")?);
                }
            }
        }
        if !off(&["hip", "knee"]) {
            let l = b.add(format!("upperleg_{sfx}"), Some(pelvis), g("hip")?);
            let l = b.add(format!("lowerleg_{sfx}"), Some(l), g("knee")?);
            if !off(&["ankle"]) {
                let l = b.add(format!("foot_{sfx}"), Some(l), g("ankle")?);
                if !off(&["toe"]) {
                    b.add(format!("toes_{sfx}"), Some(l), g("toe")?);
                }
            }
        }
    }
    Ok(())
}

fn multileg(rig: &Rig, t: &Template, b: &mut B) -> Result<(), String> {
    let (r, tip) = (get(rig, "root")?, get(rig, "tip")?);
    let pairs = (t.legs as usize).clamp(2, 8);
    let segs = (t.segments as usize).clamp(3, 4);
    let root = b.add("root", None, r);
    let mut spine = Vec::new();
    let mut prev = root;
    for p in 1..=pairs {
        let fallback = r.lerp(tip, p as f32 / (pairs + 1) as f32);
        let side = |sfx: &str| rig.position(&format!("leg_{p:02}_1_{sfx}")).map(Vec3::from);
        let at = match (side("l"), side("r")) {
            (Some(a), Some(c)) => (a + c) * 0.5,
            _ => fallback,
        };
        prev = b.add(format!("spine_{p:02}"), Some(prev), at);
        spine.push(prev);
    }
    b.add("head", Some(prev), tip);
    for p in 1..=pairs {
        for sfx in ["l", "r"] {
            let ids: Vec<String> = (1..=segs + 1).map(|j| format!("leg_{p:02}_{j}_{sfx}")).collect();
            if skipped(rig, &ids) {
                continue;
            }
            let mut parent = spine[p - 1];
            for (j, id) in ids.iter().enumerate() {
                parent = b.add(format!("leg_{p:02}_seg_{:02}_{sfx}", j + 1), Some(parent), get(rig, id)?);
            }
        }
    }
    Ok(())
}

fn tentacle(rig: &Rig, t: &Template, b: &mut B) -> Result<(), String> {
    let (r, tip) = (get(rig, "root")?, get(rig, "tip")?);
    let n = if t.segments > 0 { t.segments as usize } else { t.spine as usize }.clamp(2, 64);
    let mut parent = b.add("root", None, r);
    for k in 1..=n {
        let at = if k == n { tip } else { pt(rig, &format!("mid_{k:02}"), r.lerp(tip, k as f32 / n as f32)) };
        parent = b.add(format!("tentacle_{k:02}"), Some(parent), at);
    }
    Ok(())
}

fn nearest(b: &B, from: usize, p: Vec3, skip: Option<usize>) -> usize {
    let mut best = (f32::INFINITY, from);
    for (i, d) in b.out.iter().enumerate().skip(from) {
        if Some(i) == skip || !d.name.starts_with("part_") && i != from {
            continue;
        }
        let dist = d.pos.distance_squared(p);
        if dist < best.0 {
            best = (dist, i);
        }
    }
    best.1
}

fn mechanical(rig: &Rig, t: &Template, b: &mut B) -> Result<(), String> {
    let (r, body) = (get(rig, "root")?, get(rig, "body")?);
    let root = b.add("root", None, r);
    let main = b.add("body", Some(root), body);
    for k in 1..=(t.segments as usize).min(32) {
        let id = format!("part_{k:02}");
        if skipped(rig, std::slice::from_ref(&id)) {
            continue;
        }
        if let Some(p) = rig.position(&id) {
            b.add(id, Some(main), Vec3::from(p));
        }
    }
    for k in 1..=(t.legs as usize).min(16) {
        let (bi, ri) = (format!("piston_{k:02}_base"), format!("piston_{k:02}_rod"));
        if skipped(rig, &[bi.clone(), ri.clone()]) {
            continue;
        }
        let (Some(a), Some(c)) = (rig.position(&bi), rig.position(&ri)) else { continue };
        let (a, c) = (Vec3::from(a), Vec3::from(c));
        let pa = nearest(b, main, a, None);
        let pc = nearest(b, main, c, Some(pa).filter(|p| *p != main));
        b.add(bi, Some(pa), a);
        b.add(ri, Some(pc), c);
    }
    for k in 1..=(t.tail as usize).min(16) {
        let (wi, ai) = (format!("wheel_{k:02}"), format!("wheel_{k:02}_axis"));
        if skipped(rig, &[wi.clone(), ai.clone()]) {
            continue;
        }
        let (Some(c), Some(a)) = (rig.position(&wi), rig.position(&ai)) else { continue };
        let c = Vec3::from(c);
        let parent = nearest(b, main, c, None);
        let w = b.add(wi, Some(parent), c);
        b.add(ai, Some(w), Vec3::from(a));
    }
    Ok(())
}

fn prop(rig: &Rig, t: &Template, b: &mut B) -> Result<(), String> {
    let (r, body) = (get(rig, "root")?, get(rig, "body")?);
    let root = b.add("root", None, r);
    let main = b.add("body", Some(root), body);
    for k in 1..=(t.segments as usize).min(32) {
        let id = format!("socket_{k:02}");
        if skipped(rig, std::slice::from_ref(&id)) {
            continue;
        }
        if let Some(p) = rig.position(&id) {
            b.add(id, Some(main), Vec3::from(p));
        }
    }
    Ok(())
}
