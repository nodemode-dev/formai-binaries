mod edit;
mod graph;
mod links;
mod manage;
mod region;
mod store;
mod stroke;
mod sym;

use frg_core::{Document, Mesh};
use glam::{Mat4, Vec3};

pub use edit::{reset, scale, smooth};
pub use manage::{duplicate, from_expression, list, mirror, remove, rename, Baked, Copied, MeshInfo, MirrorSpec, MirrorStats, MorphInfo, Removed};
pub use stroke::{stroke, Brush, Falloff, Mode};
pub use sym::{estimate_plane, Sym};

#[derive(Debug, Clone)]
pub struct Fail {
    pub code: &'static str,
    pub message: String,
}

impl Fail {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Fail { code, message: message.into() }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Change {
    pub changed: usize,
    pub max_change: f32,
}

pub(crate) fn mesh_of(doc: &Document, mesh: usize) -> Result<&Mesh, Fail> {
    doc.meshes.get(mesh).ok_or_else(|| Fail::new("no_mesh", format!("mesh {mesh} does not exist")))
}

pub(crate) fn slot(doc: &Document, mesh: usize, name: &str) -> Result<usize, Fail> {
    mesh_of(doc, mesh)?.morphs.iter().position(|m| m.name == name).ok_or_else(|| Fail::new("no_morph", format!("mesh {mesh} has no morph named {name}")))
}

pub(crate) fn group(doc: &Document, mesh: usize) -> Vec<usize> {
    let mut out = vec![mesh];
    for node in &doc.nodes {
        if node.meshes.contains(&mesh) {
            out.extend(node.meshes.iter().copied().filter(|m| *m < doc.meshes.len()));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

pub(crate) fn add_zero(doc: &mut Document, mesh: usize, name: &str) {
    let m = &mut doc.meshes[mesh];
    if m.morphs.iter().any(|x| x.name == name) {
        return;
    }
    let n = m.positions.len();
    m.morphs.push(frg_core::Morph { name: name.to_string(), positions: vec![[0.0; 3]; n], normals: Vec::new() });
    m.morph_weights.resize(m.morphs.len(), 0.0);
}

pub(crate) fn world_of(doc: &Document, mesh: usize) -> Mat4 {
    let Some(m) = doc.meshes.get(mesh) else { return Mat4::IDENTITY };
    if m.skinned() {
        return Mat4::IDENTITY;
    }
    let world = doc.world_matrices();
    doc.nodes.iter().enumerate().find(|(_, n)| n.meshes.contains(&mesh)).map_or(Mat4::IDENTITY, |(i, _)| world[i])
}

pub(crate) fn diagonal(positions: &[[f32; 3]]) -> (Vec3, Vec3, f32) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for p in positions {
        let v = Vec3::from(*p);
        lo = lo.min(v);
        hi = hi.max(v);
    }
    if positions.is_empty() {
        return (Vec3::ZERO, Vec3::ZERO, 0.0);
    }
    (lo, hi, lo.distance(hi))
}
