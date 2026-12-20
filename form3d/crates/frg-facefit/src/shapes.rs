use std::collections::BTreeMap;

use frg_core::{Document, Morph};
use glam::Vec3;
use serde_json::{json, Value};

use crate::mappings::Mappings;
use crate::regions::{landmark, masks_for, mirrored, symmetrize};
use crate::template::template;
use crate::transfer::{smooth, transfer, Fitted};

pub struct ShapeSet {
    pub names: Vec<String>,
    pub deltas: Vec<Vec<Vec3>>,
    pub notes: Vec<Value>,
}

impl ShapeSet {
    pub fn get(&self, name: &str) -> Option<&Vec<Vec3>> {
        self.names.iter().position(|n| n == name).map(|i| &self.deltas[i])
    }
}

pub fn base_name(name: &str) -> &str {
    name.strip_prefix("ext_").unwrap_or(name)
}

pub fn viseme_label<'a>(maps: &'a Mappings, key: &'a str) -> &'a str {
    maps.viseme_name(key)
}

fn sm(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn in_eye(fit: &Fitted, key: &str, p: Vec3) -> Option<(f32, f32)> {
    let s = &fit.state;
    let li = fit.frame.local(landmark(s, &format!("eye_{key}_inner"))?);
    let lo = fit.frame.local(landmark(s, &format!("eye_{key}_outer"))?);
    let q = fit.frame.local(p);
    let span = li.x - lo.x;
    if span.abs() < 1e-4 || q.z < (li.z + lo.z) * 0.5 - 0.35 {
        return None;
    }
    let t = (q.x - lo.x) / span;
    if !(-0.3..=1.3).contains(&t) {
        return None;
    }
    let line = lo.y + t.clamp(0.0, 1.0) * (li.y - lo.y);
    ((q.y - line).abs() <= 0.3).then_some((q.y, line))
}

fn rim_flags(fit: &Fitted, band: &[(usize, f32, f32)]) -> Vec<bool> {
    let mut rim = vec![false; fit.pos.len()];
    for (i, y, line) in band {
        if (y - line).abs() < 0.08 {
            rim[*i] = true;
        }
    }
    rim
}

pub fn lid_residual(fit: &Fitted, key: &str, d: &[Vec3]) -> Option<(f32, usize)> {
    let up = fit.frame.up;
    let band: Vec<(usize, f32, f32)> = (0..fit.pos.len()).filter_map(|i| in_eye(fit, key, fit.pos[i]).map(|(y, line)| (i, y, line))).collect();
    let rim = rim_flags(fit, &band);
    let mut worst = 0.0f32;
    let mut n = 0;
    for (i, y, line) in band {
        if rim[i] {
            worst = worst.max((y + d[i].dot(up) / fit.frame.iod - line).abs() * fit.frame.iod);
            n += 1;
        }
    }
    (n > 0).then_some((worst, n))
}

pub fn lid_rims(fit: &Fitted, key: &str, d: &[Vec3]) -> (Vec<usize>, Vec<usize>) {
    let up = fit.frame.up;
    let band: Vec<usize> = (0..fit.pos.len()).filter(|i| in_eye(fit, key, fit.pos[*i]).is_some()).collect();
    let top = band.iter().map(|i| d[*i].dot(up).abs()).fold(0.0f32, f32::max);
    if top < 1e-6 {
        return (Vec::new(), Vec::new());
    }
    let upper = band.iter().copied().filter(|i| d[*i].dot(up) < -0.5 * top).collect();
    let lower = band.iter().copied().filter(|i| d[*i].dot(up) > 0.5 * top).collect();
    (upper, lower)
}

fn close_lids(fit: &Fitted, key: &str, d: &mut [Vec3]) -> Option<usize> {
    let up = fit.frame.up;
    let iod = fit.frame.iod;
    let band: Vec<(usize, f32, f32)> = (0..fit.pos.len()).filter_map(|i| in_eye(fit, key, fit.pos[i]).map(|(y, line)| (i, y, line))).collect();
    let rim = rim_flags(fit, &band);
    let rims: Vec<(usize, f32)> = band.iter().filter(|(i, _, _)| rim[*i]).map(|(i, y, line)| (*i, (line - y) * iod)).collect();
    if rims.len() >= 6 {
        let fixes: Vec<(usize, f32)> = band
            .iter()
            .map(|(i, _, _)| {
                let (near, fix) = rims.iter().map(|(r, want)| (fit.pos[*r].distance(fit.pos[*i]), *want - d[*r].dot(up))).fold((f32::INFINITY, 0.0), |a, b| if b.0 < a.0 { b } else { a });
                (*i, if rim[*i] { fix } else { fix * (1.0 - sm(0.02 * iod, 0.25 * iod, near)) })
            })
            .filter(|(_, f)| f.abs() > 0.0)
            .collect();
        for (i, f) in &fixes {
            d[*i] += up * *f;
        }
        return Some(fixes.len());
    }
    let top = band.iter().map(|(i, _, _)| d[*i].dot(up).abs()).fold(0.0f32, f32::max);
    if top < 1e-6 {
        return None;
    }
    let mut count = 0;
    for (i, y, line) in band {
        let dv = d[i].dot(up);
        let want = (line - y) * iod;
        if dv * want <= 0.0 && want.abs() > 1e-6 {
            continue;
        }
        let w = sm(0.3, 0.7, dv.abs() / top);
        if w > 0.0 {
            d[i] += up * (w * (want - dv));
            count += 1;
        }
    }
    Some(count)
}

fn seal_lips(fit: &Fitted, jaw: &[Vec3], close: &mut [Vec3]) -> Option<usize> {
    let up = fit.frame.up;
    let s = &fit.state;
    let b = {
        let (u, l) = (landmark(s, "lip_upper_mid")?, landmark(s, "lip_lower_mid")?);
        fit.frame.local((u + l) * 0.5).y
    };
    let band: Vec<(usize, Vec3, f32)> = (0..fit.pos.len())
        .filter_map(|i| {
            let q = fit.frame.local(fit.pos[i]);
            let dy = (q.y - b).abs();
            (fit.side[i] != 0 && dy < 0.2).then_some((i, q, 1.0 - sm(0.1, 0.2, dy)))
        })
        .collect();
    let total: Vec<f32> = band.iter().map(|(i, _, _)| (jaw[*i] + close[*i]).dot(up)).collect();
    let mut count = 0;
    for (k, (i, q, w)) in band.iter().enumerate() {
        let mut acc = 0.0;
        let mut n = 0.0;
        for (m, (_, r, _)) in band.iter().enumerate() {
            if (r.x - q.x).abs() < 0.1 {
                acc += total[m];
                n += 1.0;
            }
        }
        if n > 0.0 {
            close[*i] += up * (w * (acc / n - total[k]));
            count += 1;
        }
    }
    Some(count)
}

pub fn generate(fit: &Fitted, all: bool, maps: &Mappings) -> ShapeSet {
    let t = template();
    let mut names: Vec<String> = maps.arkit.clone();
    if all {
        names.extend(t.shapes.iter().map(|s| s.0.clone()).filter(|n| n.starts_with("ext_")));
    }
    let n = fit.pos.len();
    let mut deltas: Vec<Vec<Vec3>> = Vec::with_capacity(names.len());
    for name in &names {
        let mut d = transfer(fit, name).unwrap_or_else(|| vec![Vec3::ZERO; n]);
        let mut mask = masks_for(base_name(name), &fit.frame, &fit.pos);
        for (m, c) in mask.iter_mut().zip(&fit.core) {
            if !*c {
                *m = 0.0;
            }
        }
        for (x, m) in d.iter_mut().zip(&mask) {
            *x *= *m;
        }
        smooth(fit, &mut d, 2, 0.5);
        for (x, m) in d.iter_mut().zip(&mask) {
            *x *= *m;
        }
        deltas.push(d);
    }
    let mut notes = Vec::new();

    let index: BTreeMap<String, usize> = names.iter().enumerate().map(|(i, n)| (n.clone(), i)).collect();
    let mut done = vec![false; names.len()];
    for (i, name) in names.iter().enumerate() {
        if done[i] {
            continue;
        }
        let partner = if let Some(stem) = name.strip_suffix("Left") {
            index.get(&format!("{stem}Right")).copied()
        } else {
            None
        };
        match partner {
            Some(j) => {
                let mirrored_right = mirrored(&fit.frame, &fit.mirror, &deltas[j]);
                let left: Vec<Vec3> = deltas[i].iter().zip(&mirrored_right).map(|(a, b)| (*a + *b) * 0.5).collect();
                deltas[j] = mirrored(&fit.frame, &fit.mirror, &left);
                deltas[i] = left;
                done[i] = true;
                done[j] = true;
            }
            None if !name.ends_with("Right") => {
                symmetrize(&fit.frame, &fit.mirror, &mut deltas[i]);
                done[i] = true;
            }
            None => {}
        }
    }

    for side in ["Left", "Right"] {
        let key = if side == "Left" { "l" } else { "r" };
        let Some(i) = index.get(&format!("eyeBlink{side}")).copied() else { continue };
        if let Some(snapped) = close_lids(fit, key, &mut deltas[i]) {
            notes.push(json!({"shape": format!("eyeBlink{side}"), "lid_snapped": snapped}));
        }
    }
    if let (Some(&c), Some(&j)) = (index.get("mouthClose"), index.get("jawOpen")) {
        let jaw = deltas[j].clone();
        if let Some(snapped) = seal_lips(fit, &jaw, &mut deltas[c]) {
            notes.push(json!({"shape": "mouthClose", "seal_snapped": snapped}));
        }
    }

    let mut set = ShapeSet { names, deltas, notes };
    if all {
        let mut keys: Vec<&String> = maps.visemes.keys().collect();
        keys.sort();
        for key in keys {
            let mut d = vec![Vec3::ZERO; n];
            for (shape, w) in &maps.visemes[key] {
                if let Some(src) = set.get(shape) {
                    for (x, s) in d.iter_mut().zip(src) {
                        *x += *s * *w;
                    }
                }
            }
            if d.iter().all(|x| x.length_squared() == 0.0) {
                if let Some(first) = fit.corr.iter().position(|c| c.w > 0.5) {
                    d[first].y = 1e-5;
                }
            }
            set.names.push(format!("viseme_{}", viseme_label(maps, key)));
            set.deltas.push(d);
        }
    }
    set
}

pub struct Written {
    pub added: Vec<String>,
    pub replaced: Vec<String>,
    pub skipped: Vec<String>,
}

pub fn write(doc: &mut Document, fit: &Fitted, set: &ShapeSet, replace: bool) -> Written {
    let mut out = Written { added: Vec::new(), replaced: Vec::new(), skipped: Vec::new() };
    for (slot, mi) in fit.meshes.iter().enumerate() {
        let n = doc.meshes[*mi].positions.len();
        let mut lookup: Vec<u32> = vec![u32::MAX; n];
        for (c, (s, v)) in fit.from.iter().enumerate() {
            if *s as usize == slot {
                lookup[*v as usize] = c as u32;
            }
        }
        for (name, delta) in set.names.iter().zip(&set.deltas) {
            let positions: Vec<[f32; 3]> = lookup.iter().map(|c| if *c == u32::MAX { [0.0; 3] } else { delta[*c as usize].to_array() }).collect();
            let mesh = &mut doc.meshes[*mi];
            while mesh.morph_weights.len() < mesh.morphs.len() {
                mesh.morph_weights.push(0.0);
            }
            let existing = mesh.morphs.iter().position(|m| m.name == *name);
            let tag = |list: &mut Vec<String>| {
                if slot == 0 {
                    list.push(name.clone());
                }
            };
            match existing {
                Some(k) if replace => {
                    mesh.morphs[k] = Morph { name: name.clone(), positions, normals: Vec::new() };
                    tag(&mut out.replaced);
                }
                Some(_) => tag(&mut out.skipped),
                None => {
                    mesh.morphs.push(Morph { name: name.clone(), positions, normals: Vec::new() });
                    mesh.morph_weights.push(0.0);
                    tag(&mut out.added);
                }
            }
        }
    }
    out
}
