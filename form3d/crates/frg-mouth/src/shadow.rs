use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::rays::Rays;
use crate::rng::hash;
use crate::teeth::Dentition;

const GOLDEN: f32 = 2.399_963;
const GUMS: u32 = 1000;

/// The crown shadow: `rays` directions over each vertex's hemisphere (cosine-distributed), each blocked by a
/// neighbouring crown (and, with `gums`, by the cuffs) within `reach` millimetres, darker the nearer the block.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShadowParams {
    pub rays: u32,
    pub reach: f32,
    pub gums: bool,
    pub bias: f32,
}

impl Default for ShadowParams {
    fn default() -> Self {
        ShadowParams { rays: 48, reach: 6.0, gums: false, bias: 0.02 }
    }
}

fn basis(n: Vec3) -> (Vec3, Vec3) {
    let a = if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
    let t = n.cross(a).normalize();
    (t, n.cross(t))
}

/// Per tooth (in `d.teeth` order) and per vertex: 1 where no neighbouring tooth hides the sky, falling toward 0
/// where neighbours close over the surface. The tooth itself never shadows itself; hidden root vertices get 0.
pub fn shadow(d: &Dentition, p: &ShadowParams) -> Vec<Vec<f32>> {
    let all = CrownShadow::new(d, p);
    (0..d.teeth.len()).map(|i| all.tooth(i)).collect()
}

/// `shadow` one tooth at a time, for an app that works on several side by side.
pub struct CrownShadow<'a> {
    teeth: &'a Dentition,
    around: Rays,
    local: Vec<Vec3>,
    reach: f32,
    bias: f32,
}

impl<'a> CrownShadow<'a> {
    pub fn new(d: &'a Dentition, p: &ShadowParams) -> CrownShadow<'a> {
        let (tris, owners) = crowns(d, p);
        let rays = p.rays.max(1);
        let local = (0..rays)
            .map(|i| {
                let r = ((i as f32 + 0.5) / rays as f32).sqrt();
                let a = i as f32 * GOLDEN;
                Vec3::new(r * a.cos(), r * a.sin(), (1.0 - r * r).max(0.0).sqrt())
            })
            .collect();
        CrownShadow { teeth: d, around: Rays::new(&tris, &owners), local, reach: p.reach.max(0.1), bias: p.bias }
    }

    /// The shadow on tooth `i` of `teeth`, per vertex.
    pub fn tooth(&self, i: usize) -> Vec<f32> {
        let t = &self.teeth.teeth[i];
        let reach = self.reach;
        t.mesh
            .positions
            .iter()
            .zip(&t.mesh.normals)
            .zip(&t.level)
            .enumerate()
            .map(|(v, ((pos, nrm), level))| {
                if *level > 1.02 {
                    return 0.0;
                }
                let n = Vec3::from(*nrm);
                let (tx, ty) = basis(n);
                let spin = hash(t.id as u64, v as i64, 0) * std::f32::consts::TAU;
                let (s, c) = spin.sin_cos();
                let o = Vec3::from(*pos) + n * self.bias;
                let blocked: f32 = self
                    .local
                    .iter()
                    .map(|l| {
                        let x = l.x * c - l.y * s;
                        let y = l.x * s + l.y * c;
                        let dir = (tx * x + ty * y + n * l.z).normalize();
                        self.around.nearest(o, dir, reach, i as u32).map_or(0.0, |dist| 1.0 - dist / reach)
                    })
                    .sum();
                1.0 - blocked / self.local.len() as f32
            })
            .collect()
    }
}

fn crowns(d: &Dentition, p: &ShadowParams) -> (Vec<[Vec3; 3]>, Vec<u32>) {
    let mut tris = Vec::new();
    let mut owners = Vec::new();
    for (i, t) in d.teeth.iter().enumerate() {
        for k in 0..t.mesh.triangle_count() {
            tris.push(t.mesh.triangle(k));
            owners.push(i as u32);
        }
    }
    if p.gums {
        for g in &d.gums {
            for k in 0..g.triangle_count() {
                tris.push(g.triangle(k));
                owners.push(GUMS);
            }
        }
    }
    (tris, owners)
}
