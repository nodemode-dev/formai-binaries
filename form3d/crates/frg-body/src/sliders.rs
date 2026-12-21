use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::eval::Options;
use crate::pack::BodyModel;
use crate::shape::{adult_age_macro, Shape, ADULT_YEARS};

/// One semantic slider as the table defines it. Values are stored in `min..max` (most sliders -1..1, `height` in
/// centimetres, `age` in years) and shown multiplied by `display` (100 for the -1..1 sliders, 1 for units).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SliderDef {
    pub id: String,
    pub name: String,
    pub group: String,
    #[serde(default)]
    pub unit: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    #[serde(default = "one")]
    pub display: f32,
    #[serde(default)]
    pub low: String,
    #[serde(default)]
    pub high: String,
    #[serde(default)]
    pub hint: String,
    #[serde(default)]
    pub sides: bool,
}

fn one() -> f32 {
    1.0
}

impl SliderDef {
    pub fn clamp(&self, v: f32) -> f32 {
        if v.is_finite() {
            v.clamp(self.min, self.max)
        } else {
            self.default
        }
    }

    pub fn to_display(&self, v: f32) -> f32 {
        v * self.display
    }

    pub fn from_display(&self, shown: f32) -> f32 {
        self.clamp(shown / self.display)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SliderGroup {
    pub id: String,
    pub name: String,
}

/// What a mapping row drives: an MPFB macro (added to the model's default), an MPFB control, a shape component,
/// a model parameter (MHR's proportion and pose channels, MPFB2's joint rotations), the pinned height in metres,
/// or the arm or leg abduction hint in degrees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Drive {
    Macro,
    Control,
    Component,
    Parameter,
    Height,
    ArmAbduction,
    LegAbduction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

/// One row of the mapping: a piecewise-linear function of one slider (knots of slider value and output, held
/// flat past the ends) added into one target, for one base (`mhr`, `mpfb` or `*` for both). A row with a side
/// reads that side's value; any other row reads the mean of the two sides. A grouped row names several
/// `targets` with shared slider values `at` and one list of outputs per value in `values` (one output per
/// target); `SliderTable::from_bytes` expands it into one plain row per target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub slider: String,
    pub base: String,
    pub drive: Drive,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub side: Option<Side>,
    #[serde(default)]
    pub knots: Vec<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<Vec<f32>>,
}

fn expand(rows: Vec<Row>) -> Result<Vec<Row>, String> {
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        if r.targets.is_empty() {
            out.push(r);
            continue;
        }
        if !r.target.is_empty() || !r.knots.is_empty() || r.values.len() != r.at.len() || r.values.iter().any(|v| v.len() != r.targets.len()) {
            return Err(format!("a grouped row of slider {} does not have one value per target at each point", r.slider));
        }
        for (k, name) in r.targets.iter().enumerate() {
            out.push(Row {
                slider: r.slider.clone(),
                base: r.base.clone(),
                drive: r.drive,
                target: name.clone(),
                side: r.side,
                knots: r.at.iter().zip(&r.values).map(|(x, v)| [*x, v[k]]).collect(),
                targets: Vec::new(),
                at: Vec::new(),
                values: Vec::new(),
            });
        }
    }
    Ok(out)
}

impl Row {
    pub fn value(&self, x: f32) -> f32 {
        let k = &self.knots;
        if x <= k[0][0] {
            return k[0][1];
        }
        for w in k.windows(2) {
            if x <= w[1][0] {
                return w[0][1] + (w[1][1] - w[0][1]) * (x - w[0][0]) / (w[1][0] - w[0][0]);
            }
        }
        k[k.len() - 1][1]
    }
}

/// A one-sided limit: while `slider` is below zero, it is raised (never past zero) until the body's arm
/// clearance (`BodyModel::clearance`, 1 on the default body) is at most `max_clearance`, so a narrow clavicle
/// never pulls the shoulder sockets into a broad rib cage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    pub slider: String,
    pub max_clearance: f32,
}

/// The slider table the form3d-bodies pack ships as `sliders.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SliderTable {
    pub format: u32,
    pub version: String,
    pub groups: Vec<SliderGroup>,
    pub sliders: Vec<SliderDef>,
    pub rows: Vec<Row>,
    #[serde(default)]
    pub limits: Vec<Limit>,
}

/// Slider values by id, stored units. `<id>.left` and `<id>.right` set one side of a slider with `sides`; a side
/// not given takes `<id>`, and an id not given takes its default.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SliderValues {
    #[serde(default, flatten)]
    pub values: BTreeMap<String, f32>,
}

impl SliderValues {
    pub fn set(&mut self, id: &str, v: f32) {
        self.values.insert(id.to_string(), v);
    }
}

/// Arm and leg abduction, in degrees, to add to every stance so the limbs clear the body.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Abduction {
    pub arms_deg: f32,
    pub legs_deg: f32,
}

/// What a set of slider values makes on one model: the shape, the pinned height, the abduction hint for the
/// stances, the age the body has, and each slider a limit moved with the value it was moved to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SliderBody {
    pub shape: Shape,
    pub height_m: f32,
    pub abduction: Abduction,
    pub age_years: f32,
    pub limited: BTreeMap<String, f32>,
}

impl SliderBody {
    /// Evaluation options with the slider height pinned.
    pub fn options(&self) -> Options {
        Options { height_m: Some(self.height_m), ..Default::default() }
    }
}

const LIMIT_STEPS: usize = 12;
const AGE: &str = "age";

impl SliderTable {
    /// Reads `sliders.json` and checks it: unique ids, sane ranges, every row on a known slider with ordered knots,
    /// and no age below 18 years.
    pub fn from_bytes(bytes: &[u8]) -> Result<SliderTable, String> {
        let mut t: SliderTable = serde_json::from_slice(bytes).map_err(|e| format!("slider table: {e}"))?;
        t.rows = expand(std::mem::take(&mut t.rows))?;
        if t.format != 1 {
            return Err(format!("slider table format {} is not 1", t.format));
        }
        for (i, s) in t.sliders.iter().enumerate() {
            if t.sliders[..i].iter().any(|x| x.id == s.id) {
                return Err(format!("slider {} is defined twice", s.id));
            }
            if s.min.is_nan() || s.max.is_nan() || s.min >= s.max || !(s.min..=s.max).contains(&s.default) || s.display == 0.0 {
                return Err(format!("slider {} has a bad range", s.id));
            }
            if !t.groups.iter().any(|g| g.id == s.group) {
                return Err(format!("slider {} names group {}, which the table does not have", s.id, s.group));
            }
        }
        if let Some(age) = t.slider(AGE) {
            if age.min < ADULT_YEARS {
                return Err(format!("the age slider starts at {} years; bodies start at {ADULT_YEARS}", age.min));
            }
        }
        for r in &t.rows {
            if t.slider(&r.slider).is_none() {
                return Err(format!("a row names slider {}, which the table does not have", r.slider));
            }
            if r.knots.is_empty() || r.knots.iter().flatten().any(|x| !x.is_finite()) || r.knots.windows(2).any(|w| w[0][0] >= w[1][0]) {
                return Err(format!("a row of slider {} has knots out of order", r.slider));
            }
            let named = matches!(r.drive, Drive::Macro | Drive::Control | Drive::Component | Drive::Parameter);
            if named == r.target.is_empty() {
                return Err(format!("a row of slider {} has a target where it needs none, or none where it needs one", r.slider));
            }
        }
        for l in &t.limits {
            if t.slider(&l.slider).is_none() || l.max_clearance.is_nan() || l.max_clearance <= 0.0 {
                return Err(format!("the limit on {} is not usable", l.slider));
            }
        }
        Ok(t)
    }

    pub fn slider(&self, id: &str) -> Option<&SliderDef> {
        self.sliders.iter().find(|s| s.id == id)
    }

    /// Every slider at its default.
    pub fn defaults(&self) -> SliderValues {
        SliderValues { values: self.sliders.iter().map(|s| (s.id.clone(), s.default)).collect() }
    }

    /// The rows that apply to `model`.
    pub fn rows_for<'a>(&'a self, model: &'a BodyModel) -> impl Iterator<Item = &'a Row> + 'a {
        let kind = model.kind.as_str();
        self.rows.iter().filter(move |r| r.base == "*" || r.base == kind)
    }

    /// Checks that every row for `model` names a target it has.
    pub fn check(&self, model: &BodyModel) -> Result<(), String> {
        for r in self.rows_for(model) {
            let known = match r.drive {
                Drive::Macro => model.axes.iter().any(|a| a.name == r.target),
                Drive::Control => model.controls.iter().any(|c| c.name == r.target),
                Drive::Component => model.components.iter().any(|c| c.name == r.target && c.group != "macro"),
                Drive::Parameter => model.parameters.iter().any(|p| p == &r.target),
                _ => true,
            };
            if !known {
                return Err(format!("slider {} drives {:?} {} that {} does not have", r.slider, r.drive, r.target, model.name));
            }
        }
        Ok(())
    }

    fn side(&self, values: &SliderValues, def: &SliderDef, side: Option<Side>) -> f32 {
        let own = values.values.get(&def.id).copied();
        let pick = |s: &str| def.clamp(values.values.get(&format!("{}.{s}", def.id)).copied().filter(|_| def.sides).or(own).unwrap_or(def.default));
        match side {
            Some(Side::Left) => pick("left"),
            Some(Side::Right) => pick("right"),
            None => 0.5 * (pick("left") + pick("right")),
        }
    }

    fn compose(&self, model: &BodyModel, values: &SliderValues) -> SliderBody {
        let mut shape = Shape::default();
        let mut height_m = 0.0f32;
        let mut abduction = Abduction::default();
        let mut macros: BTreeMap<String, f32> = BTreeMap::new();
        for r in self.rows_for(model) {
            let Some(def) = self.slider(&r.slider) else { continue };
            let v = r.value(self.side(values, def, r.side));
            match r.drive {
                Drive::Macro => *macros.entry(r.target.clone()).or_insert_with(|| model.macro_value(&Shape::default(), &r.target)) += v,
                Drive::Control => *shape.controls.entry(r.target.clone()).or_insert(0.0) += v,
                Drive::Component => *shape.components.entry(r.target.clone()).or_insert(0.0) += v,
                Drive::Parameter => *shape.parameters.entry(r.target.clone()).or_insert(0.0) += v,
                Drive::Height => height_m += v,
                Drive::ArmAbduction => abduction.arms_deg += v,
                Drive::LegAbduction => abduction.legs_deg += v,
            }
        }
        for (axis, v) in macros {
            let [lo, hi] = model.macro_range(&axis);
            shape.macros.insert(axis, v.clamp(lo, hi));
        }
        for c in &model.controls {
            if let Some(v) = shape.controls.get_mut(&c.name) {
                *v = v.clamp(c.range[0], c.range[1]);
            }
        }
        for c in &model.components {
            if let (Some(v), Some(range)) = (shape.components.get_mut(&c.name), c.range) {
                *v = v.clamp(range[0], range[1]);
            }
        }
        abduction.arms_deg = abduction.arms_deg.max(0.0);
        abduction.legs_deg = abduction.legs_deg.max(0.0);
        let age_years = self.slider(AGE).map_or(ADULT_YEARS, |d| self.side(values, d, None)).max(ADULT_YEARS);
        SliderBody { shape, height_m, abduction, age_years, limited: BTreeMap::new() }
    }

    /// The body a set of slider values makes on `model`: every row summed into its target (macros start from the
    /// model's default and keep to their ranges, the age macro never below 18 years), then the limits.
    pub fn apply(&self, model: &BodyModel, values: &SliderValues) -> Result<SliderBody, String> {
        self.check(model)?;
        let mut body = self.compose(model, values);
        model.check(&body.shape)?;
        if body.height_m <= 0.0 {
            body.height_m = model.evaluate(&body.shape, &Default::default(), &Options { height_m: None, correctives: false, ground: true, plant_feet: false })?.height_m;
        }
        for limit in &self.limits {
            let Some(def) = self.slider(&limit.slider) else { continue };
            let asked = self.side(values, def, None);
            if asked >= 0.0 || model.clearance(&body.shape)?[0] <= limit.max_clearance {
                continue;
            }
            let at = |v: f32| -> Result<SliderBody, String> {
                let mut moved = values.clone();
                moved.values.retain(|k, _| k != &def.id && !k.starts_with(&format!("{}.", def.id)));
                moved.set(&def.id, v);
                Ok(self.compose(model, &moved))
            };
            if model.clearance(&at(0.0)?.shape)?[0] > limit.max_clearance {
                let mut b = at(0.0)?;
                b.height_m = body.height_m;
                b.limited = body.limited.clone();
                b.limited.insert(def.id.clone(), 0.0);
                body = b;
                continue;
            }
            let (mut lo, mut hi) = (asked, 0.0f32);
            for _ in 0..LIMIT_STEPS {
                let mid = 0.5 * (lo + hi);
                if model.clearance(&at(mid)?.shape)?[0] > limit.max_clearance {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let mut b = at(hi)?;
            b.height_m = body.height_m;
            b.limited = body.limited.clone();
            b.limited.insert(def.id.clone(), hi);
            body = b;
        }
        if model.kind == crate::pack::Kind::Mpfb {
            body.shape.macros.entry(AGE.into()).and_modify(|a| *a = a.max(adult_age_macro())).or_insert_with(|| model.macro_value(&Shape::default(), AGE));
        }
        Ok(body)
    }

    /// The change one slider makes on `model` from the defaults, per shape value: `apply` with `id` at `at`
    /// minus `apply` at the defaults, by kind and name (`macro:<axis>`, `control:<name>`, `component:<name>`,
    /// `parameter:<name>`), zero entries left out. frg-measure's fat adjustment reads the `fullness` direction.
    pub fn direction(&self, model: &BodyModel, id: &str, at: f32) -> Result<BTreeMap<String, f32>, String> {
        if self.slider(id).is_none() {
            return Err(format!("the slider table has no slider {id}"));
        }
        self.check(model)?;
        let base = self.compose(model, &self.defaults());
        let mut moved = self.defaults();
        moved.set(id, at);
        let to = self.compose(model, &moved);
        let mut out = BTreeMap::new();
        let mut diff = |kind: &str, a: &BTreeMap<String, f32>, b: &BTreeMap<String, f32>, zero: &dyn Fn(&str) -> f32| {
            for name in a.keys().chain(b.keys()) {
                let d = b.get(name).copied().unwrap_or_else(|| zero(name)) - a.get(name).copied().unwrap_or_else(|| zero(name));
                if d != 0.0 {
                    out.insert(format!("{kind}:{name}"), d);
                }
            }
        };
        diff("macro", &base.shape.macros, &to.shape.macros, &|axis| model.macro_value(&Shape::default(), axis));
        diff("control", &base.shape.controls, &to.shape.controls, &|_| 0.0);
        diff("component", &base.shape.components, &to.shape.components, &|_| 0.0);
        diff("parameter", &base.shape.parameters, &to.shape.parameters, &|_| 0.0);
        Ok(out)
    }
}
