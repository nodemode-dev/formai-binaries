use frg_core::{Document, Material, Mesh, Morph, Node, SkinSet};
use glam::{Mat4, Vec3};
use serde_json::{json, Value};

use crate::state::{head_region, state, store, Part};

pub const NAME: &str = "tongue_synth";
const RINGS: usize = 6;
const SIDES: usize = 8;
const SCALE: [f32; RINGS] = [0.75, 0.95, 1.0, 0.95, 0.75, 0.4];
const WIDTH: f32 = 0.42;
const THICK: f32 = 0.45;
const OUT: f32 = 0.55;
const DROOP: f32 = 0.15;
const PAD: f32 = 0.15;
const TIP: f32 = 0.03;
const TONGUE_COLOR: [f32; 4] = [0.80, 0.33, 0.38, 1.0];

pub fn synthesize(doc: &mut Document) -> Result<Value, String> {
    let s = state(doc);
    let sk = doc.skeleton.as_ref().ok_or("the model has no skeleton, build the face rig first")?;
    let mut idx = [0usize; 4];
    let mut at = [Vec3::ZERO; 4];
    for (k, slot) in idx.iter_mut().enumerate() {
        let name = format!("tongue_0{}", k + 1);
        let j = sk.joints.iter().position(|j| j.name == name).ok_or("the face rig has no tongue joints: run face.build with tier standard or full first")?;
        *slot = j;
        at[k] = Mat4::from_cols_array(&sk.joints[j].inverse_bind).inverse().w_axis.truncate();
    }
    let g = |n: &str| s.landmarks.get(n).map(|l| Vec3::from(l.p));
    let mouth_w = match (g("mouth_l"), g("mouth_r")) {
        (Some(a), Some(b)) => a.distance(b),
        _ => return Err("mouth_l and mouth_r are missing: run face.landmarks first".into()),
    };
    let chain = at[3] - at[0];
    let len = chain.length();
    if len < 1e-6 || mouth_w < 1e-6 {
        return Err("the tongue joints or the mouth have no size".into());
    }
    let axis = chain / len;
    let up0 = if axis.dot(Vec3::Y).abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let side = axis.cross(up0).normalize();
    let up = side.cross(axis).normalize();
    let start = at[0] - axis * (PAD * len);
    let span = len * (1.0 + 2.0 * PAD);
    let width = WIDTH * mouth_w;
    let thick = THICK * width;

    let mut pos: Vec<Vec3> = Vec::new();
    let mut uv: Vec<[f32; 2]> = Vec::new();
    for (k, sc) in SCALE.iter().enumerate() {
        let t = k as f32 / (RINGS - 1) as f32;
        let c = start + axis * (span * t);
        for i in 0..SIDES {
            let a = std::f32::consts::TAU * i as f32 / SIDES as f32;
            let (sn, cs) = a.sin_cos();
            let flat = if sn < 0.0 { 0.8 } else { 1.0 };
            pos.push(c + side * (cs * width * 0.5 * sc) + up * (sn * thick * 0.5 * sc * flat));
            uv.push([t, i as f32 / SIDES as f32]);
        }
    }
    let back = pos.len() as u32;
    pos.push(start - axis * (TIP * span));
    uv.push([0.0, 0.5]);
    pos.push(start + axis * (span * (1.0 + TIP)));
    uv.push([1.0, 0.5]);
    let tip = back + 1;

    let mut tris: Vec<[u32; 3]> = Vec::new();
    let ring = |k: usize, i: usize| (k * SIDES + i % SIDES) as u32;
    for k in 0..RINGS - 1 {
        for i in 0..SIDES {
            let (a, b, c, d) = (ring(k, i), ring(k, i + 1), ring(k + 1, i), ring(k + 1, i + 1));
            tris.push([a, c, b]);
            tris.push([b, c, d]);
        }
    }
    for i in 0..SIDES {
        tris.push([back, ring(0, i), ring(0, i + 1)]);
        tris.push([tip, ring(RINGS - 1, i + 1), ring(RINGS - 1, i)]);
    }
    for t in tris.iter_mut() {
        let (p0, p1, p2) = (pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]);
        let c = (p0 + p1 + p2) / 3.0;
        let q = start + axis * ((c - start).dot(axis)).clamp(0.0, span);
        if (p1 - p0).cross(p2 - p0).dot(c - q) < 0.0 {
            t.swap(1, 2);
        }
    }

    let mut joints: Vec<[u16; 4]> = Vec::new();
    let mut weights: Vec<[f32; 4]> = Vec::new();
    let mut delta: Vec<[f32; 3]> = Vec::new();
    let out = OUT * mouth_w;
    for p in &pos {
        let u = ((*p - at[0]).dot(axis) / len * 3.0).clamp(0.0, 3.0);
        let a = (u.floor() as usize).min(2);
        let f = u - a as f32;
        joints.push([idx[a] as u16, idx[a + 1] as u16, 0, 0]);
        weights.push([1.0 - f, f, 0.0, 0.0]);
        let v = ((*p - start).dot(axis) / span).clamp(0.0, 1.0);
        delta.push((axis * (out * v.powf(1.5)) - up * (DROOP * out * v * v)).to_array());
    }

    let material = match doc.materials.iter().position(|m| m.name == NAME) {
        Some(i) => i,
        None => {
            doc.materials.push(Material { name: NAME.into(), base_color: TONGUE_COLOR, ..Material::default() });
            doc.materials.len() - 1
        }
    };
    let mut mesh = Mesh {
        name: NAME.into(),
        positions: pos.iter().map(|p| p.to_array()).collect(),
        normals: Vec::new(),
        uvs: uv,
        indices: tris.iter().flatten().copied().collect(),
        material: Some(material),
        skin: vec![SkinSet { joints, weights }],
        morphs: vec![Morph { name: "tongueOut".into(), positions: delta, normals: Vec::new() }],
        morph_weights: vec![0.0],
    };
    mesh.compute_normals();

    let existing = doc.meshes.iter().position(|m| m.name == NAME);
    let mi = match existing {
        Some(i) => {
            doc.meshes[i] = mesh;
            i
        }
        None => {
            let carrier = head_region(doc).and_then(|h| h.meshes.first().copied()).and_then(|m0| doc.nodes.iter().position(|n| n.meshes.contains(&m0)));
            let mi = doc.meshes.len();
            doc.meshes.push(mesh);
            let mut node = Node { name: NAME.into(), meshes: vec![mi], skinned: true, ..Node::default() };
            if let Some(c) = carrier {
                let src = &doc.nodes[c];
                node.parent = src.parent;
                node.translation = src.translation;
                node.rotation = src.rotation;
                node.scale = src.scale;
            }
            let parent = node.parent;
            doc.nodes.push(node);
            if let Some(p) = parent {
                let ni = doc.nodes.len() - 1;
                doc.nodes[p].children.push(ni);
            }
            mi
        }
    };

    let mut s = state(doc);
    s.parts.retain(|p| p.mesh != mi);
    s.parts.push(Part { mesh: mi, component: None, role: "tongue".into(), auto: true });
    store(doc, &s);
    doc.dirty = true;
    Ok(json!({
        "mesh": mi,
        "name": NAME,
        "replaced": existing.is_some(),
        "vertices": doc.meshes[mi].positions.len(),
        "triangles": doc.meshes[mi].indices.len() / 3,
        "joints": ["tongue_01", "tongue_02", "tongue_03", "tongue_04"],
        "length_mm": span * 1000.0 * doc.units.metres_per_unit,
        "width_mm": width * 1000.0 * doc.units.metres_per_unit,
        "out_mm": out * 1000.0 * doc.units.metres_per_unit,
    }))
}
