use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::body::Body;
use crate::segment::{Axis, Segment};
use crate::util::{finite, lobe, range};

pub const STEP_MM: f32 = 20.0;
pub const MAX_SAMPLES: usize = 64;
pub const OFFSET_MM: f32 = 60.0;

/// Which side of a segment a contour pushes: all round it, or a lobe centred on its front, back, outer side
/// (away from the midline) or inner side.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Facing {
    #[default]
    All,
    Front,
    Back,
    Outer,
    Inner,
}

/// A contour: offsets in millimetres out from a segment's axis (negative in), sampled every 2 cm along the axis
/// from its proximal joint and joined by a cubic through the samples, fading to nothing one step beyond each end.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Contour {
    pub segment: Segment,
    #[serde(default)]
    pub facing: Facing,
    #[serde(default)]
    pub samples_mm: Vec<f32>,
}

/// The value of a contour's profile at `x` steps from the start: a Catmull-Rom cubic through the samples, with
/// zero samples one step before the first and one after the last.
pub fn profile(samples: &[f32], x: f32) -> f32 {
    let n = samples.len() as i64;
    if n == 0 || !x.is_finite() || x <= -1.0 || x >= n as f32 {
        return 0.0;
    }
    let i = x.floor() as i64;
    let u = x - i as f32;
    let y = |k: i64| if k < 0 || k >= n { 0.0 } else { samples[k as usize] };
    let (p0, p1, p2, p3) = (y(i - 1), y(i), y(i + 1), y(i + 2));
    let (u2, u3) = (u * u, u * u * u);
    0.5 * ((2.0 * p1) + (-p0 + p2) * u + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * u2 + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * u3)
}

impl Contour {
    pub fn is_identity(&self) -> bool {
        self.samples_mm.iter().all(|s| *s == 0.0)
    }

    pub fn check(&self) -> Result<(), String> {
        if self.samples_mm.len() > MAX_SAMPLES {
            return Err(format!("a contour holds {} samples; at most {MAX_SAMPLES}", self.samples_mm.len()));
        }
        finite("contour", &self.samples_mm)
    }

    fn direction(&self, axis: &Axis) -> Option<Vec3> {
        match self.facing {
            Facing::All => None,
            Facing::Front => Some(axis.front),
            Facing::Back => Some(-axis.front),
            Facing::Outer => Some(axis.outer),
            Facing::Inner => Some(-axis.outer),
        }
    }

    pub(crate) fn apply(&self, body: &mut Body) {
        if self.is_identity() {
            return;
        }
        let Some(axis) = body.axis(self.segment) else { return };
        let samples: Vec<f32> = self.samples_mm.iter().take(MAX_SAMPLES).map(|s| range(*s, -OFFSET_MM, OFFSET_MM, 0.0)).collect();
        let step = STEP_MM * body.mm;
        let facing = self.direction(&axis);
        let midline = self.segment.side() == 0.0 && matches!(self.facing, Facing::Outer | Facing::Inner);
        for v in 0..body.positions.len() {
            let m = body.member(v, self.segment);
            if m <= 0.0 {
                continue;
            }
            let (t, across) = axis.split(body.positions[v]);
            let Some(out) = across.try_normalize() else { continue };
            let f = profile(&samples, t / step);
            if f == 0.0 {
                continue;
            }
            let w = match facing {
                None => 1.0,
                Some(_) if midline => {
                    let c = out.dot(axis.width).abs();
                    lobe(if self.facing == Facing::Outer { c } else { -c }, 2)
                }
                Some(d) => lobe(out.dot(d), 2),
            };
            body.positions[v] += out * (f * w * m * body.mm);
        }
        body.moved();
    }
}
