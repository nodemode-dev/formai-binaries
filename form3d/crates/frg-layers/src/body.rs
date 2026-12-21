use frg_body::{BodyModel, Options, Shape};
use glam::Vec3;

use crate::segment::{Axis, Segment, Segments, SEGMENTS};
use crate::util::normals;

/// The shaped rest body the layers edit, in the model's own units: positions with the layers applied so far,
/// joint positions moved by the proportions, their axes and normals, and the size of a millimetre.
pub(crate) struct Body<'a> {
    pub model: &'a BodyModel,
    pub segments: Segments,
    pub rest: Vec<Vec3>,
    pub positions: Vec<Vec3>,
    pub rest_joints: Vec<Vec3>,
    pub joints: Vec<Vec3>,
    pub axes: [Option<Axis>; SEGMENTS],
    pub normals: Vec<Vec3>,
    pub mm: f32,
    stale: bool,
}

impl<'a> Body<'a> {
    pub fn new(model: &'a BodyModel, shape: &Shape, opts: &Options) -> Result<Body<'a>, String> {
        model.check(shape)?;
        let rest = model.rest(shape);
        let m = model.vertex_count();
        let positions: Vec<Vec3> = rest.positions[..m].to_vec();
        let standing = model.rest_standing(shape)?;
        let floor = standing.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let crown = model.crown().iter().filter_map(|i| standing.get(*i as usize)).map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        let extent = (crown - floor).max(1e-6);
        let metres_per_unit = match opts.height_m {
            Some(h) if h > 0.0 && h.is_finite() => h / extent,
            Some(h) => return Err(format!("height {h} m is not a height")),
            None => model.metres_per_unit,
        };
        let segments = Segments::new(model);
        let axes = segments.axes(&rest.joints, &positions);
        let normals = normals(&positions, model.triangles());
        Ok(Body {
            model,
            segments,
            rest: positions.clone(),
            positions,
            rest_joints: rest.joints.clone(),
            joints: rest.joints,
            axes,
            normals,
            mm: 0.001 / metres_per_unit,
            stale: false,
        })
    }

    pub fn axis(&self, s: Segment) -> Option<Axis> {
        self.axes[s.index()]
    }

    pub fn moved(&mut self) {
        self.stale = true;
    }

    pub fn refresh(&mut self) {
        if self.stale {
            self.axes = self.segments.axes(&self.joints, &self.positions);
            self.normals = normals(&self.positions, self.model.triangles());
            self.stale = false;
        }
    }

    pub fn member(&self, v: usize, s: Segment) -> f32 {
        self.segments.membership(v, s)
    }

    pub fn midline(&self) -> f32 {
        self.axis(Segment::Pelvis).map_or(0.0, |a| a.start.x)
    }

    pub fn half_span(&self, l: Segment, r: Segment) -> Option<f32> {
        let (a, b) = (self.axis(l)?, self.axis(r)?);
        Some(((a.start.x - b.start.x).abs() * 0.5).max(1e-6))
    }
}
