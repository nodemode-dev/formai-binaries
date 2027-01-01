//! Reads a whole character from bytes and works out its parts and joints. Bytes and values in and out; no I/O.

#![forbid(unsafe_code)]

mod build;
mod clips;
mod colour;
mod decimate;
mod fix;
mod flip;
mod gltf;
mod health;
mod joints;
mod material;
mod obj;
mod parts;
mod pose;
mod region;
mod settle;
mod space;
mod topo;
mod vrm;
mod words;

use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;

pub use colour::{colour_seams, uv_gaps, ColourSeams, Gap, Picture};
pub use decimate::reduce;
pub use fix::{fix, trim_hidden};
pub use health::{clothes_in_clips, health, health_with_pictures, ClipDepth, Finding, Level, GAME_TRIANGLES};
pub use joints::{match_joints, JointMap, JointMatch, HUMAN};
pub use parts::{guess_parts, guess_parts_with_pictures, Guess, Part};
pub use pose::{Pose, RestPose};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Glb,
    Gltf,
    Vrm,
    Obj,
}

impl Kind {
    pub fn of(file_name: &str, bytes: &[u8]) -> Option<Kind> {
        let end = file_name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
        match end.as_str() {
            "vrm" => Some(Kind::Vrm),
            "glb" => Some(Kind::Glb),
            "gltf" => Some(Kind::Gltf),
            "obj" => Some(Kind::Obj),
            _ if bytes.starts_with(b"glTF") => Some(Kind::Glb),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Up {
    Y,
    Z,
    X,
    NegY,
    NegZ,
    NegX,
}

impl Up {
    pub fn vector(self) -> [f32; 3] {
        match self {
            Up::X => [1.0, 0.0, 0.0],
            Up::Y => [0.0, 1.0, 0.0],
            Up::Z => [0.0, 0.0, 1.0],
            Up::NegX => [-1.0, 0.0, 0.0],
            Up::NegY => [0.0, -1.0, 0.0],
            Up::NegZ => [0.0, 0.0, -1.0],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Up::X => "+X",
            Up::Y => "+Y",
            Up::Z => "+Z",
            Up::NegX => "-X",
            Up::NegY => "-Y",
            Up::NegZ => "-Z",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Figure {
    pub name: String,
    pub meshes: Vec<FigMesh>,
    pub joints: Vec<Joint>,
    pub materials: Vec<FigMaterial>,
    pub images: Vec<FigImage>,
    pub clips: Vec<FigClip>,
    pub springs: Vec<Spring>,
    pub colliders: Vec<SpringCollider>,
    pub expressions: Vec<Expression>,
    pub credit: String,
    pub up: Up,
    pub facing: Up,
    pub scale_to_m: f32,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct FigMesh {
    pub name: String,
    pub node: String,
    pub group: String,
    pub source: usize,
    pub tag: Option<String>,
    pub material: Option<usize>,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub tangents: Vec<[f32; 4]>,
    pub uvs: Vec<[f32; 2]>,
    pub uvs1: Vec<[f32; 2]>,
    pub colours: Vec<[f32; 4]>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub more: Option<(Vec<[u16; 4]>, Vec<[f32; 4]>)>,
    pub triangles: Vec<[u32; 3]>,
    pub morphs: Vec<FigMorph>,
    pub morph_rest: Vec<f32>,
    pub trimmed: bool,
    pub extras: Value,
}

#[derive(Debug, Clone, Default)]
pub struct FigMorph {
    pub name: String,
    pub vertices: Vec<u32>,
    pub deltas: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
}

#[derive(Debug, Clone)]
pub struct Joint {
    pub name: String,
    pub parent: Option<usize>,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub skinned: bool,
    pub human: Option<String>,
    pub limits: Option<JointLimits>,
    pub follow: Option<Follow>,
    pub extras: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JointLimits {
    pub axes: [[f32; 3]; 3],
    pub degrees: [[f32; 2]; 3],
    pub order: [String; 3],
    pub about: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Follow {
    pub from: usize,
    pub axis: [f32; 3],
    pub share: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Alpha {
    Solid,
    Cutout,
    Blend,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Wrap {
    Repeat,
    Mirror,
    Clamp,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FigTexture {
    pub image: usize,
    pub set: u8,
    pub offset: [f32; 2],
    pub scale: [f32; 2],
    pub rotation: f32,
    pub wrap: [Wrap; 2],
}

#[derive(Debug, Clone)]
pub struct FigMaterial {
    pub name: String,
    pub base: [f32; 4],
    pub base_texture: Option<FigTexture>,
    pub metallic: f32,
    pub roughness: f32,
    pub metal_rough_texture: Option<FigTexture>,
    pub metal_texture: Option<FigTexture>,
    pub roughness_texture: Option<FigTexture>,
    pub normal_texture: Option<FigTexture>,
    pub normal_scale: f32,
    pub occlusion_texture: Option<FigTexture>,
    pub occlusion: f32,
    pub emissive: [f32; 3],
    pub emissive_texture: Option<FigTexture>,
    pub alpha: Alpha,
    pub cutoff: f32,
    pub double_sided: bool,
    pub unlit: bool,
    pub toon: bool,
    pub clearcoat: f32,
    pub clearcoat_roughness: f32,
    pub specular: f32,
    pub specular_colour: [f32; 3],
    pub transmission: f32,
    pub ior: f32,
    pub extras: Value,
}

#[derive(Debug, Clone)]
pub struct FigImage {
    pub name: String,
    pub mime: String,
    pub bytes: Arc<Vec<u8>>,
    pub size: Option<[u32; 2]>,
}

#[derive(Debug, Clone, Default)]
pub struct FigClip {
    pub name: String,
    pub seconds: f32,
    pub tracks: Vec<FigTrack>,
    pub morphs: Vec<FigMorphTrack>,
    pub extras: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Move,
    Turn,
    Size,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ease {
    Step,
    Linear,
    Cubic,
}

#[derive(Debug, Clone)]
pub struct FigTrack {
    pub joint: usize,
    pub channel: Channel,
    pub ease: Ease,
    pub times: Vec<f32>,
    pub values: Vec<[f32; 4]>,
}

#[derive(Debug, Clone)]
pub struct FigMorphTrack {
    pub meshes: Vec<usize>,
    pub ease: Ease,
    pub targets: usize,
    pub times: Vec<f32>,
    pub values: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct Spring {
    pub name: String,
    pub joints: Vec<SpringJoint>,
    pub colliders: Vec<usize>,
    pub centre: Option<usize>,
}

#[derive(Debug, Clone, Copy)]
pub struct SpringJoint {
    pub joint: usize,
    pub stiffness: f32,
    pub drag: f32,
    pub gravity: [f32; 3],
    pub radius: f32,
}

#[derive(Debug, Clone)]
pub struct SpringCollider {
    pub joint: usize,
    pub shape: SpringShape,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpringShape {
    Sphere { offset: [f32; 3], radius: f32, inside: bool },
    Capsule { offset: [f32; 3], tail: [f32; 3], radius: f32, inside: bool },
    Plane { offset: [f32; 3], normal: [f32; 3] },
}

#[derive(Debug, Clone)]
pub struct Expression {
    pub name: String,
    pub binds: Vec<ExpressionBind>,
}

#[derive(Debug, Clone, Copy)]
pub struct ExpressionBind {
    pub mesh: usize,
    pub morph: usize,
    pub weight: f32,
}

pub fn read(bytes: &[u8], kind: Kind, side: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Figure, String> {
    if bytes.is_empty() {
        return Err("The file is empty.".into());
    }
    let mut figure = match kind {
        Kind::Obj => obj::read(bytes, side)?,
        Kind::Glb | Kind::Gltf | Kind::Vrm => gltf::read(bytes, side)?,
    };
    if figure.meshes.iter().all(|m| m.triangles.is_empty()) {
        return Err("There is no surface in this file, so there is no character to open.".into());
    }
    settle::settle(&mut figure, kind);
    Ok(figure)
}

impl FigMesh {
    pub fn skinned(&self) -> bool {
        !self.weights.is_empty()
    }

    pub fn influences(&self, v: usize) -> impl Iterator<Item = (usize, f32)> + '_ {
        let first = self.joints.get(v).zip(self.weights.get(v));
        let more = self.more.as_ref().and_then(|(j, w)| j.get(v).zip(w.get(v)));
        first.into_iter().chain(more).flat_map(|(j, w)| (0..4).map(move |k| (j[k] as usize, w[k]))).filter(|x| x.1 > 0.0)
    }

    pub fn centre_and_size(&self) -> Option<([f32; 3], [f32; 3])> {
        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for p in &self.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo[0] <= hi[0]).then(|| (std::array::from_fn(|k| (lo[k] + hi[k]) * 0.5), std::array::from_fn(|k| hi[k] - lo[k])))
    }

    pub fn compute_normals(&mut self) {
        let weld = topo::weld(&self.positions);
        let mut sum = vec![glam::Vec3::ZERO; weld.count];
        for t in &self.triangles {
            let [a, b, c] = t.map(|i| glam::Vec3::from(self.positions[i as usize]));
            let n = (b - a).cross(c - a);
            for i in t {
                sum[weld.of[*i as usize] as usize] += n;
            }
        }
        self.normals = weld.of.iter().map(|g| sum[*g as usize].normalize_or(glam::Vec3::Y).to_array()).collect();
    }

    pub(crate) fn keep_vertices(&mut self, keep: &[bool]) {
        let mut to = vec![u32::MAX; keep.len()];
        let mut n = 0u32;
        for (i, k) in keep.iter().enumerate() {
            if *k {
                to[i] = n;
                n += 1;
            }
        }
        if n as usize == keep.len() {
            return;
        }
        fn pick<T: Copy>(v: &mut Vec<T>, keep: &[bool]) {
            if v.len() == keep.len() {
                let mut i = 0;
                v.retain(|_| {
                    i += 1;
                    keep[i - 1]
                });
            }
        }
        pick(&mut self.positions, keep);
        pick(&mut self.normals, keep);
        pick(&mut self.tangents, keep);
        pick(&mut self.uvs, keep);
        pick(&mut self.uvs1, keep);
        pick(&mut self.colours, keep);
        pick(&mut self.joints, keep);
        pick(&mut self.weights, keep);
        if let Some((j, w)) = &mut self.more {
            pick(j, keep);
            pick(w, keep);
        }
        self.triangles.retain(|t| t.iter().all(|i| keep[*i as usize]));
        for t in &mut self.triangles {
            *t = t.map(|i| to[i as usize]);
        }
        for m in &mut self.morphs {
            let with = m.normals.len() == m.vertices.len();
            let mut k = 0;
            for i in 0..m.vertices.len() {
                let v = to[m.vertices[i] as usize];
                if v != u32::MAX {
                    m.vertices[k] = v;
                    m.deltas[k] = m.deltas[i];
                    if with {
                        m.normals[k] = m.normals[i];
                    }
                    k += 1;
                }
            }
            m.vertices.truncate(k);
            m.deltas.truncate(k);
            m.normals.truncate(if with { k } else { 0 });
        }
    }

    pub(crate) fn drop_loose(&mut self) {
        let mut used = vec![false; self.positions.len()];
        for t in &self.triangles {
            for i in t {
                used[*i as usize] = true;
            }
        }
        self.keep_vertices(&used);
    }
}

impl Figure {
    pub fn triangles(&self) -> usize {
        self.meshes.iter().map(|m| m.triangles.len()).sum()
    }

    pub fn height(&self) -> f32 {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for p in self.meshes.iter().flat_map(|m| &m.positions) {
            lo = lo.min(p[1]);
            hi = hi.max(p[1]);
        }
        (hi - lo).max(0.0)
    }

    pub(crate) fn empty(name: &str) -> Figure {
        Figure {
            name: name.to_string(),
            meshes: Vec::new(),
            joints: Vec::new(),
            materials: Vec::new(),
            images: Vec::new(),
            clips: Vec::new(),
            springs: Vec::new(),
            colliders: Vec::new(),
            expressions: Vec::new(),
            credit: String::new(),
            up: Up::Y,
            facing: Up::Z,
            scale_to_m: 1.0,
            notes: Vec::new(),
        }
    }

    pub(crate) fn note(&mut self, text: impl Into<String>) {
        let text = text.into();
        if self.notes.len() < 64 && !self.notes.contains(&text) {
            self.notes.push(text);
        }
    }
}

impl FigMaterial {
    pub(crate) fn plain(name: &str) -> FigMaterial {
        FigMaterial {
            name: name.to_string(),
            base: [1.0; 4],
            base_texture: None,
            metallic: 0.0,
            roughness: 1.0,
            metal_rough_texture: None,
            metal_texture: None,
            roughness_texture: None,
            normal_texture: None,
            normal_scale: 1.0,
            occlusion_texture: None,
            occlusion: 1.0,
            emissive: [0.0; 3],
            emissive_texture: None,
            alpha: Alpha::Solid,
            cutoff: 0.5,
            double_sided: false,
            unlit: false,
            toon: false,
            clearcoat: 0.0,
            clearcoat_roughness: 0.0,
            specular: 1.0,
            specular_colour: [1.0; 3],
            transmission: 0.0,
            ior: 1.5,
            extras: Value::Null,
        }
    }

    pub(crate) fn textures_mut(&mut self) -> [&mut Option<FigTexture>; 7] {
        [
            &mut self.base_texture,
            &mut self.metal_rough_texture,
            &mut self.metal_texture,
            &mut self.roughness_texture,
            &mut self.normal_texture,
            &mut self.occlusion_texture,
            &mut self.emissive_texture,
        ]
    }

    pub fn textures(&self) -> impl Iterator<Item = FigTexture> + '_ {
        [
            self.base_texture,
            self.metal_rough_texture,
            self.metal_texture,
            self.roughness_texture,
            self.normal_texture,
            self.occlusion_texture,
            self.emissive_texture,
        ]
        .into_iter()
        .flatten()
    }
}

impl FigTexture {
    pub fn place(&self, uv: [f32; 2]) -> [f32; 2] {
        let (s, c) = self.rotation.sin_cos();
        let (x, y) = (uv[0] * self.scale[0], uv[1] * self.scale[1]);
        [c * x + s * y + self.offset[0], c * y - s * x + self.offset[1]]
    }

    pub(crate) fn placed(&self) -> bool {
        self.offset != [0.0; 2] || self.scale != [1.0; 2] || self.rotation != 0.0
    }
}
