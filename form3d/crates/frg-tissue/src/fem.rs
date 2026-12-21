use glam::{DMat3, DVec3};
use serde::{Deserialize, Serialize};

/// An isotropic material: Young's modulus in pascals, Poisson's ratio, density in kilograms per cubic metre.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub young_pa: f64,
    pub poisson: f64,
    pub density: f64,
}

impl Material {
    /// The Lame parameters (mu, lambda).
    pub fn lame(&self) -> (f64, f64) {
        let nu = self.poisson.clamp(0.0, 0.495);
        let e = self.young_pa.max(1.0);
        (e / (2.0 * (1.0 + nu)), e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu)))
    }
}

/// A linear tetrahedron at rest: its nodes, the gradient of each node's shape function and its volume, so the
/// deformation gradient is F = sum over nodes of x_a g_a^T.
#[derive(Debug, Clone, Copy)]
pub struct Element {
    pub nodes: [u32; 4],
    pub g: [DVec3; 4],
    pub volume: f64,
    pub layer: u8,
}

pub fn outer(a: DVec3, b: DVec3) -> DMat3 {
    DMat3::from_cols(a * b.x, a * b.y, a * b.z)
}

impl Element {
    pub fn new(nodes: [u32; 4], rest: &[DVec3], layer: u8, min_volume: f64) -> Option<Element> {
        let p = nodes.map(|n| rest[n as usize]);
        let dm = DMat3::from_cols(p[1] - p[0], p[2] - p[0], p[3] - p[0]);
        let det = dm.determinant();
        if det.abs() / 6.0 < min_volume || !det.is_finite() {
            return None;
        }
        let b = dm.inverse();
        let rows = b.transpose();
        let (g1, g2, g3) = (rows.x_axis, rows.y_axis, rows.z_axis);
        Some(Element { nodes, g: [-(g1 + g2 + g3), g1, g2, g3], volume: det.abs() / 6.0, layer })
    }

    pub fn deformation(&self, x: &[DVec3]) -> DMat3 {
        let mut f = DMat3::ZERO;
        for a in 0..4 {
            f += outer(x[self.nodes[a] as usize], self.g[a]);
        }
        f
    }

    /// The stiffness blocks of small-strain linear elasticity, K_ab = V (lambda g_a g_b^T + mu g_b g_a^T +
    /// mu (g_a . g_b) I).
    pub fn linear_block(&self, a: usize, b: usize, mu: f64, lambda: f64) -> DMat3 {
        let (ga, gb) = (self.g[a], self.g[b]);
        (outer(ga, gb) * lambda + outer(gb, ga) * mu + DMat3::from_diagonal(DVec3::splat(mu * ga.dot(gb)))) * self.volume
    }
}

/// The cofactor matrix of F, the derivative of det F by F.
pub fn cofactor(f: DMat3) -> DMat3 {
    let (c0, c1, c2) = (f.x_axis, f.y_axis, f.z_axis);
    DMat3::from_cols(c1.cross(c2), c2.cross(c0), c0.cross(c1))
}

/// Our rest-stable Neo-Hookean energy density without an origin barrier: mu/2 (I_C - 3) + lambda/2 (J - alpha)^2
/// with alpha = 1 + mu/lambda, which is zero stress at F = I and has no singularity under inversion.
pub fn neo_hookean(f: DMat3, mu: f64, lambda: f64) -> f64 {
    let ic = f.x_axis.length_squared() + f.y_axis.length_squared() + f.z_axis.length_squared();
    let alpha = 1.0 + mu / lambda.max(1e-12);
    let j = f.determinant();
    0.5 * mu * (ic - 3.0) + 0.5 * lambda * (j - alpha) * (j - alpha)
}
