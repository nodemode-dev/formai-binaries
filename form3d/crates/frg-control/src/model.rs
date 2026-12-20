use frg_core::Document;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const KEY: &str = "control";

fn identity_q() -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

fn one() -> u32 {
    1
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Attr {
    pub name: String,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    #[serde(default)]
    pub toggle: bool,
    #[serde(default)]
    pub pose: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Anchor {
    pub p: [f32; 3],
    pub pos: [f32; 3],
    pub rot: [f32; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Control {
    pub name: String,
    pub kind: String,
    pub shape: String,
    pub color: String,
    pub side: String,
    pub layer: String,
    pub limb: String,
    #[serde(default)]
    pub joint: String,
    #[serde(default)]
    pub index: u32,
    #[serde(default)]
    pub of: u32,
    pub size: f32,
    pub gizmo: String,
    pub space: String,
    pub default_space: String,
    #[serde(default)]
    pub spaces: Vec<String>,
    #[serde(default)]
    pub t: [f32; 3],
    #[serde(default = "identity_q")]
    pub r: [f32; 4],
    #[serde(default)]
    pub attrs: Vec<Attr>,
    #[serde(default)]
    pub anchor: Option<Anchor>,
    #[serde(default)]
    pub before_pin: Option<String>,
}

impl Control {
    pub fn attr(&self, name: &str) -> Option<f32> {
        self.attrs.iter().find(|a| a.name == name).map(|a| a.value)
    }

    pub fn is_fk(&self) -> bool {
        matches!(self.kind.as_str(), "fk" | "neck" | "head" | "finger" | "toes" | "chain")
    }

    pub fn is_placed(&self) -> bool {
        matches!(self.kind.as_str(), "root" | "hips" | "chest" | "ik" | "pole" | "eye_target")
    }

    pub fn is_point(&self) -> bool {
        matches!(self.kind.as_str(), "pole" | "eye_target")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FingerRec {
    pub name: String,
    pub joints: Vec<String>,
    pub thumb: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LimbRec {
    pub id: String,
    pub kind: String,
    pub side: String,
    pub name: String,
    pub joints: Vec<String>,
    #[serde(default)]
    pub fingers: Vec<FingerRec>,
    #[serde(default)]
    pub toes: Option<String>,
    #[serde(default)]
    pub tip: Option<String>,
    #[serde(default)]
    pub solver: String,
    #[serde(default)]
    pub settings: Settings,
}

impl LimbRec {
    pub fn solver_name(&self) -> &str {
        if !self.solver.is_empty() {
            return &self.solver;
        }
        match self.kind.as_str() {
            "arm" | "leg" | "foreleg" | "hindleg" => "two_bone",
            _ => "fk",
        }
    }

    pub fn is_chain(&self) -> bool {
        matches!(self.kind.as_str(), "tail" | "tentacle" | "neck")
    }
}

fn half() -> f32 {
    0.97
}

fn coupling() -> f32 {
    1.0
}

fn bias() -> [f32; 2] {
    [1.0, 1.0]
}

fn hock_lo() -> f32 {
    5.0
}

fn hock_hi() -> f32 {
    165.0
}

fn fixed() -> String {
    "fixed".into()
}

fn bezier() -> String {
    "bezier".into()
}

fn linear() -> String {
    "linear".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    #[serde(default = "coupling")]
    pub coupling_k: f32,
    #[serde(default = "bias")]
    pub bias: [f32; 2],
    #[serde(default = "hock_lo")]
    pub hock_min: f32,
    #[serde(default = "hock_hi")]
    pub hock_max: f32,
    #[serde(default = "half")]
    pub soft_reach: f32,
    #[serde(default)]
    pub stretch: f32,
    #[serde(default = "fixed")]
    pub fit: String,
    #[serde(default)]
    pub stretch_amount: f32,
    #[serde(default = "bezier")]
    pub curve: String,
    #[serde(default)]
    pub even_divisions: bool,
    #[serde(default)]
    pub twist_start: f32,
    #[serde(default)]
    pub twist_end: f32,
    #[serde(default = "linear")]
    pub twist_ease: String,
    #[serde(default = "off")]
    pub drag: String,
    #[serde(default)]
    pub cone: Option<f32>,
    #[serde(default)]
    pub cone_list: Vec<f32>,
    #[serde(default)]
    pub twist_limit: Option<f32>,
    #[serde(default)]
    pub twist_list: Vec<f32>,
    #[serde(default = "none")]
    pub up_mode: String,
    #[serde(default = "up_y")]
    pub up_vector: [f32; 3],
    #[serde(default)]
    pub up_object: String,
    #[serde(default)]
    pub up_object_end: String,
    #[serde(default = "axis_y")]
    pub up_axis: String,
}

fn off() -> String {
    "off".into()
}

fn none() -> String {
    "none".into()
}

fn up_y() -> [f32; 3] {
    [0.0, 1.0, 0.0]
}

fn axis_y() -> String {
    "y".into()
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            coupling_k: coupling(),
            bias: bias(),
            hock_min: hock_lo(),
            hock_max: hock_hi(),
            soft_reach: half(),
            stretch: 0.0,
            fit: fixed(),
            stretch_amount: 0.0,
            curve: bezier(),
            even_divisions: false,
            twist_start: 0.0,
            twist_end: 0.0,
            twist_ease: linear(),
            drag: off(),
            cone: None,
            cone_list: Vec::new(),
            twist_limit: None,
            twist_list: Vec::new(),
            up_mode: none(),
            up_vector: up_y(),
            up_object: String::new(),
            up_object_end: String::new(),
            up_axis: axis_y(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EyeRanges {
    pub inner: f32,
    pub outer: f32,
    pub up: f32,
    pub down: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EyeRec {
    pub enabled: bool,
    pub convergence: f32,
    pub ranges: EyeRanges,
    pub head_follow: f32,
    pub distance: f32,
    pub left: String,
    pub right: String,
    pub head: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PistonRec {
    pub name: String,
    pub body: String,
    pub rod: String,
    pub mode: String,
    pub stroke_min: f32,
    pub stroke_max: f32,
    pub max_aim: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Options {
    #[serde(default = "yes")]
    pub fingers: bool,
    #[serde(default = "yes")]
    pub finger_controls: bool,
    #[serde(default = "yes")]
    pub ik: bool,
    #[serde(default)]
    pub spine: String,
    #[serde(default = "yes")]
    pub eyes: bool,
    #[serde(default = "yes")]
    pub spline_chains: bool,
    #[serde(default = "auto")]
    pub digitigrade: String,
}

fn auto() -> String {
    "auto".into()
}

impl Default for Options {
    fn default() -> Self {
        Options { fingers: true, finger_controls: true, ik: true, spine: "spline".into(), eyes: true, spline_chains: true, digitigrade: auto() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Rig {
    #[serde(default = "one")]
    pub version: u32,
    #[serde(default)]
    pub options: Options,
    #[serde(default)]
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub limbs: Vec<LimbRec>,
    #[serde(default)]
    pub controls: Vec<Control>,
    #[serde(default)]
    pub eyes: Option<EyeRec>,
    #[serde(default)]
    pub pistons: Vec<PistonRec>,
}

impl Rig {
    pub fn control(&self, name: &str) -> Option<&Control> {
        self.controls.iter().find(|c| c.name == name)
    }

    pub fn control_mut(&mut self, name: &str) -> Option<&mut Control> {
        self.controls.iter_mut().find(|c| c.name == name)
    }

    pub fn limb(&self, id: &str) -> Option<&LimbRec> {
        self.limbs.iter().find(|l| l.id == id)
    }

    pub fn of_limb<'a>(&'a self, id: &'a str, kind: &'a str) -> impl Iterator<Item = &'a Control> + 'a {
        self.controls.iter().filter(move |c| c.limb == id && c.kind == kind)
    }

    pub fn layer_visible(&self, name: &str) -> bool {
        self.layers.iter().find(|l| l.name == name).is_none_or(|l| l.visible)
    }
}

pub fn load(doc: &Document) -> Option<Rig> {
    let v = doc.ext.get(KEY)?;
    serde_json::from_value(v.clone()).ok()
}

pub fn store(doc: &mut Document, rig: &Rig) {
    if let Ok(v) = serde_json::to_value(rig) {
        doc.ext.insert(KEY.to_string(), v);
    }
}

pub fn clear(doc: &mut Document) -> bool {
    doc.ext.remove(KEY).is_some()
}

pub fn value_of(rig: &Rig) -> Value {
    serde_json::to_value(rig).unwrap_or(Value::Null)
}
