use frg_core::Document;
use glam::Vec3;
use serde_json::{json, Value};

use crate::geom::{joint_pos, mesh_world, sphere_fit};
use crate::state::{components, find_joint, state, store, Part};

#[derive(Debug, Clone)]
pub struct Comp {
    pub mesh: usize,
    pub comp: usize,
    pub count: usize,
    pub in_zone: usize,
    pub min: Vec3,
    pub max: Vec3,
    pub centroid: Vec3,
    pub centre: Vec3,
    pub radius: f32,
    pub rms: f32,
    pub label: String,
    pub role: String,
}

#[derive(Debug, Clone, Copy)]
pub struct Zone {
    pub hy: f32,
    pub top: f32,
    pub s: f32,
}

pub fn zone(doc: &Document) -> Option<Zone> {
    let b = doc.bounds()?;
    let low = b.min[1];
    let mut top = f32::MIN;
    for mi in 0..doc.meshes.len() {
        for p in mesh_world(doc, mi) {
            top = top.max(p.y);
        }
    }
    let hy = match find_joint(doc, "head").and_then(|h| joint_pos(doc, h)) {
        Some(p) => p.y,
        None => top - 0.14 * (top - low),
    };
    let s = (top - hy).max(1e-4);
    Some(Zone { hy, top, s })
}

fn label_of(doc: &Document, mi: usize) -> String {
    let m = &doc.meshes[mi];
    let mat = m.material.and_then(|i| doc.materials.get(i)).map(|x| x.name.as_str()).unwrap_or("");
    format!("{} {}", m.name, mat).to_lowercase()
}

pub fn scan(doc: &Document, z: &Zone) -> Vec<Comp> {
    let mut out = Vec::new();
    for mi in 0..doc.meshes.len() {
        let mesh = &doc.meshes[mi];
        let pos = mesh_world(doc, mi);
        let ids = components(mesh);
        let n = ids.iter().filter(|c| **c != u32::MAX).map(|c| *c as usize + 1).max().unwrap_or(0);
        let mut groups: Vec<Vec<Vec3>> = vec![Vec::new(); n];
        for (v, c) in ids.iter().enumerate() {
            if *c != u32::MAX {
                groups[*c as usize].push(pos[v]);
            }
        }
        for (ci, pts) in groups.into_iter().enumerate() {
            if pts.is_empty() {
                continue;
            }
            let mut mn = Vec3::splat(f32::INFINITY);
            let mut mx = Vec3::splat(f32::NEG_INFINITY);
            let mut sum = Vec3::ZERO;
            let mut in_zone = 0;
            for p in &pts {
                mn = mn.min(*p);
                mx = mx.max(*p);
                sum += *p;
                if p.y >= z.hy {
                    in_zone += 1;
                }
            }
            let centroid = sum / pts.len() as f32;
            let (centre, radius, rms) = if (mx - mn).max_element() < 2.0 * z.s { sphere_fit(&pts).unwrap_or((centroid, 0.0, 9.0)) } else { (centroid, 0.0, 9.0) };
            out.push(Comp { mesh: mi, comp: ci, count: pts.len(), in_zone, min: mn, max: mx, centroid, centre, radius, rms, label: label_of(doc, mi), role: String::new() });
        }
    }
    out
}

fn named(label: &str, words: &[&str]) -> bool {
    words.iter().any(|w| label.contains(w))
}

pub fn classify(doc: &Document, z: &Zone, all: Vec<Comp>) -> Vec<Comp> {
    let mut heads: Vec<Comp> = Vec::new();
    for mut c in all {
        let height = c.max.y - c.min.y;
        let body = height > 2.0 * z.s && c.in_zone >= 30;
        let near = c.centroid.y >= z.hy - 0.1 * z.s && height <= 2.0 * z.s;
        if !body && !near {
            continue;
        }
        c.role = if body { "skin".into() } else { String::new() };
        heads.push(c);
    }
    let round = |c: &Comp| c.rms < 0.1 && c.radius > 0.03 * z.s && c.radius < 0.4 * z.s && c.count >= 24;
    for i in 0..heads.len() {
        if !heads[i].role.is_empty() {
            continue;
        }
        let c = &heads[i];
        let l = c.label.clone();
        let role = if named(&l, &["lash"]) {
            "lashes"
        } else if named(&l, &["brow"]) {
            "brows"
        } else if named(&l, &["tongue"]) {
            "tongue"
        } else if named(&l, &["teeth", "tooth", "gum"]) {
            if named(&l, &["lower", "bottom"]) { "teeth_lower" } else { "teeth_upper" }
        } else if named(&l, &["hair", "scalp", "ponytail", "bun"]) {
            "hair"
        } else if (named(&l, &["eye"]) && round(c)) || round(c) && heads.iter().enumerate().any(|(k, d)| k != i && round(d) && (d.radius - c.radius).abs() < 0.25 * c.radius && (d.centre.x + c.centre.x).abs() < 0.4 * c.radius.max(0.01) + 0.15 * z.s && (d.centre.y - c.centre.y).abs() < 0.3 * c.radius.max(0.01) && d.centre.x * c.centre.x < 0.0) {
            if c.centre.x >= 0.0 { "eyeball_l" } else { "eyeball_r" }
        } else if named(&l, &["skin", "face", "head", "body"]) && c.count > 200 {
            "skin"
        } else {
            "other"
        };
        heads[i].role = role.into();
    }
    if !heads.iter().any(|c| c.role == "skin") {
        let eyes: Vec<(Vec3, f32)> = heads.iter().filter(|c| c.role.starts_with("eyeball")).map(|c| (c.centre, c.radius)).collect();
        let mut best: Option<(usize, usize)> = None;
        for (i, h) in heads.iter().enumerate() {
            if h.role != "other" || h.count < 100 {
                continue;
            }
            let score = if eyes.is_empty() {
                h.count
            } else {
                let ids = components(&doc.meshes[h.mesh]);
                let pos = mesh_world(doc, h.mesh);
                (0..pos.len()).filter(|v| ids[*v] as usize == h.comp && eyes.iter().any(|(c, r)| pos[*v].distance(*c) < 3.0 * *r)).count()
            };
            if best.is_none_or(|(_, s)| score > s) {
                best = Some((i, score));
            }
        }
        if let Some((i, _)) = best {
            heads[i].role = "skin".into();
        }
    }
    if let Some(sy) = heads.iter().find(|c| c.role == "skin").map(|c| c.centroid.y) {
        for c in heads.iter_mut() {
            if c.role == "other" && c.count >= 100 && c.centroid.y >= sy {
                c.role = "hair".into();
            }
        }
    }
    let teeth: Vec<usize> = (0..heads.len()).filter(|i| heads[*i].role.starts_with("teeth") && !named(&heads[*i].label, &["lower", "upper", "top", "bottom"])).collect();
    if teeth.len() == 2 {
        let (a, b) = (teeth[0], teeth[1]);
        let (up, lo) = if heads[a].centroid.y >= heads[b].centroid.y { (a, b) } else { (b, a) };
        heads[up].role = "teeth_upper".into();
        heads[lo].role = "teeth_lower".into();
    }
    heads
}

pub fn run(doc: &mut Document) -> Result<Value, String> {
    if doc.meshes.is_empty() {
        return Err("open a model first".into());
    }
    let z = zone(doc).ok_or("the model has no geometry")?;
    let found = classify(doc, &z, scan(doc, &z));
    let mut s = state(doc);
    let user: Vec<Part> = s.parts.iter().filter(|p| !p.auto).cloned().collect();
    let mut parts: Vec<Part> = Vec::new();
    let mut rows = Vec::new();
    for c in &found {
        let kept = user.iter().find(|p| p.mesh == c.mesh && p.component == Some(c.comp));
        let (role, auto) = match kept {
            Some(p) => (p.role.clone(), false),
            None => (c.role.clone(), true),
        };
        parts.push(Part { mesh: c.mesh, component: Some(c.comp), role: role.clone(), auto });
        rows.push(json!({
            "mesh": c.mesh, "component": c.comp, "role": role, "auto": auto, "vertices": c.count,
            "min": c.min.to_array(), "max": c.max.to_array(), "centroid": c.centroid.to_array(),
            "sphere": {"centre": c.centre.to_array(), "radius": c.radius, "rms": c.rms}, "name": c.label.trim(),
        }));
    }
    s.parts = parts;
    store(doc, &s);
    doc.dirty = true;
    Ok(json!({"parts": rows, "zone": {"head_y": z.hy, "top_y": z.top, "scale": z.s}}))
}

pub fn set_part(doc: &mut Document, mesh: usize, component: Option<usize>, role: &str) -> Result<Value, String> {
    if !crate::state::ROLES.contains(&role) {
        return Err(format!("role must be one of {}", crate::state::ROLES.join(", ")));
    }
    let m = doc.meshes.get(mesh).ok_or_else(|| format!("there is no mesh {mesh}"))?;
    let ids = components(m);
    let n = ids.iter().filter(|c| **c != u32::MAX).map(|c| *c as usize + 1).max().unwrap_or(0);
    let targets: Vec<usize> = match component {
        Some(c) if c < n => vec![c],
        Some(c) => return Err(format!("mesh {mesh} has {n} components, not {}", c + 1)),
        None => (0..n).collect(),
    };
    let mut s = state(doc);
    for c in &targets {
        match s.parts.iter_mut().find(|p| p.mesh == mesh && p.component == Some(*c)) {
            Some(p) => {
                p.role = role.to_string();
                p.auto = false;
            }
            None => s.parts.push(Part { mesh, component: Some(*c), role: role.to_string(), auto: false }),
        }
    }
    store(doc, &s);
    doc.dirty = true;
    Ok(json!({"mesh": mesh, "components": targets, "role": role}))
}
