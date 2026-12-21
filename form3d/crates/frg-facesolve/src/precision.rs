use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::linalg::Lu;

pub const MAX_HANDLES: usize = 256;
pub const RADIUS_M: f32 = 0.022;
pub const RADIUS_RANGE_M: [f32; 2] = [0.004, 0.09];
pub const OFFSET_LIMIT_M: f32 = 0.02;
pub const LENGTH_LIMIT_M: f32 = 0.025;
pub const HANDLE_MASK_MIN: f32 = 0.9;
pub const RECORD_FORMAT: u32 = 1;

/// One handle of a precision record, in millimetres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HandleRecord {
    pub vertex: u32,
    pub offset_mm: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius_mm: Option<f32>,
}

/// The precision layer as a versioned record, UTF-8 JSON: `format` (1), `strength` (0 to 1) and the handles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrecisionRecord {
    pub format: u32,
    pub strength: f32,
    pub handles: Vec<HandleRecord>,
}

/// The mask factor of a vertex: 1 from `HANDLE_MASK_MIN` up, falling linearly to 0 at mask 0.
pub fn mask_factor(m: f32) -> f32 {
    if m.is_finite() && m > 0.0 {
        (m / HANDLE_MASK_MIN).min(1.0)
    } else {
        0.0
    }
}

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

    /// `add`, refusing a vertex outside `mask` or whose head mask is below `HANDLE_MASK_MIN`, where the layer is
    /// faded and the handle could not land on its offset.
    pub fn add_masked(&mut self, vertex: u32, radius: f32, offset: Vec3, mask: &[f32]) -> Result<usize, String> {
        let m = *mask.get(vertex as usize).ok_or_else(|| format!("vertex {vertex} is not on the head"))?;
        if m.is_nan() || m < HANDLE_MASK_MIN {
            return Err(format!("vertex {vertex} is outside the editable face (mask {m:.2}, needs {HANDLE_MASK_MIN})"));
        }
        if !(offset.is_finite() && radius.is_finite()) {
            return Err(format!("the handle on vertex {vertex} is not a finite offset and radius"));
        }
        self.add(vertex, radius, offset)
    }

    /// The layer as a record: offsets and radii in millimetres.
    pub fn to_record(&self) -> PrecisionRecord {
        let mm = 1000.0 / self.units_per_metre;
        PrecisionRecord {
            format: RECORD_FORMAT,
            strength: self.strength.clamp(0.0, 1.0),
            handles: self
                .handles
                .iter()
                .map(|h| HandleRecord { vertex: h.vertex, offset_mm: (h.offset * mm).to_array(), radius_mm: Some(h.radius * mm) })
                .collect(),
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(&self.to_record()).unwrap_or_default()
    }

    /// A layer from a record, checked against the head `mask`: a format other than 1 is refused; handles that are
    /// off the head, below the mask threshold, repeated or not finite are skipped and named in the second value.
    /// A missing radius takes the default. Factor the layout before `displacement`.
    pub fn from_record(record: &PrecisionRecord, units_per_metre: f32, mask: &[f32]) -> Result<(Precision, Vec<String>), String> {
        if record.format != RECORD_FORMAT {
            return Err(format!("precision record format {} is not supported (this build reads format {RECORD_FORMAT})", record.format));
        }
        let mut p = Precision::new(units_per_metre);
        p.strength = if record.strength.is_finite() { record.strength.clamp(0.0, 1.0) } else { 0.0 };
        let mut skipped = Vec::new();
        let u = units_per_metre / 1000.0;
        for h in &record.handles {
            let r = h.radius_mm.map(|r| r * u).unwrap_or(p.default_radius());
            if let Err(e) = p.add_masked(h.vertex, r, Vec3::from_array(h.offset_mm) * u, mask) {
                skipped.push(e);
            }
        }
        Ok((p, skipped))
    }

    pub fn from_bytes(bytes: &[u8], units_per_metre: f32, mask: &[f32]) -> Result<(Precision, Vec<String>), String> {
        let record: PrecisionRecord = serde_json::from_slice(bytes).map_err(|e| format!("precision record: {e}"))?;
        Precision::from_record(&record, units_per_metre, mask)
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
    /// length clamped, scaled by the strength and by `mask_factor` of the head mask (full from 0.9 up, so a handle
    /// added through `add_masked` lands exactly on its offset).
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
            let m = mask_factor(mask.get(v).copied().unwrap_or(0.0));
            if m <= 0.0 || !self.centres.iter().any(|q| q.distance_squared(*p) < reach * reach) {
                continue;
            }
            let mut d = Vec3::ZERO;
            for ((q, h), cj) in self.centres.iter().zip(&self.handles).zip(&c) {
                let w = wendland(p.distance(*q) / h.radius);
                if w > 0.0 {
                    d += *cj * w;
                }
            }
            out[v] = d.clamp_length_max(cap) * self.strength.clamp(0.0, 1.0) * m;
        }
        Ok(out)
    }
}
