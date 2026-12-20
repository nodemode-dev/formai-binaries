use std::collections::HashMap;
use std::fmt::Write as _;

use frg_core::Document;
use frg_drive::dqmask;
use serde_json::{json, Value};

use crate::infl::{sort_desc, Infl, MAX};
use crate::layers::{self, Layer, Layered};
use crate::ops::{bad, fail, Fail};
use crate::sym::is_left;
use crate::topo::diagonal;

pub const FORMAT: &str = "formrig.weights";
pub const VERSION: u64 = 1;

fn joint_names(doc: &Document) -> Vec<String> {
    doc.skeleton.as_ref().map_or(Vec::new(), |s| s.joints.iter().map(|j| j.name.clone()).collect())
}

fn joint_paths(doc: &Document) -> Vec<String> {
    let Some(sk) = doc.skeleton.as_ref() else { return Vec::new() };
    sk.joints
        .iter()
        .map(|j| {
            let mut parts = vec![j.name.clone()];
            let mut at = j.parent;
            let mut guard = 0;
            while let Some(p) = at {
                parts.push(sk.joints[p].name.clone());
                at = sk.joints[p].parent;
                guard += 1;
                if guard > sk.joints.len() {
                    break;
                }
            }
            parts.reverse();
            parts.join("/")
        })
        .collect()
}

fn num(out: &mut String, x: f32) {
    if x.is_finite() {
        let _ = write!(out, "{x}");
    } else {
        out.push_str("null");
    }
}

fn floats(out: &mut String, v: &[f32]) {
    out.push('[');
    for (i, x) in v.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        num(out, *x);
    }
    out.push(']');
}

fn csr(out: &mut String, rows: &[Infl]) {
    out.push_str("{\"offsets\":[0");
    let mut at = 0usize;
    for r in rows {
        at += r.len();
        let _ = write!(out, ",{at}");
    }
    out.push_str("],\"influence_ids\":[");
    let mut first = true;
    for r in rows {
        for e in r {
            if !first {
                out.push(',');
            }
            first = false;
            let _ = write!(out, "{}", e.0);
        }
    }
    out.push_str("],\"values\":[");
    first = true;
    for r in rows {
        for e in r {
            if !first {
                out.push(',');
            }
            first = false;
            num(out, e.1);
        }
    }
    out.push_str("]}");
}

fn opt_floats(out: &mut String, v: &Option<Vec<f32>>) {
    match v {
        Some(x) => floats(out, x),
        None => out.push_str("null"),
    }
}

pub fn export_formrig(doc: &Document, mi: usize, all: bool) -> Result<String, Fail> {
    let mesh = doc.meshes.get(mi).ok_or_else(|| bad(format!("there is no mesh {mi}")))?;
    if !mesh.skinned() {
        return Err(fail("no_skin", format!("mesh {mi} carries no skin weights; bind first")));
    }
    let names = joint_names(doc);
    let paths = joint_paths(doc);
    let stack = layers::layered(doc, mi);
    let (base, layer_list, dq) = if all {
        (stack.base.clone(), stack.layers.clone(), stack.blend_base.clone())
    } else {
        (layers::composite_rows(doc, mi), Vec::new(), dqmask::load(doc, mi))
    };
    let dq_any = dq.as_ref().is_some_and(|d| d.iter().any(|x| *x != 0.0));
    let mut out = String::new();
    let _ = write!(out, "{{\"format\":\"{FORMAT}\",\"version\":{VERSION},\"mesh\":{{\"name\":{},\"vertex_count\":{},\"positions\":[", json!(mesh.name), mesh.positions.len());
    for (i, p) in mesh.positions.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "{},{},{}", p[0], p[1], p[2]);
    }
    out.push(']');
    if !mesh.uvs.is_empty() {
        out.push_str(",\"uv\":[");
        for (i, p) in mesh.uvs.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(out, "{},{}", p[0], p[1]);
        }
        out.push(']');
    }
    out.push_str("},\"influences\":[");
    for (i, n) in names.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let side = match is_left(n) {
            Some(true) => "\"left\"",
            Some(false) => "\"right\"",
            None => "null",
        };
        let _ = write!(out, "{{\"name\":{},\"path\":{},\"label_side\":{side}}}", json!(n), json!(paths[i]));
    }
    let method = if dq_any { "blended" } else { "lbs" };
    let _ = write!(out, "],\"skinning_method\":\"{method}\",\"base\":");
    csr(&mut out, &base);
    out.push_str(",\"dq_mask\":");
    opt_floats(&mut out, &dq);
    let _ = write!(out, ",\"active\":{},\"layers\":[", if all { layers::active_of(doc, mi) } else { -1 });
    for (i, l) in layer_list.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "{{\"name\":{},\"enabled\":{},\"opacity\":{},\"mode\":{},\"locked_influences\":{},\"replace_set\":{},\"mask\":", json!(l.name), l.enabled, l.opacity, json!(l.mode), json!(l.locked), json!(l.set));
        opt_floats(&mut out, &l.mask);
        out.push_str(",\"dq\":");
        opt_floats(&mut out, &l.blend);
        out.push_str(",\"weights\":");
        csr(&mut out, &l.rows);
        out.push('}');
    }
    out.push_str("]}");
    Ok(out)
}

fn maya_value(out: &mut String, x: f32, precision: Option<usize>) {
    match precision {
        Some(p) => {
            let _ = write!(out, "{x:.p$}");
        }
        None => {
            let _ = write!(out, "{x}");
        }
    }
}

pub fn export_maya(doc: &Document, mi: usize, as_json: bool, precision: Option<usize>, tolerance: f32) -> Result<String, Fail> {
    let mesh = doc.meshes.get(mi).ok_or_else(|| bad(format!("there is no mesh {mi}")))?;
    if !mesh.skinned() {
        return Err(fail("no_skin", format!("mesh {mi} carries no skin weights; bind first")));
    }
    let names = joint_names(doc);
    let n = mesh.positions.len();
    let mut columns: Vec<Vec<(usize, f32)>> = vec![Vec::new(); names.len()];
    for (v, row) in layers::composite_rows(doc, mi).iter().enumerate() {
        for e in row {
            if e.1 > tolerance && (e.0 as usize) < columns.len() {
                columns[e.0 as usize].push((v, e.1));
            }
        }
    }
    let shape = mesh.name.clone();
    let mut out = String::new();
    if as_json {
        let _ = write!(out, "{{\"deformerWeight\":{{\"headerInfo\":{{\"fileName\":\"\",\"worldMatrix\":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1]}},\"shapes\":[{{\"name\":{},\"group\":0,\"stride\":3,\"size\":{n},\"max\":{n},\"points\":[", json!(shape));
        for (i, p) in mesh.positions.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(out, "{{\"index\":{i},\"value\":[{},{},{}]}}", p[0], p[1], p[2]);
        }
        out.push_str("]}],\"weights\":[");
        let mut first = true;
        for (j, col) in columns.iter().enumerate().filter(|(_, c)| !c.is_empty()) {
            if !first {
                out.push(',');
            }
            first = false;
            let _ = write!(out, "{{\"deformer\":\"skinCluster1\",\"source\":{},\"shape\":{},\"layer\":0,\"defaultValue\":0,\"size\":{n},\"max\":{n},\"points\":[", json!(names[j]), json!(shape));
            for (i, (v, w)) in col.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{{\"index\":{v},\"value\":");
                maya_value(&mut out, *w, precision);
                out.push('}');
            }
            out.push_str("]}");
        }
        out.push_str("]}}");
        return Ok(out);
    }
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n<deformerWeight>\n  <headerInfo fileName=\"\" worldMatrix=\"1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1\"/>\n");
    let _ = writeln!(out, "  <shape name=\"{}\" group=\"0\" stride=\"3\" size=\"{n}\" max=\"{n}\">", escape(&shape));
    for (i, p) in mesh.positions.iter().enumerate() {
        let _ = writeln!(out, "    <point index=\"{i}\" value=\"{} {} {}\"/>", p[0], p[1], p[2]);
    }
    out.push_str("  </shape>\n");
    for (j, col) in columns.iter().enumerate().filter(|(_, c)| !c.is_empty()) {
        let _ = writeln!(out, "  <weights deformer=\"skinCluster1\" source=\"{}\" shape=\"{}\" layer=\"0\" defaultValue=\"0.000\" size=\"{n}\" max=\"{n}\">", escape(&names[j]), escape(&shape));
        for (v, w) in col {
            let _ = write!(out, "    <point index=\"{v}\" value=\"");
            maya_value(&mut out, *w, precision);
            out.push_str("\"/>\n");
        }
        out.push_str("  </weights>\n");
    }
    out.push_str("</deformerWeight>\n");
    Ok(out)
}

pub struct SrcInfluence {
    pub name: String,
    pub path: String,
}

pub struct SrcLayer {
    pub name: String,
    pub enabled: bool,
    pub opacity: f32,
    pub mode: String,
    pub set: Vec<usize>,
    pub locked: Vec<usize>,
    pub mask: Option<Vec<f32>>,
    pub dq: Option<Vec<f32>>,
    pub rows: Vec<Vec<(usize, f32)>>,
}

pub struct Source {
    pub kind: &'static str,
    pub vertices: usize,
    pub positions: Option<Vec<[f32; 3]>>,
    pub uv: Option<Vec<[f32; 2]>>,
    pub influences: Vec<SrcInfluence>,
    pub base: Vec<Vec<(usize, f32)>>,
    pub dq: Option<Vec<f32>>,
    pub layers: Vec<SrcLayer>,
    pub active: i64,
    pub warnings: Vec<String>,
}

fn f32_list(v: &Value) -> Option<Vec<f32>> {
    v.as_array()?.iter().map(|x| if x.is_null() { Some(f32::NAN) } else { x.as_f64().map(|f| f as f32) }).collect()
}

fn read_csr(v: &Value, n: usize) -> Result<Vec<Vec<(usize, f32)>>, Fail> {
    let offsets: Vec<usize> = v.get("offsets").and_then(Value::as_array).ok_or_else(|| bad("the weights file has no offsets"))?.iter().map(|x| x.as_u64().unwrap_or(u64::MAX) as usize).collect();
    let ids: Vec<usize> = v.get("influence_ids").and_then(Value::as_array).ok_or_else(|| bad("the weights file has no influence ids"))?.iter().map(|x| x.as_u64().unwrap_or(u64::MAX) as usize).collect();
    let vals = v.get("values").and_then(f32_list).ok_or_else(|| bad("the weights file has no values"))?;
    if offsets.len() != n + 1 || ids.len() != vals.len() || offsets.last().copied() != Some(ids.len()) || offsets.windows(2).any(|w| w[0] > w[1]) {
        return Err(bad("the weights file rows do not match its vertex count"));
    }
    Ok((0..n).map(|r| (offsets[r]..offsets[r + 1]).map(|k| (ids[k], vals[k])).collect()).collect())
}

fn parse_formrig(v: &Value) -> Result<Source, Fail> {
    let version = v.get("version").and_then(Value::as_u64).unwrap_or(0);
    if version != VERSION {
        return Err(bad(format!("the weights file is version {version}; this engine reads version {VERSION}")));
    }
    let mesh = v.get("mesh").ok_or_else(|| bad("the weights file has no mesh"))?;
    let n = mesh.get("vertex_count").and_then(Value::as_u64).ok_or_else(|| bad("the weights file has no vertex count"))? as usize;
    let positions = mesh.get("positions").and_then(f32_list).filter(|p| p.len() == 3 * n).map(|p| p.as_chunks::<3>().0.to_vec());
    let uv = mesh.get("uv").and_then(f32_list).filter(|p| p.len() == 2 * n).map(|p| p.as_chunks::<2>().0.to_vec());
    let influences: Vec<SrcInfluence> = v
        .get("influences")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("the weights file has no influences"))?
        .iter()
        .map(|i| SrcInfluence { name: i.get("name").and_then(Value::as_str).unwrap_or("").to_string(), path: i.get("path").and_then(Value::as_str).unwrap_or("").to_string() })
        .collect();
    let base = read_csr(v.get("base").ok_or_else(|| bad("the weights file has no base weights"))?, n)?;
    let dq = v.get("dq_mask").and_then(f32_list).filter(|d| d.len() == n);
    let mut layers = Vec::new();
    for l in v.get("layers").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
        let name = l.get("name").and_then(Value::as_str).unwrap_or("Layer").to_string();
        let mode = l.get("mode").and_then(Value::as_str).unwrap_or("over").to_string();
        if !layers::known_mode(&mode) {
            return Err(bad(format!("layer {name} has the mode {mode}, which this version does not know")));
        }
        layers.push(SrcLayer {
            name,
            enabled: l.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            opacity: l.get("opacity").and_then(Value::as_f64).unwrap_or(1.0) as f32,
            mode,
            set: l.get("replace_set").and_then(Value::as_array).map_or(Vec::new(), |a| a.iter().filter_map(|x| x.as_u64().map(|u| u as usize)).collect()),
            locked: l.get("locked_influences").and_then(Value::as_array).map_or(Vec::new(), |a| a.iter().filter_map(|x| x.as_u64().map(|u| u as usize)).collect()),
            mask: l.get("mask").and_then(f32_list).filter(|m| m.len() == n),
            dq: l.get("dq").and_then(f32_list).filter(|m| m.len() == n),
            rows: read_csr(l.get("weights").ok_or_else(|| bad("a layer of the weights file has no weights"))?, n)?,
        });
    }
    Ok(Source { kind: "formrig", vertices: n, positions, uv, influences, base, dq, layers, active: v.get("active").and_then(Value::as_i64).unwrap_or(-1), warnings: Vec::new() })
}

fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

struct Tag {
    name: String,
    attrs: HashMap<String, String>,
    closing: bool,
    selfclose: bool,
}

fn tags(text: &str) -> Vec<Tag> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        if text[i..].starts_with("<!--") {
            i = text[i..].find("-->").map_or(b.len(), |e| i + e + 3);
            continue;
        }
        if matches!(b.get(i + 1), Some(b'?') | Some(b'!')) {
            i = text[i..].find('>').map_or(b.len(), |e| i + e + 1);
            continue;
        }
        let mut j = i + 1;
        let mut quote = 0u8;
        while j < b.len() {
            if quote != 0 {
                if b[j] == quote {
                    quote = 0;
                }
            } else if b[j] == b'"' || b[j] == b'\'' {
                quote = b[j];
            } else if b[j] == b'>' {
                break;
            }
            j += 1;
        }
        let inner = &text[i + 1..j.min(b.len())];
        i = j + 1;
        let closing = inner.starts_with('/');
        let selfclose = inner.ends_with('/');
        let inner = inner.trim_start_matches('/').trim_end_matches('/').trim();
        let name_end = inner.find(|c: char| c.is_whitespace()).unwrap_or(inner.len());
        let name = inner[..name_end].to_string();
        let mut attrs = HashMap::new();
        let mut rest = inner[name_end..].trim_start();
        while let Some(eq) = rest.find('=') {
            let key = rest[..eq].trim().to_string();
            let after = rest[eq + 1..].trim_start();
            let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
            let Some(end) = after[1..].find(q) else { break };
            attrs.insert(key, unescape(&after[1..1 + end]));
            rest = after[end + 2..].trim_start();
        }
        out.push(Tag { name, attrs, closing, selfclose });
    }
    out
}

struct MayaWeights {
    joint: String,
    deformer: String,
    points: Vec<(usize, f32)>,
    size: usize,
}

fn maya_source(joints: Vec<MayaWeights>, shape: Vec<[f32; 3]>, kind: &'static str) -> Result<Source, Fail> {
    let mut warnings = vec!["the Maya weight file layout is not published; it was read by its element names and attributes".to_string()];
    let deformer = joints.first().map(|j| j.deformer.clone()).unwrap_or_default();
    let used: Vec<&MayaWeights> = joints.iter().filter(|j| j.deformer == deformer).collect();
    if used.is_empty() {
        return Err(bad("the Maya file holds no skin weights"));
    }
    if joints.iter().any(|j| j.deformer != deformer) {
        warnings.push(format!("the file holds more than one deformer; only {deformer} was read"));
    }
    let top = used.iter().flat_map(|j| j.points.iter().map(|p| p.0 + 1)).max().unwrap_or(0);
    let n = used.iter().map(|j| j.size).max().unwrap_or(0).max(top).max(shape.len());
    let mut base: Vec<Vec<(usize, f32)>> = vec![Vec::new(); n];
    let mut influences = Vec::new();
    for (k, j) in used.iter().enumerate() {
        influences.push(SrcInfluence { name: j.joint.clone(), path: j.joint.clone() });
        for (v, w) in &j.points {
            if *w > 0.0 {
                base[*v].push((k, *w));
            }
        }
    }
    warnings.push("Maya writes weights with three decimals and drops small ones, so a match to the original is only within about 1e-3".into());
    Ok(Source { kind, vertices: n, positions: (shape.len() == n).then_some(shape), uv: None, influences, base, dq: None, layers: Vec::new(), active: -1, warnings })
}

fn parse_maya_xml(text: &str) -> Result<Source, Fail> {
    let mut joints: Vec<MayaWeights> = Vec::new();
    let mut shape: Vec<[f32; 3]> = Vec::new();
    let mut ctx = 0u8;
    for t in tags(text) {
        match (t.name.as_str(), t.closing) {
            ("weights", false) => {
                let g = |k: &str| t.attrs.get(k).cloned().unwrap_or_default();
                joints.push(MayaWeights {
                    joint: g("source"),
                    deformer: g("deformer"),
                    points: Vec::new(),
                    size: g("max").parse().or_else(|_| g("size").parse()).unwrap_or(0),
                });
                ctx = if t.selfclose { 0 } else { 1 };
            }
            ("shape", false) => ctx = if t.selfclose { 0 } else { 2 },
            ("weights", true) | ("shape", true) => ctx = 0,
            ("point", false) => {
                let Some(i) = t.attrs.get("index").and_then(|x| x.trim().parse::<usize>().ok()) else { continue };
                let value = t.attrs.get("value").map(String::as_str).unwrap_or("");
                match ctx {
                    1 => {
                        if let (Some(j), Ok(w)) = (joints.last_mut(), value.trim().parse::<f32>()) {
                            j.points.push((i, w));
                        }
                    }
                    2 => {
                        let p: Vec<f32> = value.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                        if p.len() >= 3 {
                            if shape.len() <= i {
                                shape.resize(i + 1, [0.0; 3]);
                            }
                            shape[i] = [p[0], p[1], p[2]];
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    joints.retain(|j| !j.joint.is_empty());
    maya_source(joints, shape, "maya_xml")
}

fn walk_maya(v: &Value, joints: &mut Vec<MayaWeights>, shape: &mut Vec<[f32; 3]>) {
    match v {
        Value::Object(map) => {
            let points = map.get("points").or_else(|| map.get("point")).and_then(Value::as_array);
            if let (Some(src), Some(points)) = (map.get("source").and_then(Value::as_str), points) {
                let pts = points
                    .iter()
                    .filter_map(|p| {
                        let i = p.get("index").and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.parse().ok())))? as usize;
                        let w = p.get("value").and_then(|x| x.as_f64().or_else(|| x.as_str().and_then(|s| s.parse().ok())))? as f32;
                        Some((i, w))
                    })
                    .collect();
                let size = map.get("max").or_else(|| map.get("size")).and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0) as usize;
                joints.push(MayaWeights { joint: src.to_string(), deformer: map.get("deformer").and_then(Value::as_str).unwrap_or("").to_string(), points: pts, size });
            } else if let (true, Some(points)) = (map.contains_key("stride") || map.contains_key("group"), points) {
                for p in points {
                    let i = p.get("index").and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))).map(|x| x as usize);
                    let xyz: Option<Vec<f32>> = match p.get("value") {
                        Some(Value::String(s)) => Some(s.split_whitespace().filter_map(|x| x.parse().ok()).collect()),
                        Some(Value::Array(a)) => Some(a.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect()),
                        _ => None,
                    };
                    if let (Some(i), Some(c)) = (i, xyz.filter(|c| c.len() >= 3)) {
                        if shape.len() <= i {
                            shape.resize(i + 1, [0.0; 3]);
                        }
                        shape[i] = [c[0], c[1], c[2]];
                    }
                }
            } else {
                map.values().for_each(|x| walk_maya(x, joints, shape));
            }
        }
        Value::Array(a) => a.iter().for_each(|x| walk_maya(x, joints, shape)),
        _ => {}
    }
}

pub fn parse(text: &str, format: &str) -> Result<Source, Fail> {
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    let kind = match format {
        "auto" if trimmed.starts_with('<') => "maya_xml",
        "auto" | "formrig" | "maya_json" if trimmed.starts_with('{') || trimmed.starts_with('[') => {
            let v: Value = serde_json::from_str(trimmed).map_err(|e| bad(format!("the weights file is not valid JSON: {e}")))?;
            let is_formrig = v.get("format").and_then(Value::as_str) == Some(FORMAT);
            if format == "formrig" && !is_formrig {
                return Err(bad("the file is not a FormRig weights file"));
            }
            if is_formrig {
                return parse_formrig(&v);
            }
            let (mut joints, mut shape) = (Vec::new(), Vec::new());
            walk_maya(&v, &mut joints, &mut shape);
            joints.retain(|j| !j.joint.is_empty());
            return maya_source(joints, shape, "maya_json");
        }
        "maya_xml" => "maya_xml",
        "auto" => return Err(bad("the file is neither XML nor JSON")),
        other => return Err(bad(format!("the file does not match the format {other}"))),
    };
    if kind == "maya_xml" {
        if !trimmed.starts_with('<') {
            return Err(bad("the file is not XML"));
        }
        return parse_maya_xml(trimmed);
    }
    Err(bad("unknown weights format"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    Auto,
    Index,
    Position,
    Uv,
}

impl Match {
    pub fn parse(t: &str) -> Option<Match> {
        match t {
            "auto" => Some(Match::Auto),
            "index" => Some(Match::Index),
            "position" => Some(Match::Position),
            "uv" => Some(Match::Uv),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Error,
    Drop,
    Fold,
}

impl Missing {
    pub fn parse(t: &str) -> Option<Missing> {
        match t {
            "error" => Some(Missing::Error),
            "drop" => Some(Missing::Drop),
            "fold_to_parent" => Some(Missing::Fold),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dest {
    Active,
    Base,
    NewLayer,
}

impl Dest {
    pub fn parse(t: &str) -> Option<Dest> {
        match t {
            "active" => Some(Dest::Active),
            "base" => Some(Dest::Base),
            "new_layer" => Some(Dest::NewLayer),
            _ => None,
        }
    }
}

pub struct Options {
    pub mesh: usize,
    pub vertex_match: Match,
    pub tolerance: f32,
    pub joint_match: Vec<String>,
    pub missing: Missing,
    pub normalize: bool,
    pub dest: Dest,
    pub restore_layers: bool,
}

#[derive(Debug, Default)]
pub struct Imported {
    pub kind: &'static str,
    pub vertex_match: &'static str,
    pub matched: usize,
    pub unmatched: usize,
    pub unmatched_vertices: Vec<u32>,
    pub influences_matched: usize,
    pub influences_missing: Vec<String>,
    pub influences_folded: usize,
    pub layers: usize,
    pub blend: bool,
    pub max_error_source: f32,
    pub warnings: Vec<String>,
}

fn tail(name: &str) -> &str {
    name.rsplit([':', '|', '/']).next().unwrap_or(name)
}

type Mapped = (Vec<Option<usize>>, Vec<String>, usize);

fn map_influences(doc: &Document, src: &Source, methods: &[String], missing: Missing) -> Result<Mapped, Fail> {
    let names = joint_names(doc);
    let paths = joint_paths(doc);
    let by_name: HashMap<&str, usize> = names.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
    let by_path: HashMap<&str, usize> = paths.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
    let mut by_tail: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, n) in names.iter().enumerate() {
        by_tail.entry(tail(n)).or_default().push(i);
    }
    let order_ok = src.influences.len() == names.len();
    let mut out: Vec<Option<usize>> = Vec::new();
    let mut lost: Vec<String> = Vec::new();
    let mut folded = 0usize;
    for (k, inf) in src.influences.iter().enumerate() {
        let mut hit: Option<usize> = None;
        for m in methods {
            hit = match m.as_str() {
                "name" => by_name.get(inf.name.as_str()).copied(),
                "path" => by_path.get(inf.path.as_str()).copied(),
                "namespace" => by_tail.get(tail(&inf.name)).filter(|v| v.len() == 1).map(|v| v[0]),
                "order" if order_ok => Some(k),
                _ => None,
            };
            if hit.is_some() {
                break;
            }
        }
        if hit.is_none() && missing == Missing::Fold {
            let parts: Vec<&str> = inf.path.split('/').collect();
            for up in (0..parts.len().saturating_sub(1)).rev() {
                if let Some(i) = by_name.get(parts[up]).or_else(|| by_tail.get(tail(parts[up])).filter(|v| v.len() == 1).map(|v| &v[0])) {
                    hit = Some(*i);
                    folded += 1;
                    break;
                }
            }
        }
        if hit.is_none() {
            lost.push(inf.name.clone());
        }
        out.push(hit);
    }
    Ok((out, lost, folded))
}

fn grid_key(p: [f32; 3], cell: f32) -> [i64; 3] {
    [(p[0] / cell).floor() as i64, (p[1] / cell).floor() as i64, (p[2] / cell).floor() as i64]
}

fn nearest(points: &[[f32; 3]], queries: &[[f32; 3]], tol: f32) -> Vec<Option<usize>> {
    let cell = tol.max(1e-9);
    let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for (i, p) in points.iter().enumerate() {
        grid.entry(grid_key(*p, cell)).or_default().push(i);
    }
    queries
        .iter()
        .map(|q| {
            let k = grid_key(*q, cell);
            let mut best: Option<(f32, usize)> = None;
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(list) = grid.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) else { continue };
                        for i in list {
                            let p = points[*i];
                            let d = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
                            if d <= tol && best.is_none_or(|b| d < b.0 || (d == b.0 && *i < b.1)) {
                                best = Some((d, *i));
                            }
                        }
                    }
                }
            }
            best.map(|b| b.1)
        })
        .collect()
}

fn vertex_map(doc: &Document, mi: usize, src: &Source, o: &Options) -> Result<(Vec<Option<usize>>, &'static str), Fail> {
    let mesh = &doc.meshes[mi];
    let n = mesh.positions.len();
    let mode = match o.vertex_match {
        Match::Auto => {
            if src.vertices == n {
                Match::Index
            } else {
                Match::Position
            }
        }
        m => m,
    };
    match mode {
        Match::Index | Match::Auto => {
            if src.vertices != n {
                return Err(bad(format!("the file holds {} vertices and mesh {mi} has {n}; match by position or uv instead", src.vertices)));
            }
            Ok(((0..n).map(Some).collect(), "index"))
        }
        Match::Position => {
            let pts = src.positions.as_ref().ok_or_else(|| bad("the file carries no vertex positions; match by index instead"))?;
            let tol = o.tolerance * diagonal(&mesh.positions).max(1e-9);
            Ok((nearest(pts, &mesh.positions, tol), "position"))
        }
        Match::Uv => {
            let uv = src.uv.as_ref().ok_or_else(|| bad("the file carries no uv coordinates; match by position or index instead"))?;
            if mesh.uvs.len() != n {
                return Err(bad(format!("mesh {mi} has no uv coordinates")));
            }
            let lift = |v: &[[f32; 2]]| v.iter().map(|p| [p[0], p[1], 0.0]).collect::<Vec<_>>();
            Ok((nearest(&lift(uv), &lift(&mesh.uvs), o.tolerance.max(1e-6)), "uv"))
        }
    }
}

fn convert_row(row: &[(usize, f32)], map: &[Option<usize>], force: bool, signed: bool) -> Infl {
    let mut out: Infl = Vec::new();
    for (k, w) in row {
        let Some(j) = map.get(*k).copied().flatten() else { continue };
        if !w.is_finite() || *w == 0.0 || (*w < 0.0 && !signed) {
            continue;
        }
        match out.iter_mut().find(|e| e.0 == j as u16) {
            Some(e) => e.1 += *w,
            None => out.push((j as u16, *w)),
        }
    }
    if signed {
        out.sort_by(|x, y| y.1.abs().total_cmp(&x.1.abs()).then(x.0.cmp(&y.0)));
        out.truncate(MAX);
        return out;
    }
    sort_desc(&mut out);
    out.truncate(MAX);
    let sum: f64 = out.iter().map(|e| e.1 as f64).sum();
    if sum <= 0.0 {
        return out;
    }
    if force && (sum - 1.0).abs() > 1e-6 {
        out.iter_mut().for_each(|e| e.1 = (e.1 as f64 / sum) as f32);
        let rest: f64 = out[1..].iter().map(|e| e.1 as f64).sum();
        out[0].1 = (1.0 - rest) as f32;
    } else if !force && sum > 1.0 + 1e-6 {
        out.iter_mut().for_each(|e| e.1 = (e.1 as f64 / sum) as f32);
    }
    out
}

pub fn import(doc: &mut Document, src: &Source, o: &Options) -> Result<Imported, Fail> {
    let mi = o.mesh;
    let mesh = doc.meshes.get(mi).ok_or_else(|| bad(format!("there is no mesh {mi}")))?;
    if !mesh.skinned() {
        return Err(fail("no_skin", format!("mesh {mi} carries no skin weights; bind first")));
    }
    let n = mesh.positions.len();
    let (map, lost, folded) = map_influences(doc, src, &o.joint_match, o.missing)?;
    if o.missing == Missing::Error && !lost.is_empty() {
        let shown: Vec<&str> = lost.iter().take(20).map(String::as_str).collect();
        return Err(bad(format!("{} influences of the file match no joint: {}{}", lost.len(), shown.join(", "), if lost.len() > 20 { ", and more" } else { "" })));
    }
    let (vmap, mode) = vertex_map(doc, mi, src, o)?;
    let mut rep = Imported { kind: src.kind, vertex_match: mode, influences_matched: map.iter().filter(|m| m.is_some()).count(), influences_missing: lost, influences_folded: folded, warnings: src.warnings.clone(), ..Imported::default() };
    for (v, m) in vmap.iter().enumerate() {
        if m.is_some() {
            rep.matched += 1;
        } else {
            rep.unmatched += 1;
            if rep.unmatched_vertices.len() < 200 {
                rep.unmatched_vertices.push(v as u32);
            }
        }
    }
    if rep.matched == 0 {
        return Err(bad("no vertex of the file matches this mesh; raise the tolerance or choose another match"));
    }
    let restore = o.restore_layers && src.kind == "formrig" && !src.layers.is_empty();
    let force = o.normalize || o.dest != Dest::NewLayer || restore;
    let pick = |rows: &[Vec<(usize, f32)>], v: usize, f: bool| -> Option<Infl> { vmap[v].map(|s| convert_row(&rows[s], &map, f, false)) };
    let pick_signed = |rows: &[Vec<(usize, f32)>], v: usize| -> Option<Infl> { vmap[v].map(|s| convert_row(&rows[s], &map, false, true)) };
    let mut stack: Layered = layers::layered(doc, mi);
    let mut active = layers::active_of(doc, mi);
    let pick_blend = |d: &Option<Vec<f32>>, current: Option<&Vec<f32>>| -> Option<Vec<f32>> {
        let d = d.as_ref()?;
        let mut out = current.cloned().unwrap_or_else(|| vec![0.0; n]);
        for v in 0..n {
            if let Some(s) = vmap[v] {
                if d[s].is_finite() {
                    out[v] = d[s].clamp(0.0, 1.0);
                }
            }
        }
        Some(out)
    };
    if restore {
        for (v, base) in stack.base.iter_mut().enumerate() {
            if let Some(r) = pick(&src.base, v, true) {
                *base = r;
            }
        }
        stack.blend_base = pick_blend(&src.dq, stack.blend_base.as_ref()).filter(|b| b.iter().any(|x| *x != 0.0));
        stack.layers.clear();
        for l in &src.layers {
            let signed = layers::kind_of(&l.mode) == layers::Kind::Add;
            let rows: Vec<Infl> = (0..n).map(|v| (if signed { pick_signed(&l.rows, v) } else { pick(&l.rows, v, false) }).unwrap_or_default()).collect();
            let mut set: Vec<u16> = l.set.iter().filter_map(|k| map.get(*k).copied().flatten()).map(|j| j as u16).collect();
            set.sort_unstable();
            set.dedup();
            let remap = |a: &Option<Vec<f32>>, fill: f32| a.as_ref().map(|x| (0..n).map(|v| vmap[v].map_or(fill, |s| x[s])).collect::<Vec<f32>>());
            stack.layers.push(Layer {
                name: l.name.clone(),
                enabled: l.enabled,
                opacity: l.opacity.clamp(0.0, 1.0),
                mode: l.mode.clone(),
                locked: l.locked.iter().filter_map(|k| map.get(*k).copied().flatten()).map(|j| j as u16).collect(),
                set,
                mask: remap(&l.mask, 1.0),
                blend: remap(&l.dq, f32::NAN),
                rows,
            });
        }
        active = src.active.clamp(-1, stack.layers.len() as i64 - 1);
        rep.layers = stack.layers.len();
        rep.blend = stack.blend_base.is_some() || stack.layers.iter().any(|l| l.blend.is_some());
    } else {
        let rows = &src.base;
        match o.dest {
            Dest::NewLayer => {
                let layer_rows: Vec<Infl> = (0..n).map(|v| pick(rows, v, force).unwrap_or_default()).collect();
                if stack.layers.len() >= 64 {
                    return Err(bad("a mesh holds at most 64 layers"));
                }
                let blend = pick_blend(&src.dq, None).map(|b| (0..n).map(|v| if vmap[v].is_some() { b[v] } else { f32::NAN }).collect());
                stack.layers.push(Layer { name: "Imported".into(), enabled: true, opacity: 1.0, mode: "over".into(), locked: Vec::new(), set: Vec::new(), mask: None, blend, rows: layer_rows });
                active = stack.layers.len() as i64 - 1;
                rep.layers = 1;
            }
            Dest::Base | Dest::Active => {
                let into_layer = o.dest == Dest::Active && active >= 0 && (active as usize) < stack.layers.len();
                for v in 0..n {
                    let Some(r) = pick(rows, v, true) else { continue };
                    if r.is_empty() {
                        continue;
                    }
                    if into_layer {
                        stack.layers[active as usize].rows[v] = r;
                    } else {
                        stack.base[v] = r;
                    }
                }
                if src.dq.is_some() {
                    if into_layer {
                        let l = &mut stack.layers[active as usize];
                        let cur = l.blend.clone().unwrap_or_else(|| vec![f32::NAN; n]);
                        let mut out = cur;
                        if let Some(d) = &src.dq {
                            for v in 0..n {
                                if let Some(s) = vmap[v] {
                                    if d[s].is_finite() {
                                        out[v] = d[s].clamp(0.0, 1.0);
                                    }
                                }
                            }
                        }
                        l.blend = Some(out);
                    } else {
                        stack.blend_base = pick_blend(&src.dq, stack.blend_base.as_ref());
                    }
                    rep.blend = true;
                }
            }
        }
    }
    layers::install(doc, mi, stack, active)?;
    Ok(rep)
}
