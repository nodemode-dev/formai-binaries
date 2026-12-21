use frg_mouth::{Dentition, Jaw, Mesh as MouthMesh, Placement, Tints, Tongue};
use glam::Mat4;

use crate::character::{rigid, Character, Part};
use crate::surface::{decode, Surface};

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
        let (to, joint, arch) = if upper_arch { (upper, head, "upper") } else { (lower, jaw, "lower") };
        push(c, &format!("teeth {arch}"), mesh, col, to, joint, surfaces.teeth);
        let g = if upper_arch { 0 } else { 1 };
        let (gum, gcol) = merged(&[(&d.gums[g], tints.gums[g].as_slice())]);
        push(c, &format!("gum {arch}"), gum, gcol, to, joint, surfaces.gums);
    }
    if let Some((t, tint)) = tongue {
        let (mesh, col) = merged(&[(&t.mesh, tint)]);
        push(c, "tongue", mesh, col, lower, jaw, surfaces.tongue);
    }
    Ok(added)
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
