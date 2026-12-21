use glam::Vec3;
use serde::{Deserialize, Serialize};

pub const IOR_RANGE: (f32, f32) = (1.25, 1.65);

/// Skin specular as two GGX lobes, a broad skin lobe and a narrow oil lobe, under one shared Fresnel term from the
/// index of refraction.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DualSpecular {
    pub ior: f32,
    pub broad_roughness: f32,
    pub oil_roughness: f32,
    pub oil_weight: f32,
}

impl Default for DualSpecular {
    fn default() -> Self {
        DualSpecular { ior: 1.42, broad_roughness: 0.52, oil_roughness: 0.22, oil_weight: 0.2 }
    }
}

pub fn ggx(alpha: f32, n_dot_h: f32) -> f32 {
    let a2 = alpha * alpha;
    let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    a2 / (std::f32::consts::PI * d * d).max(1e-12)
}

/// Height-correlated Smith visibility, G / (4 n.l n.v).
pub fn smith_visibility(alpha: f32, n_dot_v: f32, n_dot_l: f32) -> f32 {
    let a2 = alpha * alpha;
    let gv = n_dot_l * (n_dot_v * n_dot_v * (1.0 - a2) + a2).sqrt();
    let gl = n_dot_v * (n_dot_l * n_dot_l * (1.0 - a2) + a2).sqrt();
    0.5 / (gv + gl).max(1e-12)
}

impl DualSpecular {
    pub fn clamped(&self) -> DualSpecular {
        DualSpecular {
            ior: self.ior.clamp(IOR_RANGE.0, IOR_RANGE.1),
            broad_roughness: self.broad_roughness.clamp(0.02, 1.0),
            oil_roughness: self.oil_roughness.clamp(0.02, 1.0),
            oil_weight: self.oil_weight.clamp(0.0, 1.0),
        }
    }

    pub fn f0(&self) -> f32 {
        let n = self.ior.clamp(IOR_RANGE.0, IOR_RANGE.1);
        ((n - 1.0) / (n + 1.0)).powi(2)
    }

    /// Schlick's approximation from the index of refraction.
    pub fn fresnel(&self, cos: f32) -> f32 {
        let f0 = self.f0();
        f0 + (1.0 - f0) * (1.0 - cos.clamp(0.0, 1.0)).powi(5)
    }

    /// The BRDF value for unit normal, view and light directions (all pointing away from the surface).
    pub fn evaluate(&self, n: Vec3, v: Vec3, l: Vec3) -> f32 {
        let s = self.clamped();
        let (nv, nl) = (n.dot(v), n.dot(l));
        if nv <= 0.0 || nl <= 0.0 {
            return 0.0;
        }
        let h = (v + l).normalize_or_zero();
        let (nh, vh) = (n.dot(h).max(0.0), v.dot(h).max(0.0));
        let lobe = |r: f32| {
            let a = r * r;
            ggx(a, nh) * smith_visibility(a, nv, nl)
        };
        s.fresnel(vh) * ((1.0 - s.oil_weight) * lobe(s.broad_roughness) + s.oil_weight * lobe(s.oil_roughness))
    }

    /// The fraction of light reflected specularly for a view at `n_dot_v`, by quadrature over the hemisphere of light
    /// directions; one minus it is what the diffuse layer receives.
    pub fn directional_albedo(&self, n_dot_v: f32) -> f32 {
        let n = Vec3::Z;
        let c = n_dot_v.clamp(1e-3, 1.0);
        let v = Vec3::new((1.0 - c * c).sqrt(), 0.0, c);
        let (nt, np) = (64, 64);
        let mut sum = 0.0;
        for i in 0..nt {
            let u = (i as f32 + 0.5) / nt as f32;
            let cos_t = 1.0 - u;
            let sin_t = (1.0 - cos_t * cos_t).sqrt();
            for j in 0..np {
                let phi = (j as f32 + 0.5) / np as f32 * std::f32::consts::TAU;
                let l = Vec3::new(sin_t * phi.cos(), sin_t * phi.sin(), cos_t);
                sum += self.evaluate(n, v, l) * cos_t;
            }
        }
        sum * std::f32::consts::TAU / (nt * np) as f32
    }
}
