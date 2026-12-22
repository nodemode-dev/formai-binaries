use serde::Deserialize;

use crate::index::{Category, Sex, Style};
use crate::joints::{JointRow, Joints, MarkerRow};
use crate::rig::Weights;

pub const MAGIC: &[u8; 8] = b"F3BASE\0\0";
pub const FORMAT: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Surface,
    Eye,
    Iris,
    Eyelid,
    Bone,
}

/// Offsets from the linear refinement of the cage to the finest level, one per refined vertex, in steps of `step`
/// metres.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Detail {
    pub step: f64,
    pub offsets: Vec<[i16; 3]>,
}

/// A shape key: a delta per cage vertex and, on a part with detail, the rest of the delta at the finest level.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Key {
    pub name: String,
    /// `child` on a key that turns the head into a child's: for a head on its own, not for a body.
    pub depicts: Option<String>,
    pub deltas: Vec<[f32; 3]>,
    pub detail: Option<Detail>,
}

/// One mesh of an entry: the authored cage (metres, Y up, facing +Z, counter-clockwise faces) with its texture
/// coordinates (v up), face sets, creases, shape keys, and the detail of its finest level.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub name: String,
    pub role: Role,
    /// `l` or `r` on a part that has a mirrored twin.
    pub side: Option<char>,
    pub positions: Vec<[f32; 3]>,
    /// The number of corners of each face.
    pub sizes: Vec<u32>,
    pub corners: Vec<u32>,
    pub uvs: Vec<[f32; 2]>,
    /// An index into `uvs` per corner; empty on a part without a UV map.
    pub uv_corners: Vec<u32>,
    /// A set number per face; empty on a part that is all one set.
    pub face_sets: Vec<u16>,
    /// Edges that subdivision keeps sharp, with their sharpness from 0 to 1.
    pub creases: Vec<([u32; 2], f32)>,
    /// The finest level the pack has positions for; 0 when the cage is all there is.
    pub levels: u32,
    pub detail: Option<Detail>,
    pub keys: Vec<Key>,
}

/// One entry of the form3d-basemeshes pack.
#[derive(Debug, Clone, PartialEq)]
pub struct BaseMesh {
    pub id: String,
    pub name: String,
    pub category: Category,
    pub style: Style,
    pub sex: Option<Sex>,
    pub description: String,
    pub authors: Vec<String>,
    /// The authored height in metres.
    pub height: f32,
    pub parts: Vec<Part>,
    pub(crate) joints: Option<Joints>,
    /// Skin weights of the first part's cage, on the bodies that carry joints.
    pub weights: Option<Weights>,
}

#[derive(Deserialize)]
struct Span {
    at: usize,
    n: usize,
    #[serde(default)]
    step: f64,
}

#[derive(Deserialize)]
struct KeyRow {
    name: String,
    depicts: Option<String>,
    deltas: Span,
    detail: Option<Span>,
}

#[derive(Deserialize)]
struct PartRow {
    name: String,
    side: Option<char>,
    role: Role,
    vertices: usize,
    faces: usize,
    corners: usize,
    levels: u32,
    positions: Span,
    sizes: Option<Span>,
    indices: Span,
    uvs: Option<Span>,
    uv_indices: Option<Span>,
    face_sets: Option<Span>,
    creases: Option<Span>,
    crease_values: Option<Span>,
    detail: Option<Span>,
    #[serde(default)]
    keys: Vec<KeyRow>,
}

#[derive(Deserialize)]
struct JointsRow {
    joints: Vec<JointRow>,
    markers: Vec<MarkerRow>,
}

#[derive(Deserialize)]
struct Meta {
    id: String,
    name: String,
    category: Category,
    style: Style,
    sex: Option<Sex>,
    description: String,
    authors: Vec<String>,
    height: f32,
    parts: Vec<PartRow>,
    joints: Option<JointsRow>,
    weights: Option<WeightsRow>,
}

#[derive(Deserialize)]
struct WeightsRow {
    joints: Vec<String>,
    counts: Span,
    influences: Span,
    values: Span,
}

struct Data<'a>(&'a [u8]);

impl<'a> Data<'a> {
    fn bytes(&self, span: &Span, item: usize, want: Option<usize>, what: &str) -> Result<&'a [u8], String> {
        if want.is_some_and(|w| w != span.n) {
            return Err(format!("{what}: {} items where {} belong", span.n, want.unwrap_or(0)));
        }
        let end = span.n.checked_mul(item).and_then(|l| l.checked_add(span.at));
        end.and_then(|e| self.0.get(span.at..e)).ok_or_else(|| format!("{what}: past the end of the file"))
    }

    fn u32s(&self, span: &Span, want: Option<usize>, limit: usize, what: &str) -> Result<Vec<u32>, String> {
        let out: Vec<u32> = self.bytes(span, 4, want, what)?.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
        if out.iter().any(|v| *v as usize >= limit) {
            return Err(format!("{what}: an index past {limit}"));
        }
        Ok(out)
    }

    fn floats(&self, span: &Span, width: usize, want: Option<usize>, what: &str) -> Result<Vec<f32>, String> {
        let out: Vec<f32> = self.bytes(span, 4 * width, want, what)?.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        if out.iter().any(|v| !v.is_finite()) {
            return Err(format!("{what}: a value that is not finite"));
        }
        Ok(out)
    }

    fn vectors<const N: usize>(&self, span: &Span, want: Option<usize>, what: &str) -> Result<Vec<[f32; N]>, String> {
        Ok(self.floats(span, N, want, what)?.as_chunks::<N>().0.to_vec())
    }

    fn detail(&self, span: &Span, want: usize, what: &str) -> Result<Detail, String> {
        let bytes = self.bytes(span, 6, Some(want), what)?;
        if !(span.step.is_finite() && span.step > 0.0) {
            return Err(format!("{what}: no step"));
        }
        let offsets = bytes.as_chunks::<6>().0.iter().map(|b| [i16::from_le_bytes([b[0], b[1]]), i16::from_le_bytes([b[2], b[3]]), i16::from_le_bytes([b[4], b[5]])]).collect();
        Ok(Detail { step: span.step, offsets })
    }
}

fn part(row: PartRow, data: &Data) -> Result<Part, String> {
    let what = |field: &str| format!("part {}: {field}", row.name);
    let sizes: Vec<u32> = match &row.sizes {
        Some(s) => data.bytes(s, 1, Some(row.faces), &what("face sizes"))?.iter().map(|b| *b as u32).collect(),
        None => vec![4; row.faces],
    };
    if sizes.iter().any(|n| *n < 3) || sizes.iter().map(|n| *n as usize).sum::<usize>() != row.corners {
        return Err(what("its faces do not add up to its corners"));
    }
    let corners = data.u32s(&row.indices, Some(row.corners), row.vertices, &what("corners"))?;
    let (uvs, uv_corners) = match (&row.uvs, &row.uv_indices) {
        (Some(u), Some(i)) => (data.vectors::<2>(u, None, &what("texture coordinates"))?, data.u32s(i, Some(row.corners), u.n, &what("texture corners"))?),
        _ => (Vec::new(), Vec::new()),
    };
    let face_sets = match &row.face_sets {
        Some(s) => data.bytes(s, 2, Some(row.faces), &what("face sets"))?.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect(),
        None => Vec::new(),
    };
    let creases = match (&row.creases, &row.crease_values) {
        (Some(e), Some(v)) => {
            let pairs = Span { at: e.at, n: e.n.saturating_mul(2), step: 0.0 };
            let ends = data.u32s(&pairs, None, row.vertices, &what("creases"))?;
            let values = data.floats(v, 1, Some(e.n), &what("crease values"))?;
            ends.as_chunks::<2>().0.iter().copied().zip(values).collect()
        }
        _ => Vec::new(),
    };
    if row.levels > 8 || (row.levels > 0) != row.detail.is_some() {
        return Err(what("its levels and its detail disagree"));
    }
    let mut out = Part {
        name: row.name.clone(),
        role: row.role,
        side: row.side,
        positions: data.vectors::<3>(&row.positions, Some(row.vertices), &what("positions"))?,
        sizes,
        corners,
        uvs,
        uv_corners,
        face_sets,
        creases,
        levels: row.levels,
        detail: None,
        keys: Vec::new(),
    };
    let fine = match &row.detail {
        Some(d) => {
            let count = out.fine_vertices();
            out.detail = Some(data.detail(d, count, &what("detail"))?);
            count
        }
        None => 0,
    };
    for k in &row.keys {
        let label = what(&format!("shape key {}", k.name));
        let detail = match (&k.detail, row.levels) {
            (Some(d), 1..) => Some(data.detail(d, fine, &label)?),
            _ => None,
        };
        out.keys.push(Key { name: k.name.clone(), depicts: k.depicts.clone(), deltas: data.vectors::<3>(&k.deltas, Some(row.vertices), &label)?, detail });
    }
    Ok(out)
}

fn weights(row: WeightsRow, data: &Data, vertices: usize) -> Result<Weights, String> {
    let counts = data.bytes(&row.counts, 1, Some(vertices), "skin weights: counts")?;
    let total: usize = counts.iter().map(|c| *c as usize).sum();
    let joints = data.bytes(&row.influences, 1, Some(total), "skin weights: joints")?;
    let values = data.bytes(&row.values, 2, Some(total), "skin weights: values")?.as_chunks::<2>().0;
    if counts.contains(&0) || joints.iter().any(|j| *j as usize >= row.joints.len()) {
        return Err("skin weights: a vertex without a joint, or a joint past the list".into());
    }
    let mut rows = Vec::with_capacity(vertices);
    let mut at = 0;
    for c in counts {
        let end = at + *c as usize;
        let sum: u32 = values[at..end].iter().map(|v| u16::from_le_bytes(*v) as u32).sum();
        if sum == 0 {
            return Err("skin weights: a vertex whose weights are all zero".into());
        }
        rows.push((at..end).map(|k| (joints[k] as u16, u16::from_le_bytes(values[k]) as f32 / sum as f32)).collect());
        at = end;
    }
    Ok(Weights { joints: row.joints, rows })
}

impl BaseMesh {
    /// Reads one `meshes/<id>.f3base` file of the pack.
    pub fn from_bytes(bytes: &[u8]) -> Result<BaseMesh, String> {
        let word = |at: usize| bytes.get(at..at + 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes);
        if bytes.get(..8) != Some(MAGIC.as_slice()) {
            return Err("not an F3BASE file".into());
        }
        let format = word(8).ok_or("the F3BASE file is cut short")?;
        if format != FORMAT {
            return Err(format!("the F3BASE file is format {format}, this reader knows {FORMAT}"));
        }
        let end = word(12).and_then(|n| (n as usize).checked_add(16)).ok_or("the F3BASE file is cut short")?;
        let text = bytes.get(16..end).ok_or("the F3BASE file is cut short")?;
        let meta: Meta = serde_json::from_slice(text).map_err(|e| format!("the F3BASE file's description does not read: {e}"))?;
        let data = Data(&bytes[end..]);
        let parts = meta.parts.into_iter().map(|row| part(row, &data)).collect::<Result<Vec<Part>, String>>()?;
        if parts.is_empty() {
            return Err(format!("{}: no parts", meta.id));
        }
        if meta.joints.is_some() && parts.iter().flat_map(|p| &p.keys).any(|k| k.depicts.is_some()) {
            return Err(format!("{}: a head marked as a child's on an entry with joints", meta.id));
        }
        let joints = meta.joints.map(|j| Joints::new(j.joints, j.markers, &parts)).transpose()?;
        let weights = meta.weights.map(|w| weights(w, &data, parts[0].positions.len())).transpose()?;
        Ok(BaseMesh { id: meta.id, name: meta.name, category: meta.category, style: meta.style, sex: meta.sex, description: meta.description, authors: meta.authors, height: meta.height, parts, joints, weights })
    }

    pub fn part(&self, name: &str) -> Option<&Part> {
        self.parts.iter().find(|p| p.name == name)
    }

    /// The finest level any part has.
    pub fn levels(&self) -> u32 {
        self.parts.iter().map(|p| p.levels).max().unwrap_or(0)
    }
}
