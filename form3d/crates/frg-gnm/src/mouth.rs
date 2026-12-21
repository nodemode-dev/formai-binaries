use frg_mouth::{GumLook, Mesh, TeethLook, TongueLook};
use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::pack::GnmModel;

/// Whose teeth a head shows: frg-mouth's procedural dentition (MHR and MPFB2 heads), or the GNM head's own teeth,
/// gums and tongue, which its expression basis and joints already move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TeethSource {
    Procedural,
    Gnm,
}

impl TeethSource {
    /// The teeth a head model uses: GNM's own when the head is GNM.
    pub fn for_head(gnm: bool) -> TeethSource {
        if gnm {
            TeethSource::Gnm
        } else {
            TeethSource::Procedural
        }
    }
}

/// One GNM mouth part as a mesh of its own: its triangles over a compact vertex list, and the GNM vertex each
/// vertex comes from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GnmPart {
    pub triangles: Vec<[u32; 3]>,
    pub vertices: Vec<u32>,
}

/// GNM's mouth: the upper and lower teeth with their gums and the tongue, as GNM's own mesh components (Apache-2.0,
/// from the form3d-gnm pack), drawn in place of the procedural dentition when the head is GNM. The parts ride
/// GNM's evaluation: its expression basis opens the jaw with the lower teeth and moves the tongue, and a joined
/// head (`GnmHead`) carries them on the body's head joint. GNM's tongue is adapted from Salvador Medina's MIT-licensed
/// tongue meshes (the pack's NOTICE).
#[derive(Debug, Clone)]
pub struct GnmMouth {
    pub upper: GnmPart,
    pub lower: GnmPart,
    pub tongue: GnmPart,
    teeth: Vec<f32>,
}

fn part(model: &GnmModel, group: &str) -> Result<GnmPart, String> {
    let tris = model.group_triangles(&[group])?;
    let mut map = std::collections::BTreeMap::new();
    let mut vertices = Vec::new();
    let triangles = tris
        .iter()
        .map(|t| {
            t.map(|v| {
                *map.entry(v).or_insert_with(|| {
                    vertices.push(v);
                    (vertices.len() - 1) as u32
                })
            })
        })
        .collect();
    Ok(GnmPart { triangles, vertices })
}

fn encode(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

impl GnmMouth {
    pub fn new(model: &GnmModel) -> Result<GnmMouth, String> {
        let teeth = model.group("teeth").ok_or("GNM has no teeth group")?;
        Ok(GnmMouth { upper: part(model, "upper_teeth_and_gums")?, lower: part(model, "lower_teeth_and_gums")?, tongue: part(model, "tongue")?, teeth })
    }

    fn mesh(p: &GnmPart, positions: &[[f32; 3]]) -> Mesh {
        let mut m = Mesh { positions: p.vertices.iter().map(|v| positions[*v as usize]).collect(), normals: Vec::new(), indices: p.triangles.iter().flatten().copied().collect() };
        m.compute_normals();
        m
    }

    /// The three parts as frg-mouth meshes at GNM positions (a GNM evaluation, or a joined head's positions mapped
    /// back to GNM vertices; one position per GNM vertex), in the positions' units.
    pub fn meshes(&self, positions: &[[f32; 3]]) -> Result<[Mesh; 3], String> {
        self.covers(positions)?;
        Ok([Self::mesh(&self.upper, positions), Self::mesh(&self.lower, positions), Self::mesh(&self.tongue, positions)])
    }

    fn covers(&self, positions: &[[f32; 3]]) -> Result<(), String> {
        let last = [&self.upper, &self.lower, &self.tongue].iter().flat_map(|p| &p.vertices).max().map_or(0, |v| *v as usize + 1);
        if positions.len() < last || self.teeth.len() < last {
            return Err(format!("{} positions for a GNM mouth on {} vertices", positions.len(), self.teeth.len()));
        }
        Ok(())
    }

    /// Vertex colours for the three parts (sRGB bytes with alpha 1), from frg-mouth's looks: enamel on GNM's teeth
    /// group warming toward the gum by height, the gums and the tongue in frg-mouth's tones.
    pub fn tints(&self, positions: &[[f32; 3]], look: &TeethLook, gum: &GumLook, tongue: &TongueLook) -> Result<[Vec<[u8; 4]>; 3], String> {
        self.covers(positions)?;
        let l =look.lightness.clamp(0.0, 1.0);
        let gain = 0.4 + 0.6 * l;
        let white = Vec3::new(0.86, 0.84, 0.79).lerp(Vec3::new(0.82, 0.64, 0.42), look.yellow.clamp(0.0, 1.0) * 0.6) * gain;
        let neck = Vec3::new(0.72, 0.52, 0.30) * gain;
        let gl = 0.45 + 0.55 * gum.lightness.clamp(0.0, 1.0);
        let pink = Vec3::new(0.74, 0.30, 0.30).lerp(Vec3::new(0.66, 0.14, 0.16), gum.redness.clamp(0.0, 1.0) * 0.6) * gl;
        let arch = |p: &GnmPart, up: bool| -> Vec<[u8; 4]> {
            let ys: Vec<f32> = p.vertices.iter().filter(|v| self.teeth[**v as usize] > 0.5).map(|v| positions[*v as usize][1]).collect();
            let (lo, hi) = ys.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |a, y| (a.0.min(*y), a.1.max(*y)));
            p.vertices
                .iter()
                .map(|v| {
                    let t = self.teeth[*v as usize].clamp(0.0, 1.0);
                    let y = positions[*v as usize][1];
                    let level = if hi > lo { if up { (y - lo) / (hi - lo) } else { (hi - y) / (hi - lo) } } else { 0.0 };
                    let tooth = white.lerp(neck, look.cervical.clamp(0.0, 1.0) * ((level - 0.5) * 2.0).clamp(0.0, 1.0));
                    let c = pink.lerp(tooth, t);
                    [encode(c.x), encode(c.y), encode(c.z), 255]
                })
                .collect()
        };
        let tl = 0.45 + 0.55 * tongue.lightness.clamp(0.0, 1.0);
        let base = Vec3::new(0.66, 0.26, 0.27).lerp(Vec3::new(0.70, 0.13, 0.16), tongue.redness.clamp(0.0, 1.0) * 0.6) * tl;
        let t = vec![[encode(base.x), encode(base.y), encode(base.z), 255]; self.tongue.vertices.len()];
        Ok([arch(&self.upper, true), arch(&self.lower, false), t])
    }
}
