use frg_groom::{mesh_to_groom, Followers, Head, MeshOptions};

use crate::types::{Params, Part, Quality, Regroomed, Source, Zone};

/// The plain conversion frg-groom has, scaled to the strands asked for.
pub(crate) fn regroom(source: &Source, head: &Head, params: &Params) -> Result<Regroomed, String> {
    let guides = 400u32;
    let area = (head.scalp.hair_area() * 1.0e4).max(1.0);
    let finish = Followers { per_cm2: params.strands as f32 / area, clump: params.clump, frizz: params.frizz, ..Default::default() };
    let opts = MeshOptions { strands: 2000, guides, finish, seed: params.seed, loft: params.inner_fill, ..Default::default() };
    let made = mesh_to_groom(source.positions, source.triangles, head, &opts)?;
    let part = Part { zone: Zone::Head, groom: made.groom.clone(), scalp: head.scalp.clone(), strands: params.strands };
    Ok(Regroomed { groom: made.groom, zones: vec![(Zone::Head, params.strands)], coverage: 0.0, notes: vec!["The hair was traced in the plain way.".into()], parts: vec![part], quality: Quality::default() })
}
