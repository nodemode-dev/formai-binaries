use std::collections::HashSet;

use frg_core::Document;
use serde_json::{json, Value};

use crate::build::{chain_controls, default_curve, piston_control, piston_rec, spline_controls, spline_count};
use crate::leg3;
use crate::model::{EyeRec, LimbRec, PistonRec, Rig};
use crate::pose::Pose;

pub fn limb_json(rec: &LimbRec) -> Value {
    let mut v = serde_json::to_value(rec).unwrap_or(Value::Null);
    v["solver"] = json!(rec.solver_name());
    v
}

fn num(v: &Value, key: &str) -> Result<f32, String> {
    v.as_f64().filter(|f| f.is_finite()).map(|f| f as f32).ok_or_else(|| format!("{key} must be a number"))
}

fn choice(v: &Value, key: &str, allowed: &[&str]) -> Result<String, String> {
    let s = v.as_str().ok_or_else(|| format!("{key} must be a string"))?;
    if allowed.contains(&s) {
        Ok(s.to_string())
    } else {
        Err(format!("{key} must be one of {}", allowed.join(", ")))
    }
}

fn in_range(f: f32, key: &str, lo: f32, hi: f32) -> Result<f32, String> {
    if f < lo || f > hi {
        return Err(format!("{key} must be between {lo} and {hi} degrees"));
    }
    Ok(f)
}

fn limit_value(v: &Value, key: &str, lo: f32, hi: f32) -> Result<(Option<f32>, Vec<f32>), String> {
    match v {
        Value::Null => Ok((None, Vec::new())),
        Value::Array(a) => {
            if a.is_empty() || a.len() > 64 {
                return Err(format!("{key} as a list needs one to 64 numbers, one per joint from the root"));
            }
            let list = a.iter().map(|x| num(x, key).and_then(|f| in_range(f, key, lo, hi))).collect::<Result<Vec<f32>, String>>()?;
            Ok((None, list))
        }
        _ => Ok((Some(in_range(num(v, key)?, key, lo, hi)?), Vec::new())),
    }
}

fn names(rig: &Rig) -> HashSet<String> {
    rig.controls.iter().map(|c| c.name.clone()).collect()
}

pub fn set_limb(rig: &mut Rig, id: &str, settings: &Value) -> Result<(), String> {
    let mut rec = rig.limb(id).ok_or_else(|| format!("there is no limb named {id}"))?.clone();
    let map = settings.as_object().ok_or("settings must be an object")?;
    let old_solver = rec.solver_name().to_string();
    for (k, v) in map {
        let s = &mut rec.settings;
        match k.as_str() {
            "solver" => {
                let want = choice(v, k, &["two_bone", "leg3", "spline", "fk"])?;
                let leg = matches!(rec.kind.as_str(), "leg" | "hindleg");
                let ok = match want.as_str() {
                    "two_bone" => matches!(rec.kind.as_str(), "arm" | "leg" | "foreleg" | "hindleg"),
                    "leg3" => leg && rec.joints.len() >= 4,
                    "spline" => rec.is_chain() && rec.joints.len() >= 3,
                    _ => true,
                };
                if !ok {
                    return Err(format!("the {} solver does not fit limb {id}", want));
                }
                rec.solver = want;
            }
            "coupling_k" => s.coupling_k = num(v, k)?.clamp(0.0, 2.0),
            "bias" => {
                let a = v.as_array().filter(|a| a.len() == 2).ok_or("bias must be two numbers")?;
                s.bias = [num(&a[0], "bias")?.clamp(0.0, 4.0), num(&a[1], "bias")?.clamp(0.0, 4.0)];
            }
            "hock_min" => s.hock_min = num(v, k)?.clamp(0.0, 170.0),
            "hock_max" => s.hock_max = num(v, k)?.clamp(0.0, 178.0),
            "soft_reach" => s.soft_reach = num(v, k)?.clamp(0.5, 1.0),
            "stretch" => s.stretch = match v {
                Value::Bool(b) => f32::from(u8::from(*b)),
                _ => num(v, k)?.clamp(0.0, 1.0),
            },
            "fit" => s.fit = choice(v, k, &["fixed", "stretch", "blend"])?,
            "stretch_amount" => s.stretch_amount = num(v, k)?.clamp(0.0, 1.0),
            "curve" => s.curve = choice(v, k, &["bezier", "catmull_rom", "bspline"])?,
            "even_divisions" => s.even_divisions = v.as_bool().ok_or("even_divisions must be a boolean")?,
            "twist_start" => s.twist_start = num(v, k)?.clamp(-720.0, 720.0),
            "twist_end" => s.twist_end = num(v, k)?.clamp(-720.0, 720.0),
            "twist_ease" => s.twist_ease = choice(v, k, &["linear", "ease_in", "ease_out", "ease_in_out"])?,
            "drag" => {
                let want = choice(v, k, &["off", "fabrik"])?;
                if want == "fabrik" && !matches!(rec.kind.as_str(), "tail" | "tentacle" | "neck") {
                    return Err(format!("drag needs a tail, tentacle or neck, and limb {id} is not one"));
                }
                s.drag = want;
            }
            "cone" => {
                let (one, list) = limit_value(v, k, 1.0, 180.0)?;
                s.cone = one;
                s.cone_list = list;
            }
            "twist_limit" => {
                let (one, list) = limit_value(v, k, 0.0, 180.0)?;
                s.twist_limit = one;
                s.twist_list = list;
            }
            "up_mode" => s.up_mode = choice(v, k, &["none", "scene_up", "vector", "object", "object_rotation"])?,
            "up_vector" => {
                let a = v.as_array().filter(|a| a.len() == 3).ok_or("up_vector must be three numbers")?;
                let w = [num(&a[0], k)?, num(&a[1], k)?, num(&a[2], k)?];
                if w.iter().map(|x| x * x).sum::<f32>() < 1e-12 {
                    return Err("up_vector must not be zero".into());
                }
                s.up_vector = w;
            }
            "up_object" => s.up_object = v.as_str().ok_or("up_object must be a joint or control name")?.to_string(),
            "up_object_end" => s.up_object_end = v.as_str().ok_or("up_object_end must be a joint or control name")?.to_string(),
            "up_axis" => s.up_axis = choice(v, k, &["x", "y", "z", "-x", "-y", "-z"])?,
            other => return Err(format!("unknown setting {other}")),
        }
    }
    if matches!(rec.settings.up_mode.as_str(), "object" | "object_rotation") && rec.settings.up_object.is_empty() {
        return Err("up_mode object needs up_object, the joint or control that gives the up direction".into());
    }
    if rec.settings.hock_max < rec.settings.hock_min {
        rec.settings.hock_max = rec.settings.hock_min;
    }
    let new_solver = rec.solver_name().to_string();
    if new_solver != old_solver && rec.is_chain() {
        let mut taken = names(rig);
        let tail_like = rec.kind != "neck";
        if new_solver == "spline" {
            rig.controls.retain(|c| !(c.limb == rec.id && c.kind == "chain"));
            if !rig.controls.iter().any(|c| c.limb == rec.id && c.kind == "spline_ctl") {
                rec.settings.curve = default_curve(spline_count(rec.joints.len())).into();
                rig.controls.extend(spline_controls(&rec, &mut taken));
            }
        } else {
            rig.controls.retain(|c| !(c.limb == rec.id && c.kind == "spline_ctl"));
            if tail_like && !rig.controls.iter().any(|c| c.limb == rec.id && c.kind == "chain") {
                rig.controls.extend(chain_controls(&rec, &mut taken));
            }
        }
    }
    if let Some(slot) = rig.limbs.iter_mut().find(|l| l.id == id) {
        *slot = rec;
    }
    Ok(())
}

pub fn set_eyes(rig: &mut Rig, args: &Value) -> Result<EyeRec, String> {
    let rec = rig.eyes.as_mut().ok_or("this rig has no eye joints, so there is nothing to aim")?;
    let map = args.as_object().ok_or("arguments must be an object")?;
    for (k, v) in map {
        match k.as_str() {
            "convergence" => rec.convergence = num(v, k)?.clamp(0.0, 1.0),
            "head_follow" => rec.head_follow = num(v, k)?.clamp(0.0, 1.0),
            "distance" => {
                let d = num(v, k)?;
                if d <= 0.0 {
                    return Err("distance must be above zero".into());
                }
                rec.distance = d;
            }
            "enabled" => rec.enabled = v.as_bool().ok_or("enabled must be a boolean")?,
            "ranges" => {
                let r = v.as_object().ok_or("ranges must be an object")?;
                for (rk, rv) in r {
                    let x = num(rv, rk)?.clamp(0.0, 90.0);
                    match rk.as_str() {
                        "inner" => rec.ranges.inner = x,
                        "outer" => rec.ranges.outer = x,
                        "up" => rec.ranges.up = x,
                        "down" => rec.ranges.down = x,
                        other => return Err(format!("unknown range {other}")),
                    }
                }
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(rec.clone())
}

pub struct PistonArgs {
    pub name: Option<String>,
    pub body: String,
    pub rod: String,
    pub mode: Option<String>,
    pub stroke_min: Option<f32>,
    pub stroke_max: Option<f32>,
    pub max_aim: Option<f32>,
}

fn node_of(doc: &Document, name: &str) -> Option<usize> {
    doc.skeleton.as_ref()?.joints.iter().find(|j| j.name == name).map(|j| j.node)
}

pub fn set_piston(doc: &Document, rig: &mut Rig, a: &PistonArgs) -> Result<PistonRec, String> {
    let (b, r) = (node_of(doc, &a.body).ok_or_else(|| format!("there is no joint named {}", a.body))?, node_of(doc, &a.rod).ok_or_else(|| format!("there is no joint named {}", a.rod))?);
    if b == r {
        return Err("the body and the rod must be different joints".into());
    }
    let base = Pose::new(doc);
    let rest = (base.pos(b) - base.pos(r)).length();
    let existing = rig.pistons.iter().position(|p| (p.body == a.body && p.rod == a.rod) || a.name.as_deref() == Some(p.name.as_str()));
    let mut rec = match existing {
        Some(i) => rig.pistons[i].clone(),
        None => {
            let mut taken = names(rig);
            let stem: String = a.body.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
            let want = a.name.clone().unwrap_or_else(|| format!("piston_{stem}"));
            let mut name = want.clone();
            let mut n = 2;
            while taken.contains(&name) {
                name = format!("{want}_{n}");
                n += 1;
            }
            taken.insert(name.clone());
            piston_rec(&name, &a.body, &a.rod, rest)
        }
    };
    rec.body = a.body.clone();
    rec.rod = a.rod.clone();
    if let Some(m) = &a.mode {
        if m != "fixed" && m != "stretch" {
            return Err("mode must be fixed or stretch".into());
        }
        rec.mode = m.clone();
    }
    if let Some(x) = a.stroke_min {
        rec.stroke_min = x.max(0.0);
    }
    if let Some(x) = a.stroke_max {
        rec.stroke_max = x.max(0.0);
    }
    if rec.stroke_max < rec.stroke_min {
        return Err("stroke_max must not be below stroke_min".into());
    }
    if let Some(x) = a.max_aim {
        rec.max_aim = x.clamp(0.0, 180.0);
    }
    match existing {
        Some(i) => rig.pistons[i] = rec.clone(),
        None => {
            rig.pistons.push(rec.clone());
            rig.controls.push(piston_control(&rec.name, &rec.body));
        }
    }
    Ok(rec)
}

pub fn remove_piston(rig: &mut Rig, name: &str) -> Result<(), String> {
    let at = rig.pistons.iter().position(|p| p.name == name).ok_or_else(|| format!("there is no piston named {name}"))?;
    rig.pistons.remove(at);
    rig.controls.retain(|c| !(c.kind == "piston" && c.name == name));
    Ok(())
}

pub struct Fit {
    pub k: f32,
    pub raw: f32,
    pub rms_deg: f32,
    pub rms_all_deg: f32,
    pub saturated: usize,
    pub outliers: usize,
    pub samples: usize,
    pub stifle_range: f32,
    pub hock_range: f32,
}

pub fn fit_coupling(doc: &Document, rig: &mut Rig, limb: &str, clip: usize) -> Result<Fit, String> {
    let rec = rig.limb(limb).ok_or_else(|| format!("there is no limb named {limb}"))?.clone();
    let nodes: Vec<usize> = rec.joints.iter().filter_map(|n| node_of(doc, n)).collect();
    if nodes.len() < 4 {
        return Err(format!("limb {limb} has fewer than four joints, so it has no hock to couple"));
    }
    let c = doc.clips.get(clip).ok_or_else(|| format!("there is no clip {clip}"))?;
    let fps = if c.fps > 1.0 { c.fps } else { 30.0 };
    let count = (((c.duration * fps).round() as usize) + 1).clamp(2, 600);
    let step = if count > 1 { c.duration / (count - 1) as f32 } else { 0.0 };
    let mut f1 = Vec::with_capacity(count);
    let mut f2 = Vec::with_capacity(count);
    for i in 0..count {
        let mut p = Pose::new(doc);
        p.apply_clip(doc, c, step * i as f32);
        p.fk();
        if let Some(f) = leg3::flexion(&p, &nodes) {
            f1.push(f[0]);
            f2.push(f[1]);
        }
    }
    let n = f1.len();
    if n < 2 {
        return Err("the clip gives no usable frames for this limb".into());
    }
    let range = |v: &[f64]| (v.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - v.iter().cloned().fold(f64::INFINITY, f64::min)) as f32;
    let (r1, r2) = (range(&f1), range(&f2));
    let fit = |idx: &[usize]| -> Option<(f64, f64, f64, f64)> {
        let m = idx.len() as f64;
        let (m1, m2) = (idx.iter().map(|&i| f1[i]).sum::<f64>() / m, idx.iter().map(|&i| f2[i]).sum::<f64>() / m);
        let var: f64 = idx.iter().map(|&i| (f1[i] - m1).powi(2)).sum();
        let cov: f64 = idx.iter().map(|&i| (f1[i] - m1) * (f2[i] - m2)).sum();
        if var.sqrt() / m.sqrt() < 0.05 {
            return None;
        }
        let raw = cov / var;
        Some((raw, raw.clamp(0.25, 1.5), m1, m2))
    };
    let rms_of = |idx: &[usize], k: f64, m1: f64, m2: f64| -> f64 { (idx.iter().map(|&i| (f2[i] - m2 - k * (f1[i] - m1)).powi(2)).sum::<f64>() / idx.len().max(1) as f64).sqrt() };
    let all: Vec<usize> = (0..n).collect();
    let Some((raw_all, k_all, a1, a2)) = fit(&all) else {
        return Err("the clip does not bend the stifle, so the coupling cannot be fitted".into());
    };
    let rms_all = rms_of(&all, k_all, a1, a2);
    let margin = 0.75;
    let (h_lo, h_hi) = (rec.settings.hock_min as f64, rec.settings.hock_max as f64);
    let free: Vec<usize> = all.iter().copied().filter(|&i| f1[i] > 2.0 + margin && f1[i] < 170.0 - margin && f2[i] > h_lo + margin && f2[i] < h_hi - margin).collect();
    let mut used = if free.len() >= 4 && fit(&free).is_some() { free } else { all.clone() };
    let saturated = n - used.len();
    let before = used.len();
    let (mut raw, mut k, mut m1, mut m2) = fit(&used).unwrap_or((raw_all, k_all, a1, a2));
    for _ in 0..3 {
        let rms = rms_of(&used, k, m1, m2);
        let cut = (2.0 * rms).max(0.5);
        let keep: Vec<usize> = used.iter().copied().filter(|&i| (f2[i] - m2 - k * (f1[i] - m1)).abs() <= cut).collect();
        if keep.len() == used.len() || keep.len() * 10 < before * 7 {
            break;
        }
        match fit(&keep) {
            Some(f) => {
                (raw, k, m1, m2) = f;
                used = keep;
            }
            None => break,
        }
    }
    let outliers = before - used.len();
    let rms = rms_of(&used, k, m1, m2);
    if let Some(l) = rig.limbs.iter_mut().find(|l| l.id == limb) {
        l.settings.coupling_k = k as f32;
    }
    Ok(Fit { k: k as f32, raw: raw as f32, rms_deg: rms as f32, rms_all_deg: rms_all as f32, saturated, outliers, samples: n, stifle_range: r1, hock_range: r2 })
}
