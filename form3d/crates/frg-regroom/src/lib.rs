//! Turns a hair mesh into a form3d groom: finds the head, brow, moustache, beard and stubble zones of a hair mesh or
//! a fused bust, and grows an ordinary `frg_groom::Groom` for each that keeps the mesh's outline, flow and locks.
//! Values in and out: no I/O, no clock, no threads, the same seed gives the same groom.
#![forbid(unsafe_code)]

mod check;
mod faces;
mod fallback;
mod flow;
mod guides;
mod hair;
mod lines;
mod locks;
mod mesh;
mod short;
mod space;
mod tint;
mod top;
mod types;

pub use faces::zone_scalp;
pub use types::{Params, Part, Quality, Regroomed, Source, Zone};

use frg_groom::{Context, FibreOptions, Fibres, Head};
use glam::Vec3;

use crate::faces::read;
use crate::mesh::Mesh;

const STOPPED: &str = "Stopped.";
const LONG_BEARD: f32 = 0.004;

/// Per source vertex, the zone it was read as: 0 for not hair, then 1 to 5 in `Zone` order. The same bytes can be
/// corrected by hand and passed back as `Params::painted`.
pub fn zones(source: &Source, head: &Head) -> Vec<u8> {
    if check_source(source).is_err() {
        return vec![0; source.positions.len()];
    }
    let mesh = Mesh::new(source.positions, source.triangles, source.colours, |_| true);
    let label = read(&mesh, head, &Params::default()).map(|r| r.label).unwrap_or_else(|_| vec![0; mesh.points.len()]);
    mesh.from.iter().map(|v| label.get(*v as usize).copied().unwrap_or(0)).collect()
}

/// A groom made from `source`, which is in `head`'s frame in metres.
pub fn regroom(source: &Source, head: &Head, params: &Params) -> Result<Regroomed, String> {
    regroom_with(source, head, params, &mut |_, _| true)
}

/// The strands of one zone to draw: grown on the zone's own scalp and pushed out of the skin, never parted from the
/// face as `frg_groom::fibres_on` would part a recipe's hair.
pub fn strands(part: &Part, head: &Head, options: &FibreOptions) -> Fibres {
    let mut f = frg_groom::fibres(&part.groom, Some(&part.scalp), options);
    push_out(&mut f, head);
    f
}

/// Pushes strands out of the skin, twice: keeping each span's length can leave a point in a thin place such as an ear.
pub(crate) fn push_out(f: &mut Fibres, head: &Head) {
    let ctx = Context { field: Some(&head.whole), body: Some(&head.body), capsules: &[] };
    f.refit(&ctx);
    f.refit(&ctx);
}

fn check_source(source: &Source) -> Result<(), String> {
    if source.positions.is_empty() || source.triangles.is_empty() {
        return Err("This file has no hair mesh in it.".into());
    }
    if source.triangles.iter().flatten().any(|v| *v as usize >= source.positions.len()) {
        return Err("A triangle of the hair mesh names a point that is not there.".into());
    }
    Ok(())
}

/// Strands for each zone: by the skin it covers and how thick hair usually grows there, with a floor for the brows.
fn share(found: &[(Zone, f32)], strands: usize) -> Vec<usize> {
    let usual = |z: Zone| match z {
        Zone::Head => 160.0,
        Zone::Brows => 90.0,
        Zone::Moustache => 90.0,
        Zone::Beard => 70.0,
        Zone::Stubble => 45.0,
    };
    let all: f32 = found.iter().map(|(z, a)| a * usual(*z)).sum::<f32>().max(1e-9);
    found.iter().map(|(z, a)| {
        let n = (strands as f32 * a * usual(*z) / all).round() as usize;
        match z {
            Zone::Brows => n.clamp(500, 2400),
            Zone::Moustache => n.clamp(300, 4000),
            _ => n.max(200),
        }
    }).collect()
}

/// As `regroom`, telling `progress` the share done (0 to 1) and what it is doing; it stops when that returns false.
pub fn regroom_with(source: &Source, head: &Head, params: &Params, progress: &mut dyn FnMut(f32, &str) -> bool) -> Result<Regroomed, String> {
    if !progress(0.0, "Reading the hair") {
        return Err(STOPPED.into());
    }
    check_source(source)?;
    let scale = head.anchors.scale();
    let all = Mesh::new(source.positions, source.triangles, source.colours, |_| true);
    if all.triangles.is_empty() {
        return Err("This hair mesh has no surface to read.".into());
    }
    let read = read(&all, head, params)?;
    let at = |i: u32| all.from.get(i as usize).and_then(|v| read.label.get(*v as usize)).copied().unwrap_or(0);
    let wanted = |z: Zone| params.zones.is_empty() || params.zones.contains(&z);
    let mut found: Vec<(Zone, f32)> = Vec::new();
    let mut scalps = Vec::new();
    for z in Zone::ALL.into_iter().filter(|z| wanted(*z)) {
        let b = z.byte();
        let points = read.label.iter().filter(|l| **l == b).count();
        if points < 12 {
            continue;
        }
        let Ok(scalp) = zone_scalp(head, z) else { continue };
        let area = scalp.hair_area() * 1.0e4;
        found.push((z, area));
        scalps.push(scalp);
    }
    if found.is_empty() {
        return Err("No hair was found on this mesh. Paint the hair and try again.".into());
    }
    let count = share(&found, params.strands.clamp(100, 200_000));
    let mut out = Regroomed { groom: frg_groom::Groom::new(""), zones: Vec::new(), coverage: 0.0, notes: Vec::new(), parts: Vec::new(), quality: Quality::default() };
    let n = found.len();
    for (k, (((zone, _), scalp), strands)) in found.iter().zip(scalps).zip(count).enumerate() {
        let b = zone.byte();
        let mut tell = |f: f32, s: &str| progress((k as f32 + f) / n as f32, s);
        let long = match zone {
            Zone::Head => true,
            Zone::Beard => {
                let mut off: Vec<f32> = all.points.iter().zip(&read.label).filter(|(_, l)| **l == b).map(|(p, _)| head.whole.distance(*p).min(head.body.distance(*p))).collect();
                off.sort_by(f32::total_cmp);
                off[off.len() * 3 / 4] > LONG_BEARD * scale
            }
            _ => false,
        };
        let mut made = None;
        if long {
            let part = Mesh::new(source.positions, source.triangles, source.colours, |t| t.iter().filter(|v| at(**v) == b).count() >= 2);
            match hair::grow(*zone, &part, head, &scalp, params, strands, scale, &mut tell) {
                Ok(m) => {
                    if *zone == Zone::Head || out.quality == Quality::default() {
                        out.quality = m.quality;
                        out.coverage = m.quality.coverage;
                    }
                    out.notes.extend(m.notes);
                    made = Some(m.part);
                }
                Err(e) if e == STOPPED => return Err(e),
                Err(_) if *zone == Zone::Head && !read.fused => {
                    let mut plain = fallback::regroom(source, head, &Params { strands, ..params.clone() })?;
                    out.notes.append(&mut plain.notes);
                    made = plain.parts.pop();
                }
                Err(e) => out.notes.push(format!("The {} hair could not be followed: {e}", zone.name())),
            }
        }
        if made.is_none() && *zone != Zone::Head {
            let seen: Vec<usize> = read.label.iter().enumerate().filter(|(_, l)| **l == b).map(|(v, _)| v).collect();
            let places: Vec<Vec3> = seen.iter().map(|v| all.points[*v]).collect();
            let colours: Option<Vec<Vec3>> = all.colours.as_ref().map(|c| seen.iter().map(|v| c[*v]).collect());
            made = short::grow(*zone, &places, colours.as_deref(), head, &scalp, params, strands, scale);
        }
        if let Some(part) = made {
            out.zones.push((part.zone, part.strands));
            out.parts.push(part);
        }
        if !progress((k + 1) as f32 / n as f32, "Growing the strands") {
            return Err(STOPPED.into());
        }
    }
    let Some(first) = out.parts.iter().find(|p| p.zone == Zone::Head).or(out.parts.first()) else {
        return Err("No strand could be grown from this hair. Paint the hair and try again.".into());
    };
    out.groom = first.groom.clone();
    Ok(out)
}
