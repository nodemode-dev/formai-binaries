use std::collections::BTreeMap;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::pack::BodyModel;

/// A body's identity. Every map is by name; what a model does not name is an error in `BodyModel::check`.
///
/// `components` sets shape coefficients directly (MHR `identity_00` to `identity_44` and its expression shapes,
/// MPFB target names); `controls` are signed MPFB controls in -1..1 that drive a decrease or an increase target;
/// `macros` are MPFB's `gender`, `age`, `muscle` and `weight` in 0..1, interpolated between the corner targets;
/// `parameters` are MHR model parameters by name, for its bone proportion channels (`scale_*`, `*_flexible`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    #[serde(default)]
    pub components: BTreeMap<String, f32>,
    #[serde(default)]
    pub controls: BTreeMap<String, f32>,
    #[serde(default)]
    pub macros: BTreeMap<String, f32>,
    #[serde(default)]
    pub parameters: BTreeMap<String, f32>,
}

/// The youngest age any body may have, in years.
pub const ADULT_YEARS: f32 = 18.0;

const AGE_KNOTS: [(f32, f32); 4] = [(1.0, 0.0), (11.0, 0.1875), (25.0, 0.5), (90.0, 1.0)];
const MINOR_CORNERS: [&str; 2] = ["baby", "child"];

fn piecewise(knots: &[(f32, f32)], x: f32, flip: bool) -> f32 {
    let pick = |k: &(f32, f32)| if flip { (k.1, k.0) } else { *k };
    let first = pick(&knots[0]);
    let last = pick(&knots[knots.len() - 1]);
    if x <= first.0 {
        return first.1;
    }
    for w in knots.windows(2) {
        let (a, b) = (pick(&w[0]), pick(&w[1]));
        if x <= b.0 {
            return a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0);
        }
    }
    last.1
}

/// MPFB's age macro for an age in years (1 year at 0, 11 at 0.1875, 25 at 0.5, 90 at 1, linear between).
pub fn age_macro(years: f32) -> f32 {
    piecewise(&AGE_KNOTS, years, false)
}

/// The age in years an MPFB age macro value stands for.
pub fn age_years(value: f32) -> f32 {
    piecewise(&AGE_KNOTS, value, true)
}

/// The lowest age macro any shape evaluates with: `age_macro(ADULT_YEARS)`.
pub fn adult_age_macro() -> f32 {
    age_macro(ADULT_YEARS)
}

/// The shaped rest body in the model's own units: every vertex (helpers included) and every joint's rest position.
#[derive(Debug, Clone, Default)]
pub struct Rest {
    pub positions: Vec<Vec3>,
    pub joints: Vec<Vec3>,
    pub coefficients: Vec<f32>,
}

fn tent(points: &[(String, f32)], value: f32, label: &str) -> f32 {
    let Some(k) = points.iter().position(|p| p.0 == label) else { return 0.0 };
    let x = value.clamp(points.first().map_or(0.0, |p| p.1), points.last().map_or(1.0, |p| p.1));
    let at = points[k].1;
    if x == at {
        return 1.0;
    }
    if x < at {
        match k.checked_sub(1).map(|i| points[i].1) {
            Some(prev) if x > prev => (x - prev) / (at - prev),
            _ => 0.0,
        }
    } else {
        match points.get(k + 1).map(|p| p.1) {
            Some(next) if x < next => (next - x) / (next - at),
            _ => 0.0,
        }
    }
}

fn tent_slope(points: &[(String, f32)], value: f32, label: &str) -> f32 {
    let Some(k) = points.iter().position(|p| p.0 == label) else { return 0.0 };
    if points.len() < 2 {
        return 0.0;
    }
    let x = value.clamp(points[0].1, points[points.len() - 1].1);
    let s = (0..points.len() - 1).rfind(|s| points[*s].1 <= x).unwrap_or(0).min(points.len() - 2);
    let span = points[s + 1].1 - points[s].1;
    if span <= 0.0 {
        return 0.0;
    }
    if k == s {
        -1.0 / span
    } else if k == s + 1 {
        1.0 / span
    } else {
        0.0
    }
}

impl BodyModel {
    /// The derivative of every shape coefficient by the MPFB macro `axis` at `shape`: the product rule over the
    /// corner tents, each taken on the segment its value lies in (the right-hand one at a breakpoint).
    pub fn coefficient_gradient(&self, shape: &Shape, axis: &str) -> Vec<f32> {
        let mut out = vec![0.0f32; self.components.len()];
        for (c, comp) in self.components.iter().enumerate() {
            if comp.group != "macro" || !comp.corner.contains_key(axis) {
                continue;
            }
            let mut g = 1.0;
            for (name, label) in &comp.corner {
                let points = self.axes.iter().find(|a| &a.name == name).map_or(&[][..], |a| a.points.as_slice());
                let v = self.macro_value(shape, name);
                g *= if name == axis { tent_slope(points, v, label) } else { tent(points, v, label) };
            }
            out[c] = g;
        }
        out
    }

    fn minor(comp: &crate::pack::Component) -> bool {
        comp.group == "macro" && comp.corner.get("age").is_some_and(|a| MINOR_CORNERS.contains(&a.as_str()))
    }

    /// The range a macro may take: the pack's breakpoints, with `age` starting at `adult_age_macro()`.
    pub fn macro_range(&self, axis: &str) -> [f32; 2] {
        let points = self.axes.iter().find(|a| a.name == axis).map_or(&[][..], |a| a.points.as_slice());
        let lo = points.first().map_or(0.0, |p| p.1);
        let hi = points.last().map_or(1.0, |p| p.1);
        if axis == "age" {
            [lo.max(adult_age_macro()).min(hi), hi]
        } else {
            [lo, hi]
        }
    }

    pub fn check(&self, shape: &Shape) -> Result<(), String> {
        for name in shape.components.keys() {
            match self.components.iter().find(|c| &c.name == name) {
                None => return Err(format!("{} has no shape component {name}", self.name)),
                Some(c) if Self::minor(c) => return Err(format!("{name} is a corner below adult age and cannot be set directly; bodies start at {ADULT_YEARS} years")),
                Some(_) => {}
            }
        }
        for name in shape.controls.keys() {
            if !self.controls.iter().any(|c| &c.name == name) {
                return Err(format!("{} has no control {name}", self.name));
            }
        }
        for name in shape.macros.keys() {
            if !self.axes.iter().any(|a| &a.name == name) {
                return Err(format!("{} has no macro {name}", self.name));
            }
        }
        for name in shape.parameters.keys() {
            if !self.parameters.iter().any(|p| p == name) {
                return Err(format!("{} has no parameter {name}", self.name));
            }
        }
        Ok(())
    }

    pub fn macro_value(&self, shape: &Shape, axis: &str) -> f32 {
        let v = shape.macros.get(axis).or_else(|| self.macro_default.get(axis)).copied().unwrap_or(0.5);
        if axis == "age" {
            v.max(adult_age_macro())
        } else {
            v
        }
    }

    pub fn coefficients(&self, shape: &Shape) -> Vec<f32> {
        let mut out = vec![0.0f32; self.components.len()];
        for (c, comp) in self.components.iter().enumerate() {
            if comp.group == "macro" && !comp.corner.is_empty() {
                let mut w = 1.0;
                for (axis, label) in &comp.corner {
                    let points = self.axes.iter().find(|a| &a.name == axis).map_or(&[][..], |a| a.points.as_slice());
                    w *= tent(points, self.macro_value(shape, axis), label);
                }
                out[c] = w;
            }
            if let Some(v) = shape.components.get(&comp.name).filter(|_| !Self::minor(comp)) {
                out[c] += *v;
            }
        }
        for control in &self.controls {
            let Some(v) = shape.controls.get(&control.name).map(|v| v.clamp(control.range[0], control.range[1])) else { continue };
            let target = if v >= 0.0 { &control.positive } else { &control.negative };
            if let Some(c) = self.components.iter().position(|x| &x.name == target) {
                out[c] += v.abs();
            }
        }
        out
    }

    /// The shaped rest mesh and skeleton: base plus the weighted shape deltas, and each joint moved by its regressor.
    pub fn rest(&self, shape: &Shape) -> Rest {
        let coefficients = self.coefficients(shape);
        let mut positions = self.base.clone();
        for (block, w) in self.blocks.iter().zip(&coefficients) {
            block.add_to(&mut positions, *w);
        }
        let joints = self
            .rest_position
            .iter()
            .zip(&self.regressor)
            .map(|(p, row)| *p + row.iter().map(|(i, w)| (positions[*i as usize] - self.base[*i as usize]) * *w).sum::<Vec3>())
            .collect();
        Rest { positions, joints, coefficients }
    }

    pub fn parameter_vector(&self, maps: &[&BTreeMap<String, f32>]) -> Vec<f32> {
        let mut out = vec![0.0; self.parameters.len()];
        for map in maps {
            for (name, v) in map.iter() {
                if let Some(i) = self.parameters.iter().position(|p| p == name) {
                    out[i] += *v;
                }
            }
        }
        out
    }
}
