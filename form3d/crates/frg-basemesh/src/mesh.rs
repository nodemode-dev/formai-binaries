use std::collections::HashMap;

use frg_core::{Document, Mesh, Morph, Node, Units};
use glam::Vec3;

use crate::pack::{BaseMesh, Detail, Part};
use crate::refine::{refined_vertices, Refined};

/// A polygon mesh with its corners' texture coordinates and its faces' sets, as a sculpting app edits it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PolyMesh {
    pub positions: Vec<[f32; 3]>,
    pub sizes: Vec<u32>,
    pub corners: Vec<u32>,
    pub uvs: Vec<[f32; 2]>,
    pub uv_corners: Vec<u32>,
    pub face_sets: Vec<u16>,
}

/// The triangles of polygon faces as corner numbers: each face a fan from its first corner.
pub fn triangulate(sizes: &[u32]) -> Vec<[u32; 3]> {
    let mut out = Vec::with_capacity(sizes.len() * 2);
    let mut at = 0;
    for n in sizes {
        out.extend((1..n - 1).map(|k| [at, at + k, at + k + 1]));
        at += n;
    }
    out
}

impl PolyMesh {
    /// Area-weighted smooth normals, one per vertex.
    pub fn normals(&self) -> Vec<[f32; 3]> {
        let mut sum = vec![Vec3::ZERO; self.positions.len()];
        for t in triangulate(&self.sizes) {
            let v = t.map(|c| self.corners[c as usize] as usize);
            let [a, b, c] = v.map(|i| Vec3::from(self.positions[i]));
            let n = (b - a).cross(c - a);
            for i in v {
                sum[i] += n;
            }
        }
        sum.into_iter().map(|n| n.try_normalize().unwrap_or(Vec3::Y).to_array()).collect()
    }

    /// Triangles with one vertex per position and texture coordinate, smooth across texture seams, and the polygon
    /// vertex behind each of its vertices. Texture coordinates have v down, as frg-core and glTF have it.
    pub fn to_mesh(&self, name: &str) -> (Mesh, Vec<u32>) {
        let normals = self.normals();
        let mut source: Vec<u32> = Vec::with_capacity(self.positions.len());
        let mut mesh = Mesh { name: name.into(), ..Default::default() };
        let at: Vec<u32> = if self.uv_corners.is_empty() {
            source.extend(0..self.positions.len() as u32);
            self.corners.clone()
        } else {
            let mut seen: HashMap<(u32, u32), u32> = HashMap::with_capacity(self.positions.len());
            let of = |(v, t): (&u32, &u32)| {
                *seen.entry((*v, *t)).or_insert_with(|| {
                    source.push(*v);
                    let [u, w] = self.uvs[*t as usize];
                    mesh.uvs.push([u, 1.0 - w]);
                    source.len() as u32 - 1
                })
            };
            self.corners.iter().zip(&self.uv_corners).map(of).collect()
        };
        mesh.positions = source.iter().map(|v| self.positions[*v as usize]).collect();
        mesh.normals = source.iter().map(|v| normals[*v as usize]).collect();
        mesh.indices = triangulate(&self.sizes).into_iter().flatten().map(|c| at[c as usize]).collect();
        (mesh, source)
    }
}

fn add_detail(values: &mut [[f64; 3]], detail: &Detail, weight: f64) {
    for (v, o) in values.iter_mut().zip(&detail.offsets) {
        for (v, o) in v.iter_mut().zip(o) {
            *v += f64::from(*o) * detail.step * weight;
        }
    }
}

impl Part {
    /// The vertex count of the finest level.
    pub fn fine_vertices(&self) -> usize {
        if self.levels == 0 {
            self.positions.len()
        } else {
            refined_vertices(self, self.levels).unwrap_or(usize::MAX)
        }
    }

    /// The part at a level: 0 the authored cage, `levels` the finest, between them the finest surface at that
    /// level's vertices. A higher level than the part has gives its finest. Shape keys add by weight, clamped to 0
    /// to 1 each and scaled down together when they sum past 1; a name the part does not have is an error.
    pub fn at_level(&self, level: u32, weights: &[(&str, f32)]) -> Result<PolyMesh, String> {
        let level = level.min(self.levels);
        let mut keys = Vec::with_capacity(weights.len());
        for (name, w) in weights {
            let key = self.keys.iter().find(|k| k.name == *name).ok_or_else(|| format!("part {} has no shape key {name}", self.name))?;
            keys.push((key, if w.is_finite() { w.clamp(0.0, 1.0) } else { 0.0 }));
        }
        let total: f32 = keys.iter().map(|k| k.1).sum();
        for k in keys.iter_mut() {
            k.1 /= total.max(1.0);
        }
        let mut cage = self.positions.clone();
        for (key, w) in &keys {
            for (p, d) in cage.iter_mut().zip(&key.deltas) {
                *p = std::array::from_fn(|k| p[k] + d[k] * w);
            }
        }
        if level == 0 {
            return Ok(PolyMesh { positions: cage, sizes: self.sizes.clone(), corners: self.corners.clone(), uvs: self.uvs.clone(), uv_corners: self.uv_corners.clone(), face_sets: self.face_sets.clone() });
        }
        let finest = Refined::new(self, self.levels);
        let mut fine = finest.spread(&cage);
        if let Some(d) = &self.detail {
            add_detail(&mut fine, d, 1.0);
        }
        for (key, w) in &keys {
            if let Some(d) = &key.detail {
                add_detail(&mut fine, d, f64::from(*w));
            }
        }
        let shown = if level == self.levels { finest } else { Refined::new(self, level) };
        fine.truncate(shown.vertices);
        let (uvs, uv_corners) = self.uvs_at(level);
        Ok(PolyMesh {
            positions: fine.into_iter().map(|p| p.map(|v| v as f32)).collect(),
            sizes: vec![4; shown.quads.len()],
            corners: shown.quads.into_iter().flatten().collect(),
            uvs,
            uv_corners,
            face_sets: if self.face_sets.is_empty() { Vec::new() } else { shown.faces.iter().map(|f| self.face_sets[*f as usize]).collect() },
        })
    }

    /// The texture coordinates carried linearly to a level, so a texture painted on one level fits every other.
    fn uvs_at(&self, level: u32) -> (Vec<[f32; 2]>, Vec<u32>) {
        if self.uv_corners.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let flat = Part { positions: vec![[0.0; 3]; self.uvs.len()], corners: self.uv_corners.clone(), sizes: self.sizes.clone(), ..self.hollow() };
        let map = Refined::new(&flat, level);
        let uvs = map.spread(&self.uvs).into_iter().map(|t| t.map(|v| v as f32)).collect();
        (uvs, map.quads.into_iter().flatten().collect())
    }

    fn hollow(&self) -> Part {
        Part { name: String::new(), role: self.role, side: None, positions: Vec::new(), sizes: Vec::new(), corners: Vec::new(), uvs: Vec::new(), uv_corners: Vec::new(), face_sets: Vec::new(), creases: Vec::new(), levels: 0, detail: None, keys: Vec::new() }
    }

    /// The part at a level as triangles, with its shape keys as morph targets.
    pub fn mesh(&self, level: u32) -> Result<Mesh, String> {
        Ok(self.mesh_from(level, None)?.0)
    }

    fn mesh_from(&self, level: u32, sculpted: Option<&[[f32; 3]]>) -> Result<(Mesh, Vec<u32>), String> {
        let base = self.at_level(level, &[])?;
        let (mut mesh, source) = match sculpted {
            Some(p) if p.len() != base.positions.len() => return Err(format!("part {}: {} sculpted vertices where level {} has {}", self.name, p.len(), level.min(self.levels), base.positions.len())),
            Some(p) => PolyMesh { positions: p.to_vec(), ..base.clone() }.to_mesh(&self.name),
            None => base.to_mesh(&self.name),
        };
        for key in &self.keys {
            let shaped = self.at_level(level, &[(&key.name, 1.0)])?;
            let delta = |v: &u32| (Vec3::from(shaped.positions[*v as usize]) - Vec3::from(base.positions[*v as usize])).to_array();
            mesh.morphs.push(Morph { name: key.name.clone(), positions: source.iter().map(delta).collect(), normals: Vec::new() });
            mesh.morph_weights.push(0.0);
        }
        Ok((mesh, source))
    }
}

impl BaseMesh {
    /// Every part at a level (each at its own finest when the level is higher) as one frg-core document: a node per
    /// part, no skeleton, metres.
    pub fn document(&self, level: u32) -> Result<Document, String> {
        Ok(self.document_of(level, None)?.0)
    }

    /// `document` with the first part's vertices at that level replaced and the other parts carried along
    /// (`followed`), and the vertex behind each of the first mesh's.
    pub(crate) fn document_of(&self, level: u32, sculpted: Option<&[[f32; 3]]>) -> Result<(Document, Vec<u32>), String> {
        let mut doc = Document { name: self.name.clone(), units: Units::named("m", "declared").unwrap_or_default(), ..Default::default() };
        let mut first = Vec::new();
        let moved = sculpted.map(|s| self.followed(level, s)).transpose()?;
        for (i, part) in self.parts.iter().enumerate() {
            let (mesh, source) = part.mesh_from(level, moved.as_ref().map(|m| m[i].as_slice()))?;
            if i == 0 {
                first = source;
            }
            doc.meshes.push(mesh);
            doc.nodes.push(Node { name: part.name.clone(), meshes: vec![i], ..Default::default() });
        }
        Ok((doc, first))
    }
}
