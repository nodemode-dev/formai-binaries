/// One hair curve as a polyline from root to tip: points in metres, a radius and a linear colour per point, the
/// root's texture coordinate on the scalp, the lock (guide group) it belongs to, and whether it is a guide or a
/// rendered strand. The neutral type frg-groom's guides and strands map onto.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Curve {
    pub points: Vec<[f32; 3]>,
    pub radius: Vec<f32>,
    pub color: Vec<[f32; 3]>,
    pub root_uv: [f32; 2],
    pub lock: u32,
    pub guide: bool,
}

impl Curve {
    /// A curve with the radius tapered from `root` to `tip` along its length by 1 - k t^4 (k so the tip is `tip`,
    /// t the fraction of arc length), the shape of a fibre's taper, and one colour.
    pub fn tapered(points: Vec<[f32; 3]>, root: f32, tip: f32, color: [f32; 3]) -> Curve {
        let mut along = vec![0.0f32; points.len()];
        for i in 1..points.len() {
            let d = glam::Vec3::from(points[i]) - glam::Vec3::from(points[i - 1]);
            along[i] = along[i - 1] + d.length();
        }
        let total = along.last().copied().unwrap_or(0.0).max(1e-9);
        let k = if root > 0.0 { 1.0 - tip / root } else { 0.0 };
        let radius = along.iter().map(|a| root * (1.0 - k * (a / total).powi(4))).collect();
        let n = points.len();
        Curve { points, radius, color: vec![color; n], ..Default::default() }
    }
}

/// A set of curves, guides and strands together (the `guide` flag tells them apart).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Curves {
    pub name: String,
    pub curves: Vec<Curve>,
}

impl Curves {
    pub fn check(&self) -> Result<(), String> {
        for (i, c) in self.curves.iter().enumerate() {
            let n = c.points.len();
            if n < 2 {
                return Err(format!("curve {i} has {n} points; a curve needs two"));
            }
            if c.radius.len() != n || c.color.len() != n {
                return Err(format!("curve {i}: {} radii and {} colours for {n} points", c.radius.len(), c.color.len()));
            }
            if c.points.iter().flatten().chain(c.radius.iter()).any(|v| !v.is_finite()) {
                return Err(format!("curve {i} has a value that is not finite"));
            }
        }
        Ok(())
    }

    pub fn point_count(&self) -> usize {
        self.curves.iter().map(|c| c.points.len()).sum()
    }
}
