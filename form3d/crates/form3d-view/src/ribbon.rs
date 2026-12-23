use glam::Vec3;

/// Hair fibres to draw as strips: `counts` points per fibre, then flat per point a position, a radius (metres) and
/// a linear colour, root first.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Fibres {
    pub counts: Vec<u32>,
    pub points: Vec<[f32; 3]>,
    pub radius: Vec<f32>,
    pub colors: Vec<[f32; 3]>,
}

impl Fibres {
    /// frg-groom's fibres (head frame) moved into the body's frame by `origin` (`frg_groom::Head::origin`).
    pub fn from_groom(f: &frg_groom::Fibres, origin: Vec3) -> Fibres {
        Fibres {
            counts: vec![f.samples as u32; f.count()],
            points: f.points.iter().map(|p| (Vec3::from(*p) + origin).to_array()).collect(),
            radius: f.radius.clone(),
            colors: f.colour.clone(),
        }
    }

    pub fn check(&self) -> Result<(), String> {
        let total: usize = self.counts.iter().map(|c| *c as usize).sum();
        if self.points.len() != total || self.radius.len() != total || self.colors.len() != total {
            return Err(format!("fibres of {total} points with {} positions, {} radii and {} colours", self.points.len(), self.radius.len(), self.colors.len()));
        }
        Ok(())
    }

    pub fn triangles(&self) -> usize {
        self.counts.iter().map(|c| 2 * (*c as usize).saturating_sub(1)).sum()
    }
}

/// Bytes of a ribbon vertex: position, tangent, side and width, colour.
pub(crate) const RIBBON_STRIDE: u64 = 48;

#[derive(Default)]
pub(crate) struct RibbonBuffers {
    pub vertices: Vec<u8>,
    pub indices: Vec<u32>,
}

impl RibbonBuffers {
    /// One strip along a polyline: two vertices per point (side -1 and +1) with the point's tangent, `width` (a
    /// world radius when positive, a width in pixels when negative) and colour.
    pub fn strip(&mut self, points: &[Vec3], width: &dyn Fn(usize) -> f32, color: &dyn Fn(usize) -> [f32; 4]) {
        let n = points.len();
        if n < 2 {
            return;
        }
        let base = (self.vertices.len() as u64 / RIBBON_STRIDE) as u32;
        for k in 0..n {
            let t = if k + 1 < n { points[k + 1] - points[k] } else { points[k] - points[k - 1] };
            let t = t.try_normalize().unwrap_or(Vec3::Y);
            let c = color(k);
            for side in [-1.0f32, 1.0] {
                for v in points[k].to_array().iter().chain(t.to_array().iter()).chain([side, width(k)].iter()).chain(c.iter()) {
                    self.vertices.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        for k in 0..n as u32 - 1 {
            let (a, b, c, d) = (base + 2 * k, base + 2 * k + 1, base + 2 * k + 2, base + 2 * k + 3);
            self.indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
}
