use frg_core::{Marker, Rig, Side, Source, Stage, Template, TemplateKind};
use glam::Vec3;

pub fn normalize(mut t: Template) -> Template {
    t.fingers = match t.fingers {
        0 => 0,
        1 | 2 => 1,
        3 | 4 => 3,
        _ => 5,
    };
    t.spine = t.spine.clamp(1, 64);
    t.neck = t.neck.clamp(1, if t.kind == TemplateKind::Humanoid { 4 } else { 12 });
    t.tail = t.tail.min(32);
    if t.kind != TemplateKind::Humanoid {
        t.fingers = 0;
        t.face = false;
    }
    t.digitigrade = t.digitigrade && t.kind == TemplateKind::Quadruped;
    t.ears = t.ears && t.kind == TemplateKind::Quadruped;
    t.jaw = t.jaw && matches!(t.kind, TemplateKind::Quadruped | TemplateKind::Bird);
    match t.kind {
        TemplateKind::Multileg => {
            t.legs = t.legs.clamp(2, 8);
            t.segments = t.segments.clamp(3, 4);
        }
        TemplateKind::Tentacle => {
            t.legs = 0;
            t.segments = t.segments.clamp(2, 64);
        }
        TemplateKind::Mechanical => {
            t.legs = t.legs.min(16);
            t.segments = t.segments.min(32);
            t.tail = t.tail.min(16);
        }
        TemplateKind::Prop => {
            t.legs = 0;
            t.segments = t.segments.min(32);
            t.tail = 0;
        }
        _ => {
            t.legs = 0;
            t.segments = 0;
        }
    }
    t
}

fn one(id: &str, label: &str, required: bool) -> Marker {
    Marker { id: id.into(), label: label.into(), side: Side::Center, mirror: None, required, position: None, source: Source::Guess, skip: false }
}

fn pair(out: &mut Vec<Marker>, id: &str, label: &str, required: bool) {
    for (suffix, side, other, word) in [("_l", Side::Left, "_r", "Left"), ("_r", Side::Right, "_l", "Right")] {
        out.push(Marker {
            id: format!("{id}{suffix}"),
            label: format!("{word} {}", label.to_lowercase()),
            side,
            mirror: Some(format!("{id}{other}")),
            required,
            position: None,
            source: Source::Guess,
            skip: false,
        });
    }
}

fn neck_mids(out: &mut Vec<Marker>, t: &Template) {
    for k in 1..t.neck {
        out.push(one(&format!("neck_mid_{k:02}"), &format!("Neck joint {}", k + 1), false));
    }
}

pub fn marker_set(t: &Template) -> Vec<Marker> {
    let mut out = Vec::new();
    match t.kind {
        TemplateKind::Humanoid => {
            out.push(one("chin", "Chin", true));
            out.push(one("neck", "Neck base", true));
            out.push(one("pelvis", "Pelvis", true));
            out.push(one("chest", "Chest", true));
            pair(&mut out, "shoulder", "Shoulder", true);
            pair(&mut out, "elbow", "Elbow", true);
            pair(&mut out, "wrist", "Wrist", true);
            pair(&mut out, "hip", "Hip", true);
            pair(&mut out, "knee", "Knee", true);
            pair(&mut out, "ankle", "Ankle", true);
            pair(&mut out, "toe", "Toe", true);
            out.push(one("head_top", "Head top", true));
            if t.fingers > 0 {
                pair(&mut out, "thumb", "Thumb tip", false);
                pair(&mut out, "fingers", "Middle fingertip", false);
            }
            if t.face {
                pair(&mut out, "eye", "Eye", false);
                pair(&mut out, "mouth", "Mouth corner", false);
                out.push(one("nose", "Nose tip", false));
                out.push(one("jaw", "Jaw pivot", false));
                pair(&mut out, "brow", "Brow", false);
            }
        }
        TemplateKind::Quadruped => {
            out.push(one("head", "Head", true));
            out.push(one("snout", "Snout", true));
            out.push(one("neck", "Neck base", true));
            out.push(one("chest", "Chest", true));
            out.push(one("pelvis", "Pelvis", true));
            if t.tail > 0 {
                out.push(one("tail_tip", "Tail tip", true));
            }
            pair(&mut out, "shoulder", "Shoulder", true);
            pair(&mut out, "elbow", "Elbow", true);
            pair(&mut out, "front_ankle", "Front ankle", true);
            pair(&mut out, "front_toe", "Front toe", true);
            pair(&mut out, "hip", "Hip", true);
            pair(&mut out, "stifle", "Stifle", true);
            pair(&mut out, "hock", "Hock", true);
            pair(&mut out, "hind_toe", "Hind toe", true);
            neck_mids(&mut out, t);
            if t.jaw {
                out.push(one("jaw", "Jaw pivot", false));
            }
            if t.ears {
                pair(&mut out, "ear_base", "Ear base", false);
                pair(&mut out, "ear_tip", "Ear tip", false);
            }
        }
        TemplateKind::Bird => {
            out.push(one("head", "Head", true));
            out.push(one("beak", "Beak tip", true));
            out.push(one("neck", "Neck base", true));
            out.push(one("chest", "Chest", true));
            out.push(one("pelvis", "Pelvis", true));
            out.push(one("tail_tip", "Tail tip", true));
            pair(&mut out, "wing_root", "Wing root", true);
            pair(&mut out, "wing_elbow", "Wing elbow", true);
            pair(&mut out, "wing_wrist", "Wing wrist", true);
            pair(&mut out, "wing_tip", "Wing tip", true);
            pair(&mut out, "hip", "Hip", true);
            pair(&mut out, "knee", "Knee", true);
            pair(&mut out, "ankle", "Ankle", true);
            pair(&mut out, "toe", "Toe", true);
            neck_mids(&mut out, t);
            if t.jaw {
                out.push(one("jaw", "Jaw pivot", false));
            }
        }
        TemplateKind::Multileg => {
            out.push(one("root", "Body rear", true));
            out.push(one("tip", "Body front", true));
            for p in 1..=t.legs.clamp(2, 8) {
                for j in 1..=t.segments.clamp(3, 4) + 1 {
                    let label = if j == 1 { format!("Leg {p} attach") } else { format!("Leg {p} joint {j}") };
                    pair(&mut out, &format!("leg_{p:02}_{j}"), &label, true);
                }
            }
        }
        TemplateKind::Tentacle => {
            out.push(one("root", "Root", true));
            out.push(one("tip", "Tip", true));
            for k in 1..t.segments.clamp(2, 64) {
                out.push(one(&format!("mid_{k:02}"), &format!("Segment {k}"), false));
            }
        }
        TemplateKind::Prop => {
            out.push(one("root", "Root", true));
            out.push(one("body", "Body", true));
            for k in 1..=t.segments {
                out.push(one(&format!("socket_{k:02}"), &format!("Socket {k}"), false));
            }
        }
        TemplateKind::Mechanical => {
            out.push(one("root", "Root", true));
            out.push(one("body", "Body", true));
            for k in 1..=t.segments {
                out.push(one(&format!("part_{k:02}"), &format!("Part {k}"), false));
            }
            for k in 1..=t.legs {
                out.push(one(&format!("piston_{k:02}_base"), &format!("Piston {k} base"), false));
                out.push(one(&format!("piston_{k:02}_rod"), &format!("Piston {k} rod"), false));
            }
            for k in 1..=t.tail {
                out.push(one(&format!("wheel_{k:02}"), &format!("Wheel {k} centre"), false));
                out.push(one(&format!("wheel_{k:02}_axis"), &format!("Wheel {k} axis"), false));
            }
        }
    }
    out
}

pub fn apply_template(rig: &mut Rig, t: Template) {
    let t = normalize(t);
    let old = std::mem::take(&mut rig.markers);
    let mut markers = marker_set(&t);
    for m in markers.iter_mut() {
        if let Some(prev) = old.iter().find(|o| o.id == m.id) {
            m.position = prev.position;
            m.source = prev.source;
        }
    }
    rig.markers = markers;
    rig.template = Some(t);
    if rig.stage == Stage::None {
        rig.stage = Stage::Markers;
    }
}

pub fn symmetry(rig: &Rig, skip: Option<&str>) -> (Vec3, Vec3) {
    let mut normal = Vec3::ZERO;
    let mut centre = Vec3::ZERO;
    let mut n = 0.0;
    for m in rig.markers.iter().filter(|m| m.side == Side::Left) {
        if Some(m.id.as_str()) == skip || m.mirror.as_deref() == skip {
            continue;
        }
        let (Some(a), Some(other)) = (m.position, m.mirror.as_deref().and_then(|o| rig.position(o))) else { continue };
        let (a, b) = (Vec3::from(a), Vec3::from(other));
        normal += a - b;
        centre += (a + b) * 0.5;
        n += 1.0;
    }
    if n == 0.0 {
        let mut c = Vec3::ZERO;
        let mut k = 0.0;
        for m in rig.markers.iter().filter(|m| m.side == Side::Center) {
            if let Some(p) = m.position {
                c += Vec3::from(p);
                k += 1.0;
            }
        }
        return (Vec3::X, if k > 0.0 { Vec3::new(c.x / k, 0.0, 0.0) } else { Vec3::ZERO });
    }
    let normal = Vec3::new(normal.x, 0.0, normal.z).try_normalize().unwrap_or(Vec3::X);
    (normal, centre / n)
}

pub fn mirror_point(p: Vec3, normal: Vec3, centre: Vec3) -> Vec3 {
    p - normal * (2.0 * (p - centre).dot(normal))
}
