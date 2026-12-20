use frg_core::Document;
use glam::Vec3;
use serde_json::{json, Value};

use crate::geom::tri_normals;
use crate::regions::{masks_for, mirrored};
use crate::shapes::{base_name, lid_residual, lid_rims};
use crate::transfer::Fitted;

pub fn morph_delta(doc: &Document, fit: &Fitted, name: &str) -> Option<Vec<Vec3>> {
    let mut found = false;
    let mut out = vec![Vec3::ZERO; fit.pos.len()];
    for (c, (slot, v)) in fit.from.iter().enumerate() {
        let mesh = doc.meshes.get(fit.meshes[*slot as usize])?;
        if let Some(m) = mesh.morphs.iter().find(|m| m.name == name) {
            found = true;
            out[c] = Vec3::from(*m.positions.get(*v as usize)?);
        }
    }
    found.then_some(out)
}

fn nearest(fit: &Fitted, p: Vec3) -> usize {
    let mut best = (f32::INFINITY, 0);
    for (i, q) in fit.pos.iter().enumerate() {
        let d = q.distance_squared(p);
        if d < best.0 {
            best = (d, i);
        }
    }
    best.1
}

fn lm(fit: &Fitted, name: &str) -> Option<usize> {
    fit.state.landmarks.get(name).map(|l| nearest(fit, Vec3::from(l.p)))
}

fn rms(a: &[Vec3], b: &[Vec3]) -> f32 {
    let s: f32 = a.iter().zip(b).map(|(x, y)| (*x - *y).length_squared()).sum();
    (s / a.len().max(1) as f32).sqrt()
}

pub fn folds(fit: &Fitted, d: &[Vec3]) -> usize {
    let neutral = tri_normals(&fit.pos, &fit.tris);
    let posed: Vec<Vec3> = fit.pos.iter().zip(d).map(|(p, x)| *p + *x).collect();
    let after = tri_normals(&posed, &fit.tris);
    neutral.iter().zip(&after).filter(|(a, b)| a.dot(**b) < 0.0).count()
}

pub fn run(doc: &Document, fit: &Fitted, names: &[String]) -> Value {
    let iod = fit.frame.iod;
    let up = fit.frame.up;
    let mut shapes = Vec::new();
    let mut warn = 0;
    for name in names {
        let Some(d) = morph_delta(doc, fit, name) else { continue };
        let max = d.iter().map(|x| x.length()).fold(0.0f32, f32::max);
        let mask = masks_for(base_name(name), &fit.frame, &fit.pos);
        let total: f32 = d.iter().map(|x| x.length_squared()).sum();
        let outside: f32 = d.iter().zip(&mask).filter(|(_, m)| **m < 0.1).map(|(x, _)| x.length_squared()).sum();
        let leakage = if total > 0.0 { outside / total } else { 0.0 };
        let mir = mirrored(&fit.frame, &fit.mirror, &d);
        let other = if let Some(stem) = name.strip_suffix("Left") {
            morph_delta(doc, fit, &format!("{stem}Right")).map(|r| mirrored(&fit.frame, &fit.mirror, &r))
        } else if name.ends_with("Right") {
            None
        } else {
            Some(mir)
        };
        let symmetry = other.map(|o| if max > 0.0 { rms(&d, &o) / max } else { 0.0 });
        let f = folds(fit, &d);
        let empty = max < 1e-6;
        if empty || leakage > 0.1 || symmetry.is_some_and(|s| s > 0.05) || f > 0 {
            warn += 1;
        }
        shapes.push(json!({"name": name, "max_delta": max, "max_delta_iod": max / iod, "empty": empty, "leakage": leakage, "symmetry_error": symmetry, "interpenetration": f}));
    }

    let delta = |n: &str| morph_delta(doc, fit, n);
    let mut checks = serde_json::Map::new();
    if let (Some(j), Some(c), Some(u), Some(l)) = (delta("jawOpen"), delta("mouthClose"), lm(fit, "lip_upper_mid"), lm(fit, "lip_lower_mid")) {
        let neutral = (fit.pos[u] - fit.pos[l]).dot(up);
        let open = neutral + (j[u] - j[l]).dot(up);
        let sealed = neutral + (j[u] + c[u] - j[l] - c[l]).dot(up);
        let both: Vec<Vec3> = j.iter().zip(&c).map(|(a, b)| *a + *b).collect();
        checks.insert("lip_seal".into(), json!({"gap_neutral": neutral, "gap_jaw_open": open, "gap_with_mouth_close": sealed, "gap_with_mouth_close_iod": sealed / iod, "interpenetration": folds(fit, &both)}));
    }
    let mut lids = Vec::new();
    for (side, key) in [("Left", "l"), ("Right", "r")] {
        if let Some(b) = delta(&format!("eyeBlink{side}")) {
            let (upper, lower) = lid_rims(fit, key, &b);
            if upper.is_empty() || lower.is_empty() {
                continue;
            }
            let mean = |set: &[usize], moved: bool| set.iter().map(|i| (fit.pos[*i] + if moved { b[*i] } else { Vec3::ZERO }).dot(up)).sum::<f32>() / set.len() as f32;
            let neutral = mean(&upper, false) - mean(&lower, false);
            let closed = mean(&upper, true) - mean(&lower, true);
            let residual = lid_residual(fit, key, &b).map(|(w, n)| json!({"max": w, "vertices": n}));
            lids.push(json!({"side": side, "closure_line_residual": residual, "rim_vertices": [upper.len(), lower.len()], "gap_neutral": neutral, "gap_closed": closed, "gap_closed_iod": closed / iod}));
        }
    }
    checks.insert("lid_closure".into(), json!(lids));
    json!({
        "shapes": shapes,
        "checks": checks,
        "warned": warn,
        "count": shapes.len(),
        "fit": {"rms": fit.rms, "max": fit.max, "coverage": fit.coverage, "rms_iod": fit.rms / iod, "iod": iod}
    })
}
