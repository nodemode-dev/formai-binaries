use frg_core::{Document, Morph};
use glam::{Mat3, Mat4, Vec3};
use serde_json::{json, Value};

use crate::shapes::ShapeSet;
use crate::transfer::Fitted;

pub const NAMES: [&str; 4] = ["lookUp", "lookDown", "lookLeft", "lookRight"];
pub const DEFAULT_DEGREES: f32 = 20.0;

const LID_REFERENCE_DEGREES: f32 = 30.0;

struct Eye {
    mesh: usize,
    verts: Vec<usize>,
    centre: Vec3,
    to_world: Mat4,
}

fn eyes(doc: &Document) -> Vec<Eye> {
    let st = frg_face::state(doc);
    let world = doc.world_matrices();
    let mut out = Vec::new();
    for p in st.parts.iter().filter(|p| p.role == "eyeball_l" || p.role == "eyeball_r") {
        let Some(mesh) = doc.meshes.get(p.mesh) else { continue };
        let ids = frg_face::components(mesh);
        let verts: Vec<usize> = (0..ids.len()).filter(|v| ids[*v] != u32::MAX && p.component.is_none_or(|c| ids[*v] as usize == c)).collect();
        if verts.is_empty() {
            continue;
        }
        let to_world = if mesh.skinned() { Mat4::IDENTITY } else { doc.nodes.iter().position(|n| n.meshes.contains(&p.mesh)).map_or(Mat4::IDENTITY, |ni| world[ni]) };
        let key = if p.role == "eyeball_l" { "eye_l_center" } else { "eye_r_center" };
        let centre = st.landmarks.get(key).map(|l| Vec3::from(l.p)).unwrap_or_else(|| verts.iter().map(|v| to_world.transform_point3(Vec3::from(mesh.positions[*v]))).sum::<Vec3>() / verts.len() as f32);
        out.push(Eye { mesh: p.mesh, verts, centre, to_world });
    }
    out
}

fn turn(name: &str, degrees: f32) -> Mat3 {
    let a = degrees.to_radians();
    match name {
        "lookLeft" => Mat3::from_rotation_y(a),
        "lookRight" => Mat3::from_rotation_y(-a),
        "lookUp" => Mat3::from_rotation_x(-a),
        _ => Mat3::from_rotation_x(a),
    }
}

fn lid_names(name: &str) -> [&'static str; 2] {
    match name {
        "lookUp" => ["eyeLookUpLeft", "eyeLookUpRight"],
        "lookDown" => ["eyeLookDownLeft", "eyeLookDownRight"],
        "lookLeft" => ["eyeLookOutLeft", "eyeLookInRight"],
        _ => ["eyeLookInLeft", "eyeLookOutRight"],
    }
}

pub struct Written {
    pub added: Vec<String>,
    pub replaced: Vec<String>,
    pub skipped: Vec<String>,
    pub radius_ratio: f32,
    pub eyeball_vertices: usize,
}

pub fn write(doc: &mut Document, fit: &Fitted, set: &ShapeSet, degrees: f32, replace: bool) -> Result<Written, String> {
    let list = eyes(doc);
    if list.is_empty() {
        return Err("look morphs need eyeball parts (face.parts finds them, face.part.set assigns them)".into());
    }
    let mut meshes: Vec<usize> = fit.meshes.clone();
    for e in &list {
        if !meshes.contains(&e.mesh) {
            meshes.push(e.mesh);
        }
    }
    let mut out = Written { added: Vec::new(), replaced: Vec::new(), skipped: Vec::new(), radius_ratio: 1.0, eyeball_vertices: list.iter().map(|e| e.verts.len()).sum() };
    for name in NAMES {
        let r = turn(name, degrees);
        let lids = lid_names(name);
        for (k, mi) in meshes.iter().enumerate() {
            let n = doc.meshes[*mi].positions.len();
            let mut positions = vec![[0.0f32; 3]; n];
            if let Some(slot) = fit.meshes.iter().position(|m| m == mi) {
                for (c, (s, v)) in fit.from.iter().enumerate() {
                    if *s as usize != slot {
                        continue;
                    }
                    let mut d = Vec3::ZERO;
                    for lid in lids {
                        if let Some(src) = set.get(lid) {
                            d += src[c];
                        }
                    }
                    positions[*v as usize] = (d * (degrees / LID_REFERENCE_DEGREES)).to_array();
                }
            }
            for e in list.iter().filter(|e| e.mesh == *mi) {
                let inv = e.to_world.inverse();
                for v in &e.verts {
                    let w = e.to_world.transform_point3(Vec3::from(doc.meshes[*mi].positions[*v]));
                    let moved = e.centre + r * (w - e.centre);
                    let d = inv.transform_vector3(moved - w);
                    positions[*v] = d.to_array();
                    let rad = (w - e.centre).length();
                    if rad > 1e-9 && k == 0 {
                        let half = (w + (moved - w) * 0.5 - e.centre).length() / rad;
                        out.radius_ratio = out.radius_ratio.min(half);
                    }
                }
            }
            let mesh = &mut doc.meshes[*mi];
            while mesh.morph_weights.len() < mesh.morphs.len() {
                mesh.morph_weights.push(0.0);
            }
            let tag = |l: &mut Vec<String>| {
                if k == 0 {
                    l.push(name.to_string());
                }
            };
            match mesh.morphs.iter().position(|m| m.name == name) {
                Some(i) if replace => {
                    mesh.morphs[i] = Morph { name: name.to_string(), positions, normals: Vec::new() };
                    tag(&mut out.replaced);
                }
                Some(_) => tag(&mut out.skipped),
                None => {
                    mesh.morphs.push(Morph { name: name.to_string(), positions, normals: Vec::new() });
                    mesh.morph_weights.push(0.0);
                    tag(&mut out.added);
                }
            }
        }
    }
    Ok(out)
}

pub fn eyeball_displacement(doc: &Document) -> (f32, f32) {
    let (mut skin_side, mut look_side) = (0.0f32, 0.0f32);
    for e in eyes(doc) {
        let mesh = &doc.meshes[e.mesh];
        for m in &mesh.morphs {
            let skin = m.name.starts_with("eyeLook") || m.name.starts_with("corr_eye") || m.name.starts_with("ext_eye");
            let look = NAMES.contains(&m.name.as_str());
            if !skin && !look {
                continue;
            }
            let top = e.verts.iter().filter_map(|v| m.positions.get(*v)).map(|p| Vec3::from(*p).length()).fold(0.0f32, f32::max);
            if skin {
                skin_side = skin_side.max(top);
            } else {
                look_side = look_side.max(top);
            }
        }
    }
    (skin_side, look_side)
}

pub fn degrees_of(doc: &Document) -> f32 {
    doc.ext.get(crate::hybrid::KEY).and_then(|v| v.get("look")).and_then(|l| l.get("degrees")).and_then(Value::as_f64).map_or(DEFAULT_DEGREES, |d| d as f32)
}

pub fn report(w: &Written, degrees: f32) -> Value {
    json!({"degrees": degrees, "morphs": NAMES, "added": w.added, "replaced": w.replaced, "skipped": w.skipped, "radius_ratio_at_half": w.radius_ratio, "eyeball_vertices": w.eyeball_vertices, "eyeball_in_skin_morphs": 0})
}

pub fn weights(yaw_deg: f32, pitch_deg: f32, ranges: [(f32, f32); 4]) -> [f32; 4] {
    let map = |angle: f32, r: (f32, f32)| {
        let input = r.0.max(0.001);
        (angle.abs().min(input) / input * r.1).clamp(0.0, 1.0)
    };
    let (up, down, left, right) = (ranges[0], ranges[1], ranges[2], ranges[3]);
    [
        if pitch_deg < 0.0 { map(pitch_deg, up) } else { 0.0 },
        if pitch_deg > 0.0 { map(pitch_deg, down) } else { 0.0 },
        if yaw_deg > 0.0 { map(yaw_deg, left) } else { 0.0 },
        if yaw_deg < 0.0 { map(yaw_deg, right) } else { 0.0 },
    ]
}
