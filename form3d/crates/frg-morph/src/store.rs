use frg_core::{Document, Morph};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const KEY: &str = "morph_edit";

type Row = (u32, f32, f32, f32);

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Entry {
    pub mesh: usize,
    pub name: String,
    pub check: String,
    pub had_normals: bool,
    pub positions: Vec<Row>,
    pub normals: Vec<Row>,
}

fn load(doc: &Document) -> Vec<Entry> {
    doc.ext
        .get(KEY)
        .and_then(|v| v.get("backups"))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|e| serde_json::from_value(e.clone()).ok()).collect())
        .unwrap_or_default()
}

fn save(doc: &mut Document, list: Vec<Entry>) {
    if list.is_empty() {
        doc.ext.remove(KEY);
    } else {
        doc.ext.insert(KEY.into(), json!({"version": 1, "backups": list}));
    }
}

fn eat(h: &mut u64, x: u32) {
    for b in x.to_le_bytes() {
        *h ^= b as u64;
        *h = h.wrapping_mul(0x100000001b3);
    }
}

pub(crate) fn check(m: &Morph) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for p in &m.positions {
        for c in p {
            eat(&mut h, c.to_bits());
        }
    }
    eat(&mut h, m.normals.len() as u32);
    for p in &m.normals {
        for c in p {
            eat(&mut h, c.to_bits());
        }
    }
    format!("{h:016x}")
}

fn sparse(v: &[[f32; 3]]) -> Vec<Row> {
    v.iter().enumerate().filter(|(_, p)| p.iter().any(|c| c.to_bits() != 0)).map(|(i, p)| (i as u32, p[0], p[1], p[2])).collect()
}

fn dense(rows: &[Row], n: usize) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0f32; 3]; n];
    for (i, x, y, z) in rows {
        if let Some(slot) = out.get_mut(*i as usize) {
            *slot = [*x, *y, *z];
        }
    }
    out
}

fn morph<'a>(doc: &'a Document, mesh: usize, name: &str) -> Option<&'a Morph> {
    doc.meshes.get(mesh)?.morphs.iter().find(|m| m.name == name)
}

pub(crate) fn fresh(doc: &Document, mesh: usize, name: &str) -> Option<Entry> {
    let now = check(morph(doc, mesh, name)?);
    load(doc).into_iter().find(|e| e.mesh == mesh && e.name == name && e.check == now)
}

pub(crate) fn edited(doc: &Document, mesh: usize, name: &str) -> bool {
    fresh(doc, mesh, name).is_some()
}

pub(crate) fn ensure(doc: &mut Document, mesh: usize, name: &str) {
    let Some(m) = morph(doc, mesh, name) else { return };
    let now = check(m);
    let mut list = load(doc);
    if list.iter().any(|e| e.mesh == mesh && e.name == name && e.check == now) {
        return;
    }
    list.retain(|e| !(e.mesh == mesh && e.name == name));
    list.push(Entry { mesh, name: name.to_string(), check: now, had_normals: !m.normals.is_empty(), positions: sparse(&m.positions), normals: sparse(&m.normals) });
    save(doc, list);
}

pub(crate) fn seal(doc: &mut Document, mesh: usize, name: &str) {
    let Some(m) = morph(doc, mesh, name) else { return };
    let now = check(m);
    let mut list = load(doc);
    for e in list.iter_mut().filter(|e| e.mesh == mesh && e.name == name) {
        e.check = now.clone();
    }
    save(doc, list);
}

pub(crate) fn forget(doc: &mut Document, mesh: usize, name: &str) {
    let mut list = load(doc);
    let before = list.len();
    list.retain(|e| !(e.mesh == mesh && e.name == name));
    if list.len() != before {
        save(doc, list);
    }
}

pub(crate) fn rename(doc: &mut Document, mesh: usize, from: &str, to: &str) {
    let mut list = load(doc);
    let mut hit = false;
    for e in list.iter_mut().filter(|e| e.mesh == mesh && e.name == from) {
        e.name = to.to_string();
        hit = true;
    }
    if hit {
        save(doc, list);
    }
}

pub(crate) fn original(e: &Entry, n: usize) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let normals = if e.had_normals { dense(&e.normals, n) } else { Vec::new() };
    (dense(&e.positions, n), normals)
}
