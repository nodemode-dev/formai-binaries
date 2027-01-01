use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::Value;

use crate::{build, clips, material, vrm, FigImage, Figure};

const SPARE_BYTES: u64 = 256 << 20;
const UNPACK_RATIO: u64 = 24;
const MAX_ELEMENTS: usize = 40_000_000;
const MAX_NODES: usize = 200_000;

const KNOWN: [&str; 33] = [
    "KHR_mesh_quantization",
    "KHR_texture_transform",
    "KHR_materials_clearcoat",
    "KHR_materials_specular",
    "KHR_materials_transmission",
    "KHR_materials_ior",
    "KHR_materials_unlit",
    "KHR_materials_emissive_strength",
    "KHR_materials_pbrSpecularGlossiness",
    "KHR_materials_sheen",
    "KHR_materials_volume",
    "KHR_materials_variants",
    "KHR_materials_anisotropy",
    "KHR_materials_iridescence",
    "KHR_materials_dispersion",
    "KHR_lights_punctual",
    "KHR_xmp_json_ld",
    "KHR_node_visibility",
    "EXT_texture_webp",
    "EXT_texture_avif",
    "KHR_texture_basisu",
    "EXT_mesh_gpu_instancing",
    "VRM",
    "VRMC_vrm",
    "VRMC_springBone",
    "VRMC_springBone_extended_collider",
    "VRMC_node_constraint",
    "VRMC_materials_mtoon",
    "VRMC_materials_hdr_emissiveMultiplier",
    "VRMC_vrm_animation",
    "KHR_draco_mesh_compression",
    "EXT_meshopt_compression",
    "KHR_meshopt_compression",
];

pub(crate) struct Doc<'a> {
    pub json: Value,
    buffers: Vec<Cow<'a, [u8]>>,
    floats: HashMap<usize, Rc<Vec<f32>>>,
    left: u64,
}

pub(crate) struct Sparse {
    pub at: Vec<u32>,
    pub values: Vec<f32>,
}

pub(crate) fn rows<'v>(v: &'v Value, key: &str) -> &'v [Value] {
    v.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

pub(crate) fn index(v: &Value) -> Option<usize> {
    v.as_u64().and_then(|n| usize::try_from(n).ok())
}

pub(crate) fn number(v: &Value, or: f32) -> f32 {
    v.as_f64().map(|n| n as f32).filter(|n| n.is_finite()).unwrap_or(or)
}

pub(crate) fn numbers<const N: usize>(v: &Value, or: [f32; N]) -> [f32; N] {
    let Some(a) = v.as_array() else { return or };
    std::array::from_fn(|k| a.get(k).map_or(or[k], |x| number(x, or[k])))
}

pub(crate) fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(200).collect()
}

fn le32(b: &[u8], at: usize) -> Option<usize> {
    b.get(at..at.checked_add(4)?).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize)
}

const SHORT: &str = "The file is cut short. Save or download it again.";

fn split(bytes: &[u8]) -> Result<(&[u8], Option<&[u8]>), String> {
    if !bytes.starts_with(b"glTF") {
        let start = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
        if start.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
            return Err("This is not a glTF, GLB or VRM file.".into());
        }
        return Ok((start, None));
    }
    let version = le32(bytes, 4).ok_or(SHORT)?;
    if version != 2 {
        return Err(format!("This GLB uses version {version} of the format. Only version 2 can be opened."));
    }
    let total = le32(bytes, 8).ok_or(SHORT)?;
    if total > bytes.len() {
        return Err(SHORT.into());
    }
    let (mut at, mut json, mut bin) = (12usize, None, None);
    while at + 8 <= total {
        let size = le32(bytes, at).ok_or(SHORT)?;
        let kind = bytes.get(at + 4..at + 8).ok_or(SHORT)?;
        let end = (at + 8).checked_add(size).filter(|e| *e <= bytes.len()).ok_or(SHORT)?;
        let body = &bytes[at + 8..end];
        match kind {
            b"JSON" if json.is_none() => json = Some(body),
            b"BIN\0" if bin.is_none() => bin = Some(body),
            _ => {}
        }
        at = end;
    }
    Ok((json.ok_or("This GLB has no description inside, so it cannot be read.")?, bin))
}

fn percent(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    let hex = |c: Option<&u8>| c.and_then(|c| (*c as char).to_digit(16)).map(|d| d as u8);
    while i < b.len() {
        if b[i] == b'%' {
            if let (Some(h), Some(l)) = (hex(b.get(i + 1)), hex(b.get(i + 2))) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

pub(crate) fn neighbour(name: &str) -> Option<String> {
    let name = name.trim().replace('\\', "/");
    let name = name.strip_prefix("./").unwrap_or(&name).to_string();
    let bad = name.is_empty() || name.starts_with('/') || name.contains(':') || name.contains('\0') || name.split('/').any(|p| p == "..");
    (!bad).then_some(name)
}

pub(crate) enum Uri {
    Bytes(Vec<u8>, Option<String>),
    Missing(String),
    Refused(String),
}

pub(crate) fn open_uri(uri: &str, side: &dyn Fn(&str) -> Option<Vec<u8>>) -> Uri {
    if let Some(rest) = uri.strip_prefix("data:") {
        let Some((head, body)) = rest.split_once(',') else { return Uri::Refused("a part written inside the file is broken".into()) };
        let mime = head.split(';').next().filter(|m| !m.is_empty()).map(str::to_string);
        let bytes = if head.ends_with(";base64") { base64(body) } else { Some(percent(body).into_bytes()) };
        return match bytes {
            Some(b) => Uri::Bytes(b, mime),
            None => Uri::Refused("a part written inside the file is broken".into()),
        };
    }
    let plain = neighbour(uri);
    let decoded = neighbour(&percent(uri));
    for name in [&decoded, &plain].into_iter().flatten() {
        if let Some(b) = side(name) {
            return Uri::Bytes(b, None);
        }
    }
    match decoded {
        Some(name) => Uri::Missing(name),
        None => Uri::Refused(format!("it points outside its own folder ({})", uri.chars().take(80).collect::<String>())),
    }
}

pub(crate) fn sniff(bytes: &[u8]) -> Option<(&'static str, Option<[u32; 2]>)> {
    let be = |at: usize| bytes.get(at..at + 4).map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]));
    let be2 = |at: usize| bytes.get(at..at + 2).map(|s| u16::from_be_bytes([s[0], s[1]]) as u32);
    let le2 = |at: usize| bytes.get(at..at + 2).map(|s| u16::from_le_bytes([s[0], s[1]]) as u32);
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Some(("image/png", be(16).zip(be(20)).map(|(w, h)| [w, h])));
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut at = 2;
        while let (Some(0xFF), Some(kind)) = (bytes.get(at), bytes.get(at + 1)) {
            if *kind == 0xFF {
                at += 1;
                continue;
            }
            if matches!(kind, 0xC0..=0xCF) && !matches!(kind, 0xC4 | 0xC8 | 0xCC) {
                return Some(("image/jpeg", be2(at + 7).zip(be2(at + 5)).map(|(w, h)| [w, h])));
            }
            let Some(len) = be2(at + 2) else { break };
            at += 2 + len.max(2) as usize;
        }
        return Some(("image/jpeg", None));
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        let size = match bytes.get(12..16) {
            Some(b"VP8X") => bytes.get(24..30).map(|s| [1 + u32::from_le_bytes([s[0], s[1], s[2], 0]), 1 + u32::from_le_bytes([s[3], s[4], s[5], 0])]),
            Some(b"VP8 ") => le2(26).zip(le2(28)).map(|(w, h)| [w & 0x3FFF, h & 0x3FFF]),
            Some(b"VP8L") => bytes.get(21..25).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).map(|b| [1 + (b & 0x3FFF), 1 + ((b >> 14) & 0x3FFF)]),
            _ => None,
        };
        return Some(("image/webp", size));
    }
    if bytes.starts_with(&[0xAB, b'K', b'T', b'X']) {
        return Some(("image/ktx2", None));
    }
    if bytes.starts_with(b"BM") {
        return Some(("image/bmp", None));
    }
    if bytes.starts_with(b"DDS ") {
        return Some(("image/vnd-ms.dds", None));
    }
    if bytes.starts_with(b"GIF8") {
        return Some(("image/gif", le2(6).zip(le2(8)).map(|(w, h)| [w, h])));
    }
    if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        return Some(("image/tiff", None));
    }
    None
}

struct View {
    buffer: usize,
    start: usize,
    len: usize,
    stride: Option<usize>,
}

struct Shape {
    component: u64,
    size: usize,
    parts: usize,
    count: usize,
    normalized: bool,
}

fn component_size(c: u64) -> Option<usize> {
    match c {
        5120 | 5121 => Some(1),
        5122 | 5123 => Some(2),
        5125 | 5126 => Some(4),
        _ => None,
    }
}

fn component(b: &[u8], c: u64, normalized: bool) -> f32 {
    match (c, normalized) {
        (5126, _) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        (5120, false) => b[0] as i8 as f32,
        (5120, true) => (b[0] as i8 as f32 / 127.0).max(-1.0),
        (5121, false) => b[0] as f32,
        (5121, true) => b[0] as f32 / 255.0,
        (5122, false) => i16::from_le_bytes([b[0], b[1]]) as f32,
        (5122, true) => (i16::from_le_bytes([b[0], b[1]]) as f32 / 32767.0).max(-1.0),
        (5123, false) => u16::from_le_bytes([b[0], b[1]]) as f32,
        (5123, true) => u16::from_le_bytes([b[0], b[1]]) as f32 / 65535.0,
        (_, false) => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32,
        (_, true) => (u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64 / u32::MAX as f64) as f32,
    }
}

fn whole(b: &[u8], c: u64) -> u32 {
    match c {
        5120 | 5121 => b[0] as u32,
        5122 | 5123 => u16::from_le_bytes([b[0], b[1]]) as u32,
        _ => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
    }
}

const BROKEN: &str = "The file is damaged: a list of numbers points past its end.";

impl Doc<'_> {
    pub fn at(&self, key: &str, i: usize) -> &Value {
        self.json.get(key).and_then(|v| v.get(i)).unwrap_or(&Value::Null)
    }

    pub fn spend(&mut self, bytes: usize) -> Result<(), String> {
        self.left = self.left.checked_sub(bytes as u64).ok_or("This file unpacks to far more than its size. It is damaged or not safe to open.")?;
        Ok(())
    }

    fn view(&self, i: usize) -> Result<View, String> {
        let v = self.at("bufferViews", i);
        if v.is_null() {
            return Err(BROKEN.into());
        }
        let buffer = index(&v["buffer"]).ok_or(BROKEN)?;
        let start = index(&v["byteOffset"]).unwrap_or(0);
        let len = index(&v["byteLength"]).ok_or(BROKEN)?;
        let whole = self.buffers.get(buffer).ok_or(BROKEN)?;
        let end = start.checked_add(len).ok_or(BROKEN)?;
        if end > whole.len() {
            if whole.is_empty() && ["EXT_meshopt_compression", "KHR_meshopt_compression"].iter().any(|e| !v["extensions"][*e].is_null()) {
                return Err(MESHOPT.into());
            }
            return Err(SHORT.into());
        }
        let stride = index(&v["byteStride"]).filter(|s| *s > 0);
        Ok(View { buffer, start, len, stride })
    }

    pub fn view_bytes(&self, i: usize) -> Result<&[u8], String> {
        let v = self.view(i)?;
        Ok(&self.buffers[v.buffer][v.start..v.start + v.len])
    }

    fn shape(&self, i: usize) -> Result<Shape, String> {
        let a = self.at("accessors", i);
        if a.is_null() {
            return Err("The file is damaged: it asks for a list of numbers that is not there.".into());
        }
        let component = a["componentType"].as_u64().unwrap_or(0);
        let size = component_size(component).ok_or("The file stores numbers in a form that is not known.")?;
        let parts = match a["type"].as_str().unwrap_or_default() {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" | "MAT2" => 4,
            "MAT3" => 9,
            "MAT4" => 16,
            _ => return Err("The file stores numbers in a form that is not known.".into()),
        };
        let count = index(&a["count"]).ok_or(BROKEN)?;
        if count > MAX_ELEMENTS {
            return Err("One part of this file is too large to open.".into());
        }
        Ok(Shape { component, size, parts, count, normalized: a["normalized"].as_bool().unwrap_or(false) })
    }

    pub fn count(&self, i: usize) -> Result<usize, String> {
        self.shape(i).map(|s| s.count)
    }

    pub fn parts(&self, i: usize) -> Result<usize, String> {
        self.shape(i).map(|s| s.parts)
    }

    fn walk(&self, view: usize, offset: usize, s: &Shape, count: usize, mut each: impl FnMut(&[u8])) -> Result<(), String> {
        if count == 0 {
            return Ok(());
        }
        let v = self.view(view)?;
        let wide = s.size * s.parts;
        let stride = v.stride.unwrap_or(wide);
        let last = stride.checked_mul(count - 1).and_then(|n| n.checked_add(offset)).and_then(|n| n.checked_add(wide)).ok_or(BROKEN)?;
        if last > v.len {
            return Err(BROKEN.into());
        }
        let b = &self.buffers[v.buffer][v.start + offset..v.start + v.len];
        for k in 0..count {
            each(&b[k * stride..k * stride + wide]);
        }
        Ok(())
    }

    fn sparse(&self, i: usize, s: &Shape) -> Result<Option<Sparse>, String> {
        let sp = &self.at("accessors", i)["sparse"];
        if sp.is_null() {
            return Ok(None);
        }
        let n = index(&sp["count"]).ok_or(BROKEN)?;
        if n > s.count {
            return Err(BROKEN.into());
        }
        let c = sp["indices"]["componentType"].as_u64().unwrap_or(0);
        if !matches!(c, 5121 | 5123 | 5125) {
            return Err(BROKEN.into());
        }
        let shape = Shape { component: c, size: component_size(c).ok_or(BROKEN)?, parts: 1, count: n, normalized: false };
        let view = index(&sp["indices"]["bufferView"]).ok_or(BROKEN)?;
        let mut at = Vec::new();
        self.walk(view, index(&sp["indices"]["byteOffset"]).unwrap_or(0), &shape, n, |b| at.push(whole(b, c)))?;
        if at.iter().any(|v| *v as usize >= s.count) {
            return Err(BROKEN.into());
        }
        let mut values = Vec::new();
        let view = index(&sp["values"]["bufferView"]).ok_or(BROKEN)?;
        self.walk(view, index(&sp["values"]["byteOffset"]).unwrap_or(0), s, n, |b| values.extend(b.chunks_exact(s.size).map(|x| component(x, s.component, s.normalized))))?;
        Ok(Some(Sparse { at, values }))
    }

    pub fn only_sparse(&mut self, i: usize, parts: usize, count: usize) -> Result<Option<Sparse>, String> {
        let s = self.shape(i)?;
        if s.parts != parts || s.count != count {
            return Err("The file is damaged: two lists that belong together have different lengths.".into());
        }
        if !self.at("accessors", i)["bufferView"].is_null() {
            return Ok(None);
        }
        let out = self.sparse(i, &s)?;
        if let Some(o) = &out {
            self.spend(o.values.len() * 4)?;
        }
        Ok(Some(out.unwrap_or(Sparse { at: Vec::new(), values: Vec::new() })))
    }

    pub fn floats(&mut self, i: usize, parts: usize) -> Result<Rc<Vec<f32>>, String> {
        if self.shape(i)?.parts != parts {
            return Err("The file is damaged: a list of numbers has the wrong shape.".into());
        }
        if let Some(v) = self.floats.get(&i) {
            return Ok(v.clone());
        }
        let out = Rc::new(self.unpack(i)?);
        self.floats.insert(i, out.clone());
        Ok(out)
    }

    fn unpack(&mut self, i: usize) -> Result<Vec<f32>, String> {
        let s = self.shape(i)?;
        self.spend(s.count * s.parts * 4)?;
        let a = self.at("accessors", i);
        let offset = index(&a["byteOffset"]).unwrap_or(0);
        let mut out = Vec::new();
        match index(&a["bufferView"]) {
            Some(view) => {
                let have = self.view(view)?.len;
                out.reserve_exact((s.count * s.parts).min(have));
                self.walk(view, offset, &s, s.count, |b| out.extend(b.chunks_exact(s.size).map(|x| component(x, s.component, s.normalized))))?;
            }
            None => out.resize(s.count * s.parts, 0.0),
        }
        if let Some(sp) = self.sparse(i, &s)? {
            for (k, v) in sp.at.iter().enumerate() {
                let to = *v as usize * s.parts;
                out[to..to + s.parts].copy_from_slice(&sp.values[k * s.parts..(k + 1) * s.parts]);
            }
        }
        Ok(out)
    }

    pub fn whole_numbers(&mut self, i: usize, parts: usize) -> Result<Vec<u32>, String> {
        let s = self.shape(i)?;
        if s.parts != parts || s.component == 5126 {
            return Err("The file is damaged: a list of numbers has the wrong shape.".into());
        }
        self.spend(s.count * s.parts * 4)?;
        let a = self.at("accessors", i);
        let offset = index(&a["byteOffset"]).unwrap_or(0);
        let mut out = Vec::new();
        match index(&a["bufferView"]) {
            Some(view) => self.walk(view, offset, &s, s.count, |b| out.extend(b.chunks_exact(s.size).map(|x| whole(x, s.component))))?,
            None => out.resize(s.count * s.parts, 0),
        }
        if let Some(sp) = self.sparse(i, &s)? {
            for (k, v) in sp.at.iter().enumerate() {
                let to = *v as usize * s.parts;
                for p in 0..s.parts {
                    out[to + p] = sp.values[k * s.parts + p] as u32;
                }
            }
        }
        Ok(out)
    }
}

const DRACO: &str = "This file is packed with Draco compression, which cannot be opened yet. Save it again with compression turned off.";
const MESHOPT: &str = "This file is packed with meshopt compression, which cannot be opened yet. Save it again with compression turned off.";

fn refuse_packed(json: &Value) -> Result<(), String> {
    let needed: Vec<&str> = rows(json, "extensionsRequired").iter().filter_map(Value::as_str).collect();
    if needed.contains(&"KHR_draco_mesh_compression") {
        return Err(DRACO.into());
    }
    if needed.contains(&"EXT_meshopt_compression") || needed.contains(&"KHR_meshopt_compression") {
        return Err(MESHOPT.into());
    }
    let accessors = rows(json, "accessors");
    for p in rows(json, "meshes").iter().flat_map(|m| rows(m, "primitives")) {
        if !p["extensions"]["KHR_draco_mesh_compression"].is_null() {
            let bare = index(&p["attributes"]["POSITION"]).and_then(|i| accessors.get(i)).is_none_or(|a| a["bufferView"].is_null());
            if bare {
                return Err(DRACO.into());
            }
        }
    }
    Ok(())
}

pub(crate) fn read(bytes: &[u8], side: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Figure, String> {
    let (head, bin) = split(bytes)?;
    let json: Value = serde_json::from_slice(head).map_err(|_| "The description inside this file is damaged, so it cannot be read.".to_string())?;
    if !json.is_object() {
        return Err("The description inside this file is damaged, so it cannot be read.".into());
    }
    let version = json["asset"]["version"].as_str().unwrap_or("2.0");
    if !version.starts_with('2') {
        return Err(format!("This file uses version {} of glTF. Only version 2 can be opened.", version.chars().take(8).collect::<String>()));
    }
    refuse_packed(&json)?;
    if rows(&json, "nodes").len() > MAX_NODES {
        return Err("This file has too many objects to open.".into());
    }
    let mut buffers: Vec<Cow<[u8]>> = Vec::new();
    for (i, b) in rows(&json, "buffers").iter().enumerate() {
        let want = index(&b["byteLength"]).unwrap_or(0);
        let data: Cow<[u8]> = match b["uri"].as_str() {
            Some(uri) => match open_uri(uri, side) {
                Uri::Bytes(v, _) => Cow::Owned(v),
                Uri::Missing(name) => return Err(format!("This file needs \"{name}\" from the same folder. Add it and open the file again.")),
                Uri::Refused(why) => return Err(format!("This file cannot be opened: {why}.")),
            },
            None if i == 0 && bin.is_some() => Cow::Borrowed(bin.unwrap_or_default()),
            None => Cow::Borrowed(&[][..]),
        };
        if !data.is_empty() && data.len() < want {
            return Err(SHORT.into());
        }
        buffers.push(data);
    }
    let total: u64 = buffers.iter().map(|b| b.len() as u64).sum();
    let mut doc = Doc { json, buffers, floats: HashMap::new(), left: SPARE_BYTES + total * UNPACK_RATIO };
    let mut figure = Figure::empty(&title(&doc.json));
    figure.credit = text(&doc.json["asset"]["copyright"]);
    for e in rows(&doc.json, "extensionsRequired").iter().filter_map(Value::as_str) {
        if !KNOWN.contains(&e) {
            figure.note(format!("The file uses \"{}\", which is not known here. Something may be missing.", e.chars().take(60).collect::<String>()));
        }
    }
    images(&mut doc, side, &mut figure)?;
    material::read(&doc, &mut figure);
    let scene = build::scene(&mut doc, &mut figure)?;
    clips::read(&mut doc, &scene, &mut figure)?;
    vrm::read(&doc, &scene, &mut figure);
    drop(doc);
    scene.finish(&mut figure);
    Ok(figure)
}

fn title(json: &Value) -> String {
    let scene = index(&json["scene"]).unwrap_or(0);
    let tries = [&json["extensions"]["VRMC_vrm"]["meta"]["name"], &json["extensions"]["VRM"]["meta"]["title"], &json["asset"]["extras"]["title"], &json["scenes"][scene]["name"]];
    let plain = ["", "scene", "auxscene", "sketchfab_scene", "default", "root scene"];
    tries.into_iter().map(text).find(|t| !plain.contains(&t.trim().to_lowercase().as_str())).unwrap_or_default()
}

fn images(doc: &mut Doc, side: &dyn Fn(&str) -> Option<Vec<u8>>, figure: &mut Figure) -> Result<(), String> {
    for i in 0..rows(&doc.json, "images").len() {
        let im = doc.at("images", i).clone();
        let mut name = text(&im["name"]);
        let mut mime = text(&im["mimeType"]);
        let mut bytes = Vec::new();
        if let Some(view) = index(&im["bufferView"]) {
            bytes = doc.view_bytes(view)?.to_vec();
            doc.spend(bytes.len())?;
        } else if let Some(uri) = im["uri"].as_str() {
            if name.is_empty() && !uri.starts_with("data:") {
                name = percent(uri).rsplit(['/', '\\']).next().unwrap_or_default().to_string();
            }
            match open_uri(uri, side) {
                Uri::Bytes(b, m) => {
                    bytes = b;
                    mime = m.unwrap_or(mime);
                }
                Uri::Missing(n) => figure.note(format!("The picture \"{n}\" is missing.")),
                Uri::Refused(_) => figure.note(format!("Picture {} could not be read.", i + 1)),
            }
        }
        figure.images.push(picture(name, mime, bytes));
    }
    if figure.images.iter().any(|i| matches!(i.mime.as_str(), "image/ktx2" | "image/vnd-ms.dds")) {
        figure.note("Some pictures are packed for a graphics card (KTX2 or DDS) and cannot be shown. Save the file with PNG or JPEG pictures.");
    }
    Ok(())
}

pub(crate) fn picture(name: String, mime: String, bytes: Vec<u8>) -> FigImage {
    let found = sniff(&bytes);
    let mime = found.map(|f| f.0.to_string()).unwrap_or_else(|| {
        if !mime.is_empty() {
            return mime;
        }
        match name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() {
            "tga" => "image/x-tga".into(),
            "png" => "image/png".into(),
            "jpg" | "jpeg" => "image/jpeg".into(),
            _ => "application/octet-stream".into(),
        }
    });
    FigImage { name, mime, bytes: Arc::new(bytes), size: found.and_then(|f| f.1) }
}
