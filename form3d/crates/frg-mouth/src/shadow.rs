use frg_body::Tree;
use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::rng::hash;
use crate::teeth::{Dentition, Tooth};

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

/// The crown shadow of the default teeth, from `examples/bake_shadow.rs`.
static BAKED: &[u8] = include_bytes!("../data/shadow.bin");
const WHOLE: f32 = u16::MAX as f32;
const ALIKE_MM: f32 = 1e-3;

/// `shadow` one tooth at a time, for an app that works on several side by side. The default teeth come with theirs.
pub struct CrownShadow<'a> {
    teeth: &'a Dentition,
    around: Tree,
    local: Vec<Vec3>,
    reach: f32,
    bias: f32,
    ready: Vec<Option<Vec<f32>>>,
}

/// What tells a tooth from the one a stored shadow was made for: where its points lie and how far they spread.
fn mark(t: &Tooth) -> [f32; 4] {
    let n = t.mesh.positions.len().max(1) as f64;
    let sum = t.mesh.positions.iter().fold([0.0f64; 4], |s, p| {
        let p = p.map(f64::from);
        [s[0] + p[0], s[1] + p[1], s[2] + p[2], s[3] + (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt()]
    });
    sum.map(|s| (s / n) as f32)
}

/// The stored shadow, where it was made for these teeth and nothing else.
fn stored(d: &Dentition, p: &ShadowParams, bytes: &[u8]) -> Option<Vec<Option<Vec<f32>>>> {
    let mut rest = bytes;
    let mut word = || {
        let (head, tail) = rest.split_first_chunk::<4>()?;
        rest = tail;
        Some(u32::from_le_bytes(*head))
    };
    let asked = [p.rays, p.reach.to_bits(), u32::from(p.gums), p.bias.to_bits(), d.teeth.len() as u32];
    for a in asked {
        if word()? != a {
            return None;
        }
    }
    for t in &d.teeth {
        if word()? != u32::from(t.id) || word()? != t.mesh.positions.len() as u32 {
            return None;
        }
        for m in mark(t) {
            if (f32::from_bits(word()?) - m).abs() > ALIKE_MM {
                return None;
            }
        }
    }
    let mut values = rest.as_chunks::<2>().0.iter().map(|b| f32::from(u16::from_le_bytes(*b)) / WHOLE);
    let out: Vec<Option<Vec<f32>>> = d.teeth.iter().map(|t| Some(values.by_ref().take(t.mesh.positions.len()).collect())).collect();
    out.iter().flatten().zip(&d.teeth).all(|(v, t)| v.len() == t.mesh.positions.len()).then_some(out)
}

impl<'a> CrownShadow<'a> {
    pub fn new(d: &'a Dentition, p: &ShadowParams) -> CrownShadow<'a> {
        match stored(d, p, BAKED) {
            Some(ready) => CrownShadow { teeth: d, around: Tree::default(), local: Vec::new(), reach: p.reach, bias: p.bias, ready },
            None => CrownShadow::worked_out(d, p),
        }
    }

    /// The bytes `data/shadow.bin` is made of: what the shadow was asked with, each tooth's mark, then every value.
    pub fn to_bytes(&self) -> Vec<u8> {
        let p = ShadowParams { rays: self.local.len() as u32, reach: self.reach, bias: self.bias, ..Default::default() };
        let mut out = Vec::new();
        for w in [p.rays, p.reach.to_bits(), u32::from(p.gums), p.bias.to_bits(), self.teeth.teeth.len() as u32] {
            out.extend(w.to_le_bytes());
        }
        for t in &self.teeth.teeth {
            out.extend(u32::from(t.id).to_le_bytes());
            out.extend((t.mesh.positions.len() as u32).to_le_bytes());
            out.extend(mark(t).iter().flat_map(|m| m.to_le_bytes()));
        }
        out.extend((0..self.teeth.teeth.len()).flat_map(|i| self.tooth(i)).flat_map(|v| ((v.clamp(0.0, 1.0) * WHOLE).round() as u16).to_le_bytes()));
        out
    }

    /// As `new`, never from the stored one.
    pub fn worked_out(d: &'a Dentition, p: &ShadowParams) -> CrownShadow<'a> {
        let (tris, owners) = crowns(d, p);
        let rays = p.rays.max(1);
        let local = (0..rays)
            .map(|i| {
                let r = ((i as f32 + 0.5) / rays as f32).sqrt();
                let a = i as f32 * GOLDEN;
                Vec3::new(r * a.cos(), r * a.sin(), (1.0 - r * r).max(0.0).sqrt())
            })
            .collect();
        CrownShadow { teeth: d, around: Tree::new(&tris, |t| owners[t]), local, reach: p.reach.max(0.1), bias: p.bias, ready: Vec::new() }
    }

    /// The shadow on tooth `i` of `teeth`, per vertex.
    pub fn tooth(&self, i: usize) -> Vec<f32> {
        if let Some(made) = self.ready.get(i).and_then(Option::as_ref) {
            return made.clone();
        }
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
                        self.around.ray(o, dir, reach, Some(i as u32)).map_or(0.0, |dist| 1.0 - dist / reach)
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
