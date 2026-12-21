use frg_core::{Document, Mesh, SkinSet};
use glam::{Mat4, Quat, Vec3};

use crate::surface::Surface;

/// One joint of an exported skeleton: its name, parent, local rest transform and inverse bind matrix.
#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub name: String,
    pub parent: Option<usize>,
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    pub inverse_bind: Mat4,
}

impl Joint {
    pub fn local(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

/// A mesh to export, in bind space (metres, Y up): its skin sets index the character's joints. `colors` are linear
/// RGBA per vertex, `surface` an index into the character's surfaces, `reduced` the four-influence palette
/// (frg-weights' `four::reduce`) when the full sets have more.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Part {
    pub mesh: Mesh,
    pub colors: Option<Vec<[f32; 4]>>,
    pub surface: Option<usize>,
    pub reduced: Option<SkinSet>,
}

/// A character to export: a skeleton, the parts skinned to it, their surfaces, and an optional pose as each
/// joint's local matrix (rest when none) with morph weights per part.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Character {
    pub name: String,
    pub joints: Vec<Joint>,
    pub parts: Vec<Part>,
    pub surfaces: Vec<Surface>,
    pub pose: Option<Vec<Mat4>>,
    pub morph_weights: Vec<Option<Vec<f32>>>,
}

impl Character {
    /// The skeleton and meshes of a rigged frg-core document (for instance `frg_body::BodyModel::rigged`, with
    /// frg-facesolve's morph targets written into it): joints in skeleton order with their nodes' rest transforms
    /// and inverse binds, every mesh a part with its skin sets, morphs and weights.
    pub fn from_document(doc: &Document) -> Result<Character, String> {
        let skeleton = doc.skeleton.as_ref().ok_or("the document has no skeleton")?;
        let mut joints = Vec::with_capacity(skeleton.joints.len());
        for (i, j) in skeleton.joints.iter().enumerate() {
            let node = doc.nodes.get(j.node).ok_or_else(|| format!("joint {} names node {}, which does not exist", j.name, j.node))?;
            if j.parent.is_some_and(|p| p >= i) {
                return Err(format!("joint {} comes before its parent", j.name));
            }
            joints.push(Joint {
                name: j.name.clone(),
                parent: j.parent,
                translation: Vec3::from(node.translation),
                rotation: Quat::from_array(node.rotation).normalize(),
                scale: Vec3::from(node.scale),
                inverse_bind: Mat4::from_cols_array(&j.inverse_bind),
            });
        }
        let parts: Vec<Part> = doc.meshes.iter().map(|m| Part { mesh: m.clone(), ..Default::default() }).collect();
        let morph_weights = doc.meshes.iter().map(|m| (!m.morph_weights.is_empty()).then(|| m.morph_weights.clone())).collect();
        Ok(Character { name: doc.name.clone(), joints, parts, surfaces: Vec::new(), pose: None, morph_weights })
    }

    pub fn joint(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|j| j.name == name)
    }

    /// Each joint's world matrix at bind (the inverse of its inverse bind), the frame `frg_mouth::Placement` and
    /// other rigid attachments are placed in.
    pub fn bind_world(&self) -> Vec<Mat4> {
        self.joints.iter().map(|j| j.inverse_bind.inverse()).collect()
    }

    /// World matrices of the skeleton for local matrices per joint (the rest when `locals` is shorter).
    pub fn world(&self, locals: &[Mat4]) -> Vec<Mat4> {
        let mut out: Vec<Mat4> = Vec::with_capacity(self.joints.len());
        for (i, j) in self.joints.iter().enumerate() {
            let l = locals.get(i).copied().unwrap_or_else(|| j.local());
            let w = match j.parent {
                Some(p) => out[p] * l,
                None => l,
            };
            out.push(w);
        }
        out
    }

    pub fn add_surface(&mut self, surface: Surface) -> usize {
        self.surfaces.push(surface);
        self.surfaces.len() - 1
    }

    pub fn add_part(&mut self, part: Part) -> usize {
        self.parts.push(part);
        self.morph_weights.push(None);
        self.parts.len() - 1
    }

    /// Checks every part against the skeleton: per-vertex arrays of the vertex count, indices in range, joint
    /// indices in range, morphs of the vertex count.
    pub fn check(&self) -> Result<(), String> {
        let joints = self.joints.len();
        if joints == 0 {
            return Err("the character has no joints".into());
        }
        if let Some(pose) = &self.pose {
            if pose.len() != joints {
                return Err(format!("a pose of {} joints for a skeleton of {joints}", pose.len()));
            }
        }
        for p in &self.parts {
            let m = &p.mesh;
            let n = m.positions.len();
            let bad = |what: &str, len: usize| format!("part {}: {len} {what} for {n} vertices", m.name);
            if !m.normals.is_empty() && m.normals.len() != n {
                return Err(bad("normals", m.normals.len()));
            }
            if !m.uvs.is_empty() && m.uvs.len() != n {
                return Err(bad("texture coordinates", m.uvs.len()));
            }
            if let Some(c) = &p.colors {
                if c.len() != n {
                    return Err(bad("colours", c.len()));
                }
            }
            if m.indices.len() % 3 != 0 || m.indices.iter().any(|i| *i as usize >= n) {
                return Err(format!("part {}: its indices are not whole triangles within its vertices", m.name));
            }
            for set in m.skin.iter().chain(p.reduced.iter()) {
                if set.joints.len() != n || set.weights.len() != n {
                    return Err(bad("skin entries", set.joints.len()));
                }
                if set.joints.iter().flatten().any(|j| *j as usize >= joints) {
                    return Err(format!("part {}: a skin names a joint past the {joints} joints", m.name));
                }
            }
            for morph in &m.morphs {
                if morph.positions.len() != n {
                    return Err(format!("part {}: morph {} has {} deltas for {n} vertices", m.name, morph.name, morph.positions.len()));
                }
            }
            if let Some(s) = p.surface {
                if s >= self.surfaces.len() {
                    return Err(format!("part {}: surface {s} does not exist", m.name));
                }
            }
        }
        Ok(())
    }
}

/// A rigid part: a mesh given in its own frame, carried into bind space by `to_bind` and skinned wholly to `joint`,
/// so it follows that joint exactly (teeth on the head or jaw, an accessory on a bone).
pub fn rigid(name: &str, positions: &[[f32; 3]], normals: &[[f32; 3]], indices: &[u32], to_bind: Mat4, joint: u16) -> Mesh {
    let normal = Mat4::from_mat3(glam::Mat3::from_mat4(to_bind).inverse().transpose());
    let n = positions.len();
    Mesh {
        name: name.into(),
        positions: positions.iter().map(|p| to_bind.transform_point3(Vec3::from(*p)).to_array()).collect(),
        normals: normals.iter().map(|v| normal.transform_vector3(Vec3::from(*v)).normalize_or_zero().to_array()).collect(),
        indices: indices.to_vec(),
        skin: vec![SkinSet { joints: vec![[joint, 0, 0, 0]; n], weights: vec![[1.0, 0.0, 0.0, 0.0]; n] }],
        ..Default::default()
    }
}
