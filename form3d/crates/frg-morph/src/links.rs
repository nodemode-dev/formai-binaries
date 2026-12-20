use frg_core::Document;
use serde_json::Value;

fn is_ref(v: &Value, mesh: usize, name: &str) -> bool {
    v.get("mesh").and_then(Value::as_u64) == Some(mesh as u64) && v.get("name").and_then(Value::as_str) == Some(name)
}

fn drivers(doc: &mut Document) -> Option<&mut Vec<Value>> {
    doc.ext.get_mut("drive")?.get_mut("drivers")?.as_array_mut()
}

fn correctives(doc: &mut Document) -> Option<&mut Vec<Value>> {
    doc.ext.get_mut("drive")?.get_mut("correctives")?.as_array_mut()
}

fn expressions(doc: &mut Document) -> Option<&mut Vec<Value>> {
    doc.ext.get_mut("expressions")?.as_array_mut()
}

pub(crate) fn rename(doc: &mut Document, mesh: usize, old: &str, new: &str) {
    if let Some(list) = drivers(doc) {
        for d in list.iter_mut() {
            if let Some(r) = d.get_mut("target").and_then(|t| t.get_mut("morph")) {
                if is_ref(r, mesh, old) {
                    r["name"] = Value::String(new.to_string());
                }
            }
        }
    }
    if let Some(list) = correctives(doc) {
        for c in list.iter_mut() {
            if c.get("mesh").and_then(Value::as_u64) == Some(mesh as u64) && c.get("morph").and_then(Value::as_str) == Some(old) {
                c["morph"] = Value::String(new.to_string());
                if c.get("name").and_then(Value::as_str) == Some(old) {
                    c["name"] = Value::String(new.to_string());
                }
            }
        }
    }
    if let Some(list) = expressions(doc) {
        for e in list.iter_mut() {
            if let Some(items) = e.get_mut("morphs").and_then(Value::as_array_mut) {
                for r in items.iter_mut().filter(|r| is_ref(r, mesh, old)) {
                    r["name"] = Value::String(new.to_string());
                }
            }
        }
    }
}

pub(crate) fn remove(doc: &mut Document, mesh: usize, slot: usize, name: &str) -> usize {
    let mut dropped = 0;
    if let Some(list) = drivers(doc) {
        let before = list.len();
        list.retain(|d| !d.get("target").and_then(|t| t.get("morph")).is_some_and(|r| is_ref(r, mesh, name)));
        dropped += before - list.len();
    }
    if let Some(list) = correctives(doc) {
        list.retain(|c| !(c.get("mesh").and_then(Value::as_u64) == Some(mesh as u64) && c.get("morph").and_then(Value::as_str) == Some(name)));
        for c in list.iter_mut() {
            if c.get("mesh").and_then(Value::as_u64) == Some(mesh as u64) {
                if let Some(i) = c.get("morph_index").and_then(Value::as_u64) {
                    if i as usize > slot {
                        c["morph_index"] = Value::from(i - 1);
                    }
                }
            }
        }
    }
    if let Some(list) = expressions(doc) {
        for e in list.iter_mut() {
            if let Some(items) = e.get_mut("morphs").and_then(Value::as_array_mut) {
                let before = items.len();
                items.retain(|r| !is_ref(r, mesh, name));
                dropped += before - items.len();
            }
        }
    }
    dropped
}
