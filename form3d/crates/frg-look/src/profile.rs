use serde::{Deserialize, Serialize};

use crate::linalg::nnls;
use crate::pigment::{epidermis_beam, km_layer, reflectance, Optics, Pigment};
use crate::spectral::{channel_weights, linear_srgb, per_channel, SAMPLES};

/// The six lobe variances, mm^2: a geometric series of ours, ratio 3.9, from 0.0072 mm^2.
pub const VARIANCES: [f32; 6] = [0.0072, 0.028_08, 0.109_5, 0.427_1, 1.665_7, 6.496_2];

/// The refractive index the dipole's boundary condition uses.
pub const DIPOLE_ETA: f32 = 1.4;

/// One normalised 2D Gaussian, 1 / (2 pi v) exp(-r^2 / 2v), with its weight.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Lobe {
    pub weight: f32,
    pub variance: f32,
}

/// A radial diffusion profile per sRGB channel as a sum of six Gaussians; each Gaussian integrates to one over the
/// plane, so a channel's total diffuse albedo is the sum of its weights. `medium_albedo` is the scattering medium's
/// own diffuse albedo per channel (without the layers above it), which the mean free path conversion needs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub lobes: [[Lobe; 6]; 3],
    pub medium_albedo: [f32; 3],
}

pub fn gaussian(variance: f32, r: f32) -> f32 {
    (-r * r / (2.0 * variance)).exp() / (2.0 * std::f32::consts::PI * variance)
}

/// The classical dipole diffusion profile (Jensen, Marschner, Levoy and Hanrahan 2001) for absorption and reduced
/// scattering in mm^-1, at radius r in mm.
pub fn dipole(sigma_a: f32, sigma_s: f32, r: f32) -> f32 {
    let sigma_t = sigma_a + sigma_s;
    let alpha = sigma_s / sigma_t;
    let sigma_tr = (3.0 * sigma_a * sigma_t).sqrt();
    let eta = DIPOLE_ETA;
    let fdr = -1.440 / (eta * eta) + 0.710 / eta + 0.668 + 0.0636 * eta;
    let a = (1.0 + fdr) / (1.0 - fdr);
    let zr = 1.0 / sigma_t;
    let zv = zr * (1.0 + 4.0 / 3.0 * a);
    let dr = (r * r + zr * zr).sqrt();
    let dv = (r * r + zv * zv).sqrt();
    let term = |z: f32, d: f32| z * (1.0 + sigma_tr * d) * (-sigma_tr * d).exp() / (d * d * d);
    alpha / (4.0 * std::f32::consts::PI) * (term(zr, dr) + term(zv, dv))
}

/// Six-Gaussian weights for one channel, fitted to a radial profile sampled at `radii` with area weighting (r dr), by
/// non-negative least squares, then scaled so they sum to `albedo`.
pub fn fit_lobes(radii: &[f32], values: &[f32], albedo: f32, variances: &[f32; 6]) -> [Lobe; 6] {
    let rows: Vec<Vec<f64>> = radii.iter().map(|r| variances.iter().map(|v| (gaussian(*v, *r) * r.sqrt()) as f64).collect()).collect();
    let rhs: Vec<f64> = radii.iter().zip(values).map(|(r, v)| (*v * r.sqrt()) as f64).collect();
    let w = nnls(&rows, &rhs, 6);
    let total: f64 = w.iter().sum();
    let albedo = albedo.max(1e-6);
    let mut out = [Lobe { weight: 0.0, variance: 0.0 }; 6];
    for i in 0..6 {
        let weight = if total > 0.0 { (w[i] / total) as f32 * albedo } else if i == 2 { albedo } else { 0.0 };
        out[i] = Lobe { weight, variance: variances[i] };
    }
    out
}

impl Profile {
    /// The skin profile of a pigment state: the dermis's dipole profile at every wavelength sample, averaged into each
    /// sRGB channel by the channel's spectral response, fitted by six Gaussians; the weights sum to the subsurface
    /// colour (the part of the reflectance that passed through the dermis).
    pub fn skin(p: &Pigment) -> Profile {
        let o = Optics::of(p);
        let weights = channel_weights();
        let albedo = subsurface_color(p);
        let medium = per_channel(&reflectance(p).dermis, &weights).map(|v| v.clamp(0.0, 1.0));
        let mut lobes = [[Lobe { weight: 0.0, variance: 0.0 }; 6]; 3];
        for c in 0..3 {
            let peak = weights[c].0.iter().fold(0.0f32, |m, v| m.max(*v));
            let mut sigma_tr_min = f32::MAX;
            for i in 0..SAMPLES {
                if weights[c].0[i] > 0.01 * peak {
                    let (sa, ss) = (o.dermis_absorption.0[i].max(1e-5), o.dermis_scattering.0[i].max(1e-3));
                    sigma_tr_min = sigma_tr_min.min((3.0 * sa * (sa + ss)).sqrt());
                }
            }
            let reach = (8.0 / sigma_tr_min).clamp(1.0, 60.0);
            let n = 240;
            let radii: Vec<f32> = (0..n).map(|k| (k as f32 + 0.5) / n as f32 * reach).collect();
            let mut values = vec![0.0f32; n];
            for i in 0..SAMPLES {
                let w = weights[c].0[i];
                if w <= 0.0 {
                    continue;
                }
                let (sa, ss) = (o.dermis_absorption.0[i].max(1e-5), o.dermis_scattering.0[i].max(1e-3));
                for (v, r) in values.iter_mut().zip(&radii) {
                    *v += w * dipole(sa, ss, *r);
                }
            }
            lobes[c] = fit_lobes(&radii, &values, albedo[c], &VARIANCES);
        }
        Profile { lobes, medium_albedo: medium }
    }

    pub fn evaluate(&self, r: f32) -> [f32; 3] {
        let mut out = [0.0; 3];
        for (c, lobes) in self.lobes.iter().enumerate() {
            out[c] = lobes.iter().map(|l| l.weight * gaussian(l.variance, r)).sum();
        }
        out
    }

    /// Each channel's total diffuse albedo.
    pub fn albedo(&self) -> [f32; 3] {
        let mut out = [0.0; 3];
        for (c, lobes) in self.lobes.iter().enumerate() {
            out[c] = lobes.iter().map(|l| l.weight).sum();
        }
        out
    }

    /// The profile with each channel's radius multiplied by `spread[c] * scale` (spec 6: per-channel spread and a
    /// global scale 0 to 5); a scale of 0 leaves a point (Lambert).
    pub fn scaled(&self, spread: [f32; 3], scale: f32) -> Profile {
        let mut out = *self;
        for c in 0..3 {
            let k = (spread[c].max(0.0) * scale.clamp(0.0, 5.0)).max(1e-3);
            for l in &mut out.lobes[c] {
                l.variance *= k * k;
            }
        }
        out
    }

    /// Each channel's mean scattering distance in the plane, mm: the weighted mean of the lobes' Rayleigh means,
    /// sqrt(pi v / 2).
    pub fn mean_radius(&self) -> [f32; 3] {
        let mut out = [0.0; 3];
        for (c, lobes) in self.lobes.iter().enumerate() {
            let a: f32 = lobes.iter().map(|l| l.weight).sum();
            let m: f32 = lobes.iter().map(|l| l.weight * (std::f32::consts::FRAC_PI_2 * l.variance).sqrt()).sum();
            out[c] = if a > 0.0 { m / a } else { 0.0 };
        }
        out
    }

    /// Per-channel mean free path, mm, for a random-walk subsurface medium in a path tracer: the profile's mean radius
    /// matched to Christensen and Burley's normalized diffusion (mean radius 2.5 d), and d carried to the mean free
    /// path by their searchlight scaling s(A) = 1.85 - A + 7 |A - 0.8|^3, with A the medium's own albedo.
    pub fn mean_free_path(&self) -> [f32; 3] {
        self.mean_free_path_for(self.medium_albedo)
    }

    /// `mean_free_path` with the searchlight scaling taken at the albedo the path tracer is given (its subsurface
    /// colour), so the walk it derives from that albedo spreads as far as the profile.
    pub fn mean_free_path_for(&self, albedo: [f32; 3]) -> [f32; 3] {
        let mean = self.mean_radius();
        let mut out = [0.0; 3];
        for c in 0..3 {
            let a = albedo[c].clamp(0.0, 1.0);
            let s = 1.85 - a + 7.0 * (a - 0.8).abs().powi(3);
            out[c] = s * mean[c] / 2.5;
        }
        out
    }
}

/// Linear sRGB of the part of the skin's reflectance that passed through the dermis, clamped into the gamut. Not the
/// skin's colour: a renderer's subsurface colour is the whole reflectance (`color`, or `SkinLook::base_color`).
pub fn subsurface_color(p: &Pigment) -> [f32; 3] {
    let r = reflectance(p);
    let o = Optics::of(p);
    let mut s = r.total;
    for i in 0..SAMPLES {
        let (_, t0) = epidermis_beam(o.epidermis_absorption.0[i], o.epidermis_scattering.0[i], o.epidermis_mm);
        let (r1, t1) = km_layer(2.0 * o.epidermis_absorption.0[i], 0.75 * o.epidermis_scattering.0[i], o.epidermis_mm);
        let r2 = r.dermis.0[i];
        s.0[i] = t0 * r2 * t1 / (1.0 - r1 * r2);
    }
    linear_srgb(&s).map(|v| v.clamp(0.0, 1.0))
}

/// The pre-integrated curvature lookup for raster preview: for each normal-light angle and surface curvature, the
/// profile convolved with clamped cosine round a circle of that curvature, minus Lambert, so the table stores the
/// signed change from Lambert (zero on flat skin).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CurvatureLut {
    pub width: usize,
    pub height: usize,
    pub curvature_max: f32,
    pub data: Vec<[f32; 3]>,
}

impl CurvatureLut {
    /// u runs over cos(theta) from -1 to 1 along the width; v over curvature 1/r from 0 to `curvature_max` (mm^-1)
    /// down the height.
    pub fn bake(profile: &Profile, width: usize, height: usize, curvature_max: f32) -> CurvatureLut {
        let steps = 512;
        let mut data = vec![[0.0f32; 3]; width * height];
        for y in 1..height {
            let k = curvature_max * y as f32 / (height - 1).max(1) as f32;
            let radius = 1.0 / k;
            let mut weights = vec![[0.0f32; 3]; steps];
            let mut norm = [0.0f32; 3];
            for (s, w) in weights.iter_mut().enumerate() {
                let x = -std::f32::consts::PI + (s as f32 + 0.5) / steps as f32 * std::f32::consts::TAU;
                let d = 2.0 * radius * (x.abs() * 0.5).sin();
                *w = profile.evaluate(d);
                for c in 0..3 {
                    norm[c] += w[c];
                }
            }
            for x in 0..width {
                let cos_t = -1.0 + 2.0 * x as f32 / (width - 1).max(1) as f32;
                let theta = cos_t.clamp(-1.0, 1.0).acos();
                let mut acc = [0.0f32; 3];
                for (s, w) in weights.iter().enumerate() {
                    let off = -std::f32::consts::PI + (s as f32 + 0.5) / steps as f32 * std::f32::consts::TAU;
                    let lit = (theta + off).cos().max(0.0);
                    for c in 0..3 {
                        acc[c] += lit * w[c];
                    }
                }
                let lambert = cos_t.max(0.0);
                let cell = &mut data[y * width + x];
                for c in 0..3 {
                    cell[c] = if norm[c] > 0.0 { acc[c] / norm[c] - lambert } else { 0.0 };
                }
            }
        }
        CurvatureLut { width, height, curvature_max, data }
    }

    /// The table mapped into [0, 1] for an 8 or 16-bit texture: 0.5 + delta / (2 range).
    pub fn biased(&self, range: f32) -> Vec<[f32; 3]> {
        self.data.iter().map(|d| d.map(|v| (0.5 + v / (2.0 * range)).clamp(0.0, 1.0))).collect()
    }

    pub fn largest(&self) -> f32 {
        self.data.iter().flat_map(|d| d.iter()).fold(0.0f32, |m, v| m.max(v.abs()))
    }
}
