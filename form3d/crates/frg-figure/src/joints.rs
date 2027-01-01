use std::collections::BTreeMap;

use glam::Vec3;
use serde::Serialize;
use serde_json::Value;

use crate::words::{norm, tokens};
use crate::Figure;

pub const HUMAN: [&str; 55] = [
    "hips", "spine", "chest", "upperChest", "neck", "head", "leftEye", "rightEye", "jaw", "leftUpperLeg", "leftLowerLeg", "leftFoot", "leftToes", "rightUpperLeg", "rightLowerLeg", "rightFoot",
    "rightToes", "leftShoulder", "leftUpperArm", "leftLowerArm", "leftHand", "rightShoulder", "rightUpperArm", "rightLowerArm", "rightHand", "leftThumbMetacarpal", "leftThumbProximal",
    "leftThumbDistal", "leftIndexProximal", "leftIndexIntermediate", "leftIndexDistal", "leftMiddleProximal", "leftMiddleIntermediate", "leftMiddleDistal", "leftRingProximal",
    "leftRingIntermediate", "leftRingDistal", "leftLittleProximal", "leftLittleIntermediate", "leftLittleDistal", "rightThumbMetacarpal", "rightThumbProximal", "rightThumbDistal",
    "rightIndexProximal", "rightIndexIntermediate", "rightIndexDistal", "rightMiddleProximal", "rightMiddleIntermediate", "rightMiddleDistal", "rightRingProximal", "rightRingIntermediate",
    "rightRingDistal", "rightLittleProximal", "rightLittleIntermediate", "rightLittleDistal",
];

const NEEDED: [&str; 15] = [
    "hips", "spine", "head", "leftUpperLeg", "leftLowerLeg", "leftFoot", "rightUpperLeg", "rightLowerLeg", "rightFoot", "leftUpperArm", "leftLowerArm", "leftHand", "rightUpperArm", "rightLowerArm",
    "rightHand",
];

const HELPERS: [&str; 46] = [
    "twist", "roll", "ik", "fk", "ctrl", "control", "pole", "target", "end", "nub", "helper", "corrective", "soft", "hair", "jiggle", "null", "socket", "attach", "weapon", "skirt", "sleeve", "cloth",
    "shadow", "dummy", "tip", "breast", "glute", "scarf", "cape", "tail", "ear", "bag", "shorts", "ribbon", "secondary", "adj", "share", "proc", "bend", "stretch", "prop", "mch", "org", "volume",
    "muscle", "leaf",
];

const FINGERS: [&str; 5] = ["Thumb", "Index", "Middle", "Ring", "Little"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JointMatch {
    pub name: String,
    pub joint: usize,
    pub sure: f32,
    pub why: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct JointMap {
    pub style: String,
    pub found: Vec<JointMatch>,
    pub missing: Vec<String>,
}

impl JointMap {
    pub fn get(&self, name: &str) -> Option<usize> {
        self.found.iter().find(|m| m.name == name).map(|m| m.joint)
    }

    pub fn name_of(&self, joint: usize) -> Option<&str> {
        self.found.iter().find(|m| m.joint == joint).map(|m| m.name.as_str())
    }

    pub fn set(&mut self, name: &str, joint: Option<usize>) {
        if !HUMAN.contains(&name) {
            return;
        }
        self.found.retain(|m| m.name != name && Some(m.joint) != joint);
        if let Some(joint) = joint {
            self.found.push(JointMatch { name: name.into(), joint, sure: 1.0, why: "You chose it.".into() });
        }
        self.finish();
    }

    pub fn complete(&self) -> bool {
        NEEDED.iter().all(|n| self.get(n).is_some())
    }

    fn finish(&mut self) {
        let rank = |n: &str| HUMAN.iter().position(|h| *h == n).unwrap_or(HUMAN.len());
        self.found.sort_by_key(|m| rank(&m.name));
        self.missing = HUMAN.iter().filter(|h| self.get(h).is_none()).map(|h| h.to_string()).collect();
    }
}

struct Style {
    label: String,
    prefix: String,
    names: Vec<(String, String)>,
}

fn styles() -> Vec<Style> {
    let all: Value = serde_json::from_str(include_str!("../data/conventions.json")).unwrap_or(Value::Null);
    let mut out = Vec::new();
    for c in all["conventions"].as_array().into_iter().flatten() {
        let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let mut names = Vec::new();
        for (slot, v) in c["central"].as_object().into_iter().flatten() {
            names.push((norm(&word(v)), slot.clone()));
        }
        for (slot, list) in c["chains"].as_object().into_iter().flatten() {
            for (i, v) in list.as_array().into_iter().flatten().enumerate() {
                names.push((norm(&word(v)), format!("{slot}#{i}")));
            }
        }
        for side in ["left", "right"] {
            let s = word(&c["side"][side]);
            let pattern = word(&c["limb_pattern"]);
            for (limb, v) in c["limbs"].as_object().into_iter().flatten() {
                names.push((norm(&pattern.replace("{S}", &s).replace("{b}", &word(v))), format!("{side}{limb}")));
            }
            let f = &c["fingers"];
            let pattern = word(&f["pattern"]);
            for (finger, v) in f["names"].as_object().into_iter().flatten() {
                let (key, stages) = if finger == "Thumb" { ("thumb", ["Metacarpal", "Proximal", "Distal"]) } else { ("other", ["Proximal", "Intermediate", "Distal"]) };
                for (i, stage) in stages.iter().enumerate() {
                    let name = pattern.replace("{S}", &s).replace("{f}", &word(v)).replace("{n}", &word(&f[key][i]));
                    names.push((norm(&name), format!("{side}{finger}{stage}")));
                }
            }
        }
        out.push(Style { label: word(&c["label"]), prefix: norm(&word(&c["prefix"])), names });
    }
    out
}

#[derive(Default, Clone)]
pub(crate) struct Slots {
    pub style: String,
    map: BTreeMap<String, (usize, f32, String)>,
}

impl Slots {
    pub fn get(&self, name: &str) -> Option<usize> {
        self.map.get(name).map(|m| m.0)
    }

    fn holds(&self, joint: usize) -> bool {
        self.map.values().any(|m| m.0 == joint)
    }

    fn put(&mut self, name: &str, joint: usize, sure: f32, why: impl Into<String>) -> bool {
        if self.map.contains_key(name) || self.holds(joint) || !HUMAN.contains(&name) {
            return false;
        }
        self.map.insert(name.to_string(), (joint, sure, why.into()));
        true
    }

    fn core(&self) -> usize {
        NEEDED.iter().filter(|n| self.map.contains_key(**n)).count()
    }
}

fn last_piece(name: &str) -> &str {
    name.rsplit([':', '|']).next().filter(|s| !s.is_empty()).unwrap_or(name)
}

fn common_start(names: &[&str]) -> Option<String> {
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for n in names {
        let head: String = n.chars().take_while(|c| c.is_alphanumeric()).collect();
        if head.chars().count() > 1 && head.len() < n.len() {
            *count.entry(head).or_default() += 1;
        }
    }
    count.into_iter().max_by_key(|c| c.1).filter(|c| c.1 * 10 >= names.len() * 6).map(|c| c.0)
}

fn without_number(name: &str) -> &str {
    let cut = name.trim_end_matches(|c: char| c.is_ascii_digit());
    match cut.strip_suffix(['_', '.']) {
        Some(c) if cut.len() < name.len() && !c.is_empty() => c,
        _ => name,
    }
}

fn readings(figure: &Figure) -> Vec<Vec<String>> {
    let plain: Vec<&str> = figure.joints.iter().map(|j| last_piece(&j.name)).collect();
    let start = common_start(&plain);
    let strip = |n: &str| start.as_deref().and_then(|s| n.strip_prefix(s)).map_or(n, |r| r.trim_start_matches(|c: char| !c.is_alphanumeric())).to_string();
    vec![
        plain.iter().map(|n| n.to_string()).collect(),
        plain.iter().map(|n| without_number(n).to_string()).collect(),
        plain.iter().map(|n| strip(n)).collect(),
        plain.iter().map(|n| strip(without_number(n))).collect(),
    ]
}

pub(crate) fn by_names(figure: &Figure) -> Slots {
    let mut slots = Slots::default();
    for (i, j) in figure.joints.iter().enumerate() {
        if let Some(h) = &j.human {
            slots.put(h, i, 1.0, "The file itself says so.");
        }
    }
    if slots.core() >= 12 {
        slots.style = "VRM humanoid".into();
    }
    let readings = readings(figure);
    let mut best: Option<(usize, String, Slots)> = None;
    for style in styles() {
        let lookup: BTreeMap<&str, &str> = style.names.iter().rev().map(|(n, s)| (n.as_str(), s.as_str())).collect();
        for names in &readings {
            let mut trial = slots.clone();
            let mut chains: BTreeMap<&str, Vec<(usize, usize)>> = BTreeMap::new();
            let mut hits = 0;
            for (i, n) in names.iter().enumerate() {
                let key = norm(n);
                let bare = key.strip_prefix(&style.prefix).filter(|k| !k.is_empty()).unwrap_or(&key);
                let Some(slot) = lookup.get(bare).or_else(|| lookup.get(key.as_str())) else { continue };
                hits += 1;
                match slot.split_once('#') {
                    Some((chain, k)) => chains.entry(chain).or_default().push((k.parse().unwrap_or(0), i)),
                    None => {
                        trial.put(slot, i, 0.97, format!("\"{n}\" is its name in {}.", style.label));
                    }
                }
            }
            for (chain, mut list) in chains {
                list.sort_unstable();
                let list: Vec<usize> = list.into_iter().map(|l| l.1).collect();
                spread(&mut trial, chain, &list, 0.95, &format!("It is part of the {chain} in {}.", style.label));
            }
            if best.as_ref().is_none_or(|b| hits > b.0) {
                best = Some((hits, style.label.clone(), trial));
            }
        }
    }
    let mut plain = slots.clone();
    words(figure, &readings[3], &mut plain);
    if let Some((hits, label, mut trial)) = best {
        words(figure, &readings[3], &mut trial);
        if trial.core() >= 6 && hits >= 8 && trial.core() >= plain.core() && trial.map.len() >= plain.map.len() {
            slots = trial;
            if slots.style.is_empty() {
                slots.style = label;
            }
        } else {
            slots = plain;
        }
    }
    if slots.style.is_empty() && slots.core() >= 6 {
        slots.style = "Plain names".into();
    }
    slots
}

fn spread(slots: &mut Slots, chain: &str, list: &[usize], sure: f32, why: &str) {
    if chain == "neck" {
        if let Some(j) = list.first() {
            slots.put("neck", *j, sure, why);
        }
        return;
    }
    let n = list.len();
    let picks: Vec<(&str, usize)> = match n {
        0 => vec![],
        1 => vec![("spine", 0)],
        2 => vec![("spine", 0), ("chest", 1)],
        _ => vec![("spine", 0), ("chest", (n - 1).div_ceil(2)), ("upperChest", n - 1)],
    };
    for (name, k) in picks {
        slots.put(name, list[k], sure, why);
    }
}

fn limb(word: &str, sided: bool) -> Option<&'static str> {
    Some(match word {
        "upperarm" | "uparm" | "armupper" | "humerus" | "bicep" | "arm" => "UpperArm",
        "lowerarm" | "forearm" | "lowarm" | "armlower" | "elbow" | "forarm" => "LowerArm",
        "hand" | "wrist" | "palm" => "Hand",
        "shoulder" | "clavicle" | "collar" | "collarbone" | "scapula" => "Shoulder",
        "thigh" | "upperleg" | "upleg" | "legupper" | "femur" => "UpperLeg",
        "hip" if sided => "UpperLeg",
        "calf" | "shin" | "lowerleg" | "lowleg" | "leglower" | "knee" | "tibia" => "LowerLeg",
        "leg" => "Leg",
        "foot" | "ankle" => "Foot",
        "toe" | "toes" | "toebase" | "ball" => "Toes",
        "eye" | "eyeball" => "Eye",
        _ => return None,
    })
}

fn words(figure: &Figure, names: &[String], slots: &mut Slots) {
    let mut limbs: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut fingers: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (i, n) in names.iter().enumerate() {
        let mut list = tokens(n);
        if list.iter().any(|t| HELPERS.contains(&t.as_str())) {
            continue;
        }
        let mut side = None;
        list.retain(|t| {
            let s = match t.as_str() {
                "l" | "left" | "lft" => Some(0),
                "r" | "right" | "rgt" => Some(1),
                _ => None,
            };
            side = side.or(s);
            s.is_none() && !matches!(t.as_str(), "def" | "bind" | "jnt" | "joint" | "bone" | "b" | "c" | "x" | "m" | "center" | "skin" | "sk")
        });
        let digits: Vec<usize> = list.iter().filter_map(|t| t.parse().ok()).collect();
        list.retain(|t| !t.chars().all(|c| c.is_ascii_digit()));
        let mut word = list.concat();
        if side.is_none() && limb(&word, true).is_none() {
            for (k, s) in ["l", "r", "left", "right"].into_iter().enumerate() {
                if let Some(rest) = word.strip_prefix(s).or_else(|| word.strip_suffix(s)).filter(|r| limb(r, true).is_some()) {
                    side = Some(k % 2);
                    word = rest.to_string();
                    break;
                }
            }
        }
        let Some(side) = side else {
            let (slot, sure) = match word.as_str() {
                "hips" | "pelvis" | "hip" => ("hips", 0.85),
                "head" | "skull" => ("head", 0.85),
                "neck" if digits.first().is_none_or(|d| *d <= 1) => ("neck", 0.85),
                "jaw" | "lowerjaw" | "mandible" => ("jaw", 0.85),
                "chest" | "ribcage" if digits.is_empty() => ("chest", 0.8),
                "upperchest" | "upperback" => ("upperChest", 0.85),
                "lowerback" | "abdomen" | "waist" | "torso" | "belly" => ("spine", 0.75),
                _ => continue,
            };
            slots.put(slot, i, sure, format!("Its name is \"{}\".", figure.joints[i].name));
            continue;
        };
        let finger = ["thumb", "index", "middle", "ring", "little"].iter().position(|f| word.contains(f)).or(match &word {
            w if w.contains("pinky") || w.contains("pinkie") => Some(4),
            w if w.contains("mid") && !w.contains("midi") => Some(2),
            w if w.ends_with("finger") || w == "handfinger" => digits.first().filter(|d| (1..=5).contains(*d)).map(|d| d - 1),
            _ => None,
        });
        if let Some(f) = finger.filter(|_| !word.contains("metacarpal") || word.contains("thumb")).filter(|_| !word.contains("toe") && !word.contains("foot")) {
            fingers.entry((side, f)).or_default().push(i);
        } else if let Some(l) = limb(&word, true) {
            limbs.entry(format!("{}{l}", ["left", "right"][side])).or_default().push(i);
        }
    }
    for side in ["left", "right"] {
        let Some(list) = limbs.remove(&format!("{side}Leg")) else { continue };
        let have_upper = limbs.contains_key(&format!("{side}UpperLeg")) || slots.get(&format!("{side}UpperLeg")).is_some();
        limbs.entry(format!("{side}{}", if have_upper { "LowerLeg" } else { "UpperLeg" })).or_default().extend(list);
    }
    for (slot, list) in limbs {
        let Some(j) = list.iter().copied().min_by_key(|j| (!figure.joints[*j].skinned, *j)) else { continue };
        slots.put(&slot, j, 0.85, format!("Its name is \"{}\".", figure.joints[j].name));
    }
    for ((side, f), list) in fingers {
        put_finger(slots, ["left", "right"][side], f, &list, 0.85, "Its name says which finger it is.");
    }
}

fn put_finger(slots: &mut Slots, side: &str, finger: usize, list: &[usize], sure: f32, why: &str) {
    let stages = if finger == 0 { ["Metacarpal", "Proximal", "Distal"] } else { ["Proximal", "Intermediate", "Distal"] };
    for (stage, j) in stages.iter().zip(list) {
        slots.put(&format!("{side}{}{stage}", FINGERS[finger]), *j, sure, why);
    }
}

struct Tree {
    at: Vec<Vec3>,
    children: Vec<Vec<usize>>,
    parent: Vec<Option<usize>>,
    tall: f32,
    floor: f32,
}

impl Tree {
    fn of(figure: &Figure) -> Tree {
        let at: Vec<Vec3> = figure.rest_world().iter().map(|m| m.w_axis.truncate()).collect();
        let parent: Vec<Option<usize>> = figure.joints.iter().map(|j| j.parent).collect();
        let mut children = vec![Vec::new(); at.len()];
        for (i, p) in parent.iter().enumerate() {
            if let Some(p) = p {
                children[*p].push(i);
            }
        }
        let used: Vec<f32> = figure.joints.iter().zip(&at).filter(|(j, p)| j.skinned && p.is_finite()).map(|(_, p)| p.y).collect();
        let (lo, hi) = used.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), y| (a.min(*y), b.max(*y)));
        Tree { at, children, parent, tall: (hi - lo).max(1e-6), floor: lo }
    }

    fn up(&self, from: usize) -> Vec<usize> {
        let (mut out, mut at) = (vec![from], self.parent[from]);
        while let Some(p) = at {
            out.push(p);
            at = self.parent[p];
        }
        out
    }

    fn between(&self, top: usize, end: usize) -> Option<Vec<usize>> {
        let up = self.up(end);
        let k = up.iter().position(|j| *j == top)?;
        let mut path = up[..=k].to_vec();
        path.reverse();
        Some(path)
    }

    fn meet(&self, a: usize, b: usize) -> Option<usize> {
        let up = self.up(a);
        self.up(b).into_iter().find(|j| up.contains(j))
    }

    fn below(&self, from: usize) -> Vec<usize> {
        let mut out = vec![from];
        let mut k = 0;
        while k < out.len() {
            out.extend(&self.children[out[k]]);
            k += 1;
        }
        out
    }
}

fn helper(figure: &Figure, j: usize) -> bool {
    tokens(&figure.joints[j].name).iter().any(|t| HELPERS.contains(&t.as_str()))
}

fn fill_spine(figure: &Figure, tree: &Tree, slots: &mut Slots, sure: f32) {
    let (Some(hips), Some(head)) = (slots.get("hips"), slots.get("head")) else { return };
    let Some(path) = tree.between(hips, head) else { return };
    let inner = &path[1..path.len().saturating_sub(1)];
    if inner.is_empty() {
        return;
    }
    let branch = slots.get("leftUpperArm").zip(slots.get("rightUpperArm")).and_then(|(a, b)| tree.meet(a, b)).and_then(|m| inner.iter().position(|j| *j == m));
    let neck = slots.get("neck").and_then(|n| inner.iter().position(|j| *j == n));
    let cut = neck.unwrap_or_else(|| branch.map_or(inner.len() - 1, |b| b + 1)).min(inner.len());
    if neck.is_none() && cut < inner.len() {
        slots.put("neck", inner[cut], sure, "It sits just under the head.");
    }
    let trunk: Vec<usize> = inner[..cut].iter().copied().filter(|j| !helper(figure, *j)).collect();
    if ["spine", "chest", "upperChest"].iter().any(|n| slots.get(n).is_some()) {
        let held: Vec<Option<usize>> = ["spine", "chest", "upperChest"].iter().map(|n| slots.get(n).and_then(|j| trunk.iter().position(|t| *t == j))).collect();
        if held[0].is_none() && slots.get("spine").is_none() {
            let first = held[1].or(held[2]).unwrap_or(trunk.len());
            if let Some(j) = trunk[..first].first() {
                slots.put("spine", *j, sure, "It is the first joint above the hips.");
            }
        }
        if slots.get("chest").is_none() {
            let (a, b) = (slots.get("spine").and_then(|j| trunk.iter().position(|t| *t == j)).map_or(0, |k| k + 1), held[2].unwrap_or(trunk.len()));
            if a < b {
                slots.put("chest", trunk[(a + b) / 2], sure, "It sits between the hips and the neck.");
            }
        }
        if slots.get("upperChest").is_none() {
            if let Some(c) = slots.get("chest").and_then(|j| trunk.iter().position(|t| *t == j)) {
                if c + 1 < trunk.len() {
                    slots.put("upperChest", trunk[trunk.len() - 1], sure, "It is the last joint under the neck.");
                }
            }
        }
    } else {
        spread(slots, "spine", &trunk, sure, "It sits between the hips and the neck.");
    }
}

fn nearest_half(tree: &Tree, path: &[usize], a: usize, b: usize) -> Option<usize> {
    let (pa, pb) = (tree.at[a], tree.at[b]);
    let d = (pb - pa).length_squared().max(1e-12);
    path.iter().copied().filter(|j| *j != a && *j != b).min_by(|x, y| {
        let t = |j: usize| ((tree.at[j] - pa).dot(pb - pa) / d - 0.5).abs();
        t(*x).total_cmp(&t(*y))
    })
}

fn fill_limbs(tree: &Tree, slots: &mut Slots, sure: f32) {
    for side in ["left", "right"] {
        for (upper, lower, end, word) in [("UpperArm", "LowerArm", "Hand", "arm"), ("UpperLeg", "LowerLeg", "Foot", "leg")] {
            let (u, l, e) = (format!("{side}{upper}"), format!("{side}{lower}"), format!("{side}{end}"));
            if let (Some(a), None, Some(b)) = (slots.get(&u), slots.get(&l), slots.get(&e)) {
                if let Some(j) = tree.between(a, b).and_then(|p| nearest_half(tree, &p, a, b)) {
                    slots.put(&l, j, sure, format!("It is the middle joint of the {side} {word}."));
                }
            }
            if let (Some(a), Some(b), None) = (slots.get(&u), slots.get(&l), slots.get(&e)) {
                let want = (tree.at[b] - tree.at[a]).length();
                let next = tree.below(b).into_iter().skip(1).min_by(|x, y| {
                    let off = |j: usize| ((tree.at[j] - tree.at[b]).length() - want).abs();
                    off(*x).total_cmp(&off(*y))
                });
                if let Some(j) = next.filter(|j| (tree.at[*j] - tree.at[b]).length() > want * 0.5) {
                    slots.put(&e, j, sure * 0.9, format!("It is at the end of the {side} {word}."));
                }
            }
        }
        if let (Some(u), None) = (slots.get(&format!("{side}UpperArm")), slots.get(&format!("{side}Shoulder"))) {
            if let Some(p) = tree.parent[u].filter(|p| tree.children[*p].len() <= 2 && !slots.holds(*p)) {
                slots.put(&format!("{side}Shoulder"), p, sure, "It is the joint above the arm.");
            }
        }
        if let (Some(f), None) = (slots.get(&format!("{side}Foot")), slots.get(&format!("{side}Toes"))) {
            let ahead = |j: usize| tree.at[j].z - tree.at[f].z;
            if let Some(t) = tree.children[f].iter().copied().filter(|j| ahead(*j) > 0.02 * tree.tall && !slots.holds(*j)).min_by(|a, b| tree.at[*a].y.total_cmp(&tree.at[*b].y)) {
                slots.put(&format!("{side}Toes"), t, sure, "It lies in front of the foot.");
            }
        }
    }
}

fn fill_fingers(figure: &Figure, tree: &Tree, slots: &mut Slots, sure: f32) {
    for side in ["left", "right"] {
        let Some(hand) = slots.get(&format!("{side}Hand")) else { continue };
        if FINGERS.iter().any(|f| slots.get(&format!("{side}{f}Proximal")).is_some()) {
            continue;
        }
        let mut rows: Vec<Vec<usize>> = Vec::new();
        for c in &tree.children[hand] {
            if helper(figure, *c) {
                continue;
            }
            let mut chain = vec![*c];
            while let Some(n) = tree.children[chain[chain.len() - 1]].first() {
                chain.push(*n);
            }
            if chain.len() >= 2 {
                rows.push(chain);
            }
        }
        if rows.is_empty() || rows.len() > 5 {
            continue;
        }
        let tip = |r: &Vec<usize>| tree.at[r[r.len() - 1]] - tree.at[hand];
        rows.sort_by(|a, b| tree.at[b[0]].z.total_cmp(&tree.at[a[0]].z));
        let base = |r: &Vec<usize>| (tree.at[r[0]] - tree.at[hand]).length();
        let mut by_base: Vec<usize> = (0..rows.len()).collect();
        by_base.sort_by(|a, b| base(&rows[*a]).total_cmp(&base(&rows[*b])));
        if by_base.len() > 1 && base(&rows[by_base[0]]) < 0.75 * base(&rows[by_base[1]]) {
            let thumb = rows.remove(by_base[0]);
            rows.insert(0, thumb);
        }
        let long = rows.iter().map(|r| tip(r).length()).fold(0.0, f32::max);
        let has_thumb = rows.len() == 5 || tip(&rows[0]).length() < 0.8 * long;
        for (k, r) in rows.iter().enumerate() {
            let f = if has_thumb { k } else { k + 1 };
            if f < 5 {
                let extra = r.len() > 3 && f > 0 && (tree.at[r[0]] - tree.at[hand]).length() < 0.35 * (tree.at[r[1]] - tree.at[hand]).length();
                put_finger(slots, side, f, &r[usize::from(extra)..], sure * 0.85, "It is placed where that finger is.");
            }
        }
    }
}

fn whole_body(figure: &Figure, tree: &Tree, slots: &mut Slots) {
    let n = tree.at.len();
    let high = |j: usize| (tree.at[j].y - tree.floor) / tree.tall;
    let live = |j: usize| figure.joints[j].skinned && !helper(figure, j);
    let low: Vec<usize> = (0..n).filter(|j| live(*j) && high(*j) < 0.14).collect();
    let pick = |sign: f32, list: &[usize], score: &dyn Fn(usize) -> f32| list.iter().copied().filter(|j| tree.at[*j].x * sign > 0.01 * tree.tall).max_by(|a, b| score(*a).total_cmp(&score(*b)));
    let deep = |j: usize| tree.up(j).len() as f32;
    let feet = (pick(1.0, &low, &deep), pick(-1.0, &low, &deep));
    let (Some(fl), Some(fr)) = feet else { return };
    let Some(hips) = tree.meet(fl, fr) else { return };
    if high(hips) < 0.3 {
        return;
    }
    let mid: Vec<usize> = (0..n).filter(|j| live(*j) && high(*j) > 0.3).collect();
    let wide = |j: usize| tree.at[j].x.abs();
    let (Some(hl), Some(hr)) = (pick(1.0, &mid, &wide), pick(-1.0, &mid, &wide)) else { return };
    let Some(chest) = tree.meet(hl, hr) else { return };
    let why = "Its place in the body says so.";
    slots.put("hips", hips, 0.6, why);
    for (side, foot) in [("left", fl), ("right", fr)] {
        let Some(path) = tree.between(hips, foot) else { continue };
        let path: Vec<usize> = path[1..].to_vec();
        if path.len() < 2 {
            continue;
        }
        let ankle = path.iter().position(|j| high(*j) < 0.14).unwrap_or(path.len() - 1);
        slots.put(&format!("{side}UpperLeg"), path[0], 0.6, why);
        slots.put(&format!("{side}Foot"), path[ankle], 0.6, why);
    }
    for (side, tip) in [("left", hl), ("right", hr)] {
        let Some(path) = tree.between(chest, tip) else { continue };
        let path: Vec<usize> = path[1..].to_vec();
        let hand = path.iter().rposition(|j| tree.children[*j].iter().filter(|c| !tree.children[**c].is_empty()).count() >= 3).unwrap_or(path.len().saturating_sub(1).min(3));
        if hand < 2 {
            continue;
        }
        let first = if hand >= 3 { 1 } else { 0 };
        if first == 1 {
            slots.put(&format!("{side}Shoulder"), path[0], 0.6, why);
        }
        slots.put(&format!("{side}UpperArm"), path[first], 0.6, why);
        slots.put(&format!("{side}Hand"), path[hand], 0.6, why);
    }
    let middle = |j: usize| tree.at[j].x.abs() < 0.03 * tree.tall;
    let top = tree.below(chest).into_iter().filter(|j| live(*j) && middle(*j)).max_by(|a, b| tree.at[*a].y.total_cmp(&tree.at[*b].y));
    if let Some(path) = top.and_then(|t| tree.between(chest, t)) {
        let crown = figure.meshes.iter().flat_map(|m| &m.positions).map(|p| p[1]).fold(tree.floor + tree.tall, f32::max);
        let base = figure.meshes.iter().flat_map(|m| &m.positions).map(|p| p[1]).fold(tree.floor, f32::min);
        let want = base + 0.88 * (crown - base);
        if let Some(h) = path[1..].iter().copied().min_by(|a, b| (tree.at[*a].y - want).abs().total_cmp(&(tree.at[*b].y - want).abs())) {
            slots.put("head", h, 0.6, why);
        }
    }
}

fn eyes(tree: &Tree, slots: &mut Slots) {
    let (Some(head), None, None) = (slots.get("head"), slots.get("leftEye"), slots.get("rightEye")) else { return };
    let kids: Vec<usize> = tree.children[head].iter().copied().filter(|j| !slots.holds(*j)).collect();
    let at = |j: usize| tree.at[j] - tree.at[head];
    for a in &kids {
        for b in &kids {
            let (p, q) = (at(*a), at(*b));
            let alike = (p - Vec3::new(-q.x, q.y, q.z)).length() < 0.005 * tree.tall;
            if alike && p.x > 0.008 * tree.tall && p.x < 0.05 * tree.tall && p.z > 0.02 * tree.tall && p.y > 0.0 {
                slots.put("leftEye", *a, 0.5, "It is one of a pair at the front of the head.");
                slots.put("rightEye", *b, 0.5, "It is one of a pair at the front of the head.");
                return;
            }
        }
    }
}

pub fn match_joints(figure: &Figure) -> JointMap {
    if figure.joints.is_empty() {
        let mut out = JointMap { style: "No joints".into(), ..JointMap::default() };
        out.finish();
        return out;
    }
    let mut slots = by_names(figure);
    let tree = Tree::of(figure);
    if slots.core() < 8 || slots.get("hips").is_none() || slots.get("head").is_none() {
        if slots.get("hips").is_none() {
            if let Some(j) = slots.get("leftUpperLeg").zip(slots.get("rightUpperLeg")).and_then(|(a, b)| tree.meet(a, b)) {
                slots.put("hips", j, 0.7, "Both legs start there.");
            }
        }
        whole_body(figure, &tree, &mut slots);
        if slots.style.is_empty() {
            slots.style = if slots.core() >= 8 { "Found by place, not by name".into() } else { "Not known".into() };
        }
    }
    fill_limbs(&tree, &mut slots, 0.65);
    fill_spine(figure, &tree, &mut slots, 0.75);
    fill_fingers(figure, &tree, &mut slots, 0.65);
    eyes(&tree, &mut slots);
    let mut out = JointMap { style: slots.style.clone(), ..JointMap::default() };
    for (name, (joint, mut sure, mut why)) in slots.map {
        let x = tree.at[joint].x / tree.tall;
        let crossed = (name.starts_with("left") && x < -0.01) || (name.starts_with("right") && x > 0.01);
        if crossed && !name.contains("Eye") {
            sure *= 0.5;
            why.push_str(" But it lies on the other side of the body.");
        }
        out.found.push(JointMatch { name, joint, sure, why });
    }
    out.finish();
    out
}
