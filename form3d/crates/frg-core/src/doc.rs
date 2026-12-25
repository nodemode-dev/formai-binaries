use std::collections::HashSet;

use glam::{Mat4, Quat, Vec3};
use serde_json::Value;

use crate::{Mat, Mesh};

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub name: String,
    pub mime: String,
    pub bytes: std::sync::Arc<Vec<u8>>,
}

/// How a surface covers what is behind it. `Auto` leaves it to the writer: blended where `base_color`'s alpha is
/// below 1, opaque otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlphaMode {
    #[default]
    Auto,
    Opaque,
    Mask,
    Blend,
}

/// A surface in glTF 2.0's metallic-roughness terms. `metallic`, `roughness`, `normal_scale` and
/// `occlusion_strength` multiply their textures where there is one, so a reader sets them from the file and a writer
/// writes them as they are.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub name: String,
    pub base_color: [f32; 4],
    pub emissive: [f32; 3],
    pub base_tex: Option<usize>,
    pub normal_tex: Option<usize>,
    pub emissive_tex: Option<usize>,
    pub occlusion_tex: Option<usize>,
    pub metal_rough_tex: Option<usize>,
    pub specular_color_tex: Option<usize>,
    pub metallic: f32,
    pub roughness: f32,
    pub normal_scale: f32,
    pub occlusion_strength: f32,
    pub alpha_mode: AlphaMode,
    /// The alpha below which `AlphaMode::Mask` leaves a surface out.
    pub alpha_cutoff: f32,
    pub double_sided: bool,
}

impl Default for Material {
    fn default() -> Self {
        Material {
            name: String::new(),
            base_color: [0.8, 0.8, 0.8, 1.0],
            emissive: [0.0; 3],
            base_tex: None,
            normal_tex: None,
            emissive_tex: None,
            occlusion_tex: None,
            metal_rough_tex: None,
            specular_color_tex: None,
            metallic: 0.0,
            roughness: 0.8,
            normal_scale: 1.0,
            occlusion_strength: 1.0,
            alpha_mode: AlphaMode::Auto,
            alpha_cutoff: 0.5,
            double_sided: false,
        }
    }
}

impl Material {
    pub fn texture_slots(&self) -> [(&'static str, Option<usize>); 5] {
        [("base_color", self.base_tex), ("normal", self.normal_tex), ("emissive", self.emissive_tex), ("occlusion", self.occlusion_tex), ("metallic_roughness", self.metal_rough_tex)]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub meshes: Vec<usize>,
    pub skinned: bool,
}

impl Default for Node {
    fn default() -> Self {
        Node { name: String::new(), parent: None, children: Vec::new(), translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3], meshes: Vec::new(), skinned: false }
    }
}

impl Node {
    pub fn local_matrix(&self) -> Mat4 {
        let q = Quat::from_array(self.rotation);
        let q = if q.length_squared() > 0.0 { q.normalize() } else { Quat::IDENTITY };
        Mat4::from_scale_rotation_translation(Vec3::from(self.scale), q, Vec3::from(self.translation))
    }

    pub fn set_matrix(&mut self, m: Mat4) {
        let (s, r, t) = m.to_scale_rotation_translation();
        self.scale = s.to_array();
        self.rotation = r.to_array();
        self.translation = t.to_array();
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub name: String,
    pub node: usize,
    pub parent: Option<usize>,
    pub inverse_bind: Mat,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Skeleton {
    pub joints: Vec<Joint>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Units {
    pub name: String,
    pub metres_per_unit: f32,
    pub source: String,
}

impl Default for Units {
    fn default() -> Self {
        Units { name: "m".into(), metres_per_unit: 1.0, source: "default".into() }
    }
}

impl Units {
    pub const NAMES: [&'static str; 5] = ["m", "cm", "mm", "in", "ft"];

    pub fn factor_of(name: &str) -> Option<f32> {
        match name {
            "m" => Some(1.0),
            "cm" => Some(0.01),
            "mm" => Some(0.001),
            "in" => Some(0.0254),
            "ft" => Some(0.3048),
            _ => None,
        }
    }

    pub fn named(name: &str, source: &str) -> Option<Units> {
        Units::factor_of(name).map(|f| Units { name: name.to_string(), metres_per_unit: f, source: source.to_string() })
    }

    pub fn custom(metres_per_unit: f32, source: &str) -> Units {
        let name = Units::NAMES.iter().find(|n| Units::factor_of(n).is_some_and(|f| (f - metres_per_unit).abs() <= 1e-6 * f)).map_or("custom", |n| *n);
        Units { name: name.to_string(), metres_per_unit, source: source.to_string() }
    }

    pub fn detect(extent: f32) -> Units {
        let name = if extent >= 400.0 {
            "mm"
        } else if extent >= 12.0 {
            "cm"
        } else {
            "m"
        };
        Units::named(name, "detected").unwrap_or_default()
    }

    pub fn state(&self) -> serde_json::Value {
        serde_json::json!({"name": self.name, "metres_per_unit": self.metres_per_unit, "source": self.source})
    }

    pub fn from_state(v: &serde_json::Value) -> Option<Units> {
        let f = v.get("metres_per_unit").and_then(serde_json::Value::as_f64).filter(|f| f.is_finite() && *f > 0.0)? as f32;
        let name = v.get("name").and_then(serde_json::Value::as_str).filter(|n| Units::factor_of(n).is_some() || *n == "custom").unwrap_or("custom");
        let source = v.get("source").and_then(serde_json::Value::as_str).filter(|s| ["default", "declared", "detected", "user"].contains(s)).unwrap_or("user");
        Some(Units { name: name.to_string(), metres_per_unit: f, source: source.to_string() })
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Document {
    pub name: String,
    pub path: Option<String>,
    pub source_format: Option<String>,
    pub dirty: bool,
    pub materials: Vec<Material>,
    pub images: Vec<Image>,
    pub meshes: Vec<Mesh>,
    pub nodes: Vec<Node>,
    pub skeleton: Option<Skeleton>,
    pub warnings: Vec<String>,
    pub rig: crate::Rig,
    pub clips: Vec<crate::Clip>,
    pub skin_locks: Vec<usize>,
    pub units: Units,
    pub ext: std::collections::BTreeMap<String, serde_json::Value>,
}

fn repeat_links(list: &mut Vec<Value>, mesh: &str, of: usize, at: usize) {
    let more: Vec<Value> = list.iter().filter(|r| r.pointer(mesh).and_then(Value::as_u64) == Some(of as u64)).cloned().collect();
    for mut link in more {
        if let Some(m) = link.pointer_mut(mesh) {
            *m = at.into();
        }
        if let Some(id) = link.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()).map(|s| format!("{s}.{at}")) {
            link["id"] = id.into();
        }
        list.push(link);
    }
}

impl Document {
    pub fn extent(&self) -> f32 {
        if let Some(sk) = self.skeleton.as_ref().filter(|s| s.joints.len() >= 2) {
            let world = self.world_matrices();
            let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for j in &sk.joints {
                if let Some(m) = world.get(j.node) {
                    let p = m.w_axis.truncate();
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
            let e = (hi - lo).max_element();
            if e.is_finite() && e > 0.0 {
                return e;
            }
        }
        self.bounds().map_or(0.0, |b| (0..3).map(|i| b.max[i] - b.min[i]).fold(0.0, f32::max))
    }

    pub fn detect_units(&mut self) {
        self.units = Units::detect(self.extent());
    }

    pub fn is_empty(&self) -> bool {
        self.meshes.is_empty() && self.nodes.is_empty()
    }

    pub fn roots(&self) -> Vec<usize> {
        self.nodes.iter().enumerate().filter(|(_, n)| n.parent.is_none()).map(|(i, _)| i).collect()
    }

    pub fn world_matrices(&self) -> Vec<Mat4> {
        let mut out: Vec<Option<Mat4>> = vec![None; self.nodes.len()];
        for start in 0..self.nodes.len() {
            let mut chain = Vec::new();
            let mut at = Some(start);
            while let Some(i) = at {
                if out[i].is_some() || chain.len() > self.nodes.len() {
                    break;
                }
                chain.push(i);
                at = self.nodes[i].parent;
            }
            for i in chain.into_iter().rev() {
                let up = self.nodes[i].parent.and_then(|p| out[p]).unwrap_or(Mat4::IDENTITY);
                out[i] = Some(up * self.nodes[i].local_matrix());
            }
        }
        out.into_iter().map(|m| m.unwrap_or(Mat4::IDENTITY)).collect()
    }

    /// Gives every further node that uses an unskinned mesh a copy of its own, so that each such mesh has one place in
    /// the world and can be moved into it. Copies go to the end of `meshes` under new names; the morph tracks,
    /// expressions and morph drivers of the mesh are repeated for them.
    pub fn separate_meshes(&mut self) {
        let mut names: HashSet<String> = self.meshes.iter().map(|m| m.name.clone()).collect();
        let mut used = vec![false; self.meshes.len()];
        for ni in 0..self.nodes.len() {
            for slot in 0..self.nodes[ni].meshes.len() {
                let mi = self.nodes[ni].meshes[slot];
                let Some(seen) = used.get_mut(mi).filter(|_| !self.meshes[mi].skinned()) else { continue };
                if !std::mem::replace(seen, true) {
                    continue;
                }
                let at = self.meshes.len();
                let mut copy = self.meshes[mi].clone();
                copy.name = (2..).map(|k| format!("{}_{k}", copy.name)).find(|n| !names.contains(n)).unwrap_or_default();
                names.insert(copy.name.clone());
                self.meshes.push(copy);
                self.nodes[ni].meshes[slot] = at;
                self.repeat_morph_links(mi, at);
            }
        }
    }

    fn repeat_morph_links(&mut self, of: usize, at: usize) {
        for clip in self.clips.iter_mut() {
            let more: Vec<crate::MorphTrack> = clip.morphs.iter().filter(|t| t.mesh == of).map(|t| crate::MorphTrack { mesh: at, ..t.clone() }).collect();
            clip.morphs.extend(more);
        }
        for e in self.ext.get_mut("expressions").and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(binds) = e.get_mut("morphs").and_then(Value::as_array_mut) {
                repeat_links(binds, "/mesh", of, at);
            }
        }
        if let Some(drivers) = self.ext.get_mut("drive").and_then(|d| d.get_mut("drivers")).and_then(Value::as_array_mut) {
            repeat_links(drivers, "/target/morph/mesh", of, at);
        }
    }

    pub fn bounds(&self) -> Option<Bounds> {
        let world = self.world_matrices();
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        let mut grow = |p: Vec3| {
            min = min.min(p);
            max = max.max(p);
        };
        let mut placed = vec![false; self.meshes.len()];
        for (ni, node) in self.nodes.iter().enumerate() {
            for mi in &node.meshes {
                let Some(mesh) = self.meshes.get(*mi) else { continue };
                placed[*mi] = true;
                let m = if mesh.skinned() { Mat4::IDENTITY } else { world[ni] };
                mesh.positions.iter().for_each(|p| grow(m.transform_point3(Vec3::from(*p))));
            }
        }
        for (mi, mesh) in self.meshes.iter().enumerate() {
            if !placed[mi] {
                mesh.positions.iter().for_each(|p| grow(Vec3::from(*p)));
            }
        }
        if min.x > max.x {
            return None;
        }
        Some(Bounds { min: min.to_array(), max: max.to_array() })
    }

    pub fn validate(&self) -> Result<(), String> {
        for mesh in &self.meshes {
            mesh.valid()?;
        }
        let n = self.nodes.len();
        for node in &self.nodes {
            if node.parent.is_some_and(|p| p >= n) || node.children.iter().any(|c| *c >= n) || node.meshes.iter().any(|m| *m >= self.meshes.len()) {
                return Err(format!("node {} points outside the document", node.name));
            }
        }
        if let Some(skeleton) = &self.skeleton {
            let count = skeleton.joints.len();
            if skeleton.joints.iter().any(|j| j.node >= n || j.parent.is_some_and(|p| p >= count)) {
                return Err("a joint points outside the document".into());
            }
            for mesh in &self.meshes {
                if mesh.skin.iter().any(|s| s.joints.iter().any(|j| j.iter().any(|x| *x as usize >= count))) {
                    return Err(format!("mesh {} uses a joint the skeleton does not have", mesh.name));
                }
            }
        } else if self.meshes.iter().any(|m| m.skinned()) {
            return Err("a skinned mesh has no skeleton".into());
        }
        Ok(())
    }
}
