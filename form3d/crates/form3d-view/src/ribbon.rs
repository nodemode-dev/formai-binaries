use glam::{Mat4, Vec3};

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

    /// Fibres as strips under a triangle budget (0 for none): over budget, every k-th fibre is kept and widened by
    /// the square root of k so the coverage stays about the same.
    pub fn fibres(f: &Fibres, transform: &Mat4, budget: usize) -> RibbonBuffers {
        let tris = f.triangles();
        let k = if budget > 0 && tris > budget { tris.div_ceil(budget) } else { 1 };
        let widen = (k as f32).sqrt();
        let scale = transform.transform_vector3(Vec3::X).length();
        let mut out = RibbonBuffers::default();
        let mut at = 0usize;
        for (i, c) in f.counts.iter().enumerate() {
            let n = *c as usize;
            if i % k == 0 {
                let pts: Vec<Vec3> = f.points[at..at + n].iter().map(|p| transform.transform_point3(Vec3::from(*p))).collect();
                let r = &f.radius[at..at + n];
                let col = &f.colors[at..at + n];
                out.strip(&pts, &|j| (r[j] * widen * scale).max(1e-7), &|j| [col[j][0], col[j][1], col[j][2], 1.0]);
            }
            at += n;
        }
        out
    }
}
