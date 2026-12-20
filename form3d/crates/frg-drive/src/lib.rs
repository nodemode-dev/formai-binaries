mod bake;
mod corrective;
pub mod dqmask;
mod ddm;
mod eval;
mod model;
pub mod preview;
mod skel;
mod skin;

use frg_core::Document;
use serde_json::Value;

pub use bake::{bake, Baked};
pub use corrective::{generate, pose_rotation, remove_corrective, Generated, Spec};
pub use eval::{apply, base_weights};
pub use model::{load, store, Config, Driver, Parameter};
pub use skel::Skel;
pub use skin::{blended, blended_with_morphs, delta_mush, delta_mush_with_morphs, dqs, dqs_with_morphs, lbs, lbs_with_morphs, mix_by_mask};

pub fn rest_locals(doc: &Document) -> Vec<glam::Mat4> {
    Skel::new(doc).map(|s| s.rest).unwrap_or_default()
}

fn check(doc: &Document, skel: Option<&Skel>, cfg: &Config, d: &Driver) -> Result<(), String> {
    if d.id.is_empty() {
        return Err("a driver needs an id".into());
    }
    if !model::KINDS.contains(&d.kind.as_str()) {
        return Err(format!("driver {} has unknown kind {}", d.id, d.kind));
    }
    let joint = |name: &Option<String>| -> Result<(), String> {
        let n = name.as_deref().ok_or_else(|| format!("driver {} needs a joint", d.id))?;
        if skel.is_some_and(|s| s.find(n).is_some()) {
            Ok(())
        } else {
            Err(format!("driver {} names joint {n}, which the skeleton does not have", d.id))
        }
    };
    let param = |name: &Option<String>| -> Result<(), String> {
        let n = name.as_deref().ok_or_else(|| format!("driver {} needs a parameter", d.id))?;
        if cfg.parameters.iter().any(|p| p.name == n) {
            Ok(())
        } else {
            Err(format!("driver {} uses parameter {n}, which does not exist", d.id))
        }
    };
    let morph = || -> Result<(), String> {
        let r = d.target.morph.as_ref().ok_or_else(|| format!("driver {} needs a target morph", d.id))?;
        let mesh = doc.meshes.get(r.mesh).ok_or_else(|| format!("driver {} targets mesh {}, which does not exist", d.id, r.mesh))?;
        if mesh.morphs.iter().any(|m| m.name == r.name) {
            Ok(())
        } else {
            Err(format!("driver {} targets morph {} that mesh {} does not have", d.id, r.name, r.mesh))
        }
    };
    match d.kind.as_str() {
        "copy_rotation" => {
            joint(&d.source.joint)?;
            joint(&d.target.joint)
        }
        "joint_to_morph" => {
            joint(&d.source.joint)?;
            morph()
        }
        "joint_to_parameter" => {
            joint(&d.source.joint)?;
            param(&d.target.parameter)
        }
        "parameter_to_joint" => {
            param(&d.source.parameter)?;
            joint(&d.target.joint)
        }
        _ => {
            param(&d.source.parameter)?;
            morph()
        }
    }
}

pub fn add_drivers(doc: &mut Document, drivers: Vec<Value>) -> Result<(), String> {
    let mut cfg = model::load(doc);
    let skel = Skel::new(doc);
    let mut parsed = Vec::new();
    for v in drivers {
        let d: Driver = serde_json::from_value(v).map_err(|e| format!("not a driver: {e}"))?;
        check(doc, skel.as_ref(), &cfg, &d)?;
        parsed.push(d);
    }
    for d in parsed {
        if d.group.is_empty() {
            return Err(format!("driver {} needs a group", d.id));
        }
        match cfg.drivers.iter().position(|x| x.id == d.id) {
            Some(i) => cfg.drivers[i] = d,
            None => cfg.drivers.push(d),
        }
    }
    model::store(doc, &cfg);
    Ok(())
}

pub fn remove_group(doc: &mut Document, group: &str, prefix: &str) {
    let mut cfg = model::load(doc);
    let before = cfg.drivers.len();
    cfg.drivers.retain(|d| !(d.group == group && d.id.starts_with(prefix)));
    if cfg.drivers.len() != before {
        model::store(doc, &cfg);
    }
}
