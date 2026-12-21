use frg_core::SkinSet;
use glam::{Mat4, Quat, Vec3};
use serde_json::{json, Value};

use crate::character::{Character, Part};
use crate::glb::{finite, Gltf, ARRAY_BUFFER, ELEMENT_ARRAY_BUFFER};

pub const GENERATOR: &str = "form3d form3d-export";

/// Which skin palette a GLB's standard attributes carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Palette {
    /// Every full skin set as `JOINTS_n` and `WEIGHTS_n`; the four-influence palette, where a part has one, as the
    /// application attributes `_JOINTS_REDUCED` and `_WEIGHTS_REDUCED`.
    #[default]
    Full,
    /// Only the four-influence palette, as `JOINTS_0` and `WEIGHTS_0`, for engines that read one set.
    Reduced,
}

/// How a GLB is written: the palette, and the size below which a morph delta counts as zero (metres; the default
/// zeroes sub-micrometre noise so morph targets stay sparse).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlbOptions {
    pub palette: Palette,
    pub morph_epsilon: f32,
    pub morphs: bool,
}

impl Default for GlbOptions {
    fn default() -> Self {
        GlbOptions { palette: Palette::Full, morph_epsilon: 1e-6, morphs: true }
    }
}

/// Each vertex's influences merged over every set (a joint named twice is added once), zero and negative weights
/// dropped, the largest first and normalised to sum to one; a vertex with none goes wholly to joint 0.
pub fn influences(sets: &[SkinSet], vertex: usize) -> Vec<(u16, f32)> {
    let mut out: Vec<(u16, f32)> = Vec::new();
    for set in sets {
        let (Some(j), Some(w)) = (set.joints.get(vertex), set.weights.get(vertex)) else { continue };
        for k in 0..4 {
            let wk = finite(w[k]);
            if wk <= 0.0 {
                continue;
            }
            match out.iter_mut().find(|(jj, _)| *jj == j[k]) {
                Some(e) => e.1 += wk,
                None => out.push((j[k], wk)),
            }
        }
    }
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let total: f32 = out.iter().map(|e| e.1).sum();
    if total <= 0.0 {
        return vec![(0, 1.0)];
    }
    for e in out.iter_mut() {
        e.1 /= total;
    }
    out
}

/// Influences packed into `sets` four-wide sets (enough for the vertex with most), unused slots joint 0 weight 0.
pub fn pack(lists: &[Vec<(u16, f32)>], sets: usize) -> Vec<SkinSet> {
    let need = lists.iter().map(|l| l.len().div_ceil(4)).max().unwrap_or(1).max(sets).max(1);
    let mut out = vec![SkinSet { joints: Vec::with_capacity(lists.len()), weights: Vec::with_capacity(lists.len()) }; need];
    for list in lists {
        for (s, set) in out.iter_mut().enumerate() {
            let mut j = [0u16; 4];
            let mut w = [0.0f32; 4];
            for k in 0..4 {
                if let Some((jj, ww)) = list.get(s * 4 + k) {
                    j[k] = *jj;
                    w[k] = *ww;
                }
            }
            set.joints.push(j);
            set.weights.push(w);
        }
    }
    out
}

/// The four largest influences renormalised: the palette a part without a reduced set gets under `Palette::Reduced`.
pub fn largest_four(list: &[(u16, f32)]) -> Vec<(u16, f32)> {
    let mut l: Vec<(u16, f32)> = list.iter().take(4).copied().collect();
    let total: f32 = l.iter().map(|e| e.1).sum();
    if total > 0.0 {
        for e in l.iter_mut() {
            e.1 /= total;
        }
    }
    l
}

fn trs(m: &Mat4) -> (Vec3, Quat, Vec3) {
    let (s, r, t) = m.to_scale_rotation_translation();
    (t, r.normalize(), s)
}

fn node_trs(node: &mut Value, t: Vec3, r: Quat, s: Vec3) {
    if t.length_squared() > 0.0 {
        node["translation"] = json!(t.to_array().map(finite));
    }
    if (r.x, r.y, r.z) != (0.0, 0.0, 0.0) {
        node["rotation"] = json!(r.to_array().map(finite));
    }
    if (s - Vec3::ONE).abs().max_element() > 1e-7 {
        node["scale"] = json!(s.to_array().map(finite));
    }
}

/// Writes the skeleton as nodes (posed by `c.pose` when given) and one skin; returns the joint nodes and the skin.
pub(crate) fn skeleton(g: &mut Gltf, c: &Character) -> (Vec<usize>, usize) {
    let first = g.nodes.len();
    for (i, j) in c.joints.iter().enumerate() {
        let (t, r, s) = match c.pose.as_ref().and_then(|p| p.get(i)) {
            Some(m) => trs(m),
            None => (j.translation, j.rotation, j.scale),
        };
        let mut node = json!({ "name": j.name });
        node_trs(&mut node, t, r, s);
        g.push_node(node);
    }
    let nodes: Vec<usize> = (0..c.joints.len()).map(|i| first + i).collect();
    for (i, j) in c.joints.iter().enumerate() {
        match j.parent {
            Some(p) => {
                let entry = &mut g.nodes[nodes[p]];
                if entry.get("children").is_none() {
                    entry["children"] = json!([]);
                }
                if let Some(list) = entry["children"].as_array_mut() {
                    list.push(json!(nodes[i]));
                }
            }
            None => g.scene_nodes.push(nodes[i]),
        }
    }
    let ibm: Vec<f32> = c
        .joints
        .iter()
        .flat_map(|j| {
            let mut m = j.inverse_bind.to_cols_array();
            (m[3], m[7], m[11], m[15]) = (0.0, 0.0, 0.0, 1.0);
            m
        })
        .collect();
    let acc = g.floats(&ibm, 16, None, false);
    let roots: Vec<usize> = c.joints.iter().enumerate().filter(|(_, j)| j.parent.is_none()).map(|(i, _)| nodes[i]).collect();
    let mut skin = json!({ "joints": nodes, "inverseBindMatrices": acc, "name": format!("{} skeleton", c.name) });
    if roots.len() == 1 {
        skin["skeleton"] = json!(roots[0]);
    }
    g.skins.push(skin);
    (nodes, g.skins.len() - 1)
}

fn skin_attributes(g: &mut Gltf, attrs: &mut serde_json::Map<String, Value>, sets: &[SkinSet], prefix: (&str, &str)) {
    for (k, set) in sets.iter().enumerate() {
        let joints: Vec<u32> = set.joints.iter().flat_map(|j| j.map(|x| x as u32)).collect();
        let weights: Vec<f32> = set.weights.iter().flatten().copied().collect();
        let ja = g.uints(&joints, 4, Some(ARRAY_BUFFER), true);
        let wa = g.floats(&weights, 4, Some(ARRAY_BUFFER), false);
        let suffix = if prefix.0.starts_with('_') && sets.len() == 1 { String::new() } else { format!("_{k}") };
        attrs.insert(format!("{}{suffix}", prefix.0), json!(ja));
        attrs.insert(format!("{}{suffix}", prefix.1), json!(wa));
    }
}

/// Writes one part as a mesh and a skinned node; returns the node.
pub(crate) fn part(g: &mut Gltf, c: &Character, index: usize, p: &Part, skin: usize, materials: &[usize], o: &GlbOptions) -> Result<usize, String> {
    let m = &p.mesh;
    let n = m.positions.len();
    let mut attrs = serde_json::Map::new();
    let pos: Vec<f32> = m.positions.iter().flatten().copied().collect();
    attrs.insert("POSITION".into(), json!(g.floats(&pos, 3, Some(ARRAY_BUFFER), true)));
    let normals: Vec<[f32; 3]> = if m.normals.len() == n {
        m.normals.iter().map(|v| Vec3::from(*v).try_normalize().unwrap_or(Vec3::Y).to_array()).collect()
    } else {
        let mut copy = m.clone();
        copy.compute_normals();
        copy.normals
    };
    let nrm: Vec<f32> = normals.iter().flatten().copied().collect();
    attrs.insert("NORMAL".into(), json!(g.floats(&nrm, 3, Some(ARRAY_BUFFER), false)));
    if m.uvs.len() == n && n > 0 {
        let uv: Vec<f32> = m.uvs.iter().flatten().copied().collect();
        attrs.insert("TEXCOORD_0".into(), json!(g.floats(&uv, 2, Some(ARRAY_BUFFER), false)));
    }
    if let Some(colors) = &p.colors {
        let col: Vec<f32> = colors.iter().flat_map(|c| c.map(|v| finite(v).clamp(0.0, 1.0))).collect();
        attrs.insert("COLOR_0".into(), json!(g.floats(&col, 4, Some(ARRAY_BUFFER), false)));
    }
    let full: Vec<Vec<(u16, f32)>> = (0..n).map(|v| influences(&m.skin, v)).collect();
    let reduced: Option<Vec<Vec<(u16, f32)>>> = p.reduced.as_ref().map(|r| (0..n).map(|v| influences(std::slice::from_ref(r), v)).collect());
    match o.palette {
        Palette::Full => {
            skin_attributes(g, &mut attrs, &pack(&full, m.skin.len()), ("JOINTS", "WEIGHTS"));
            if let Some(r) = &reduced {
                skin_attributes(g, &mut attrs, &pack(r, 1), ("_JOINTS_REDUCED", "_WEIGHTS_REDUCED"));
            }
        }
        Palette::Reduced => {
            let four: Vec<Vec<(u16, f32)>> = match &reduced {
                Some(r) => r.iter().map(|l| largest_four(l)).collect(),
                None => full.iter().map(|l| largest_four(l)).collect(),
            };
            skin_attributes(g, &mut attrs, &pack(&four, 1)[..1], ("JOINTS", "WEIGHTS"));
        }
    }
    let idx = g.uints(&m.indices, 1, Some(ELEMENT_ARRAY_BUFFER), false);
    let mut prim = json!({ "attributes": Value::Object(attrs), "indices": idx, "mode": 4 });
    if let Some(s) = p.surface {
        prim["material"] = json!(materials[s]);
    }
    let mut mesh = json!({ "name": m.name });
    if o.morphs && !m.morphs.is_empty() {
        let eps2 = o.morph_epsilon.max(0.0) * o.morph_epsilon.max(0.0);
        let mut targets = Vec::with_capacity(m.morphs.len());
        let mut names = Vec::with_capacity(m.morphs.len());
        for morph in &m.morphs {
            let mut indices = Vec::new();
            let mut values = Vec::new();
            for (v, d) in morph.positions.iter().enumerate() {
                let d = Vec3::from(*d);
                if d.is_finite() && d.length_squared() > eps2 {
                    indices.push(v as u32);
                    values.push(d.to_array());
                }
            }
            targets.push(json!({ "POSITION": g.sparse_vec3(n, &indices, &values) }));
            names.push(json!(morph.name));
        }
        prim["targets"] = json!(targets);
        let weights: Vec<f32> = match c.morph_weights.get(index).and_then(|w| w.as_ref()) {
            Some(w) => (0..m.morphs.len()).map(|k| finite(w.get(k).copied().unwrap_or(0.0))).collect(),
            None => (0..m.morphs.len()).map(|k| finite(m.morph_weights.get(k).copied().unwrap_or(0.0))).collect(),
        };
        mesh["weights"] = json!(weights);
        mesh["extras"] = json!({ "targetNames": names });
    }
    mesh["primitives"] = json!([prim]);
    g.meshes.push(mesh);
    let node = g.push_node(json!({ "name": m.name, "mesh": g.meshes.len() - 1, "skin": skin }));
    g.scene_nodes.push(node);
    Ok(node)
}

/// Writes the character's skeleton, surfaces and parts into `g`; returns the joint nodes.
pub(crate) fn build(g: &mut Gltf, c: &Character, o: &GlbOptions) -> Result<Vec<usize>, String> {
    c.check()?;
    let (nodes, skin) = skeleton(g, c);
    let mut materials = Vec::with_capacity(c.surfaces.len());
    for s in &c.surfaces {
        materials.push(s.write(g)?);
    }
    for (i, p) in c.parts.iter().enumerate() {
        part(g, c, i, p, skin, &materials, o)?;
    }
    g.extras.insert("form3d".into(), json!({ "palette": match o.palette { Palette::Full => "full", Palette::Reduced => "reduced" }, "morph_epsilon_m": o.morph_epsilon }));
    Ok(nodes)
}

/// A rigged GLB of a character at rest or in its pose: the skeleton as nodes with one skin, every part a skinned
/// mesh with its full skin sets (and reduced palette) or the reduced palette alone, sparse morph targets with their
/// names, vertex colours and PBR materials.
pub fn rigged(c: &Character, o: &GlbOptions) -> Result<Vec<u8>, String> {
    let mut g = Gltf::new();
    build(&mut g, c, o)?;
    Ok(g.finish(GENERATOR))
}
