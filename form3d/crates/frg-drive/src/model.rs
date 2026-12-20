use frg_core::Document;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

fn linear() -> String {
    "linear".into()
}

fn unit() -> [f32; 2] {
    [0.0, 1.0]
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MorphRef {
    pub mesh: usize,
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Endpoint {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub morph: Option<MorphRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MapSpec {
    #[serde(default = "linear", rename = "type")]
    pub kind: String,
    #[serde(default = "unit", rename = "in")]
    pub input: [f32; 2],
    #[serde(default = "unit")]
    pub out: [f32; 2],
    #[serde(default)]
    pub points: Vec<[f32; 2]>,
    #[serde(default)]
    pub clamp: bool,
}

impl Default for MapSpec {
    fn default() -> Self {
        MapSpec { kind: linear(), input: unit(), out: unit(), points: Vec::new(), clamp: false }
    }
}

impl MapSpec {
    pub fn eval(&self, x: f32) -> f32 {
        if self.kind == "curve" && self.points.len() >= 2 {
            let mut p = self.points.clone();
            p.sort_by(|a, b| a[0].total_cmp(&b[0]));
            let n = p.len();
            if x <= p[0][0] {
                return if self.clamp { p[0][1] } else { slope(p[0], p[1], x) };
            }
            if x >= p[n - 1][0] {
                return if self.clamp { p[n - 1][1] } else { slope(p[n - 2], p[n - 1], x) };
            }
            let hi = p.partition_point(|q| q[0] <= x).clamp(1, n - 1);
            return slope(p[hi - 1], p[hi], x);
        }
        let span = self.input[1] - self.input[0];
        let mut t = if span.abs() > 1e-9 { (x - self.input[0]) / span } else { 0.0 };
        if self.clamp {
            t = t.clamp(0.0, 1.0);
        }
        self.out[0] + t * (self.out[1] - self.out[0])
    }
}

fn slope(a: [f32; 2], b: [f32; 2], x: f32) -> f32 {
    let d = b[0] - a[0];
    if d.abs() < 1e-9 {
        return a[1];
    }
    a[1] + (x - a[0]) / d * (b[1] - a[1])
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Driver {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub source: Endpoint,
    #[serde(default)]
    pub target: Endpoint,
    #[serde(default)]
    pub map: MapSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fraction: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combine: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Parameter {
    pub name: String,
    #[serde(default)]
    pub min: f32,
    #[serde(default = "one")]
    pub max: f32,
    #[serde(default)]
    pub default: f32,
    #[serde(default)]
    pub value: Option<f32>,
}

fn one() -> f32 {
    1.0
}

impl Parameter {
    pub fn current(&self) -> f32 {
        let (lo, hi) = (self.min.min(self.max), self.min.max(self.max));
        self.value.unwrap_or(self.default).clamp(lo, hi)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Config {
    pub parameters: Vec<Parameter>,
    pub drivers: Vec<Driver>,
    pub correctives: Vec<Value>,
}

pub fn load(doc: &Document) -> Config {
    let Some(root) = doc.ext.get("drive") else { return Config::default() };
    let list = |key: &str| root.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    Config {
        parameters: list("parameters").into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect(),
        drivers: list("drivers").into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect(),
        correctives: list("correctives"),
    }
}

pub fn store(doc: &mut Document, cfg: &Config) {
    let empty = cfg.parameters.is_empty() && cfg.drivers.is_empty() && cfg.correctives.is_empty();
    if empty {
        doc.ext.remove("drive");
        return;
    }
    doc.ext.insert(
        "drive".into(),
        json!({
            "parameters": cfg.parameters,
            "drivers": cfg.drivers,
            "correctives": cfg.correctives,
        }),
    );
}

pub const KINDS: [&str; 5] = ["copy_rotation", "joint_to_morph", "joint_to_parameter", "parameter_to_joint", "parameter_to_morph"];
