use std::collections::HashMap;

use frg_core::Document;
use glam::{EulerRot, Mat4, Quat, Vec3};

use crate::model::{self, Driver};
use crate::skel::{channel_part, channel_value, Skel};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Add,
    Multiply,
    Min,
}

fn mode_of(d: &Driver) -> Mode {
    match d.combine.as_deref() {
        Some("multiply") => Mode::Multiply,
        Some("min") => Mode::Min,
        _ => Mode::Add,
    }
}

fn combine(base: f32, mode: Mode, ys: &[f32]) -> f32 {
    match mode {
        Mode::Add => base + ys.iter().sum::<f32>(),
        Mode::Multiply => ys.iter().product(),
        Mode::Min => ys.iter().copied().fold(f32::INFINITY, f32::min),
    }
}

pub fn base_weights(doc: &Document) -> Vec<Vec<f32>> {
    doc.meshes.iter().map(|m| (0..m.morphs.len()).map(|i| m.morph_weights.get(i).copied().unwrap_or(0.0)).collect()).collect()
}

fn source_scalar(skel: &Skel, locals: &[Mat4], d: &Driver) -> Option<f32> {
    let j = skel.find(d.source.joint.as_deref()?)?;
    let ch = d.source.channel.as_deref().unwrap_or("all");
    Some(channel_value(skel.delta(locals, j), skel.axis(j), ch))
}

fn morph_slot(doc: &Document, d: &Driver) -> Option<(usize, usize)> {
    let r = d.target.morph.as_ref()?;
    let k = doc.meshes.get(r.mesh)?.morphs.iter().position(|m| m.name == r.name)?;
    Some((r.mesh, k))
}

pub fn apply(doc: &Document, locals: &mut [Mat4]) -> Vec<Vec<f32>> {
    let mut out = base_weights(doc);
    let cfg = model::load(doc);
    if cfg.drivers.is_empty() {
        return out;
    }
    let needs_joints = cfg.drivers.iter().any(|d| d.kind != "parameter_to_morph");
    let skel = if needs_joints { Skel::new(doc) } else { None };
    let usable = skel.as_ref().is_some_and(|s| locals.len() >= s.len());

    let mut pv: HashMap<String, f32> = cfg.parameters.iter().map(|p| (p.name.clone(), p.current())).collect();
    let mut pacc: HashMap<String, (Mode, Vec<f32>)> = HashMap::new();
    if let (Some(skel), true) = (&skel, usable) {
        for d in cfg.drivers.iter().filter(|d| d.kind == "joint_to_parameter") {
            let (Some(name), Some(x)) = (d.target.parameter.as_ref(), source_scalar(skel, locals, d)) else { continue };
            let e = pacc.entry(name.clone()).or_insert((mode_of(d), Vec::new()));
            e.1.push(d.map.eval(x));
        }
    }
    for (name, (mode, ys)) in &pacc {
        let base = pv.get(name).copied().unwrap_or(0.0);
        pv.insert(name.clone(), combine(base, *mode, ys));
    }

    if let (Some(skel), true) = (&skel, usable) {
        for d in cfg.drivers.iter().filter(|d| d.kind == "parameter_to_joint") {
            let (Some(p), Some(jn)) = (d.source.parameter.as_ref(), d.target.joint.as_ref()) else { continue };
            let (Some(x), Some(j)) = (pv.get(p).copied(), skel.find(jn)) else { continue };
            let v = d.map.eval(x);
            let off = Vec3::from(d.offset.unwrap_or([1.0, 0.0, 0.0]));
            let (s, r, t) = locals[j].to_scale_rotation_translation();
            match d.target.channel.as_deref().unwrap_or("rotation") {
                "translation" => locals[j] = Mat4::from_scale_rotation_translation(s, r, t + off * v),
                "scale" => locals[j] = Mat4::from_scale_rotation_translation(s + off * v, r, t),
                "twist" => skel.rotate(locals, j, Quat::from_axis_angle(skel.axis(j), (off.x * v).to_radians())),
                _ => skel.rotate(locals, j, Quat::from_euler(EulerRot::XYZ, (off.x * v).to_radians(), (off.y * v).to_radians(), (off.z * v).to_radians())),
            }
        }
    }

    let mut macc: HashMap<(usize, usize), (Mode, Vec<f32>)> = HashMap::new();
    for d in &cfg.drivers {
        match d.kind.as_str() {
            "copy_rotation" => {
                let (Some(skel), true) = (&skel, usable) else { continue };
                let (Some(sj), Some(tj)) = (d.source.joint.as_deref().and_then(|n| skel.find(n)), d.target.joint.as_deref().and_then(|n| skel.find(n))) else { continue };
                let ch = d.source.channel.as_deref().unwrap_or("all");
                let part = channel_part(skel.delta(locals, sj), skel.axis(sj), ch);
                let part = if part.w < 0.0 { -part } else { part };
                let f = d.fraction.unwrap_or(1.0);
                let frac = Quat::IDENTITY.slerp(part, f);
                let c = skel.frame(tj).inverse() * skel.frame(sj);
                skel.rotate(locals, tj, (c * frac * c.inverse()).normalize());
            }
            "joint_to_morph" => {
                let (Some(skel), true) = (&skel, usable) else { continue };
                let (Some(x), Some(slot)) = (source_scalar(skel, locals, d), morph_slot(doc, d)) else { continue };
                macc.entry(slot).or_insert((mode_of(d), Vec::new())).1.push(d.map.eval(x));
            }
            "parameter_to_morph" => {
                let (Some(p), Some(slot)) = (d.source.parameter.as_ref(), morph_slot(doc, d)) else { continue };
                let Some(x) = pv.get(p).copied() else { continue };
                macc.entry(slot).or_insert((mode_of(d), Vec::new())).1.push(d.map.eval(x));
            }
            _ => {}
        }
    }
    for ((m, k), (mode, ys)) in macc {
        let base = out[m][k];
        out[m][k] = combine(base, mode, &ys);
    }
    out
}
