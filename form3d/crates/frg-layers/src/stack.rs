use frg_body::{BodyModel, Evaluated, Options, Pose, Shape};
use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::body::Body;
use crate::contour::Contour;
use crate::crease::{Clearance, Crease};
use crate::patch::{Breasts, Glutes, Material};
use crate::proportions::Proportions;
use crate::relief::{ArmSection, BackSurface, FootProfile, ShinRelief};

/// The layers in the order they are applied; each reads the body the ones before it left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerKind {
    Proportions,
    Contours,
    ArmSection,
    ShinRelief,
    BackSurface,
    FootProfile,
    Breasts,
    Glutes,
}

pub const ORDER: [LayerKind; 8] = [
    LayerKind::Proportions,
    LayerKind::Contours,
    LayerKind::ArmSection,
    LayerKind::ShinRelief,
    LayerKind::BackSurface,
    LayerKind::FootProfile,
    LayerKind::Breasts,
    LayerKind::Glutes,
];

/// Every edit layer of a body, in bind space. Defaults change nothing. `keep_height` scales the edited rest body
/// uniformly about the middle of its floor so its floor-to-crown height stays what it was before the layers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Layers {
    #[serde(default)]
    pub proportions: Proportions,
    #[serde(default)]
    pub contours: Vec<Contour>,
    #[serde(default)]
    pub arm_section: ArmSection,
    #[serde(default)]
    pub shin_relief: ShinRelief,
    #[serde(default)]
    pub back_surface: BackSurface,
    #[serde(default)]
    pub foot_profile: FootProfile,
    #[serde(default)]
    pub breasts: Breasts,
    #[serde(default)]
    pub glutes: Glutes,
    #[serde(default)]
    pub keep_height: bool,
}

/// The layers applied to one shape: rest-space offsets per mesh vertex for `BodyModel::evaluate_with`, the rest
/// joint moves the proportions imply (the model's own units), and how many model units make a millimetre.
#[derive(Debug, Clone, Default)]
pub struct Applied {
    pub offsets: Vec<Vec3>,
    pub joints: Vec<Vec3>,
    pub units_per_mm: f32,
}

impl Applied {
    /// The largest offset in millimetres.
    pub fn largest_mm(&self) -> f32 {
        self.offsets.iter().map(|o| o.length()).fold(0.0, f32::max) / self.units_per_mm.max(1e-12)
    }
}

/// A body evaluated with its layers and, when asked, crease clearance.
#[derive(Debug, Clone, Default)]
pub struct Layered {
    pub body: Evaluated,
    pub applied: Applied,
    pub clearance: Option<Clearance>,
}

impl Layers {
    pub fn is_identity(&self) -> bool {
        self.proportions.is_identity()
            && self.contours.iter().all(|c| c.is_identity())
            && self.arm_section.is_identity()
            && self.shin_relief.is_identity()
            && self.back_surface.is_identity()
            && self.foot_profile.is_identity()
            && self.breasts.is_identity()
            && self.glutes.is_identity()
    }

    pub fn check(&self) -> Result<(), String> {
        self.proportions.check()?;
        for c in &self.contours {
            c.check()?;
        }
        self.arm_section.check()?;
        self.shin_relief.check()?;
        self.back_surface.check()?;
        self.foot_profile.check()?;
        self.breasts.check()?;
        self.glutes.check()
    }

    /// Applies every layer, in `ORDER`, to the rest body of `shape`. Millimetres are measured at the height
    /// `opts` pins (the model's own size without one).
    pub fn apply(&self, model: &BodyModel, shape: &Shape, opts: &Options) -> Result<Applied, String> {
        self.check()?;
        let mut body = Body::new(model, shape, opts)?;
        let mut material = None;
        for kind in ORDER {
            body.refresh();
            match kind {
                LayerKind::Proportions => self.proportions.apply(&mut body),
                LayerKind::Contours => self.contours.iter().for_each(|c| c.apply(&mut body)),
                LayerKind::ArmSection => self.arm_section.apply(&mut body),
                LayerKind::ShinRelief => self.shin_relief.apply(&mut body),
                LayerKind::BackSurface => self.back_surface.apply(&mut body),
                LayerKind::FootProfile => self.foot_profile.apply(&mut body),
                LayerKind::Breasts if !self.breasts.is_identity() => {
                    let m = material.get_or_insert_with(|| Material::new(&body));
                    self.breasts.apply(&mut body, m);
                }
                LayerKind::Glutes if !self.glutes.is_identity() => {
                    let m = material.get_or_insert_with(|| Material::new(&body));
                    self.glutes.apply(&mut body, m);
                }
                _ => {}
            }
        }
        if self.keep_height {
            keep_height(&mut body);
        }
        Ok(Applied {
            offsets: body.positions.iter().zip(&body.rest).map(|(p, r)| *p - *r).collect(),
            joints: body.joints.iter().zip(&body.rest_joints).map(|(p, r)| *p - *r).collect(),
            units_per_mm: body.mm,
        })
    }

    /// The body with its layers: `apply`, then `BodyModel::evaluate_layered` on the offsets and joint moves, then
    /// crease clearance against the same body at rest when `crease` is given.
    pub fn evaluate(&self, model: &BodyModel, shape: &Shape, pose: &Pose, opts: &Options, crease: Option<&Crease>) -> Result<Layered, String> {
        let applied = self.apply(model, shape, opts)?;
        let mut body = model.evaluate_layered(shape, pose, opts, &applied.offsets, &applied.joints)?;
        let clearance = match crease {
            Some(c) => {
                let rest = model.evaluate_layered(shape, &Pose::default(), opts, &applied.offsets, &applied.joints)?;
                let clearance = c.clear(model, &rest, &body)?;
                clearance.apply(model, &mut body);
                Some(clearance)
            }
            None => None,
        };
        Ok(Layered { body, applied, clearance })
    }
}

fn keep_height(body: &mut Body) {
    let crown = body.model.crown();
    let extent = |p: &[Vec3]| {
        let floor = p.iter().map(|x| x.y).fold(f32::INFINITY, f32::min);
        let top = crown.iter().filter_map(|i| p.get(*i as usize)).map(|x| x.y).fold(f32::NEG_INFINITY, f32::max);
        (floor, top - floor)
    };
    let (_, before) = extent(&body.rest);
    let (floor, after) = extent(&body.positions);
    if !(before > 0.0 && after > 0.0) || (after - before).abs() <= before * 1e-7 {
        return;
    }
    let k = before / after;
    let n = body.positions.len().max(1) as f32;
    let centre = Vec3::new(body.positions.iter().map(|p| p.x).sum::<f32>() / n, floor, body.positions.iter().map(|p| p.z).sum::<f32>() / n);
    for p in body.positions.iter_mut().chain(body.joints.iter_mut()) {
        *p = centre + (*p - centre) * k;
    }
    body.moved();
}
