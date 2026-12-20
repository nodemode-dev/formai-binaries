use frg_core::Mesh;
use glam::Vec3;
use serde_json::Value;

use crate::Fail;

pub(crate) enum Region {
    All,
    Sphere { center: Vec3, radius: f32, soft: f32 },
    Box { min: Vec3, max: Vec3 },
    Side { left: bool },
    Vertices(Vec<u32>),
}

fn bad(m: impl Into<String>) -> Fail {
    Fail::new("bad_args", m)
}

fn vec3(v: &Value, key: &str) -> Result<Vec3, Fail> {
    let a = v.get(key).and_then(Value::as_array).filter(|a| a.len() == 3).ok_or_else(|| bad(format!("region {key} must be [x, y, z]")))?;
    let mut out = [0.0f32; 3];
    for (i, x) in a.iter().enumerate() {
        out[i] = x.as_f64().filter(|f| f.is_finite()).ok_or_else(|| bad(format!("region {key} must be numbers")))? as f32;
    }
    Ok(Vec3::from(out))
}

fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl Region {
    pub(crate) fn parse(v: Option<&Value>) -> Result<Region, Fail> {
        let Some(v) = v.filter(|v| !v.is_null()) else { return Ok(Region::All) };
        if !v.is_object() {
            return Err(bad("region must be an object"));
        }
        if v.get("center").is_some() {
            let radius = v.get("radius").and_then(Value::as_f64).filter(|r| r.is_finite() && *r > 0.0).ok_or_else(|| bad("region radius must be a positive number"))? as f32;
            let soft = v.get("soft").and_then(Value::as_f64).unwrap_or(0.5).clamp(0.0, 1.0) as f32;
            return Ok(Region::Sphere { center: vec3(v, "center")?, radius, soft });
        }
        if v.get("min").is_some() {
            return Ok(Region::Box { min: vec3(v, "min")?, max: vec3(v, "max")? });
        }
        if let Some(side) = v.get("side").and_then(Value::as_str) {
            return match side {
                "left" => Ok(Region::Side { left: true }),
                "right" => Ok(Region::Side { left: false }),
                _ => Err(bad("region side must be left or right")),
            };
        }
        if let Some(list) = v.get("vertices").and_then(Value::as_array) {
            let ids: Result<Vec<u32>, Fail> = list.iter().map(|x| x.as_u64().filter(|n| *n <= u32::MAX as u64).map(|n| n as u32).ok_or_else(|| bad("region vertices must be non-negative integers"))).collect();
            return Ok(Region::Vertices(ids?));
        }
        Err(bad("region needs center and radius, min and max, side, or vertices"))
    }

    pub(crate) fn weights(&self, mesh: &Mesh) -> Vec<f32> {
        let pos = &mesh.positions;
        match self {
            Region::All => vec![1.0; pos.len()],
            Region::Sphere { center, radius, soft } => pos
                .iter()
                .map(|p| {
                    let t = Vec3::from(*p).distance(*center) / radius;
                    if t >= 1.0 {
                        0.0
                    } else if *soft <= 0.0 || t <= 1.0 - soft {
                        1.0
                    } else {
                        1.0 - smoothstep((t - (1.0 - soft)) / soft)
                    }
                })
                .collect(),
            Region::Box { min, max } => pos
                .iter()
                .map(|p| {
                    let v = Vec3::from(*p);
                    if v.cmpge(min.min(*max)).all() && v.cmple(min.max(*max)).all() {
                        1.0
                    } else {
                        0.0
                    }
                })
                .collect(),
            Region::Side { left } => {
                let plane = crate::sym::estimate_plane(mesh);
                let (_, _, diag) = crate::diagonal(pos);
                let band = (diag * 2e-3).max(1e-9);
                let sign = if *left { 1.0 } else { -1.0 };
                pos.iter().map(|p| smoothstep((sign * (p[0] - plane) + band) / (2.0 * band))).collect()
            }
            Region::Vertices(ids) => {
                let mut out = vec![0.0; pos.len()];
                for i in ids {
                    if let Some(w) = out.get_mut(*i as usize) {
                        *w = 1.0;
                    }
                }
                out
            }
        }
    }
}
