use frg_core::{Document, Side};
use glam::Vec3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimbKind {
    Spine,
    Neck,
    Head,
    Arm,
    Leg,
    FrontLeg,
    HindLeg,
    Wing,
    Tail,
    Finger,
    Thumb,
    Toe,
    Tentacle,
    Jaw,
    Eye,
    Ear,
    Mechanical,
    Prop,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Limb {
    pub kind: LimbKind,
    pub side: Side,
    pub name: String,
    pub joints: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Root,
    Hips,
    Spine,
    Neck,
    Head,
    Shoulder,
    UpperArm,
    LowerArm,
    Hand,
    UpperLeg,
    LowerLeg,
    Foot,
    Toes,
    Finger(u8),
    Wing,
    Tail,
    Tentacle,
    Jaw,
    Eye,
    Ear,
    MultiLeg,
    Piston,
    Wheel,
    Part,
    Socket,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Region {
    None,
    Front,
    Hind,
}

struct Info {
    role: Role,
    side: Side,
    region: Region,
    nums: Vec<u32>,
}

const PREFIXES: [&str; 9] = ["b", "bip", "mixamorig", "def", "jnt", "bn", "bone", "mch", "org"];
const FINGERS: [&str; 6] = ["thumb", "index", "middle", "ring", "pinky", "little"];

fn tokens(name: &str) -> Vec<String> {
    let base = name.rsplit(':').next().unwrap_or(name);
    let chars: Vec<char> = base.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for (k, c) in chars.iter().copied().enumerate() {
        if !c.is_alphanumeric() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            continue;
        }
        if k > 0 && chars[k - 1].is_alphanumeric() && !cur.is_empty() {
            let p = chars[k - 1];
            let next_lower = chars.get(k + 1).is_some_and(|x| x.is_lowercase());
            let boundary = (p.is_lowercase() && c.is_uppercase()) || (p.is_alphabetic() != c.is_alphabetic()) || (p.is_uppercase() && c.is_uppercase() && next_lower);
            if boundary {
                out.push(std::mem::take(&mut cur));
            }
        }
        cur.push(c.to_ascii_lowercase());
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    while out.len() > 1 && PREFIXES.contains(&out[0].as_str()) {
        out.remove(0);
        if out.len() > 1 && out[0].chars().all(|c| c.is_ascii_digit()) {
            out.remove(0);
        }
    }
    out
}

fn parse(name: &str) -> Info {
    let toks = tokens(name);
    let multi = toks.len() > 1;
    let mut side = Side::Center;
    let mut region = Region::None;
    let mut nums = Vec::new();
    let mut words: Vec<String> = Vec::new();
    for t in toks {
        match t.as_str() {
            "left" => side = Side::Left,
            "right" => side = Side::Right,
            "l" if multi => side = Side::Left,
            "r" if multi => side = Side::Right,
            "front" => region = Region::Front,
            "hind" | "rear" => region = Region::Hind,
            _ if t.chars().all(|c| c.is_ascii_digit()) => nums.push(t.parse().unwrap_or(0)),
            _ => words.push(t),
        }
    }
    let joined: String = words.concat();
    let has = |w: &str| words.iter().any(|x| x == w);
    let role = if has("tail") {
        Role::Tail
    } else if has("tentacle") {
        Role::Tentacle
    } else if has("wing") {
        Role::Wing
    } else if has("jaw") {
        Role::Jaw
    } else if has("eye") && !has("brow") && !has("lid") {
        Role::Eye
    } else if joined == "ear" {
        Role::Ear
    } else if let Some(f) = FINGERS.iter().position(|f| has(f)) {
        Role::Finger(f.min(4) as u8)
    } else if has("piston") {
        Role::Piston
    } else if has("wheel") {
        Role::Wheel
    } else if has("part") {
        Role::Part
    } else if has("socket") {
        Role::Socket
    } else if has("end") || (has("head") && has("top")) {
        Role::Other
    } else {
        match joined.as_str() {
            "hips" | "hip" | "pelvis" => Role::Hips,
            "chest" | "upperchest" | "upchest" => Role::Spine,
            j if j.starts_with("spine") => Role::Spine,
            "neck" => Role::Neck,
            "head" => Role::Head,
            "shoulder" | "clavicle" | "collar" | "scapula" => Role::Shoulder,
            "upperarm" | "uparm" | "arm" | "humerus" => Role::UpperArm,
            "forearm" | "lowerarm" | "radius" => Role::LowerArm,
            "hand" | "wrist" => Role::Hand,
            "thigh" | "upleg" | "upperleg" | "femur" => Role::UpperLeg,
            "calf" | "shin" | "lowerleg" | "tibia" => Role::LowerLeg,
            "legseg" => Role::MultiLeg,
            "leg" => {
                if nums.first() == Some(&1) {
                    Role::UpperLeg
                } else {
                    Role::LowerLeg
                }
            }
            "foot" | "ankle" | "metatarsus" | "tarsus" | "hock" => {
                if nums.first() == Some(&2) {
                    Role::Toes
                } else {
                    Role::Foot
                }
            }
            "toe" | "toes" | "toebase" | "ball" | "paw" => Role::Toes,
            "root" | "rootjoint" | "master" | "armature" => Role::Root,
            _ => Role::Other,
        }
    };
    Info { role, side, region, nums }
}

fn label(side: Side, base: &str) -> String {
    match side {
        Side::Left => format!("left{base}"),
        Side::Right => format!("right{base}"),
        Side::Center => {
            let mut c = base.chars();
            c.next().map_or(String::new(), |f| f.to_lowercase().collect::<String>() + c.as_str())
        }
    }
}

pub fn uses_leg3(limb: &Limb, template: Option<frg_core::TemplateKind>, mode: &str) -> bool {
    use frg_core::TemplateKind::{Bird, Quadruped};
    if !matches!(limb.kind, LimbKind::Leg | LimbKind::HindLeg) || limb.joints.len() < 4 {
        return false;
    }
    match mode {
        "off" => false,
        "on" => true,
        _ => digitigrade(limb) || (matches!(template, Some(Quadruped | Bird)) && !limb.name.chars().any(|c| c.is_ascii_digit())),
    }
}

pub fn uses_spline(limb: &Limb, template: Option<frg_core::TemplateKind>) -> bool {
    use frg_core::TemplateKind::{Bird, Multileg, Quadruped, Tentacle};
    matches!(limb.kind, LimbKind::Tail | LimbKind::Tentacle | LimbKind::Neck) && limb.joints.len() >= 4 && matches!(template, Some(Quadruped | Bird | Multileg | Tentacle))
}

pub fn coupling_preset(template: Option<frg_core::TemplateKind>, lengths: [f32; 3]) -> f32 {
    match template {
        Some(frg_core::TemplateKind::Bird) => 1.0,
        _ if lengths[0] > 1e-9 && lengths[2] / lengths[0] >= 0.7 => 1.0,
        _ => 0.75,
    }
}

pub fn digitigrade(limb: &Limb) -> bool {
    matches!(limb.kind, LimbKind::Leg | LimbKind::HindLeg) && limb.joints.len() == 4 && !limb.name.chars().any(|c| c.is_ascii_digit())
}

pub fn limbs(doc: &Document) -> Vec<Limb> {
    let Some(sk) = doc.skeleton.as_ref() else { return Vec::new() };
    let n = sk.joints.len();
    let info: Vec<Info> = sk.joints.iter().map(|j| parse(&j.name)).collect();
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, j) in sk.joints.iter().enumerate() {
        if let Some(p) = j.parent {
            if p < n && p != i {
                kids[p].push(i);
            }
        }
    }
    let world = doc.world_matrices();
    let pos: Vec<Vec3> = sk.joints.iter().map(|j| world.get(j.node).map_or(Vec3::ZERO, |m| m.w_axis.truncate())).collect();
    let role = |i: usize| info[i].role;
    let next = |i: usize, r: Role| kids[i].iter().copied().find(|k| info[*k].role == r);
    let parent_role = |i: usize| sk.joints[i].parent.filter(|p| *p < n).map(|p| info[p].role);
    let follow = |start: usize, r: Role| {
        let mut v = vec![start];
        let mut cur = start;
        while let Some(k) = next(cur, r) {
            if v.contains(&k) {
                break;
            }
            v.push(k);
            cur = k;
        }
        v
    };
    let starts = |r: Role| -> Vec<usize> { (0..n).filter(|i| role(*i) == r && parent_role(*i) != Some(r)).collect() };
    let mut out: Vec<Limb> = Vec::new();

    let first = (0..n).find(|i| role(*i) == Role::Hips).or_else(|| starts(Role::Spine).first().copied());
    let mut horizontal = false;
    let winged = (0..n).any(|i| role(i) == Role::Wing);
    if let Some(start) = first {
        let mut v = vec![start];
        let mut cur = start;
        while let Some(k) = next(cur, Role::Spine) {
            if v.contains(&k) {
                break;
            }
            v.push(k);
            cur = k;
        }
        if v.len() >= 2 {
            let d = pos[v[v.len() - 1]] - pos[v[0]];
            horizontal = !winged && d.y.abs() < 0.8 * (d.x * d.x + d.z * d.z).sqrt();
        }
        out.push(Limb { kind: LimbKind::Spine, side: Side::Center, name: "spine".into(), joints: v });
    }
    for s in starts(Role::Neck) {
        out.push(Limb { kind: LimbKind::Neck, side: Side::Center, name: "neck".into(), joints: follow(s, Role::Neck) });
    }
    if let Some(h) = (0..n).find(|i| role(*i) == Role::Head) {
        out.push(Limb { kind: LimbKind::Head, side: Side::Center, name: "head".into(), joints: vec![h] });
    }
    for (r, kind, base) in [(Role::Jaw, LimbKind::Jaw, "Jaw"), (Role::Eye, LimbKind::Eye, "Eye")] {
        for i in (0..n).filter(|i| role(*i) == r) {
            out.push(Limb { kind, side: info[i].side, name: label(info[i].side, base), joints: vec![i] });
        }
    }
    for s in starts(Role::Ear) {
        out.push(Limb { kind: LimbKind::Ear, side: info[s].side, name: label(info[s].side, "Ear"), joints: follow(s, Role::Ear) });
    }
    for s in starts(Role::Tail) {
        out.push(Limb { kind: LimbKind::Tail, side: Side::Center, name: "tail".into(), joints: follow(s, Role::Tail) });
    }
    for i in (0..n).filter(|i| role(*i) == Role::Shoulder) {
        out.push(Limb { kind: LimbKind::Other, side: info[i].side, name: label(info[i].side, "Shoulder"), joints: vec![i] });
    }
    for i in (0..n).filter(|i| role(*i) == Role::UpperArm && parent_role(*i) != Some(Role::UpperArm)) {
        let mut v = vec![i];
        let upper_end = follow(i, Role::UpperArm).last().copied().unwrap_or(i);
        if let Some(l) = next(upper_end, Role::LowerArm) {
            v.push(l);
            let lower_end = follow(l, Role::LowerArm).last().copied().unwrap_or(l);
            if let Some(h) = next(lower_end, Role::Hand) {
                v.push(h);
            }
        }
        if v.len() < 2 {
            continue;
        }
        let front = info[i].region == Region::Front || horizontal;
        let (kind, base) = if front { (LimbKind::FrontLeg, "FrontLeg") } else { (LimbKind::Arm, "Arm") };
        out.push(Limb { kind, side: info[i].side, name: label(info[i].side, base), joints: v });
    }
    for s in starts(Role::Wing) {
        out.push(Limb { kind: LimbKind::Wing, side: info[s].side, name: label(info[s].side, "Wing"), joints: follow(s, Role::Wing) });
    }
    let mut toe_limbs: Vec<Limb> = Vec::new();
    for i in (0..n).filter(|i| role(*i) == Role::UpperLeg && parent_role(*i) != Some(Role::UpperLeg)) {
        let mut v = vec![i];
        let mut toes = None;
        let upper_end = follow(i, Role::UpperLeg).last().copied().unwrap_or(i);
        if let Some(l) = next(upper_end, Role::LowerLeg) {
            v.push(l);
            let lower_end = follow(l, Role::LowerLeg).last().copied().unwrap_or(l);
            if let Some(f) = next(lower_end, Role::Foot) {
                v.push(f);
                toes = next(f, Role::Toes);
            }
        }
        if v.len() < 2 {
            continue;
        }
        let side = info[i].side;
        let (kind, base) = match info[i].region {
            Region::Front => (LimbKind::FrontLeg, "FrontLeg"),
            Region::Hind => (LimbKind::HindLeg, "HindLeg"),
            Region::None if horizontal => (LimbKind::HindLeg, "HindLeg"),
            Region::None => (LimbKind::Leg, "Leg"),
        };
        if let (Some(t), Some(f)) = (toes, v.get(2).copied()) {
            let d = pos[t] - pos[f];
            let len = d.length();
            if len > 1e-6 && (winged || (kind == LimbKind::HindLeg && d.y.abs() >= 0.64 * len)) {
                v.push(t);
            } else {
                toe_limbs.push(Limb { kind: LimbKind::Toe, side, name: label(side, &base.replace("Leg", "Toes")), joints: vec![t] });
            }
        }
        out.push(Limb { kind, side, name: label(side, base), joints: v });
    }
    out.extend(toe_limbs);
    for i in (0..n).filter(|i| matches!(role(*i), Role::Finger(_)) && parent_role(*i) != Some(role(*i))) {
        let r = role(i);
        let Role::Finger(f) = r else { continue };
        let names = ["Thumb", "Index", "Middle", "Ring", "Little"];
        let kind = if f == 0 { LimbKind::Thumb } else { LimbKind::Finger };
        let side = info[i].side;
        out.push(Limb { kind, side, name: label(side, names[f as usize]), joints: follow(i, r) });
    }
    let tentacles = starts(Role::Tentacle);
    for (k, s) in tentacles.iter().enumerate() {
        let name = if tentacles.len() == 1 { "tentacle".to_string() } else { format!("tentacle{:02}", k + 1) };
        out.push(Limb { kind: LimbKind::Tentacle, side: Side::Center, name, joints: follow(*s, Role::Tentacle) });
    }
    let mut legs: Vec<(u32, u8, u32, usize)> = Vec::new();
    for i in (0..n).filter(|i| role(*i) == Role::MultiLeg) {
        let side = match info[i].side {
            Side::Left => 0,
            Side::Right => 1,
            Side::Center => 2,
        };
        legs.push((info[i].nums[0], side, info[i].nums[1], i));
    }
    legs.sort();
    let mut at = 0;
    while at < legs.len() {
        let (pair, side, _, _) = legs[at];
        let mut v = Vec::new();
        while at < legs.len() && legs[at].0 == pair && legs[at].1 == side {
            v.push(legs[at].3);
            at += 1;
        }
        let side = [Side::Left, Side::Right, Side::Center][side as usize];
        out.push(Limb { kind: LimbKind::Leg, side, name: label(side, &format!("Leg{pair:02}")), joints: v });
    }
    for i in (0..n).filter(|i| role(*i) == Role::Part) {
        out.push(Limb { kind: LimbKind::Mechanical, side: Side::Center, name: sk.joints[i].name.clone(), joints: vec![i] });
    }
    for (r, base) in [(Role::Piston, "piston"), (Role::Wheel, "wheel")] {
        let mut groups: Vec<(u32, Vec<usize>)> = Vec::new();
        for i in (0..n).filter(|i| role(*i) == r) {
            let key = info[i].nums.first().copied().unwrap_or(0);
            match groups.iter_mut().find(|g| g.0 == key) {
                Some(g) => g.1.push(i),
                None => groups.push((key, vec![i])),
            }
        }
        for (key, joints) in groups {
            out.push(Limb { kind: LimbKind::Mechanical, side: Side::Center, name: format!("{base}{key:02}"), joints });
        }
    }
    for i in (0..n).filter(|i| role(*i) == Role::Socket) {
        out.push(Limb { kind: LimbKind::Prop, side: Side::Center, name: sk.joints[i].name.clone(), joints: vec![i] });
    }
    out
}
