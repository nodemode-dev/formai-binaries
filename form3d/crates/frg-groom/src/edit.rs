use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::curve;
use crate::distance::{Capsule, Field};
use crate::fibre::Fibres;
use crate::groom::{Curl, CurlShape, Followers, Groom, LockGroup, Selection, Sweep, Tint, View, Zone};
use crate::head::Head;
use crate::pigment::Pigment;
use crate::rng::{hash, Rng};
use crate::SAMPLES;

/// The largest root length offset (millimetres).
pub const ROOT_LENGTH_LIMIT_MM: f32 = 120.0;
/// The unit of recorded displacements: a hundredth of a millimetre.
pub const UNIT_M: f32 = 1.0e-5;
const REFIT_CLEARANCE: f32 = 0.0015;
/// The shortest part line an `Edit::Part` acts on (metres); a shorter stroke is a click, not a parting.
pub const PART_MIN: f32 = 0.002;

fn one() -> f32 {
    1.0
}

/// What edits that touch the character need: the head's distance field, the upper body's, and body capsules
/// (head frame).
#[derive(Debug, Clone, Copy, Default)]
pub struct Context<'a> {
    pub field: Option<&'a Field>,
    pub body: Option<&'a Field>,
    pub capsules: &'a [Capsule],
}

impl<'a> Context<'a> {
    pub fn of(head: &'a Head) -> Context<'a> {
        Context { field: Some(&head.whole), body: Some(&head.body), capsules: &head.capsules }
    }

    pub fn none() -> Context<'static> {
        Context { field: None, body: None, capsules: &[] }
    }
}

/// One guide's recorded sculpt: the first station that moved and each later station's displacement in
/// hundredths of a millimetre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Station {
    pub guide: u32,
    pub first: u32,
    pub deltas: Vec<[i32; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartMode {
    Spread,
    Close,
    Lift,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupMode {
    Set,
    Add,
    Remove,
    Delete,
}

/// The silhouette box fit: width and lower width as fractions, the rest in metres; 0 leaves the groom as it is.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Fit {
    #[serde(default)]
    pub width: f32,
    #[serde(default)]
    pub crown_height: f32,
    #[serde(default)]
    pub hanging_ends: f32,
    #[serde(default)]
    pub back_depth: f32,
    #[serde(default)]
    pub forehead_clearance: f32,
    #[serde(default)]
    pub lower_width: f32,
    #[serde(default)]
    pub extend_ends: f32,
    #[serde(default)]
    pub ends_forward: f32,
}

/// Every grooming edit as a record: replaying the records in order on the same grown groom gives the same groom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Edit {
    Sculpt { changes: Vec<Station> },
    Part { line: Vec<[f32; 3]>, mode: PartMode, amount: f32, width: f32 },
    Shape { path: Vec<[f32; 3]>, #[serde(default)] select: Selection, #[serde(default = "one")] strength: f32 },
    Cut { sweep: Sweep },
    Scissors { ends: Vec<[u32; 2]> },
    Trim { #[serde(default)] select: Selection, amount: f32 },
    Curl { #[serde(default)] select: Selection, curl: Curl, #[serde(default)] variance: f32, #[serde(default)] seed: u64 },
    Coil { #[serde(default)] select: Selection, curl: Curl, #[serde(default)] shape: CurlShape, #[serde(default)] variance: f32, #[serde(default)] seed: u64 },
    Tint { #[serde(default)] select: Selection, zone: Zone, colour: [f32; 3], amount: f32 },
    Untint { #[serde(default)] select: Selection, zone: Zone, amount: f32 },
    Pin { #[serde(default)] select: Selection, value: f32 },
    Hold { #[serde(default)] select: Selection, value: f32 },
    RootLength { offsets: Vec<[i32; 2]> },
    Refine {
        #[serde(default)]
        select: Selection,
        #[serde(default = "one")]
        thickness: f32,
        #[serde(default)]
        gather: f32,
        #[serde(default)]
        soften: f32,
        #[serde(default)]
        stagger: f32,
        #[serde(default)]
        stagger_mm: f32,
    },
    CutHeight { height: f32, #[serde(default)] tip_variation: f32, #[serde(default)] select: Selection, #[serde(default)] seed: u64 },
    Blend { other: Vec<Vec<[i32; 3]>>, t: f32, #[serde(default)] protect: Vec<String> },
    Fit { #[serde(default)] select: Selection, fit: Fit },
    Group { name: String, #[serde(default)] guides: Vec<u32>, mode: GroupMode },
    Followers { followers: Followers },
    Colour { pigment: Pigment, #[serde(default)] tip_lighten: f32, #[serde(default)] grey: f32 },
    /// Takes whole strands out: every guide `select` holds by half or more, with the hair it leads, and the single
    /// fibres in `strands` (their ids). Guides keep their numbers, so later records still mean the same hair; `undo`
    /// puts them back.
    Remove { #[serde(default)] select: Option<Selection>, #[serde(default)] strands: Vec<u32>, #[serde(default)] undo: bool },
    /// Makes hair longer by `amount` metres (shorter when negative), growing on from each tip the way the hair
    /// already bends; `droop` (0 to 1) lets the new hair turn down.
    Lengthen { #[serde(default)] select: Selection, amount: f32, #[serde(default)] droop: f32 },
}

fn zones(z: Zone) -> &'static [usize] {
    match z {
        Zone::Root => &[0],
        Zone::Mid => &[1],
        Zone::Tip => &[2],
        Zone::Accent => &[3],
        Zone::All => &[0, 1, 2, 3],
    }
}

fn guide_mut(groom: &mut Groom, i: u32) -> Result<&mut crate::groom::Guide, String> {
    let n = groom.guides.len();
    groom.guides.get_mut(i as usize).ok_or_else(|| format!("the edit names guide {i}, the groom has {n}"))
}

/// Pushes every station after the root out of the colliders, keeping each span's length.
pub fn refit(points: &mut [Vec3], ctx: &Context) {
    if ctx.field.is_none() && ctx.body.is_none() && ctx.capsules.is_empty() {
        return;
    }
    let spans: Vec<f32> = points.windows(2).map(|w| w[0].distance(w[1])).collect();
    for i in 1..points.len() {
        let mut q = points[i];
        for _ in 0..3 {
            let before = q;
            for f in [ctx.field, ctx.body].into_iter().flatten() {
                if let Some(d) = f.distance_within(q, REFIT_CLEARANCE).filter(|d| *d < REFIT_CLEARANCE) {
                    q += f.gradient(q) * (REFIT_CLEARANCE - d);
                }
            }
            for c in ctx.capsules {
                let (d, n) = c.distance(q);
                if d < REFIT_CLEARANCE {
                    q += n * (REFIT_CLEARANCE - d);
                }
            }
            if q == before {
                break;
            }
        }
        let dir = (q - points[i - 1]).try_normalize().unwrap_or(Vec3::NEG_Y);
        points[i] = points[i - 1] + dir * spans[i - 1];
    }
}

fn root_length(points: &[Vec3], offset: f32) -> Vec<Vec3> {
    let total = curve::length(points);
    if offset.abs() < 1e-6 || total <= 0.0 {
        return points.to_vec();
    }
    if offset > 0.0 {
        let d0 = (points[1] - points[0]).try_normalize().unwrap_or(Vec3::Y);
        let mut path = vec![points[0]];
        path.extend(points.iter().map(|p| *p + d0 * offset));
        curve::resample(&path, points.len())
    } else {
        let cut = (-offset).min(total - 0.001).max(0.0);
        let cum = curve::arc_lengths(points);
        let start = curve::at(points, &cum, cut);
        let mut path = vec![start];
        path.extend(points.iter().zip(&cum).filter(|(_, c)| **c > cut).map(|(p, _)| *p));
        let shift = points[0] - start;
        let moved: Vec<Vec3> = path.iter().map(|p| *p + shift).collect();
        curve::resample(&moved, points.len())
    }
}

fn rotate_chain(points: &[Vec3], axis: Vec3, angle: impl Fn(f32) -> f32) -> Vec<Vec3> {
    let n = points.len();
    let mut out = vec![points[0]];
    for i in 1..n {
        let t = i as f32 / (n - 1) as f32;
        let q = Quat::from_axis_angle(axis, angle(t));
        let prev = out[i - 1];
        out.push(prev + q * (points[i] - points[i - 1]));
    }
    out
}

fn nearest_on_line(line: &[Vec3], p: Vec3) -> (Vec3, Vec3) {
    let mut best = (f32::INFINITY, line[0], Vec3::Z);
    if line.len() == 1 {
        return (line[0], Vec3::Z);
    }
    for w in line.windows(2) {
        let ab = w[1] - w[0];
        let t = if ab.length_squared() > 0.0 { ((p - w[0]).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
        let q = w[0] + ab * t;
        let d = q.distance_squared(p);
        if d < best.0 {
            best = (d, q, ab.try_normalize().unwrap_or(Vec3::Z));
        }
    }
    (best.1, best.2)
}

/// Applies one edit record to `groom`.
pub fn apply(groom: &mut Groom, edit: &Edit, ctx: &Context) -> Result<(), String> {
    let centre = Vec3::from(groom.centre);
    match edit {
        Edit::Sculpt { changes } => {
            for c in changes {
                let g = guide_mut(groom, c.guide)?;
                let first = (c.first as usize).max(1);
                for (k, d) in c.deltas.iter().enumerate() {
                    if let Some(p) = g.points.get_mut(first + k) {
                        for a in 0..3 {
                            p[a] += d[a] as f32 * UNIT_M;
                        }
                    }
                }
            }
        }
        Edit::Part { line, mode, amount, width } => {
            let line: Vec<Vec3> = line.iter().map(|p| Vec3::from(*p)).collect();
            if curve::length(&line) < PART_MIN {
                return Ok(());
            }
            let width = width.max(1e-4);
            for g in groom.guides.iter_mut() {
                let pts = g.stations();
                let r = pts[0];
                let (q, e) = nearest_on_line(&line, r);
                let d = r.distance(q);
                if d > 3.0 * width {
                    continue;
                }
                let w = (-(d / width).powi(2)).exp();
                let n = (r - centre).try_normalize().unwrap_or(Vec3::Y);
                let side = {
                    let s = r - q;
                    let s = s - e * s.dot(e) - n * s.dot(n);
                    s.try_normalize().unwrap_or_else(|| e.cross(n).normalize_or_zero())
                };
                let axis = match mode {
                    PartMode::Spread => n.cross(side),
                    PartMode::Close => side.cross(n),
                    PartMode::Lift => {
                        let lie = (pts[pts.len() / 3] - r).try_normalize().unwrap_or(side);
                        lie.cross(n)
                    }
                };
                let Some(axis) = axis.try_normalize() else { continue };
                let a = amount.to_radians() * w;
                let moved = rotate_chain(&pts, axis, |t| a * (1.0 - 0.7 * t));
                g.set_stations(&moved);
            }
        }
        Edit::Shape { path, select, strength } => {
            if path.len() < 2 {
                return Ok(());
            }
            let path: Vec<Vec3> = path.iter().map(|p| Vec3::from(*p)).collect();
            let pcum = curve::arc_lengths(&path);
            let plen = *pcum.last().unwrap_or(&0.0);
            if plen <= 0.0 {
                return Ok(());
            }
            let weights = select.weights(groom);
            for (g, w) in groom.guides.iter_mut().zip(weights) {
                let w = w * strength;
                if w <= 0.0 {
                    continue;
                }
                let pts = g.stations();
                let cum = curve::arc_lengths(&pts);
                let len = *cum.last().unwrap_or(&0.0);
                if len <= 0.0 {
                    continue;
                }
                let k = len / plen;
                let moved: Vec<Vec3> = pts
                    .iter()
                    .zip(&cum)
                    .map(|(p, c)| {
                        let target = pts[0] + (curve::at(&path, &pcum, c / len * plen) - path[0]) * k;
                        p.lerp(target, w.min(1.0))
                    })
                    .collect();
                g.set_stations(&moved);
            }
        }
        Edit::Cut { sweep } => {
            for g in groom.guides.iter_mut() {
                let pts = curve::truncate(&g.stations(), g.end);
                if let Some(f) = sweep.first_inside(&pts) {
                    g.end = (g.end * f).max(0.02);
                }
            }
            groom.cuts.push(sweep.clone());
        }
        Edit::Scissors { ends } => {
            for [id, end] in ends {
                let v = (*end as f32 / 1000.0).clamp(0.02, 1.0);
                let e = groom.fibre_ends.entry(*id).or_insert(1.0);
                *e = e.min(v);
            }
        }
        Edit::Trim { select, amount } => {
            let weights = select.weights(groom);
            for (g, w) in groom.guides.iter_mut().zip(weights) {
                g.stagger = g.stagger.max(amount.clamp(0.0, 1.0) * w);
            }
        }
        Edit::Curl { select, curl, variance, seed } => {
            let weights = select.weights(groom);
            for (g, w) in groom.guides.iter_mut().zip(weights) {
                if w <= 0.0 {
                    continue;
                }
                let mut rng = Rng::derive(hash(*seed, 0xC1), g.lock as u64);
                let v = variance.clamp(0.0, 1.0);
                let lock = Curl { radius: curl.radius * (1.0 + 0.4 * v * rng.signed()), frequency: curl.frequency * (1.0 + 0.3 * v * rng.signed()), phase: curl.phase + v * rng.unit(), ramp: curl.ramp };
                g.curl = g.curl.mix(&lock, w);
            }
        }
        Edit::Coil { select, curl, shape, variance, seed } => {
            let weights = select.weights(groom);
            for (g, w) in groom.guides.iter_mut().zip(weights) {
                if w <= 0.0 {
                    continue;
                }
                let mut rng = Rng::derive(hash(*seed, 0xC1), g.lock as u64);
                let v = variance.clamp(0.0, 1.0);
                let lock = Curl { radius: curl.radius * (1.0 + 0.4 * v * rng.signed()), frequency: curl.frequency * (1.0 + 0.3 * v * rng.signed()), phase: curl.phase + v * rng.unit(), ramp: curl.ramp };
                let form = CurlShape { start: (shape.start + 0.08 * v * rng.signed()).clamp(0.0, 0.95), ..*shape };
                g.curl = g.curl.mix(&lock, w);
                g.shape = g.shape.mix(&form, w);
            }
        }
        Edit::Tint { select, zone, colour, amount } => {
            let weights = select.weights(groom);
            for (g, w) in groom.guides.iter_mut().zip(weights) {
                let a = (amount * w).clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                for z in zones(*zone) {
                    let old = g.tint[*z];
                    let weight = (old.weight + a).min(1.0);
                    let mixed = if old.weight <= 0.0 { *colour } else { [0, 1, 2].map(|k| old.colour[k] + (colour[k] - old.colour[k]) * (a / weight)) };
                    g.tint[*z] = Tint { colour: mixed, weight };
                }
            }
        }
        Edit::Untint { select, zone, amount } => {
            let weights = select.weights(groom);
            for (g, w) in groom.guides.iter_mut().zip(weights) {
                for z in zones(*zone) {
                    g.tint[*z].weight = (g.tint[*z].weight - amount * w).max(0.0);
                }
            }
        }
        Edit::Pin { select, value } => {
            let weights = select.weights(groom);
            for (g, w) in groom.guides.iter_mut().zip(weights) {
                g.pin = (g.pin + (value - g.pin) * w).clamp(0.0, 1.0);
            }
        }
        Edit::Hold { select, value } => {
            let weights = select.weights(groom);
            for (g, w) in groom.guides.iter_mut().zip(weights) {
                g.hold = (g.hold + (value - g.hold) * w).clamp(0.0, 1.0);
            }
        }
        Edit::RootLength { offsets } => {
            for [guide, hundredths] in offsets {
                let mm = (*hundredths as f32 / 100.0).clamp(-ROOT_LENGTH_LIMIT_MM, ROOT_LENGTH_LIMIT_MM);
                let g = guide_mut(groom, *guide as u32)?;
                let moved = root_length(&g.stations(), mm * 0.001);
                g.set_stations(&moved);
            }
        }
        Edit::CutHeight { height, tip_variation, select, seed } => {
            let weights = select.weights(groom);
            for (i, (g, w)) in groom.guides.iter_mut().zip(weights).enumerate() {
                if w <= 0.0 {
                    continue;
                }
                let v = (hash(*seed, i as u64) >> 40) as f32 / (1u64 << 24) as f32;
                let line = height - tip_variation.max(0.0) * v;
                let pts = curve::truncate(&g.stations(), g.end);
                let cum = curve::arc_lengths(&pts);
                let total = *cum.last().unwrap_or(&0.0);
                if total <= 0.0 {
                    continue;
                }
                if let Some(k) = (1..pts.len()).find(|k| pts[*k].y < line) {
                    let (a, b) = (pts[k - 1], pts[k]);
                    let f = if (a.y - b.y).abs() > 1e-9 { ((a.y - line) / (a.y - b.y)).clamp(0.0, 1.0) } else { 0.0 };
                    let at = (cum[k - 1] + (cum[k] - cum[k - 1]) * f) / total;
                    g.end = (g.end * (1.0 - w + w * at)).max(0.02);
                }
            }
        }
        Edit::Refine { select, thickness, gather, soften, stagger, stagger_mm } => {
            let weights = select.weights(groom);
            for (g, w) in groom.guides.iter_mut().zip(weights) {
                if w <= 0.0 {
                    continue;
                }
                g.thickness = (g.thickness * (1.0 + (thickness - 1.0) * w)).clamp(0.05, 5.0);
                g.gather = (g.gather + gather * w).clamp(-1.0, 1.0);
                let mm = if *stagger_mm > 0.0 { 0.001 * stagger_mm / (0.2 * g.length() * g.end).max(1e-4) } else { 0.0 };
                g.stagger = g.stagger.max(stagger.clamp(0.0, 1.0) * w).max((mm * w).clamp(0.0, 1.0));
                if *soften > 0.0 {
                    let mut pts = g.stations();
                    curve::soften(&mut pts, (soften * w).clamp(0.0, 1.0), 3);
                    g.set_stations(&pts);
                }
            }
        }
        Edit::Blend { other, t, protect } => {
            if other.len() != groom.guides.len() {
                return Err(format!("the blend's other version has {} guides, the groom has {}", other.len(), groom.guides.len()));
            }
            let protected: Vec<u32> = protect.iter().filter_map(|n| groom.group(n)).flat_map(|g| g.guides.iter().copied()).collect();
            let t = t.clamp(0.0, 1.0);
            for (i, (g, o)) in groom.guides.iter_mut().zip(other).enumerate() {
                if protected.contains(&(i as u32)) || o.len() != SAMPLES {
                    continue;
                }
                let root = g.root_point();
                let other_root = Vec3::from(o[0].map(|x| x as f32 * UNIT_M));
                let pts: Vec<Vec3> = g.stations().iter().zip(o).map(|(p, q)| p.lerp(Vec3::from(q.map(|x| x as f32 * UNIT_M)) - other_root + root, t)).collect();
                g.set_stations(&pts);
            }
        }
        Edit::Fit { select, fit } => {
            let weights = select.weights(groom);
            let ear_y = centre.y - 0.04;
            for (g, w) in groom.guides.iter_mut().zip(weights) {
                if w <= 0.0 {
                    continue;
                }
                let pts = g.stations();
                let n = pts.len();
                let (_, el) = {
                    let d = pts[0] - centre;
                    (d.x.atan2(d.z), d.y.atan2((d.x * d.x + d.z * d.z).sqrt()))
                };
                let crown = ((el.to_degrees() - 20.0) / 50.0).clamp(0.0, 1.0);
                let mut out: Vec<Vec3> = pts
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        if i == 0 {
                            return *p;
                        }
                        let t = i as f32 / (n - 1) as f32;
                        let mut q = *p;
                        let rel = q - centre;
                        let lower = if q.y < ear_y { fit.lower_width * t } else { 0.0 };
                        q.x = centre.x + rel.x * (1.0 + w * (fit.width * t.powf(0.8) + lower));
                        q.y += w * fit.crown_height * crown * (t / 0.3).min(1.0);
                        if t > 0.5 {
                            q.y -= w * fit.hanging_ends * ((t - 0.5) / 0.5).powi(2);
                        }
                        if rel.z < 0.0 {
                            q.z -= w * fit.back_depth * t;
                        } else if rel.y > -0.03 {
                            q.z += w * fit.forehead_clearance * (t / 0.2).min(1.0);
                        }
                        if t > 0.6 {
                            q.z += w * fit.ends_forward * ((t - 0.6) / 0.4).powi(2);
                        }
                        q
                    })
                    .collect();
                if fit.extend_ends.abs() > 0.0 {
                    let extra = fit.extend_ends * w;
                    if extra > 0.0 {
                        let tip = out[n - 1];
                        let d = (tip - out[n - 2]).try_normalize().unwrap_or(Vec3::NEG_Y);
                        let droop = (d + Vec3::NEG_Y * 0.5).normalize();
                        out.push(tip + droop * extra);
                        out = curve::resample(&out, n);
                    } else {
                        let len = curve::length(&out);
                        out = curve::truncate(&out, ((len + extra) / len.max(1e-6)).clamp(0.05, 1.0));
                    }
                }
                refit(&mut out, ctx);
                g.set_stations(&out);
            }
        }
        Edit::Group { name, guides, mode } => {
            let at = groom.groups.iter().position(|g| &g.name == name);
            match (mode, at) {
                (GroupMode::Set, Some(k)) => groom.groups[k].guides = guides.clone(),
                (GroupMode::Set | GroupMode::Add, None) => groom.groups.push(LockGroup { name: name.clone(), guides: guides.clone() }),
                (GroupMode::Add, Some(k)) => {
                    for g in guides {
                        if !groom.groups[k].guides.contains(g) {
                            groom.groups[k].guides.push(*g);
                        }
                    }
                }
                (GroupMode::Remove, Some(k)) => groom.groups[k].guides.retain(|g| !guides.contains(g)),
                (GroupMode::Delete, Some(k)) => {
                    groom.groups.remove(k);
                }
                (GroupMode::Remove | GroupMode::Delete, None) => {}
            }
        }
        Edit::Followers { followers } => groom.followers = *followers,
        Edit::Colour { pigment, tip_lighten, grey } => {
            groom.pigment = *pigment;
            groom.tip_lighten = *tip_lighten;
            groom.grey = *grey;
        }
        Edit::Remove { select, strands, undo } => {
            let held: Vec<u32> = select.as_ref().map(|s| s.weights(groom)).unwrap_or_default().iter().enumerate().filter(|(_, w)| **w >= 0.5).map(|(i, _)| i as u32).collect();
            if *undo {
                held.iter().for_each(|g| {
                    groom.gone.remove(g);
                });
                strands.iter().for_each(|s| {
                    groom.plucked.remove(s);
                });
            } else {
                groom.gone.extend(held);
                groom.plucked.extend(strands.iter().copied());
            }
        }
        Edit::Lengthen { select, amount, droop } => {
            let weights = select.weights(groom);
            for (g, w) in groom.guides.iter_mut().zip(weights) {
                let extra = amount * w;
                if extra.abs() < 1e-6 {
                    continue;
                }
                let n = g.points.len();
                let mut pts = curve::truncate(&g.stations(), g.end);
                let len = curve::length(&pts);
                if len <= 1e-6 {
                    continue;
                }
                if extra > 0.0 {
                    grow_on(&mut pts, extra, droop.clamp(0.0, 1.0));
                    pts = curve::smooth_resample(&pts, n);
                    refit(&mut pts, ctx);
                } else {
                    pts = curve::resample(&curve::truncate(&pts, ((len + extra) / len).clamp(0.05, 1.0)), n);
                }
                g.end = 1.0;
                g.set_stations(&pts);
            }
        }
    }
    Ok(())
}

const GROW_STEP: f32 = 0.005;

/// Grows `pts` on from its tip by `extra`, turning as its last third turns and fading that turn out, so a long
/// extension runs straight rather than round in a ring.
fn grow_on(pts: &mut Vec<Vec3>, extra: f32, droop: f32) {
    let n = pts.len();
    let way = |a: usize, b: usize| (pts[b] - pts[a]).try_normalize().unwrap_or(Vec3::NEG_Y);
    let back = (n / 3).max(1).min(n - 1);
    let (from, to) = (way(n - 1 - back, n - back), way(n - 2, n - 1));
    let span: f32 = curve::length(&pts[n - 1 - back..]).max(1e-5);
    let (axis, angle) = Quat::from_rotation_arc(from, to).to_axis_angle();
    let steps = (extra / GROW_STEP).ceil().max(1.0) as usize;
    let step = extra / steps as f32;
    let mut dir = to;
    let mut at = pts[n - 1];
    for k in 0..steps {
        let fade = (-(k as f32 * step) / span).exp();
        dir = Quat::from_axis_angle(axis, (angle / span * step * fade).clamp(-0.35, 0.35)) * dir;
        dir = (dir + Vec3::NEG_Y * (droop * step / 0.03)).try_normalize().unwrap_or(dir);
        at += dir * step;
        pts.push(at);
    }
}

/// Replays `edits` in order on a copy of `base`.
pub fn replay(base: &Groom, edits: &[Edit], ctx: &Context) -> Result<Groom, String> {
    let mut g = base.clone();
    for e in edits {
        apply(&mut g, e, ctx)?;
    }
    Ok(g)
}

/// The sculpt record of one brush dab: stations within `radius_px` of `centre_px` in `view` move by `delta`
/// (head frame, metres) times the brush falloff (smooth, measured on screen) times the selection weight. Roots
/// never move.
pub fn sculpt(groom: &Groom, view: &View, centre_px: [f32; 2], radius_px: f32, delta: [f32; 3], select: &Selection) -> Edit {
    let c = Vec2::from(centre_px);
    let weights = select.weights(groom);
    let delta = Vec3::from(delta);
    let mut changes = Vec::new();
    for (i, (g, sw)) in groom.guides.iter().zip(weights).enumerate() {
        if sw <= 0.0 {
            continue;
        }
        let mut moved: Vec<(usize, [i32; 3])> = Vec::new();
        for (k, p) in g.points.iter().enumerate().skip(1) {
            let Some((px, _)) = view.project(Vec3::from(*p)) else { continue };
            let d = px.distance(c) / radius_px.max(1e-3);
            if d >= 1.0 {
                continue;
            }
            let f = (1.0 - d * d).powi(2) * sw;
            let q = (delta * f / UNIT_M).round();
            if q != Vec3::ZERO {
                moved.push((k, [q.x as i32, q.y as i32, q.z as i32]));
            }
        }
        if let Some(first) = moved.first().map(|m| m.0) {
            let last = moved.last().map_or(first, |m| m.0);
            let mut deltas = vec![[0; 3]; last - first + 1];
            for (k, d) in moved {
                deltas[k - first] = d;
            }
            changes.push(Station { guide: i as u32, first: first as u32, deltas });
        }
    }
    Edit::Sculpt { changes }
}

fn crossing(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> Option<f32> {
    let r = b - a;
    let s = d - c;
    let den = r.perp_dot(s);
    if den.abs() < 1e-9 {
        return None;
    }
    let t = (c - a).perp_dot(s) / den;
    let u = (c - a).perp_dot(r) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
}

fn first_crossing(view: &View, fibre: &[[f32; 3]], line: &[Vec2]) -> Option<(f32, f32)> {
    let pts: Vec<Vec3> = fibre.iter().map(|p| Vec3::from(*p)).collect();
    let cum = curve::arc_lengths(&pts);
    let total = *cum.last()?;
    let screen: Vec<Option<Vec2>> = pts.iter().map(|p| view.project(*p).map(|x| x.0)).collect();
    for k in 1..pts.len() {
        let (Some(a), Some(b)) = (screen[k - 1], screen[k]) else { continue };
        for w in line.windows(2) {
            if let Some(t) = crossing(a, b, w[0], w[1]) {
                let s = cum[k - 1] + (cum[k] - cum[k - 1]) * t;
                return Some((s, total));
            }
        }
    }
    None
}

/// The scissors record of a stroke: each fibre is projected to the screen and ends where it first crosses the
/// stroke; the record keeps each cut fibre's id and its new end in thousandths of its length.
pub fn scissors(fibres: &Fibres, view: &View, stroke: &[[f32; 2]]) -> Edit {
    let line: Vec<Vec2> = stroke.iter().map(|p| Vec2::from(*p)).collect();
    let mut ends = Vec::new();
    for i in 0..fibres.count() {
        if let Some((s, total)) = first_crossing(view, fibres.fibre(i), &line) {
            let base = fibres.end[i];
            let frac = (s / total.max(1e-9) * base).clamp(0.02, 1.0);
            ends.push([fibres.id[i], (frac * 1000.0).round() as u32]);
        }
    }
    Edit::Scissors { ends }
}

/// The root length record of a traced line: for each guide, the fibres of its lock that cross the line give the
/// median length to the crossing, and the guide's offset is that length minus its own (so its ends meet the
/// line), within 120 mm either way.
pub fn root_length_trace(groom: &Groom, fibres: &Fibres, view: &View, stroke: &[[f32; 2]]) -> Edit {
    let line: Vec<Vec2> = stroke.iter().map(|p| Vec2::from(*p)).collect();
    let mut per: Vec<Vec<f32>> = vec![Vec::new(); groom.guides.len()];
    for i in 0..fibres.count() {
        if let Some((s, _)) = first_crossing(view, fibres.fibre(i), &line) {
            if let Some(v) = per.get_mut(fibres.guide[i] as usize) {
                v.push(s);
            }
        }
    }
    let mut offsets = Vec::new();
    for (g, mut v) in per.into_iter().enumerate() {
        if v.is_empty() {
            continue;
        }
        v.sort_by(|a, b| a.total_cmp(b));
        let median = v[v.len() / 2];
        let own = groom.guides[g].length() * groom.guides[g].end;
        let mm = ((median - own) * 1000.0).clamp(-ROOT_LENGTH_LIMIT_MM, ROOT_LENGTH_LIMIT_MM);
        offsets.push([g as i32, (mm * 100.0).round() as i32]);
    }
    Edit::RootLength { offsets }
}

/// The range an `Edit::CutHeight` can use (head frame, metres): from the lowest guide end, where a cut does
/// nothing, up to the highest root, above which every guide would be cut to its shortest.
pub fn cut_bounds(groom: &Groom) -> (f32, f32) {
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for g in &groom.guides {
        let pts = curve::truncate(&g.stations(), g.end);
        if let (Some(r), Some(t)) = (pts.first(), pts.last()) {
            lo = lo.min(t.y);
            hi = hi.max(r.y);
        }
    }
    if lo.is_finite() && hi.is_finite() {
        (lo, hi)
    } else {
        (0.0, 0.0)
    }
}

/// The groom's guide stations in hundredths of a millimetre, for a blend record.
pub fn snapshot(groom: &Groom) -> Vec<Vec<[i32; 3]>> {
    groom.guides.iter().map(|g| g.points.iter().map(|p| p.map(|x| (x / UNIT_M).round() as i32)).collect()).collect()
}
