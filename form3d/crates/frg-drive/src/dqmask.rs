use frg_core::Document;
use serde_json::{Map, Value};

const KEY: &str = "dq_mask";
const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
    }
    out
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes() {
        if c == b'=' {
            break;
        }
        let v = TABLE.iter().position(|t| *t == c)? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

pub fn encode_f32(values: &[f32]) -> String {
    encode(&values.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())
}

pub fn decode_f32(text: &str) -> Option<Vec<f32>> {
    let bytes = decode(text)?;
    if bytes.len() % 4 != 0 {
        return None;
    }
    Some(bytes.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect())
}

pub fn load(doc: &Document, mesh: usize) -> Option<Vec<f32>> {
    let n = doc.meshes.get(mesh)?.positions.len();
    let text = doc.ext.get(KEY)?.get(mesh.to_string())?.as_str()?;
    let values = decode_f32(text).filter(|v| v.len() == n)?;
    Some(values.into_iter().map(|x| if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 }).collect())
}

pub fn store(doc: &mut Document, mesh: usize, mask: Option<&[f32]>) {
    let mut map: Map<String, Value> = doc.ext.get(KEY).and_then(Value::as_object).cloned().unwrap_or_default();
    match mask.filter(|m| m.iter().any(|x| *x != 0.0)) {
        Some(m) => {
            map.insert(mesh.to_string(), Value::String(encode_f32(m)));
        }
        None => {
            map.remove(&mesh.to_string());
        }
    }
    if map.is_empty() {
        doc.ext.remove(KEY);
    } else {
        doc.ext.insert(KEY.into(), Value::Object(map));
    }
}

pub fn painted(doc: &Document, mesh: usize) -> bool {
    load(doc, mesh).is_some_and(|m| m.iter().any(|x| *x != 0.0))
}
