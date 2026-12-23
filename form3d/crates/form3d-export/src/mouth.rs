use std::collections::BTreeMap;

use frg_core::Morph;
use frg_mouth::{ArchMotion, Dentition, Jaw, Mesh as MouthMesh, Placement, Tints, Tongue};
use glam::{Mat4, Vec3};

use crate::character::{rigid, Character, Part};
use crate::surface::{decode, Surface};

const TEETH_UPPER: &str = "teeth upper";
const TEETH_LOWER: &str = "teeth lower";
const GUM_UPPER: &str = "gum upper";
const GUM_LOWER: &str = "gum lower";
const TONGUE: &str = "tongue";

/// Which surfaces the mouth's parts take (indices into the character's surfaces); `None` leaves a part without one.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MouthSurfaces {
    pub teeth: Option<usize>,
    pub gums: Option<usize>,
    pub tongue: Option<usize>,
}

fn colours(tint: &[[u8; 4]]) -> Vec<[f32; 4]> {
    tint.iter().map(|c| [decode(c[0]), decode(c[1]), decode(c[2]), 1.0]).collect()
}

fn merged(meshes: &[(&MouthMesh, &[[u8; 4]])]) -> (MouthMesh, Vec<[f32; 4]>) {
    let mut out = MouthMesh::default();
    let mut col = Vec::new();
    for (m, tint) in meshes {
        let base = out.positions.len() as u32;
        out.positions.extend_from_slice(&m.positions);
        out.normals.extend_from_slice(&m.normals);
        out.indices.extend(m.indices.iter().map(|i| i + base));
        if tint.len() == m.positions.len() {
            col.extend(colours(tint));
        } else {
            col.extend(std::iter::repeat_n([1.0, 1.0, 1.0, 1.0], m.positions.len()));
        }
    }
    (out, col)
}

/// The mouth as rigid parts of a character whose joints are the body's (a `rigged` document of the same body,
/// shape and options `placement` was fitted with): the upper teeth and gum on the head, the lower teeth, gum and
/// tongue on the jaw joint where the base has one (MHR's), else on the head. Placed by `placement` at the bind
/// pose with the jaw closed, millimetres carried into metres; the tints (frg-mouth's sRGB) become linear vertex
/// colours. Returns the parts added.
pub fn add_mouth(c: &mut Character, d: &Dentition, tints: &Tints, tongue: Option<(&Tongue, &[[u8; 4]])>, placement: &Placement, surfaces: MouthSurfaces) -> Result<Vec<usize>, String> {
    let bind = c.bind_world();
    if placement.head >= bind.len() || placement.jaw.is_some_and(|j| j >= bind.len()) {
        return Err("the mouth placement names a joint the character does not have; fit it on the same body".into());
    }
    let upper = placement.upper(&bind);
    let lower = placement.lower(&bind, &Jaw::default());
    let head = placement.head as u16;
    let jaw = placement.jaw.unwrap_or(placement.head) as u16;
    let mut added = Vec::new();
    let mut push = |c: &mut Character, name: &str, mesh: MouthMesh, colors: Vec<[f32; 4]>, to: Mat4, joint: u16, surface: Option<usize>| {
        if mesh.positions.is_empty() {
            return;
        }
        let m = rigid(name, &mesh.positions, &mesh.normals, &mesh.indices, to, joint);
        added.push(c.add_part(Part { mesh: m, colors: Some(colors), surface, reduced: None }));
    };
    for upper_arch in [true, false] {
        let teeth: Vec<(&MouthMesh, &[[u8; 4]])> = d.teeth.iter().enumerate().filter(|(_, t)| t.upper == upper_arch).map(|(i, t)| (&t.mesh, tints.teeth.get(i).map_or(&[][..], |v| v.as_slice()))).collect();
        let (mesh, col) = merged(&teeth);
        let (to, joint, teeth_name, gum_name) = if upper_arch { (upper, head, TEETH_UPPER, GUM_UPPER) } else { (lower, jaw, TEETH_LOWER, GUM_LOWER) };
        push(c, teeth_name, mesh, col, to, joint, surfaces.teeth);
        let g = if upper_arch { 0 } else { 1 };
        let (gum, gcol) = merged(&[(&d.gums[g], tints.gums[g].as_slice())]);
        push(c, gum_name, gum, gcol, to, joint, surfaces.gums);
    }
    if let Some((t, tint)) = tongue {
        let (mesh, col) = merged(&[(&t.mesh, tint)]);
        push(c, TONGUE, mesh, col, lower, jaw, surfaces.tongue);
    }
    Ok(added)
}

/// Morph targets on the mouth's parts (the indices `add_mouth` returned), one per face control in `motions`
/// (frg-mouth's `Placement::control_motions` for the same placement), named like the skin's targets
/// (frg-facesolve's `FaceRig::write_morphs`): a viewer that sets a control's weight on every mesh moves the teeth,
/// gums and tongue with the lips and the jaw, where MHR's joints do not move for an expression. The upper
/// teeth and gum take the upper arch's motion, the lower teeth and gum and the tongue the lower's, by the names
/// `add_mouth` gives them. The weights are `weights`' values for the controls (0 when absent). Existing targets of
/// the same name are replaced. Returns the number of targets written. An index the character does not have, or a part
/// that is not one of the mouth's, is an error, found before anything is written.
pub fn add_mouth_morphs(c: &mut Character, parts: &[usize], motions: &[ArchMotion], weights: &BTreeMap<String, f32>) -> Result<usize, String> {
    let mut arches: Vec<(usize, bool)> = Vec::with_capacity(parts.len());
    for &k in parts {
        let part = c.parts.get(k).ok_or_else(|| format!("the character has no part {k}"))?;
        let upper = match part.mesh.name.as_str() {
            TEETH_UPPER | GUM_UPPER => true,
            TEETH_LOWER | GUM_LOWER | TONGUE => false,
            other => return Err(format!("part {k} is \"{other}\", not one of the mouth's parts add_mouth writes")),
        };
        arches.push((k, upper));
    }
    let mut written = 0;
    for (k, upper) in arches {
        let mesh = &mut c.parts[k].mesh;
        for m in motions {
            let motion = if upper { m.upper } else { m.lower };
            let positions: Vec<[f32; 3]> = mesh.positions.iter().map(|p| (motion.transform_point3(Vec3::from(*p)) - Vec3::from(*p)).to_array()).collect();
            let normals: Vec<[f32; 3]> = mesh.normals.iter().map(|n| (motion.transform_vector3(Vec3::from(*n)) - Vec3::from(*n)).to_array()).collect();
            let morph = Morph { name: m.control.clone(), positions, normals };
            let weight = weights.get(&m.control).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            match mesh.morphs.iter().position(|x| x.name == m.control) {
                Some(at) => {
                    mesh.morphs[at] = morph;
                    mesh.morph_weights.resize(mesh.morphs.len(), 0.0);
                    mesh.morph_weights[at] = weight;
                }
                None => {
                    mesh.morphs.push(morph);
                    mesh.morph_weights.resize(mesh.morphs.len() - 1, 0.0);
                    mesh.morph_weights.push(weight);
                }
            }
            written += 1;
        }
    }
    Ok(written)
}

/// Surfaces for the mouth's tinted parts: enamel, gum and tongue roughness and IOR (our own values), their colour
/// from the vertex tints.
pub fn mouth_surfaces(c: &mut Character) -> MouthSurfaces {
    MouthSurfaces {
        teeth: Some(c.add_surface(Surface::tinted("teeth", 0.28, 1.62))),
        gums: Some(c.add_surface(Surface::tinted("gums", 0.42, 1.4))),
        tongue: Some(c.add_surface(Surface::tinted("tongue", 0.55, 1.4))),
    }
}
