use std::collections::BTreeSet;

use serde_json::{json, Map, Value};

pub const ARRAY_BUFFER: u32 = 34962;
pub const ELEMENT_ARRAY_BUFFER: u32 = 34963;
pub const FLOAT: u32 = 5126;
pub const UNSIGNED_BYTE: u32 = 5121;
pub const UNSIGNED_SHORT: u32 = 5123;
pub const UNSIGNED_INT: u32 = 5125;

const MAGIC: u32 = 0x4654_6C67;
const JSON_CHUNK: u32 = 0x4E4F_534A;
const BIN_CHUNK: u32 = 0x004E_4942;

/// A finite float for JSON: NaN and infinities become 0.
pub fn finite(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

fn kind(components: usize) -> &'static str {
    match components {
        1 => "SCALAR",
        2 => "VEC2",
        3 => "VEC3",
        4 => "VEC4",
        16 => "MAT4",
        _ => "SCALAR",
    }
}

/// A glTF 2.0 document under construction: the JSON arrays and one binary buffer, written out as a GLB.
#[derive(Default)]
pub struct Gltf {
    pub bin: Vec<u8>,
    pub views: Vec<Value>,
    pub accessors: Vec<Value>,
    pub meshes: Vec<Value>,
    pub nodes: Vec<Value>,
    pub skins: Vec<Value>,
    pub materials: Vec<Value>,
    pub textures: Vec<Value>,
    pub images: Vec<Value>,
    pub samplers: Vec<Value>,
    pub animations: Vec<Value>,
    pub scene_nodes: Vec<usize>,
    pub used: BTreeSet<String>,
    pub extras: Map<String, Value>,
}

impl Gltf {
    pub fn new() -> Gltf {
        Gltf::default()
    }

    /// Appends bytes as a buffer view, aligned to four bytes.
    pub fn view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        self.bin.extend_from_slice(bytes);
        let mut v = json!({ "buffer": 0, "byteOffset": offset, "byteLength": bytes.len() });
        if let Some(t) = target {
            v["target"] = json!(t);
        }
        self.views.push(v);
        self.views.len() - 1
    }

    /// A float accessor of `components` per element (1, 2, 3, 4 or 16), with min and max when asked.
    pub fn floats(&mut self, data: &[f32], components: usize, target: Option<u32>, bounds: bool) -> usize {
        let count = data.len() / components.max(1);
        let mut bytes = Vec::with_capacity(data.len() * 4);
        for v in data {
            bytes.extend_from_slice(&finite(*v).to_le_bytes());
        }
        let view = self.view(&bytes, target);
        let mut a = json!({ "bufferView": view, "componentType": FLOAT, "count": count, "type": kind(components) });
        if bounds && count > 0 {
            let (min, max) = min_max(data, components);
            a["min"] = json!(min);
            a["max"] = json!(max);
        }
        self.accessors.push(a);
        self.accessors.len() - 1
    }

    /// An unsigned integer accessor stored as bytes, shorts or ints by its largest value (`small` allows bytes).
    pub fn uints(&mut self, data: &[u32], components: usize, target: Option<u32>, small: bool) -> usize {
        let count = data.len() / components.max(1);
        let largest = data.iter().copied().max().unwrap_or(0);
        let (ty, bytes) = if small && largest < 256 {
            (UNSIGNED_BYTE, data.iter().map(|v| *v as u8).collect::<Vec<u8>>())
        } else if largest < 65536 {
            (UNSIGNED_SHORT, data.iter().flat_map(|v| (*v as u16).to_le_bytes()).collect())
        } else {
            (UNSIGNED_INT, data.iter().flat_map(|v| v.to_le_bytes()).collect())
        };
        let mut padded = bytes;
        if components > 1 && ty != UNSIGNED_INT {
            let size = if ty == UNSIGNED_BYTE { 1 } else { 2 };
            let element = size * components;
            if !element.is_multiple_of(4) {
                let stride = element.next_multiple_of(4);
                let mut out = Vec::with_capacity(count * stride);
                for e in padded.chunks(element) {
                    out.extend_from_slice(e);
                    out.resize(out.len() + stride - element, 0);
                }
                padded = out;
                let view = self.view(&padded, target);
                self.views[view]["byteStride"] = json!(stride);
                self.accessors.push(json!({ "bufferView": view, "componentType": ty, "count": count, "type": kind(components) }));
                return self.accessors.len() - 1;
            }
        }
        let view = self.view(&padded, target);
        self.accessors.push(json!({ "bufferView": view, "componentType": ty, "count": count, "type": kind(components) }));
        self.accessors.len() - 1
    }

    /// A VEC3 float accessor of `count` elements that are zero except at `indices` (ascending), stored sparse; with
    /// no non-zero element it has no data at all, which glTF reads as zeros.
    pub fn sparse_vec3(&mut self, count: usize, indices: &[u32], values: &[[f32; 3]]) -> usize {
        let all = count > 0 && values.len() >= count;
        let mut min = [if all { f32::INFINITY } else { 0.0 }; 3];
        let mut max = [if all { f32::NEG_INFINITY } else { 0.0 }; 3];
        for v in values {
            for c in 0..3 {
                min[c] = min[c].min(finite(v[c]));
                max[c] = max[c].max(finite(v[c]));
            }
        }
        let mut a = json!({ "componentType": FLOAT, "count": count, "type": "VEC3", "min": min, "max": max });
        if !indices.is_empty() {
            let (ty, ibytes): (u32, Vec<u8>) = if count < 65536 {
                (UNSIGNED_SHORT, indices.iter().flat_map(|i| (*i as u16).to_le_bytes()).collect())
            } else {
                (UNSIGNED_INT, indices.iter().flat_map(|i| i.to_le_bytes()).collect())
            };
            let iview = self.view(&ibytes, None);
            let vbytes: Vec<u8> = values.iter().flat_map(|v| v.iter().flat_map(|x| finite(*x).to_le_bytes())).collect();
            let vview = self.view(&vbytes, None);
            a["sparse"] = json!({
                "count": indices.len(),
                "indices": { "bufferView": iview, "componentType": ty },
                "values": { "bufferView": vview },
            });
        }
        self.accessors.push(a);
        self.accessors.len() - 1
    }

    pub fn push_node(&mut self, node: Value) -> usize {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    pub fn extension(&mut self, name: &str) {
        self.used.insert(name.to_string());
    }

    /// The finished GLB: a 12-byte header, the JSON chunk padded with spaces and the binary chunk padded with zeros.
    pub fn finish(self, generator: &str) -> Vec<u8> {
        let mut root = Map::new();
        root.insert("asset".into(), json!({ "version": "2.0", "generator": generator }));
        root.insert("scene".into(), json!(0));
        root.insert("scenes".into(), json!([{ "nodes": self.scene_nodes }]));
        let mut put = |key: &str, items: Vec<Value>| {
            if !items.is_empty() {
                root.insert(key.into(), Value::Array(items));
            }
        };
        put("nodes", self.nodes);
        put("meshes", self.meshes);
        put("skins", self.skins);
        put("materials", self.materials);
        put("textures", self.textures);
        put("images", self.images);
        put("samplers", self.samplers);
        put("animations", self.animations);
        put("accessors", self.accessors);
        put("bufferViews", self.views);
        let mut bin = self.bin;
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        if !bin.is_empty() {
            root.insert("buffers".into(), json!([{ "byteLength": bin.len() }]));
        }
        if !self.used.is_empty() {
            root.insert("extensionsUsed".into(), json!(self.used.iter().collect::<Vec<_>>()));
        }
        if !self.extras.is_empty() {
            root.insert("extras".into(), Value::Object(self.extras));
        }
        let mut text = serde_json::to_vec(&Value::Object(root)).unwrap_or_default();
        while !text.len().is_multiple_of(4) {
            text.push(b' ');
        }
        let total = 12 + 8 + text.len() + if bin.is_empty() { 0 } else { 8 + bin.len() };
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&MAGIC.to_le_bytes());
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(text.len() as u32).to_le_bytes());
        out.extend_from_slice(&JSON_CHUNK.to_le_bytes());
        out.extend_from_slice(&text);
        if !bin.is_empty() {
            out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
            out.extend_from_slice(&BIN_CHUNK.to_le_bytes());
            out.extend_from_slice(&bin);
        }
        out
    }
}

fn min_max(data: &[f32], components: usize) -> (Vec<f32>, Vec<f32>) {
    let mut min = vec![f32::INFINITY; components];
    let mut max = vec![f32::NEG_INFINITY; components];
    for e in data.chunks(components) {
        for (c, v) in e.iter().enumerate() {
            let v = finite(*v);
            min[c] = min[c].min(v);
            max[c] = max[c].max(v);
        }
    }
    (min, max)
}

/// The JSON and binary chunks of a GLB, checked: the header, the version, the declared length and the chunk types.
pub fn split(glb: &[u8]) -> Result<(Value, &[u8]), String> {
    let word = |at: usize| -> Option<u32> { glb.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) };
    if word(0) != Some(MAGIC) {
        return Err("not a GLB".into());
    }
    if word(4) != Some(2) {
        return Err("not a glTF 2.0 GLB".into());
    }
    if word(8).map(|l| l as usize) != Some(glb.len()) {
        return Err("the GLB's length does not match its header".into());
    }
    let json_len = word(12).ok_or("the GLB has no JSON chunk")? as usize;
    if word(16) != Some(JSON_CHUNK) {
        return Err("the GLB's first chunk is not JSON".into());
    }
    let text = glb.get(20..20 + json_len).ok_or("the JSON chunk is cut short")?;
    let json: Value = serde_json::from_slice(text).map_err(|e| format!("the GLB's JSON: {e}"))?;
    let at = 20 + json_len;
    if at == glb.len() {
        return Ok((json, &[]));
    }
    let bin_len = word(at).ok_or("the binary chunk is cut short")? as usize;
    if word(at + 4) != Some(BIN_CHUNK) {
        return Err("the GLB's second chunk is not BIN".into());
    }
    let bin = glb.get(at + 8..at + 8 + bin_len).ok_or("the binary chunk is cut short")?;
    Ok((json, bin))
}
