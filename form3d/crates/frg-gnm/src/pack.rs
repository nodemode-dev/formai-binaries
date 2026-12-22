use std::collections::BTreeMap;

use glam::{DMat3, DVec3};
use serde::Deserialize;

use crate::adult::AdultPoints;
use crate::mesh::GROUP_THRESHOLD;

pub const MAGIC: &[u8; 6] = b"F3GNM\0";
pub const FORMAT: u16 = 1;

/// One component of a sparse GNM basis: runs of vertices (first vertex, count) and the deltas of the vertices the
/// runs cover, in order, in metres.
#[derive(Debug, Clone, Default)]
pub struct Component {
    pub(crate) runs: Vec<(u32, u32)>,
    pub(crate) deltas: Vec<[f32; 3]>,
}

impl Component {
    /// Adds `weight` times this component into `out` (one entry per vertex; vertices past its end are skipped).
    pub fn add_to(&self, out: &mut [DVec3], weight: f64) {
        let mut k = 0usize;
        for (first, count) in &self.runs {
            let (at, n) = (*first as usize, *count as usize);
            let run = self.deltas.get(k..k + n).unwrap_or(&[]);
            for (o, d) in out.iter_mut().skip(at).zip(run) {
                *o += DVec3::new(d[0] as f64, d[1] as f64, d[2] as f64) * weight;
            }
            k += n;
        }
    }

    /// The delta at one vertex, if the component moves it.
    pub fn at(&self, vertex: u32) -> Option<[f32; 3]> {
        let mut k = 0usize;
        for (first, count) in &self.runs {
            if vertex >= *first && vertex - *first < *count {
                return self.deltas.get(k + (vertex - *first) as usize).copied();
            }
            k += *count as usize;
        }
        None
    }

    /// Every (vertex, delta) pair the component holds, in vertex order.
    pub fn entries(&self) -> impl Iterator<Item = (u32, [f32; 3])> + '_ {
        self.runs.iter().flat_map(|(f, c)| *f..*f + *c).zip(self.deltas.iter().copied())
    }

    /// How many vertices the component moves.
    pub fn len(&self) -> usize {
        self.deltas.len()
    }

    pub fn is_empty(&self) -> bool {
        self.deltas.is_empty()
    }
}

/// Rows of a sparse matrix over the vertices: per row, its vertices and values.
#[derive(Debug, Clone, Default)]
pub struct Rows {
    pub(crate) starts: Vec<u32>,
    pub(crate) index: Vec<u32>,
    pub(crate) values: Vec<f32>,
}

impl Rows {
    /// A row's (vertex, value) pairs; empty for a row there is not.
    pub fn row(&self, r: usize) -> impl Iterator<Item = (u32, f32)> + '_ {
        let span = self.starts.get(r).zip(self.starts.get(r + 1)).map_or(0..0, |(a, b)| *a as usize..*b as usize);
        let (index, values) = (self.index.get(span.clone()).unwrap_or(&[]), self.values.get(span).unwrap_or(&[]));
        index.iter().copied().zip(values.iter().copied())
    }

    pub fn rows(&self) -> usize {
        self.starts.len().saturating_sub(1)
    }
}

// The decoder below is a Rust port of the dense decoder in GNM's semantic_sampler.py, Copyright 2026 Google LLC,
// Apache-2.0, changed (rewritten in Rust, lengths checked); see NOTICE.md.

/// A dense layer of a semantic sampler decoder: `inputs` by `outputs` kernel (row-major, input rows), bias, and
/// whether a ReLU follows.
#[derive(Debug, Clone)]
pub struct Layer {
    pub inputs: usize,
    pub outputs: usize,
    pub relu: bool,
    pub kernel: Vec<f32>,
    pub bias: Vec<f32>,
}

/// A semantic sampler decoder: a latent vector and a condition vector, concatenated, through dense layers.
#[derive(Debug, Clone)]
pub struct Decoder {
    pub latent: usize,
    pub condition: usize,
    pub layers: Vec<Layer>,
}

impl Decoder {
    /// The decoder's output for one latent and condition vector: each layer is `x @ kernel + bias`, then a ReLU
    /// where the layer has one, as GNM's NumPy decoder runs it.
    pub fn predict(&self, latent: &[f32], condition: &[f32]) -> Result<Vec<f32>, String> {
        if latent.len() != self.latent || condition.len() != self.condition {
            return Err(format!("the decoder takes {} latent and {} condition values, got {} and {}", self.latent, self.condition, latent.len(), condition.len()));
        }
        let mut x: Vec<f32> = latent.iter().chain(condition).copied().collect();
        for layer in &self.layers {
            let mut y = layer.bias.clone();
            for (i, xi) in x.iter().enumerate() {
                if *xi == 0.0 {
                    continue;
                }
                let row = layer.kernel.chunks_exact(layer.outputs.max(1)).nth(i).ok_or("the decoder's layers do not chain")?;
                for (o, k) in y.iter_mut().zip(row) {
                    *o += xi * k;
                }
            }
            if layer.relu {
                for v in y.iter_mut() {
                    *v = v.max(0.0);
                }
            }
            x = y;
        }
        Ok(x)
    }
}

#[derive(Debug, Clone, Deserialize)]
struct JointMeta {
    name: String,
    parent: i64,
}

#[derive(Debug, Clone, Deserialize)]
struct Meta {
    format: u16,
    name: String,
    variant: String,
    gnm_version: String,
    vertices: usize,
    quads: usize,
    joints: Vec<JointMeta>,
    identity_names: Vec<String>,
    expression_names: Vec<String>,
    components: Vec<String>,
    groups: Vec<String>,
    rotation_frame: String,
    #[serde(default)]
    source: serde_json::Value,
}

/// A GNM head model read from an F3GNM file of the form3d-gnm pack: Google's GNM Head v4.0 (Apache-2.0), template,
/// identity and expression bases, joints and skinning, topology with texture coordinates, mesh components, vertex
/// groups, mirror indices, the head_sparse_68 landmarks and, for the full head, the two semantic sampler decoders.
/// Units are metres, x to the head's left, y up, z forward.
#[derive(Debug, Clone)]
pub struct GnmModel {
    pub name: String,
    pub variant: String,
    pub gnm_version: String,
    pub joints: Vec<String>,
    pub parents: Vec<Option<usize>>,
    pub identity_names: Vec<String>,
    pub expression_names: Vec<String>,
    pub components: Vec<String>,
    pub groups: Vec<String>,
    pub source: serde_json::Value,
    pub(crate) template: Vec<DVec3>,
    pub(crate) joint_template: Vec<DVec3>,
    pub(crate) bone: Vec<DMat3>,
    pub(crate) identity: Vec<Component>,
    pub(crate) joint_identity: Vec<[f32; 3]>,
    pub(crate) expression: Vec<Component>,
    pub(crate) skin: Vec<Vec<(u16, f32)>>,
    pub(crate) skin_dense: Vec<f32>,
    pub(crate) regressor: Rows,
    pub(crate) quads: Vec<[u32; 4]>,
    pub(crate) quad_uvs: Vec<[[f32; 2]; 4]>,
    pub(crate) group_rows: Rows,
    pub(crate) mirror: Vec<u32>,
    pub(crate) landmarks68: Vec<[(u32, f32); 3]>,
    pub(crate) identity_decoder: Option<Decoder>,
    pub(crate) expression_decoder: Option<Decoder>,
    pub(crate) group_index: BTreeMap<String, usize>,
    pub(crate) adult: AdultPoints,
}

fn product(factors: &[usize]) -> Result<usize, String> {
    factors.iter().try_fold(1usize, |a, b| a.checked_mul(*b)).ok_or_else(|| "F3GNM count overflows".into())
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    what: &'static str,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.data.len()).ok_or_else(|| format!("F3GNM section {} is truncated", self.what))?;
        let out = &self.data[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u32s(&mut self, n: usize) -> Result<Vec<u32>, String> {
        let b = self.take(n.checked_mul(4).ok_or("F3GNM count overflows")?)?;
        Ok(b.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect())
    }

    fn f32s(&mut self, n: usize) -> Result<Vec<f32>, String> {
        let b = self.take(n.checked_mul(4).ok_or("F3GNM count overflows")?)?;
        Ok(b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect())
    }

    fn i32s(&mut self, n: usize) -> Result<Vec<i32>, String> {
        let b = self.take(n.checked_mul(4).ok_or("F3GNM count overflows")?)?;
        Ok(b.as_chunks::<4>().0.iter().map(|c| i32::from_le_bytes(*c)).collect())
    }

    fn done(&self) -> Result<(), String> {
        if self.at == self.data.len() {
            Ok(())
        } else {
            Err(format!("F3GNM section {} has {} bytes left over", self.what, self.data.len() - self.at))
        }
    }
}

fn sections(bytes: &[u8]) -> Result<BTreeMap<[u8; 4], &[u8]>, String> {
    if bytes.len() < 12 || &bytes[..6] != MAGIC {
        return Err("not an F3GNM file".into());
    }
    let format = u16::from_le_bytes([bytes[6], bytes[7]]);
    if format != FORMAT {
        return Err(format!("F3GNM format {format} is not the format {FORMAT} this frg-gnm reads"));
    }
    let count = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    let mut out = BTreeMap::new();
    for k in 0..count {
        let at = 12 + 12 * k;
        let row = bytes.get(at..at + 12).ok_or("F3GNM section table is truncated")?;
        let tag = [row[0], row[1], row[2], row[3]];
        let offset = u32::from_le_bytes([row[4], row[5], row[6], row[7]]) as usize;
        let length = u32::from_le_bytes([row[8], row[9], row[10], row[11]]) as usize;
        let body = offset.checked_add(length).and_then(|end| bytes.get(offset..end)).ok_or_else(|| format!("F3GNM section {} lies outside the file", String::from_utf8_lossy(&tag)))?;
        out.insert(tag, body);
    }
    Ok(out)
}

fn basis(data: &[u8], what: &'static str, vertices: usize, expected: usize) -> Result<Vec<Component>, String> {
    let mut r = Reader { data, at: 0, what };
    let n = r.u32()? as usize;
    if n != expected {
        return Err(format!("F3GNM {what} has {n} components, META names {expected}"));
    }
    let mut out = Vec::new();
    for _ in 0..n {
        let runs = r.u32()? as usize;
        let count = r.u32()? as usize;
        let pairs = r.u32s(product(&[runs, 2])?)?;
        let runs: Vec<(u32, u32)> = pairs.as_chunks::<2>().0.iter().map(|p| (p[0], p[1])).collect();
        let covered = runs.iter().try_fold(0usize, |a, (_, c)| a.checked_add(*c as usize));
        if covered != Some(count) || runs.iter().any(|(f, c)| (*f as usize).saturating_add(*c as usize) > vertices) {
            return Err(format!("F3GNM {what} has a run outside the mesh"));
        }
        let values = r.f32s(product(&[count, 3])?)?;
        out.push(Component { runs, deltas: values.as_chunks::<3>().0.to_vec() });
    }
    r.done()?;
    Ok(out)
}

fn rows(data: &[u8], what: &'static str, rows: usize, vertices: usize) -> Result<Rows, String> {
    let mut r = Reader { data, at: 0, what };
    let starts = r.u32s(rows + 1)?;
    let n = *starts.last().unwrap_or(&0) as usize;
    if starts.windows(2).any(|w| w[0] > w[1]) || starts[0] != 0 {
        return Err(format!("F3GNM {what} row starts are not ordered"));
    }
    let index = r.u32s(n)?;
    let values = r.f32s(n)?;
    r.done()?;
    if index.iter().any(|v| *v as usize >= vertices) {
        return Err(format!("F3GNM {what} names a vertex outside the mesh"));
    }
    Ok(Rows { starts, index, values })
}

fn decoder(data: &[u8], what: &'static str, outputs: usize) -> Result<Decoder, String> {
    let mut r = Reader { data, at: 0, what };
    let latent = r.u32()? as usize;
    let condition = r.u32()? as usize;
    let count = r.u32()? as usize;
    let mut width = latent.checked_add(condition).ok_or("F3GNM count overflows")?;
    let mut layers = Vec::new();
    for _ in 0..count {
        let inputs = r.u32()? as usize;
        let out = r.u32()? as usize;
        let act = r.u32()?;
        if inputs != width || act > 1 {
            return Err(format!("F3GNM {what} has a layer that does not chain"));
        }
        let kernel = r.f32s(product(&[inputs, out])?)?;
        let bias = r.f32s(out)?;
        layers.push(Layer { inputs, outputs: out, relu: act == 1, kernel, bias });
        width = out;
    }
    r.done()?;
    if width != outputs {
        return Err(format!("F3GNM {what} gives {width} values for {outputs} components"));
    }
    Ok(Decoder { latent, condition, layers })
}

impl GnmModel {
    /// Reads an F3GNM file (`gnm/gnm-head.f3gnm` or `gnm/gnm-openxr-head.f3gnm` of the form3d-gnm pack).
    pub fn from_bytes(bytes: &[u8]) -> Result<GnmModel, String> {
        let s = sections(bytes)?;
        let get = |tag: &[u8; 4]| s.get(tag).copied().ok_or_else(|| format!("F3GNM has no {} section", String::from_utf8_lossy(tag)));
        let meta: Meta = serde_json::from_slice(get(b"META")?).map_err(|e| format!("F3GNM META: {e}"))?;
        if meta.format != FORMAT {
            return Err(format!("F3GNM META format {} is not {FORMAT}", meta.format));
        }
        if meta.rotation_frame != "world_aligned" {
            return Err(format!("F3GNM rotation frame {} is not read by this frg-gnm", meta.rotation_frame));
        }
        let (v, j, q) = (meta.vertices, meta.joints.len(), meta.quads);
        let (ni, ne, ng) = (meta.identity_names.len(), meta.expression_names.len(), meta.groups.len());
        let f = |tag: &[u8; 4], what: &'static str, size: &[usize]| -> Result<Vec<f32>, String> {
            let mut r = Reader { data: get(tag)?, at: 0, what };
            let out = r.f32s(product(size)?)?;
            r.done()?;
            Ok(out)
        };
        let vec3 = |x: &[f32]| x.as_chunks::<3>().0.iter().map(|c| DVec3::new(c[0] as f64, c[1] as f64, c[2] as f64)).collect::<Vec<_>>();
        let template = vec3(&f(b"TMPL", "TMPL", &[v, 3])?);
        let joint_template = vec3(&f(b"JTMP", "JTMP", &[j, 3])?);
        let bone: Vec<DMat3> = f(b"BONE", "BONE", &[j, 9])?.as_chunks::<9>().0.iter().map(|m| DMat3::from_cols_array(&[m[0], m[3], m[6], m[1], m[4], m[7], m[2], m[5], m[8]].map(|x| x as f64))).collect();
        let mut pr = Reader { data: get(b"JPAR")?, at: 0, what: "JPAR" };
        let par = pr.i32s(j)?;
        pr.done()?;
        let mut parents = Vec::with_capacity(j);
        for (k, p) in par.iter().enumerate() {
            parents.push(match *p {
                p if p < 0 => None,
                p if (p as usize) < k => Some(p as usize),
                _ => return Err("F3GNM joints are not ordered parents first".into()),
            });
        }
        if meta.joints.iter().zip(&par).any(|(m, p)| m.parent != *p as i64) {
            return Err("F3GNM META joints and JPAR disagree".into());
        }
        let identity = basis(get(b"IDVB")?, "IDVB", v, ni)?;
        let joint_identity: Vec<[f32; 3]> = f(b"IDJB", "IDJB", &[ni, j, 3])?.as_chunks::<3>().0.to_vec();
        let expression = basis(get(b"EXPB")?, "EXPB", v, ne)?;
        let skin_dense = f(b"SKIN", "SKIN", &[j, v])?;
        let mut skin: Vec<Vec<(u16, f32)>> = vec![Vec::new(); v];
        for jj in 0..j {
            for (vv, slot) in skin.iter_mut().enumerate() {
                let w = skin_dense[jj * v + vv];
                if w != 0.0 {
                    slot.push((jj as u16, w));
                }
            }
        }
        let regressor = rows(get(b"JREG")?, "JREG", j, v)?;
        let mut qr = Reader { data: get(b"QUAD")?, at: 0, what: "QUAD" };
        let quads: Vec<[u32; 4]> = qr.u32s(product(&[q, 4])?)?.as_chunks::<4>().0.to_vec();
        qr.done()?;
        if quads.iter().flatten().any(|x| *x as usize >= v) {
            return Err("F3GNM quads name a vertex outside the mesh".into());
        }
        let quad_uvs: Vec<[[f32; 2]; 4]> = f(b"QUVS", "QUVS", &[q, 8])?.as_chunks::<8>().0.iter().map(|c| [[c[0], c[1]], [c[2], c[3]], [c[4], c[5]], [c[6], c[7]]]).collect();
        let group_rows = rows(get(b"GRPS")?, "GRPS", ng, v)?;
        let mut mr = Reader { data: get(b"MIRR")?, at: 0, what: "MIRR" };
        let mirror = mr.u32s(v)?;
        mr.done()?;
        if mirror.iter().any(|m| *m as usize >= v) {
            return Err("F3GNM mirror indices leave the mesh".into());
        }
        let lm = get(b"LM68")?;
        let count = lm.len() / 24;
        let mut lr = Reader { data: lm, at: 0, what: "LM68" };
        let li = lr.u32s(count * 3)?;
        let lw = lr.f32s(count * 3)?;
        lr.done()?;
        if li.iter().any(|x| *x as usize >= v) {
            return Err("F3GNM landmarks name a vertex outside the mesh".into());
        }
        let landmarks68: Vec<[(u32, f32); 3]> = (0..count).map(|k| [(li[3 * k], lw[3 * k]), (li[3 * k + 1], lw[3 * k + 1]), (li[3 * k + 2], lw[3 * k + 2])]).collect();
        let identity_decoder = s.get(b"DECI").map(|d| decoder(d, "DECI", ni)).transpose()?;
        let expression_decoder = s.get(b"DECE").map(|d| decoder(d, "DECE", ne)).transpose()?;
        let group_index: BTreeMap<String, usize> = meta.groups.iter().enumerate().map(|(k, n)| (n.clone(), k)).collect();
        let outer = *group_index.get("skin_exterior").ok_or("F3GNM has no skin_exterior group")?;
        let outer_skin: Vec<u32> = group_rows.row(outer).filter(|(_, w)| *w > GROUP_THRESHOLD).map(|(x, _)| x).collect();
        let crown = outer_skin.iter().copied().max_by(|a, b| template[*a as usize].y.total_cmp(&template[*b as usize].y)).ok_or("F3GNM's skin_exterior group is empty")?;
        let adult = AdultPoints::new(&template, &identity, &landmarks68, crown, outer_skin)?;
        Ok(GnmModel {
            name: meta.name,
            variant: meta.variant,
            gnm_version: meta.gnm_version,
            joints: meta.joints.into_iter().map(|m| m.name).collect(),
            parents,
            identity_names: meta.identity_names,
            expression_names: meta.expression_names,
            components: meta.components,
            groups: meta.groups,
            source: meta.source,
            template,
            joint_template,
            bone,
            identity,
            joint_identity,
            expression,
            skin,
            skin_dense,
            regressor,
            quads,
            quad_uvs,
            group_rows,
            mirror,
            landmarks68,
            identity_decoder,
            expression_decoder,
            group_index,
            adult,
        })
    }

    pub fn vertex_count(&self) -> usize {
        self.template.len()
    }

    pub fn joint_count(&self) -> usize {
        self.joints.len()
    }

    pub fn identity_dim(&self) -> usize {
        self.identity.len()
    }

    pub fn expression_dim(&self) -> usize {
        self.expression.len()
    }

    /// Whether the expression basis is the 68 OpenXR-named shapes (the `openxr_head` variant).
    pub fn is_openxr(&self) -> bool {
        self.variant == "openxr_head"
    }

    pub fn joint(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|j| j == name)
    }

    pub fn expression_index(&self, name: &str) -> Option<usize> {
        self.expression_names.iter().position(|n| n == name)
    }

    pub fn identity_index(&self, name: &str) -> Option<usize> {
        self.identity_names.iter().position(|n| n == name)
    }

    /// The template vertex positions.
    pub fn template(&self) -> Vec<[f32; 3]> {
        self.template.iter().map(|p| p.as_vec3().to_array()).collect()
    }

    /// The template joint positions.
    pub fn joint_template(&self) -> Vec<[f32; 3]> {
        self.joint_template.iter().map(|p| p.as_vec3().to_array()).collect()
    }

    /// One identity component (sparse vertex deltas in metres).
    pub fn identity_component(&self, k: usize) -> Option<&Component> {
        self.identity.get(k)
    }

    /// One expression component (sparse vertex deltas in metres).
    pub fn expression_component(&self, k: usize) -> Option<&Component> {
        self.expression.get(k)
    }

    /// The skinning influences of one vertex: (joint, weight) with every non-zero weight; none for a vertex the model
    /// does not have.
    pub fn influences(&self, vertex: usize) -> &[(u16, f32)] {
        self.skin.get(vertex).map_or(&[], |s| s.as_slice())
    }

    /// The skinning weight of every vertex for one joint; empty for a joint the model does not have.
    pub fn skin_weights(&self, joint: usize) -> &[f32] {
        let v = self.vertex_count();
        if joint >= self.joint_count() {
            return &[];
        }
        &self.skin_dense[joint * v..(joint + 1) * v]
    }

    /// The joint regressor's row of one joint: the vertices and weights GNM publishes (joints follow the identity
    /// through the joint identity basis; the regressor is carried for reference).
    pub fn regressor_row(&self, joint: usize) -> Vec<(u32, f32)> {
        if joint >= self.regressor.rows() {
            return Vec::new();
        }
        self.regressor.row(joint).collect()
    }

    /// The bone-aligned template orientation of a joint as rows (the identity in v4.0).
    pub fn bone_orientation(&self, joint: usize) -> Option<[[f32; 3]; 3]> {
        self.bone.get(joint).map(|m| {
            let t = m.transpose();
            [t.x_axis.as_vec3().to_array(), t.y_axis.as_vec3().to_array(), t.z_axis.as_vec3().to_array()]
        })
    }

    /// The vertex on the other side of the mesh for every vertex.
    pub fn mirror_indices(&self) -> &[u32] {
        &self.mirror
    }

    /// The identity sampler's decoder, on the full head variant.
    pub fn identity_decoder(&self) -> Option<&Decoder> {
        self.identity_decoder.as_ref()
    }

    /// The expression sampler's decoder, on the full head variant.
    pub fn expression_decoder(&self) -> Option<&Decoder> {
        self.expression_decoder.as_ref()
    }
}
