use frg_groom::{Followers, Groom, Head, Pigment, Scalp};

use crate::check::measure;
use crate::flow::{travel, Shell};
use crate::guides::{growth, Maker};
use crate::locks::locks;
use crate::mesh::Mesh;
use crate::space::{Ground, Space};
use crate::tint::pigment;
use crate::top::{caps, dome};
use crate::types::{Params, Part, Quality, Zone};

const MOST: usize = 480;
const USUAL: f32 = 50.0;
const WIDER: f32 = 1.15;

pub(crate) struct Made {
    pub part: Part,
    pub quality: Quality,
    pub notes: Vec<String>,
}

/// Points of pieces that are flat strips rather than volumes: twice the area over the open edge is the strip's width.
fn cards(mesh: &Mesh, scale: f32) -> Vec<bool> {
    let mut edge = vec![0.0f32; mesh.piece_area.len()];
    let mut piece = vec![0u32; mesh.points.len()];
    for (t, p) in mesh.triangles.iter().zip(&mesh.pieces) {
        t.iter().for_each(|v| piece[*v as usize] = *p);
    }
    for (a, b) in &mesh.open {
        edge[piece[*a as usize] as usize] += mesh.points[*a as usize].distance(mesh.points[*b as usize]);
    }
    piece.iter().map(|p| edge[*p as usize] > 0.0 && 2.0 * mesh.piece_area[*p as usize] / edge[*p as usize] < 0.04 * scale).collect()
}

/// Hair on `scalp` in the shape of `mesh`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn grow(zone: Zone, mesh: &Mesh, head: &Head, scalp: &Scalp, params: &Params, strands: usize, scale: f32, tell: &mut dyn FnMut(f32, &str) -> bool) -> Result<Made, String> {
    let stopped = || "Stopped.".to_string();
    let ground = Ground::new(head, scalp);
    let source = mesh;
    let mut notes = Vec::new();
    let mut ready = None;
    let mut capped = false;
    if zone == Zone::Head {
        let drop = caps(source, &ground, scale);
        capped = drop.contains(&true);
        let open = if capped { Some(source.changed(&drop, None)) } else { None };
        let base = open.as_ref().unwrap_or(source);
        let space = Space::new(base, &ground, scale, &cards(base, scale))?;
        match dome(base, &space, scalp, head.anchors.top.into(), capped, scale) {
            Some(add) => {
                let whole = base.changed(&[], Some(add));
                let space = Space::new(&whole, &ground, scale, &cards(&whole, scale))?;
                ready = Some((space, Some(whole)));
                notes.push("The hair on top was missing, so it was filled in from the hair around it.".to_string());
            }
            None if !capped => ready = Some((space, None)),
            None => {}
        }
    }
    let (space, filled) = match ready {
        Some(r) => r,
        None => (Space::new(source, &ground, scale, &cards(source, scale))?, None),
    };
    let mesh = filled.as_ref().unwrap_or(source);
    if !tell(0.15, "Finding the flow") {
        return Err(stopped());
    }
    let mut shell = Shell::new(&space, &ground, mesh);
    if shell.len() < 20 {
        return Err("This hair is too small to read.".into());
    }
    let travelled = travel(&space, &ground);
    shell.direct(&space, &ground, &travelled, scale);
    if !tell(0.45, "Finding the locks") {
        return Err(stopped());
    }
    let (lock, _) = locks(&shell, &space);
    let grows = growth(&space, scalp);
    let maker = Maker { space: &space, shell: &shell, ground: &ground, scalp, growth: &grows, lock: &lock, scale, fill: params.inner_fill.clamp(0.0, 1.0), points: params.points.clamp(32, 400), coloured: mesh.colours.is_some() };
    let paths = maker.guides(MOST, params.seed);
    if paths.len() < 4 {
        return Err("No strand could be laid along this hair.".into());
    }
    if !tell(0.75, "Checking against the mesh") {
        return Err(stopped());
    }
    let mut groom = Groom::new("From a mesh");
    groom.centre = scalp.centre.to_array();
    groom.seed = params.seed;
    groom.across_face = true;
    groom.guides = paths.into_iter().map(|p| p.guide).collect();
    let mut names: Vec<u32> = groom.guides.iter().map(|g| g.lock).collect();
    names.sort_unstable();
    names.dedup();
    groom.guides.iter_mut().for_each(|g| g.lock = names.binary_search(&g.lock).unwrap_or(0) as u32);
    let area = {
        let mut s = scalp.clone();
        s.density.iter_mut().zip(&grows).for_each(|(d, g)| *d *= g);
        s.hair_area()
    };
    groom.growth = grows;
    groom.followers = Followers {
        per_cm2: strands as f32 / (area * 1.0e4).max(0.01),
        clump: 0.6 * params.clump.clamp(0.0, 1.0),
        frizz: params.frizz.clamp(0.0, 1.0),
        flyaways: (0.6 * params.frizz).clamp(0.0, 1.0),
        clump_noise: 0.0,
        spread: 0.8,
        keep: 1.0,
        radius_scale: (WIDER * (USUAL * area * 1.0e4 / strands.max(1) as f32).sqrt()).clamp(0.3, 3.0),
        ..Default::default()
    };
    groom.pigment = mesh.mean_colour(&[]).map_or_else(Pigment::default, pigment);
    groom.check()?;
    let seen = if capped { source } else { mesh };
    let quality = measure(&groom, scalp, seen, &space, &shell, &lock, &names, &ground, strands, scale);
    Ok(Made { part: Part { zone, groom, scalp: scalp.clone(), strands }, quality, notes })
}
