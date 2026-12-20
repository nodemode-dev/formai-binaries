use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub const DEFAULT_JSON: &str = include_str!("../assets/mappings.json");

pub type Weights = BTreeMap<String, f32>;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Mappings {
    pub arkit: Vec<String>,
    #[serde(default)]
    pub viseme_aliases: BTreeMap<String, String>,
    pub vrm_presets: BTreeMap<String, Weights>,
    pub visemes: BTreeMap<String, Weights>,
    pub rhubarb: BTreeMap<String, Weights>,
    #[serde(default)]
    pub unified: BTreeMap<String, String>,
}

pub fn parse(json: &str) -> Result<Mappings, String> {
    let m: Mappings = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if m.arkit.len() != 52 {
        return Err(format!("arkit list has {} names, expected 52", m.arkit.len()));
    }
    for (group, table) in [("vrm_presets", &m.vrm_presets), ("visemes", &m.visemes)] {
        for (name, w) in table {
            if let Some(bad) = w.keys().find(|k| !m.arkit.contains(k)) {
                return Err(format!("{group}.{name} uses unknown ARKit name {bad}"));
            }
        }
    }
    for (cue, w) in &m.rhubarb {
        if let Some(bad) = w.keys().find(|k| !m.visemes.contains_key(*k)) {
            return Err(format!("rhubarb.{cue} uses unknown viseme {bad}"));
        }
    }
    Ok(m)
}

pub fn defaults() -> &'static Mappings {
    static M: OnceLock<Mappings> = OnceLock::new();
    M.get_or_init(|| parse(DEFAULT_JSON).expect("bundled mappings.json is valid"))
}

pub fn from_override(ext: Option<&serde_json::Value>) -> Mappings {
    match ext {
        Some(v) if !v.is_null() => parse(&v.to_string()).unwrap_or_else(|_| defaults().clone()),
        _ => defaults().clone(),
    }
}

impl Mappings {
    pub fn viseme_name<'a>(&'a self, name: &'a str) -> &'a str {
        self.viseme_aliases.get(name).map(String::as_str).unwrap_or(name)
    }

    pub fn preset(&self, name: &str) -> Option<&Weights> {
        self.vrm_presets.get(name)
    }

    pub fn viseme(&self, name: &str) -> Option<&Weights> {
        self.visemes.get(self.viseme_name(name))
    }

    pub fn rhubarb_visemes(&self, cue: &str) -> Option<&Weights> {
        self.rhubarb.get(cue)
    }

    pub fn rhubarb_arkit(&self, cue: &str) -> Option<Weights> {
        let mut out = Weights::new();
        for (viseme, vw) in self.rhubarb.get(cue)? {
            for (shape, w) in self.viseme(viseme)? {
                *out.entry(shape.clone()).or_insert(0.0) += vw * w;
            }
        }
        for w in out.values_mut() {
            *w = w.clamp(0.0, 1.0);
        }
        Some(out)
    }

    pub fn unified_to_arkit(&self, name: &str) -> Option<&str> {
        self.unified.get(name).map(String::as_str)
    }

    pub fn arkit_to_unified(&self, name: &str) -> Option<&str> {
        self.unified.iter().find(|(_, v)| v.as_str() == name).map(|(k, _)| k.as_str())
    }

    pub fn is_arkit(&self, name: &str) -> bool {
        self.arkit.iter().any(|n| n == name)
    }
}
