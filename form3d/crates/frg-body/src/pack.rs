use std::collections::BTreeMap;

use glam::{Quat, Vec3};
use serde::Deserialize;

pub const MAGIC: &[u8; 6] = b"F3BODY";
pub const FORMAT: u16 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Mhr,
    Mpfb,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Mhr => "mhr",
            Kind::Mpfb => "mpfb",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Component {
    pub name: String,
    pub group: String,
    #[serde(default)]
    pub range: Option<[f32; 2]>,
    #[serde(default)]
    pub corner: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Control {
    pub name: String,
    pub group: String,
    pub negative: String,
    pub positive: String,
    pub range: [f32; 2],
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Axis {
    pub name: String,
    pub points: Vec<(String, f32)>,
}

#[derive(Debug, Deserialize)]
struct Meta {
    format: u16,
    name: String,
    kind: String,
    metres_per_unit: f32,
    vertices: usize,
    mesh_vertices: usize,
    triangles: usize,
    quads: usize,
    uvs: usize,
    influences: usize,
    index_bytes: usize,
    joints: Vec<String>,
    parents: Vec<i32>,
    roles: BTreeMap<String, serde_json::Value>,
    feet: BTreeMap<String, Vec<String>>,
    components: Vec<Component>,
    #[serde(default)]
    controls: Vec<Control>,
    #[serde(default)]
    parameters: Vec<String>,
    #[serde(default)]
    correctives: Option<CorrectiveMeta>,
    #[serde(default, rename = "macro")]
    macros: Option<MacroMeta>,
    #[serde(default)]
    source: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct CorrectiveMeta {
    hidden: usize,
    features: usize,
    first_joint: usize,
}

#[derive(Debug, Deserialize)]
struct MacroMeta {
    axes: BTreeMap<String, Vec<(String, f32)>>,
    default: BTreeMap<String, f32>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Block {
    pub indices: Vec<u32>,
    pub scale: f32,
    pub deltas: Vec<i16>,
}

impl Block {
    pub fn add_to(&self, out: &mut [Vec3], weight: f32) {
        if weight == 0.0 || self.scale == 0.0 {
            return;
        }
        let f = weight * self.scale;
        if self.indices.is_empty() {
            for (o, d) in out.iter_mut().zip(self.deltas.as_chunks::<3>().0) {
                *o += Vec3::new(d[0] as f32, d[1] as f32, d[2] as f32) * f;
            }
        } else {
            for (i, d) in self.indices.iter().zip(self.deltas.as_chunks::<3>().0) {
                if let Some(o) = out.get_mut(*i as usize) {
                    *o += Vec3::new(d[0] as f32, d[1] as f32, d[2] as f32) * f;
                }
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Csr {
    pub rows: usize,
    pub cols: usize,
    pub starts: Vec<u32>,
    pub columns: Vec<u32>,
    pub values: Vec<f32>,
}

impl Csr {
    pub fn apply(&self, x: &[f32]) -> Vec<f32> {
        let mut out = vec![0.0; self.rows];
        for (r, o) in out.iter_mut().enumerate() {
            let (a, b) = (self.starts[r] as usize, self.starts[r + 1] as usize);
            for k in a..b {
                *o += self.values[k] * x.get(self.columns[k] as usize).copied().unwrap_or(0.0);
            }
        }
        out
    }
}

/// A body model read from an F3BODY file of the form3d-bodies data pack.
#[derive(Debug, Clone)]
pub struct BodyModel {
    pub name: String,
    pub kind: Kind,
    pub metres_per_unit: f32,
    pub joints: Vec<String>,
    pub parents: Vec<Option<usize>>,
    pub components: Vec<Component>,
    pub controls: Vec<Control>,
    pub parameters: Vec<String>,
    pub axes: Vec<Axis>,
    pub source: serde_json::Value,
    pub(crate) macro_default: BTreeMap<String, f32>,
    pub(crate) base: Vec<Vec3>,
    pub(crate) mesh_vertices: usize,
    pub(crate) triangles: Vec<[u32; 3]>,
    pub(crate) uv: Vec<[f32; 2]>,
    pub(crate) skin_joints: Vec<u16>,
    pub(crate) skin_weights: Vec<f32>,
    pub(crate) influences: usize,
    pub(crate) rest_position: Vec<Vec3>,
    pub(crate) rest_rotation: Vec<Quat>,
    pub(crate) regressor: Vec<Vec<(u32, f32)>>,
    pub(crate) blocks: Vec<Block>,
    pub(crate) transform: Option<Csr>,
    pub(crate) w1: Option<Csr>,
    pub(crate) w2: Vec<Block>,
    pub(crate) first_corrective_joint: usize,
    pub(crate) crown: Vec<u32>,
    pub(crate) roles: BTreeMap<String, Vec<usize>>,
    pub(crate) foot_vertices: [Vec<u32>; 2],
    pub(crate) render: Vec<(u32, u32)>,
    pub(crate) render_triangles: Vec<[u32; 3]>,
    pub(crate) width_default: (f32, f32),
    pub(crate) digest: String,
}

/// A 64-bit digest of a data file's bytes as 16 hex digits (an FNV-1a style mix over 8-byte words and the length),
/// the same on every platform: a cheap identity for the file a value was measured on. Not a security hash; the pack
/// records' SHA-256 is that.
pub fn digest(bytes: &[u8]) -> String {
    let mix = |h: u64, w: u64| {
        let x = (h ^ w).wrapping_mul(0x0000_0100_0000_01B3);
        x ^ (x >> 29)
    };
    let (words, rest) = bytes.as_chunks::<8>();
    let mut h = words.iter().fold(0xCBF2_9CE4_8422_2325, |h, w| mix(h, u64::from_le_bytes(*w)));
    let mut tail = [0u8; 8];
    tail[..rest.len()].copy_from_slice(rest);
    h = mix(mix(h, u64::from_le_bytes(tail)), bytes.len() as u64);
    format!("{h:016x}")
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.bytes.len()).ok_or("a section ends early")?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn align(&mut self) {
        self.at += (4 - self.at % 4) % 4;
    }

    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn u32s(&mut self, n: usize) -> Result<Vec<u32>, String> {
        Ok(self.take(n * 4)?.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect())
    }

    fn f32s(&mut self, n: usize) -> Result<Vec<f32>, String> {
        Ok(self.take(n * 4)?.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect())
    }

    fn block(&mut self, vertices: usize, index_bytes: usize) -> Result<Block, String> {
        let k = self.u32()? as usize;
        let scale = self.f32()?;
        let indices = if k == vertices {
            Vec::new()
        } else if index_bytes == 2 {
            let raw = self.take(k * 2)?;
            raw.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c) as u32).collect()
        } else {
            self.u32s(k)?
        };
        self.align();
        let deltas = self.take(k * 6)?.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect();
        self.align();
        if indices.iter().any(|i| *i as usize >= vertices) {
            return Err("a shape block points outside the vertices".into());
        }
        Ok(Block { indices, scale, deltas })
    }

    fn csr(&mut self) -> Result<Csr, String> {
        let rows = self.u32()? as usize;
        let cols = self.u32()? as usize;
        let starts = self.u32s(rows + 1)?;
        let n = *starts.last().unwrap_or(&0) as usize;
        if starts.windows(2).any(|w| w[0] > w[1]) {
            return Err("a sparse matrix has unordered rows".into());
        }
        let columns = self.u32s(n)?;
        let values = self.f32s(n)?;
        if columns.iter().any(|c| *c as usize >= cols) {
            return Err("a sparse matrix points outside its columns".into());
        }
        Ok(Csr { rows, cols, starts, columns, values })
    }
}

fn sections(bytes: &[u8]) -> Result<BTreeMap<[u8; 4], &[u8]>, String> {
    if bytes.len() < 12 || &bytes[..6] != MAGIC {
        return Err("not an F3BODY file".into());
    }
    let format = u16::from_le_bytes([bytes[6], bytes[7]]);
    if format != FORMAT {
        return Err(format!("F3BODY format {format} is not supported (this build reads format {FORMAT})"));
    }
    let count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let mut out = BTreeMap::new();
    for k in 0..count {
        let at = 12 + 12 * k;
        let entry = bytes.get(at..at + 12).ok_or("the section table ends early")?;
        let tag: [u8; 4] = entry[..4].try_into().unwrap();
        let offset = u32::from_le_bytes(entry[4..8].try_into().unwrap()) as usize;
        let length = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let data = bytes.get(offset..offset.checked_add(length).ok_or("a section is too long")?).ok_or("a section lies outside the file")?;
        out.insert(tag, data);
    }
    Ok(out)
}

fn triangulate(base: &[Vec3], q: [u32; 4]) -> [[u32; 3]; 2] {
    let p = |i: u32| base[i as usize];
    let quality = |t: [u32; 3]| {
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        let area = (b - a).cross(c - a).length() * 0.5;
        let edges = (b - a).length_squared() + (c - b).length_squared() + (a - c).length_squared();
        if edges > 0.0 {
            4.0 * 3f32.sqrt() * area / edges
        } else {
            0.0
        }
    };
    let normal = |t: [u32; 3]| (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0]));
    let first = [[q[0], q[1], q[2]], [q[0], q[2], q[3]]];
    let second = [[q[0], q[1], q[3]], [q[1], q[2], q[3]]];
    let folds = |o: &[[u32; 3]; 2]| normal(o[0]).dot(normal(o[1])) < 0.0;
    match (folds(&first), folds(&second)) {
        (true, false) => second,
        (false, true) => first,
        _ => {
            let worst = |o: &[[u32; 3]; 2]| quality(o[0]).min(quality(o[1]));
            if worst(&second) > worst(&first) {
                second
            } else {
                first
            }
        }
    }
}

impl BodyModel {
    /// Reads an F3BODY file (the bytes of `bodies/<name>.f3body` from the form3d-bodies pack).
    pub fn from_bytes(bytes: &[u8]) -> Result<BodyModel, String> {
        let s = sections(bytes)?;
        let get = |tag: &[u8; 4]| s.get(tag).copied();
        let need = |tag: &[u8; 4]| get(tag).ok_or_else(|| format!("F3BODY has no {} section", String::from_utf8_lossy(tag)));
        let meta: Meta = serde_json::from_slice(need(b"META")?).map_err(|e| format!("F3BODY META: {e}"))?;
        if meta.format != FORMAT {
            return Err(format!("F3BODY META format {} is not {FORMAT}", meta.format));
        }
        let kind = match meta.kind.as_str() {
            "mhr" => Kind::Mhr,
            "mpfb" => Kind::Mpfb,
            other => return Err(format!("F3BODY kind {other} is not known")),
        };
        let (v, m, j) = (meta.vertices, meta.mesh_vertices, meta.joints.len());
        if m > v || meta.parents.len() != j || meta.influences == 0 || meta.influences > 8 || !matches!(meta.index_bytes, 2 | 4) {
            return Err("F3BODY META counts do not agree".into());
        }
        let mut parents = Vec::with_capacity(j);
        for (k, p) in meta.parents.iter().enumerate() {
            if *p >= k as i32 {
                return Err("F3BODY joints are not ordered parents first".into());
            }
            parents.push(if *p < 0 { None } else { Some(*p as usize) });
        }
        let read = |tag: &[u8; 4]| -> Result<Reader, String> { Ok(Reader { bytes: need(tag)?, at: 0 }) };
        let base: Vec<Vec3> = read(b"BASE")?.f32s(v * 3)?.as_chunks::<3>().0.iter().map(|c| Vec3::from_array(*c)).collect();
        let tris = |tag: &[u8; 4], n: usize| -> Result<Vec<u32>, String> { if n == 0 { Ok(Vec::new()) } else { read(tag)?.u32s(n) } };
        let t = tris(b"TRIS", meta.triangles * 3)?;
        let q = tris(b"QUAD", meta.quads * 4)?;
        let ut = tris(b"UVTR", meta.triangles * 3)?;
        let uq = tris(b"UVQD", meta.quads * 4)?;
        if t.iter().chain(&q).any(|i| *i as usize >= m) || ut.iter().chain(&uq).any(|i| *i as usize >= meta.uvs) {
            return Err("F3BODY faces point outside the mesh".into());
        }
        let uv: Vec<[f32; 2]> = read(b"UVXY")?.f32s(meta.uvs * 2)?.as_chunks::<2>().0.to_vec();
        let mut triangles: Vec<[u32; 3]> = t.as_chunks::<3>().0.to_vec();
        let mut uv_triangles: Vec<[u32; 3]> = ut.as_chunks::<3>().0.to_vec();
        for (quad, uvq) in q.as_chunks::<4>().0.iter().zip(uq.as_chunks::<4>().0) {
            let quad = [quad[0], quad[1], quad[2], quad[3]];
            let pair = triangulate(&base, quad);
            for tri in pair {
                triangles.push(tri);
                let corner = |x: u32| uvq[quad.iter().position(|y| *y == x).unwrap_or(0)];
                uv_triangles.push([corner(tri[0]), corner(tri[1]), corner(tri[2])]);
            }
        }
        let k = meta.influences;
        let mut skin = read(b"SKIN")?;
        let raw_j = skin.take(m * k * 2)?;
        let raw_w = skin.take(m * k * 2)?;
        let skin_joints: Vec<u16> = raw_j.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        if skin_joints.iter().any(|x| *x as usize >= j) {
            return Err("F3BODY skin names a joint it does not have".into());
        }
        let mut skin_weights: Vec<f32> = raw_w.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c) as f32 / 65535.0).collect();
        for w in skin_weights.chunks_exact_mut(k) {
            let total: f32 = w.iter().sum();
            if total > 0.0 {
                w.iter_mut().for_each(|x| *x /= total);
            }
        }
        let rest_position: Vec<Vec3> = read(b"JPOS")?.f32s(j * 3)?.as_chunks::<3>().0.iter().map(|c| Vec3::from_array(*c)).collect();
        let rest_rotation: Vec<Quat> = read(b"JROT")?.f32s(j * 4)?.as_chunks::<4>().0.iter().map(|c| Quat::from_xyzw(c[0], c[1], c[2], c[3]).normalize()).collect();
        let mut reg = read(b"JREG")?;
        let starts = reg.u32s(j + 1)?;
        let n = *starts.last().unwrap_or(&0) as usize;
        let idx = reg.u32s(n)?;
        let wts = reg.f32s(n)?;
        if idx.iter().any(|i| *i as usize >= v) || starts.windows(2).any(|w| w[0] > w[1]) {
            return Err("F3BODY joint regressor points outside the vertices".into());
        }
        let regressor = (0..j).map(|r| (starts[r] as usize..starts[r + 1] as usize).map(|x| (idx[x], wts[x])).collect()).collect();
        let mut shap = read(b"SHAP")?;
        let blocks = (0..meta.components.len()).map(|_| shap.block(v, meta.index_bytes)).collect::<Result<Vec<_>, _>>()?;
        let transform = get(b"PXFM").map(|b| Reader { bytes: b, at: 0 }.csr()).transpose()?;
        if let Some(x) = &transform {
            if x.rows != j * 7 || x.cols != meta.parameters.len() {
                return Err("F3BODY parameter transform does not match the joints and parameters".into());
            }
        }
        let (w1, w2, first) = match (&meta.correctives, get(b"CRW1"), get(b"CRW2")) {
            (Some(c), Some(a), Some(b)) => {
                let w1 = Reader { bytes: a, at: 0 }.csr()?;
                if w1.rows != c.hidden || w1.cols != c.features || c.features != (j.saturating_sub(c.first_joint)) * 6 {
                    return Err("F3BODY pose correctives do not match the joints".into());
                }
                let mut r = Reader { bytes: b, at: 0 };
                let w2 = (0..c.hidden).map(|_| r.block(v, meta.index_bytes)).collect::<Result<Vec<_>, _>>()?;
                (Some(w1), w2, c.first_joint)
            }
            _ => (None, Vec::new(), 0),
        };
        let crown = read(b"CRWN")?;
        let crown_n = crown.bytes.len() / 4;
        let crown = Reader { bytes: crown.bytes, at: 0 }.u32s(crown_n)?;
        if crown.is_empty() || crown.iter().any(|i| *i as usize >= m) {
            return Err("F3BODY has no crown inside the mesh".into());
        }
        let find = |name: &str| meta.joints.iter().position(|x| x == name);
        let mut roles = BTreeMap::new();
        for (role, value) in &meta.roles {
            let names: Vec<String> = match value {
                serde_json::Value::String(s) => vec![s.clone()],
                other => serde_json::from_value(other.clone()).map_err(|e| format!("F3BODY role {role}: {e}"))?,
            };
            let ids = names.iter().map(|n| find(n).ok_or_else(|| format!("F3BODY role {role} names joint {n}, which it does not have"))).collect::<Result<Vec<_>, _>>()?;
            roles.insert(role.clone(), ids);
        }
        let foot = |side: &str| -> Result<Vec<usize>, String> {
            meta.feet.get(side).map_or(Ok(Vec::new()), |names| names.iter().map(|n| find(n).ok_or_else(|| format!("F3BODY foot joint {n} is missing"))).collect())
        };
        let feet = [foot("left")?, foot("right")?];
        let mut foot_vertices = [Vec::new(), Vec::new()];
        for vi in 0..m {
            let w = &skin_weights[vi * k..vi * k + k];
            let best = (0..k).max_by(|a, b| w[*a].total_cmp(&w[*b]).then(b.cmp(a))).unwrap_or(0);
            let joint = skin_joints[vi * k + best] as usize;
            for side in 0..2 {
                if feet[side].contains(&joint) {
                    foot_vertices[side].push(vi as u32);
                }
            }
        }
        let mut render = Vec::new();
        let mut seen: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        let mut render_triangles = Vec::with_capacity(triangles.len());
        for (tri, uvt) in triangles.iter().zip(&uv_triangles) {
            let mut out = [0u32; 3];
            for c in 0..3 {
                let key = (tri[c], uvt[c]);
                out[c] = *seen.entry(key).or_insert_with(|| {
                    render.push(key);
                    render.len() as u32 - 1
                });
            }
            render_triangles.push(out);
        }
        let axes = meta.macros.as_ref().map_or(Vec::new(), |m| m.axes.iter().map(|(name, points)| Axis { name: name.clone(), points: points.clone() }).collect());
        let mut model = BodyModel {
            name: meta.name,
            kind,
            metres_per_unit: meta.metres_per_unit,
            joints: meta.joints,
            parents,
            components: meta.components,
            controls: meta.controls,
            parameters: meta.parameters,
            axes,
            source: meta.source,
            macro_default: meta.macros.map(|m| m.default).unwrap_or_default(),
            base,
            mesh_vertices: m,
            triangles,
            uv,
            skin_joints,
            skin_weights,
            influences: k,
            rest_position,
            rest_rotation,
            regressor,
            blocks,
            transform,
            w1,
            w2,
            first_corrective_joint: first,
            crown,
            roles,
            foot_vertices,
            render,
            render_triangles,
            width_default: (1.0, 1.0),
            digest: digest(bytes),
        };
        let rest = model.rest(&crate::Shape::default());
        model.width_default = crate::pose::widths(&model, &rest);
        Ok(model)
    }

    pub fn vertex_count(&self) -> usize {
        self.mesh_vertices
    }

    /// The `digest` of the F3BODY file this model was read from, so a value measured on one release of a body can
    /// tell when it meets another.
    pub fn digest(&self) -> &str {
        &self.digest
    }

    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }

    pub fn joint(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|j| j == name)
    }

    pub fn role(&self, role: &str) -> Option<&[usize]> {
        self.roles.get(role).map(|v| v.as_slice())
    }

    /// The seam map: for each vertex of `render_mesh` and of `rigged`'s mesh (in their order), the body vertex
    /// it comes from and its texture coordinate index. Morph targets and layers made on the body map onto the
    /// rendered or rigged mesh by `seam_map()[i].0`.
    pub fn seam_map(&self) -> &[(u32, u32)] {
        &self.render
    }

    /// The crown vertices the height pin measures to.
    pub fn crown(&self) -> &[u32] {
        &self.crown
    }

    /// A mesh vertex's skin influences as (joint, weight), strongest first, zero weights left out.
    pub fn influences_of(&self, vertex: usize) -> Vec<(usize, f32)> {
        let k = self.influences;
        let mut out: Vec<(usize, f32)> = (0..k)
            .map(|s| (self.skin_joints[vertex * k + s] as usize, self.skin_weights[vertex * k + s]))
            .filter(|(_, w)| *w > 0.0)
            .collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        out
    }

    /// Adds `weight` times shape component `component`'s vertex deltas to `out` (the model's own units, every
    /// vertex helpers included), the same blend `rest` uses; out-of-range components add nothing.
    pub fn add_component(&self, component: usize, out: &mut [Vec3], weight: f32) {
        if let Some(block) = self.blocks.get(component) {
            block.add_to(out, weight);
        }
    }

    /// Whether `joint` is `ancestor` or below it.
    pub fn descends_from(&self, joint: usize, ancestor: usize) -> bool {
        let mut at = Some(joint);
        while let Some(j) = at {
            if j == ancestor {
                return true;
            }
            at = self.parents.get(j).copied().flatten();
        }
        false
    }
}
