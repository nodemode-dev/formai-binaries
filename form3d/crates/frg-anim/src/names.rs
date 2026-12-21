#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Convention {
    Generic,
    Mixamo,
    Xsens,
    Cmu,
    Mhr,
}

fn strip_namespace(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

pub fn detect(names: &[String]) -> Convention {
    let lower: Vec<String> = names.iter().map(|n| n.to_ascii_lowercase()).collect();
    let bare = |needle: &str| lower.iter().any(|n| strip_namespace(n) == needle);
    if bare("c_spine0") || (bare("l_uparm") && bare("l_lowleg")) {
        return Convention::Mhr;
    }
    if lower.iter().any(|n| n.starts_with("mixamorig")) || lower.iter().any(|n| strip_namespace(n).ends_with("upleg")) {
        return Convention::Mixamo;
    }
    let has = |needle: &str| lower.iter().any(|n| n.ends_with(needle));
    if lower.iter().any(|n| n == "lfemur") && lower.iter().any(|n| n == "lhumerus") {
        return Convention::Cmu;
    }
    if has("collar") && has("elbow") {
        return Convention::Xsens;
    }
    Convention::Generic
}

fn split_side(name: &str) -> (Option<&'static str>, String) {
    let lower = strip_namespace(name).to_ascii_lowercase();
    for (prefix, side) in [("left", "left"), ("right", "right")] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            return (Some(side), rest.to_string());
        }
    }
    for (suffix, side) in [("_left", "left"), (".left", "left"), ("_right", "right"), (".right", "right"), ("_l", "left"), (".l", "left"), ("_r", "right"), (".r", "right"), ("-l", "left"), ("-r", "right")] {
        if let Some(rest) = lower.strip_suffix(suffix) {
            return (Some(side), rest.to_string());
        }
    }
    for (prefix, side) in [("l_", "left"), ("l.", "left"), ("r_", "right"), ("r.", "right")] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            return (Some(side), rest.to_string());
        }
    }
    (None, lower)
}

fn clean(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

fn finger(base: &str, mixamo: bool) -> Option<String> {
    let base = base.strip_prefix("hand").unwrap_or(base);
    let (name, rest) = [("thumb", "Thumb"), ("index", "Index"), ("middle", "Middle"), ("ring", "Ring"), ("pinky", "Little"), ("little", "Little")].iter().find_map(|(k, v)| base.strip_prefix(k).map(|r| (*v, r)))?;
    let stage = match rest {
        "metacarpal" => "Metacarpal",
        "proximal" => "Proximal",
        "intermediate" => "Intermediate",
        "distal" => "Distal",
        "1" => {
            if name == "Thumb" && mixamo {
                "Metacarpal"
            } else {
                "Proximal"
            }
        }
        "2" => {
            if name == "Thumb" {
                "Proximal"
            } else {
                "Intermediate"
            }
        }
        "3" => "Distal",
        _ => return None,
    };
    if name != "Thumb" && (stage == "Metacarpal") {
        return None;
    }
    Some(format!("{name}{stage}"))
}

fn sided_slot(conv: Convention, base: &str) -> Option<String> {
    let slot = match (conv, base) {
        (Convention::Xsens, "collar") => "Shoulder",
        (Convention::Xsens, "shoulder") => "UpperArm",
        (Convention::Xsens, "elbow") => "LowerArm",
        (Convention::Xsens, "wrist") => "Hand",
        (Convention::Xsens, "hip") => "UpperLeg",
        (Convention::Xsens, "knee") => "LowerLeg",
        (Convention::Xsens, "ankle") => "Foot",
        (_, "shoulder" | "clavicle" | "collar" | "collarbone") => "Shoulder",
        (_, "upperarm" | "arm" | "humerus" | "shldr") => "UpperArm",
        (_, "lowerarm" | "forearm" | "radius") => "LowerArm",
        (_, "hand") => "Hand",
        (_, "upperleg" | "upleg" | "thigh" | "femur") => "UpperLeg",
        (_, "lowerleg" | "leg" | "calf" | "shin" | "tibia") => "LowerLeg",
        (_, "foot") => "Foot",
        (_, "toes" | "toe" | "toebase" | "ball") => "Toes",
        (_, "eye") => "Eye",
        _ => return finger(base, conv == Convention::Mixamo),
    };
    Some(slot.to_string())
}

fn central_slot(conv: Convention, base: &str) -> Option<&'static str> {
    Some(match (conv, base) {
        (_, "hips" | "pelvis" | "hip") => "hips",
        (Convention::Xsens, "chest") => "spine",
        (Convention::Xsens, "chest2") => "chest",
        (Convention::Xsens, "chest3") => "upperChest",
        (Convention::Mixamo, "spine1") => "chest",
        (Convention::Mixamo, "spine2") => "upperChest",
        (_, "spine") => "spine",
        (_, "chest") => "chest",
        (_, "upperchest") => "upperChest",
        (_, "neck") => "neck",
        (_, "head") => "head",
        (_, "jaw") => "jaw",
        _ => return None,
    })
}

fn cmu_slot(name: &str) -> Option<String> {
    let central = match name {
        "root" => "hips",
        "lowerback" => "spine",
        "upperback" => "chest",
        "thorax" => "upperChest",
        "lowerneck" => "neck",
        "head" => "head",
        _ => "",
    };
    if !central.is_empty() {
        return Some(central.to_string());
    }
    let (side, rest) = match name.as_bytes().first()? {
        b'l' => ("left", &name[1..]),
        b'r' => ("right", &name[1..]),
        _ => return None,
    };
    let slot = match rest {
        "clavicle" => "Shoulder",
        "humerus" => "UpperArm",
        "radius" => "LowerArm",
        "hand" => "Hand",
        "femur" => "UpperLeg",
        "tibia" => "LowerLeg",
        "foot" => "Foot",
        "toes" => "Toes",
        _ => return None,
    };
    Some(format!("{side}{slot}"))
}

fn mhr_slot(name: &str) -> Option<String> {
    let central = match name {
        "root" => "hips",
        "c_spine0" => "spine",
        "c_spine2" => "chest",
        "c_spine3" => "upperChest",
        "c_neck" => "neck",
        "c_head" => "head",
        "c_jaw" => "jaw",
        _ => "",
    };
    if !central.is_empty() {
        return Some(central.to_string());
    }
    let (side, rest) = if let Some(r) = name.strip_prefix("l_") {
        ("left", r)
    } else {
        ("right", name.strip_prefix("r_")?)
    };
    let slot = match rest {
        "clavicle" => "Shoulder",
        "uparm" => "UpperArm",
        "lowarm" => "LowerArm",
        "wrist" => "Hand",
        "upleg" => "UpperLeg",
        "lowleg" => "LowerLeg",
        "foot" => "Foot",
        "ball" => "Toes",
        "eye" => "Eye",
        _ => return finger(rest, true).map(|f| format!("{side}{f}")),
    };
    Some(format!("{side}{slot}"))
}

pub fn canonical(name: &str, conv: Convention) -> Option<String> {
    if conv == Convention::Cmu {
        return cmu_slot(&strip_namespace(name).to_ascii_lowercase());
    }
    if conv == Convention::Mhr {
        return mhr_slot(&strip_namespace(name).to_ascii_lowercase());
    }
    let (side, rest) = split_side(name);
    let base = clean(&rest);
    match side {
        Some(side) => sided_slot(conv, &base).map(|slot| format!("{side}{slot}")),
        None => central_slot(conv, &base).map(str::to_string),
    }
}

pub fn plain(name: &str) -> String {
    clean(&strip_namespace(name).to_ascii_lowercase())
}
