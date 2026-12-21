use glam::Vec3;
use serde::{Deserialize, Serialize};

pub const MAGIC: &[u8; 6] = b"F3ANAT";
pub const FORMAT: u16 = 1;

/// One bone of the atlas: its vertices and triangles are contiguous runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bone {
    pub name: String,
    #[serde(default)]
    pub fma: String,
    pub first_vertex: u32,
    pub vertices: u32,
    pub first_triangle: u32,
    pub triangles: u32,
}

/// A bony landmark of the atlas, the face marker (frg-facesolve's name, or one of ours for the back and sides of
/// the head) it lies under, and the soft-tissue depth between them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AtlasLandmark {
    pub name: String,
    pub marker: String,
    pub point: [f32; 3],
    pub depth_mm: f32,
}

/// A muscle path: points near the skull, each with where in its tissue column the path runs (0 bone, 1 skin), the
/// largest fraction of its length it shortens by, and its relative stiffness.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CableDef {
    pub name: String,
    pub group: String,
    pub contraction: f32,
    pub stiffness: f32,
    pub points: Vec<[f32; 4]>,
}

#[derive(Deserialize)]
struct Header {
    format: u16,
    units: String,
    vertices: usize,
    triangles: usize,
    bones: Vec<Bone>,
    landmarks: Vec<AtlasLandmark>,
    cables: Vec<CableDef>,
    #[serde(default)]
    source: serde_json::Value,
}

/// The skull atlas of the form3d-anatomy pack: positions in millimetres (x left, y up, z front), triangles, bones,
/// landmarks with tissue depths, and our muscle cables.
#[derive(Debug, Clone)]
pub struct SkullAtlas {
    pub positions: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub bones: Vec<Bone>,
    pub landmarks: Vec<AtlasLandmark>,
    pub cables: Vec<CableDef>,
    pub source: serde_json::Value,
}

impl SkullAtlas {
    /// Reads the bytes of an F3ANAT file (`anatomy/skull.f3anat`). Every count and index is checked.
    pub fn from_bytes(bytes: &[u8]) -> Result<SkullAtlas, String> {
        if bytes.len() < 12 || &bytes[..6] != MAGIC {
            return Err("not an F3ANAT file".into());
        }
        let format = u16::from_le_bytes([bytes[6], bytes[7]]);
        if format != FORMAT {
            return Err(format!("F3ANAT format {format} is not {FORMAT}, which this frg-tissue reads"));
        }
        let length = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
        let body = 12usize.checked_add(length).filter(|e| *e <= bytes.len()).ok_or("the F3ANAT header runs past the end")?;
        let header: Header = serde_json::from_slice(&bytes[12..body]).map_err(|e| format!("F3ANAT header: {e}"))?;
        if header.format != FORMAT || header.units != "mm" {
            return Err("the F3ANAT header names another format or units".into());
        }
        let need = header.vertices.checked_mul(12).and_then(|a| header.triangles.checked_mul(12).and_then(|b| a.checked_add(b))).ok_or("F3ANAT counts overflow")?;
        if bytes.len() - body != need {
            return Err(format!("F3ANAT holds {} bytes of data, its header needs {need}", bytes.len() - body));
        }
        let word = |k: usize| [bytes[body + 4 * k], bytes[body + 4 * k + 1], bytes[body + 4 * k + 2], bytes[body + 4 * k + 3]];
        let positions: Vec<Vec3> = (0..header.vertices).map(|v| Vec3::new(f32::from_le_bytes(word(3 * v)), f32::from_le_bytes(word(3 * v + 1)), f32::from_le_bytes(word(3 * v + 2)))).collect();
        let base = 3 * header.vertices;
        let mut triangles = Vec::with_capacity(header.triangles);
        for t in 0..header.triangles {
            let tri = [0, 1, 2].map(|k| u32::from_le_bytes(word(base + 3 * t + k)));
            if tri.iter().any(|i| *i as usize >= header.vertices) {
                return Err(format!("F3ANAT triangle {t} points past the vertices"));
            }
            triangles.push(tri);
        }
        if positions.iter().any(|p| !p.is_finite()) {
            return Err("F3ANAT holds a position that is not finite".into());
        }
        for b in &header.bones {
            if (b.first_vertex + b.vertices) as usize > header.vertices || (b.first_triangle + b.triangles) as usize > header.triangles {
                return Err(format!("F3ANAT bone {} runs past the data", b.name));
            }
        }
        for c in &header.cables {
            if c.points.len() < 2 {
                return Err(format!("cable {} has fewer than two points", c.name));
            }
        }
        Ok(SkullAtlas { positions, triangles, bones: header.bones, landmarks: header.landmarks, cables: header.cables, source: header.source })
    }

    pub fn bone(&self, name: &str) -> Option<&Bone> {
        self.bones.iter().find(|b| b.name == name)
    }
}
