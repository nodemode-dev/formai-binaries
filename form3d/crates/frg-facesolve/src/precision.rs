use glam::Vec3;

use crate::linalg::Lu;

pub const MAX_HANDLES: usize = 256;
pub const RADIUS_M: f32 = 0.022;
pub const RADIUS_RANGE_M: [f32; 2] = [0.004, 0.09];
pub const OFFSET_LIMIT_M: f32 = 0.02;
pub const LENGTH_LIMIT_M: f32 = 0.025;

/// Wendland's compactly supported C2 kernel, (1 - d)^4 (4 d + 1) for d < 1, else 0.
pub fn wendland(d: f32) -> f32 {
    if d >= 1.0 {
        0.0
    } else {
        let a = 1.0 - d;
        a * a * a * a * (4.0 * d + 1.0)
    }
}

/// A precision handle: a head vertex, its kernel radius and the offset it should move by, in model units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Handle {
    pub vertex: u32,
    pub radius: f32,
    pub offset: Vec3,
}

/// The precision layer: up to 256 handles solved together as one radial interpolation, so each handle lands on
/// its offset however the kernels overlap. `units_per_metre` turns the metric limits into model units.
#[derive(Debug, Clone)]
pub struct Precision {
    pub handles: Vec<Handle>,
    pub strength: f32,
    units_per_metre: f32,
    centres: Vec<Vec3>,
    factor: Option<Lu>,
}

impl Precision {
    pub fn new(units_per_metre: f32) -> Precision {
        Precision { handles: Vec::new(), strength: 1.0, units_per_metre, centres: Vec::new(), factor: None }
    }

    /// The default radius in model units.
    pub fn default_radius(&self) -> f32 {
        RADIUS_M * self.units_per_metre
    }

    /// Adds a handle (radius clamped to its range, offset per axis to its limit); the layout must be factored again.
    pub fn add(&mut self, vertex: u32, radius: f32, offset: Vec3) -> Result<usize, String> {
        if self.handles.len() >= MAX_HANDLES {
            return Err(format!("the precision layer holds at most {MAX_HANDLES} handles"));
        }
        if self.handles.iter().any(|h| h.vertex == vertex) {
            return Err(format!("vertex {vertex} already has a handle"));
        }
        let u = self.units_per_metre;
        let r = radius.clamp(RADIUS_RANGE_M[0] * u, RADIUS_RANGE_M[1] * u);
        self.handles.push(Handle { vertex, radius: r, offset: self.limit(offset) });
        self.factor = None;
        Ok(self.handles.len() - 1)
    }

    /// Moves a handle's target offset; the layout's factor is kept.
    pub fn set_offset(&mut self, handle: usize, offset: Vec3) -> Result<(), String> {
        let o = self.limit(offset);
        let h = self.handles.get_mut(handle).ok_or("no such handle")?;
        h.offset = o;
        Ok(())
    }

    pub fn remove(&mut self, handle: usize) {
        if handle < self.handles.len() {
            self.handles.remove(handle);
            self.factor = None;
        }
    }

    fn limit(&self, o: Vec3) -> Vec3 {
        o.clamp(Vec3::splat(-OFFSET_LIMIT_M * self.units_per_metre), Vec3::splat(OFFSET_LIMIT_M * self.units_per_metre))
    }

    /// Factors the kernel matrix K_ij = phi_j(|x_i - x_j| / r_j) of the current layout on `positions` by LU with
    /// row pivoting, once per layout; offsets can then change on every drag step without refactoring.
    pub fn factor(&mut self, positions: &[Vec3]) -> Result<(), String> {
        let n = self.handles.len();
        self.centres = self.handles.iter().map(|h| positions.get(h.vertex as usize).copied().unwrap_or(Vec3::ZERO)).collect();
        let mut k = vec![0.0f64; n * n];
        for i in 0..n {
            for j in 0..n {
                k[i * n + j] = wendland(self.centres[i].distance(self.centres[j]) / self.handles[j].radius) as f64;
            }
        }
        self.factor = if n == 0 { None } else { Some(Lu::new(&k, n).ok_or("the precision handles are degenerate")?) };
        Ok(())
    }

    /// The layer's displacement of every vertex of `positions`: the interpolant's sum of kernels, each vertex's
    /// length clamped, scaled by the strength and by the head mask.
    pub fn displacement(&self, positions: &[Vec3], mask: &[f32]) -> Result<Vec<Vec3>, String> {
        let n = self.handles.len();
        let mut out = vec![Vec3::ZERO; positions.len()];
        if n == 0 {
            return Ok(out);
        }
        let lu = self.factor.as_ref().ok_or("factor the precision layout first")?;
        let mut c = vec![Vec3::ZERO; n];
        for axis in 0..3 {
            let b: Vec<f64> = self.handles.iter().map(|h| h.offset[axis] as f64).collect();
            for (ci, x) in c.iter_mut().zip(lu.solve(&b)) {
                ci[axis] = x as f32;
            }
        }
        let cap = LENGTH_LIMIT_M * self.units_per_metre;
        let reach = self.handles.iter().map(|h| h.radius).fold(0.0f32, f32::max);
        for (v, p) in positions.iter().enumerate() {
            let m = mask.get(v).copied().unwrap_or(0.0);
            if m <= 0.0 || !self.centres.iter().any(|q| q.distance_squared(*p) < reach * reach) {
                continue;
            }
            let mut d = Vec3::ZERO;
            for j in 0..n {
                let w = wendland(p.distance(self.centres[j]) / self.handles[j].radius);
                if w > 0.0 {
                    d += c[j] * w;
                }
            }
            out[v] = d.clamp_length_max(cap) * self.strength.clamp(0.0, 1.0) * m;
        }
        Ok(out)
    }
}
