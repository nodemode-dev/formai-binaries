use std::collections::BTreeSet;

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::crown::{crown, fdi, parse_fdi, template, ToothKind};
use crate::gum::{self, GumParams};
use crate::mesh::Mesh;
use crate::occlusion::{self, Occlusion};

const STEP: f32 = 0.1;
const CURVE_LENGTH: f32 = 90.0;
const UPPER_OFFSET: [f32; 8] = [1.0, 0.6, 0.7, 0.25, 0.1, 0.0, -0.3, -0.8];
const LOWER_OFFSET: [f32; 8] = [1.0, 1.0, 0.9, 0.3, 0.05, 0.0, 0.3, 0.8];

fn yes() -> bool {
    true
}

/// One tooth's parameters in millimetres and degrees. `width` is the contact (mesiodistal) width, `height` the
/// exposed crown height above the gum, `depth` the buccolingual depth, `offset` the shift of the crown along the
/// bite normal toward the other arch. `torque` tips the crown top toward the lip or cheek, `tip` toward the midline,
/// `rotation` turns it about its long axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToothParams {
    pub id: u8,
    #[serde(default = "yes")]
    pub present: bool,
    pub width: f32,
    pub height: f32,
    pub depth: f32,
    #[serde(default)]
    pub offset: f32,
    #[serde(default)]
    pub torque: f32,
    #[serde(default)]
    pub tip: f32,
    #[serde(default)]
    pub rotation: f32,
}

impl ToothParams {
    /// The defaults of the tooth with FDI number `id` from its crown template (third molars start absent).
    pub fn default_for(id: u8) -> Option<ToothParams> {
        let (upper, _, kind) = parse_fdi(id)?;
        let t = template(upper, kind)?;
        let offset = if upper { UPPER_OFFSET } else { LOWER_OFFSET }[kind as usize];
        Some(ToothParams { id, present: kind != ToothKind::Molar3, width: t.width, height: t.exposed, depth: t.depth, offset, torque: t.torque, tip: t.tip, rotation: 0.0 })
    }
}

/// The upper arch's occlusal centre line in the bite plane: a superelliptic front (`exponent` 2 is an ellipse,
/// higher is squarer) from the incisal point out to `half_width` at `depth` behind it, then straight back,
/// `divergence` degrees outward.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ArchForm {
    pub half_width: f32,
    pub depth: f32,
    pub exponent: f32,
    pub divergence: f32,
}

impl Default for ArchForm {
    fn default() -> Self {
        ArchForm { half_width: 22.5, depth: 20.0, exponent: 2.3, divergence: 3.0 }
    }
}

/// Everything that shapes a dentition. The lower arch's centre line is the upper one moved inward by `overjet` at
/// the incisors and `posterior_offset` at the molars, then forward by `lower_forward`. The lower arch is built
/// `gap` mm open and, with `seat`, closed onto the upper by the exact occlusion contact; with `settle` above 0,
/// each lower tooth then rises on its own to its first contact where that is within `settle` mm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeethParams {
    #[serde(default)]
    pub arch: ArchForm,
    pub overjet: f32,
    pub posterior_offset: f32,
    #[serde(default)]
    pub lower_forward: f32,
    #[serde(default)]
    pub midline_gap: f32,
    pub gap: f32,
    #[serde(default = "yes")]
    pub seat: bool,
    #[serde(default)]
    pub settle: f32,
    pub segments: u32,
    #[serde(default)]
    pub gum: GumParams,
    pub teeth: Vec<ToothParams>,
}

impl Default for TeethParams {
    fn default() -> Self {
        let mut teeth = Vec::new();
        for q in 1..=4u8 {
            for p in 1..=8u8 {
                if let Some(t) = ToothParams::default_for(q * 10 + p) {
                    teeth.push(t);
                }
            }
        }
        TeethParams { arch: ArchForm::default(), overjet: 3.0, posterior_offset: 2.4, lower_forward: 0.0, midline_gap: 0.0, gap: 3.0, seat: true, settle: 0.6, segments: 40, gum: GumParams::default(), teeth }
    }
}

impl TeethParams {
    pub fn tooth(&self, id: u8) -> Option<&ToothParams> {
        self.teeth.iter().find(|t| t.id == id)
    }

    pub fn tooth_mut(&mut self, id: u8) -> Option<&mut ToothParams> {
        self.teeth.iter_mut().find(|t| t.id == id)
    }
}

/// A built tooth in the mouth frame (millimetres). `level` runs from 0 at the occlusal reference to 1 at the gum
/// line (and on to about 1.35 on the hidden root stub). `axes` are its distal, outward and rootward directions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tooth {
    pub id: u8,
    pub kind: ToothKind,
    pub upper: bool,
    pub left: bool,
    pub mesh: Mesh,
    pub level: Vec<f32>,
    pub top: [f32; 3],
    pub axes: [[f32; 3]; 3],
    pub contacts: [[f32; 3]; 2],
    pub cervix: Vec<[f32; 3]>,
    pub width: f32,
    pub height: f32,
}

/// The two arches: every present tooth, the gingival cuff of each arch (upper first) with its level per vertex (0
/// at the margin, 1 at the fold), the lift that seated the lower arch, the occlusion found there (after any
/// settle), and the left halves of both arches' centre lines in the bite plane as (x, z), upper first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dentition {
    pub teeth: Vec<Tooth>,
    pub gums: [Mesh; 2],
    pub gum_level: [Vec<f32>; 2],
    pub lift: f32,
    pub occlusion: Option<Occlusion>,
    pub curves: [Vec<[f32; 2]>; 2],
}

impl Tooth {
    fn raise(&mut self, dy: f32) {
        self.mesh.translate(Vec3::new(0.0, dy, 0.0));
        self.top[1] += dy;
        for c in self.contacts.iter_mut().chain(self.cervix.iter_mut()) {
            c[1] += dy;
        }
    }
}

pub(crate) fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn resample(points: &[Vec2], step: f32) -> Vec<Vec2> {
    let mut out = vec![points[0]];
    let mut carry = 0.0;
    for w in points.windows(2) {
        let seg = w[1] - w[0];
        let len = seg.length();
        let mut at = step - carry;
        while at <= len {
            out.push(w[0] + seg * (at / len));
            at += step;
        }
        carry = len - (at - step);
    }
    out
}

/// The left half (x >= 0) of an arch's occlusal centre line from the midline back, every 0.1 mm.
pub fn upper_curve(form: &ArchForm) -> Vec<[f32; 2]> {
    curve(form).iter().map(|p| p.to_array()).collect()
}

fn curve(form: &ArchForm) -> Vec<Vec2> {
    let (w, d, p) = (form.half_width.max(5.0), form.depth.max(2.0), form.exponent.max(2.0));
    let e = 2.0 / p;
    let mut pts: Vec<Vec2> = (0..=2000)
        .map(|i| {
            let phi = std::f32::consts::FRAC_PI_2 * i as f32 / 2000.0;
            Vec2::new(w * phi.sin().max(0.0).powf(e), -d + d * phi.cos().max(0.0).powf(e))
        })
        .collect();
    let end = *pts.last().unwrap_or(&Vec2::ZERO);
    let dir = Vec2::new(form.divergence.to_radians().sin(), -form.divergence.to_radians().cos());
    for i in 1..=100 {
        pts.push(end + dir * (CURVE_LENGTH * i as f32 / 100.0));
    }
    resample(&pts, STEP)
}

fn inward(c: &[Vec2], i: usize) -> Vec2 {
    let a = c[i.saturating_sub(1)];
    let b = c[(i + 1).min(c.len() - 1)];
    let t = (b - a).normalize_or(Vec2::X);
    Vec2::new(t.y, -t.x)
}

fn lower_curve(upper: &[Vec2], p: &TeethParams) -> Vec<Vec2> {
    let moved: Vec<Vec2> = upper
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let s = i as f32 * STEP;
            let d = p.overjet + (p.posterior_offset - p.overjet) * smoothstep(6.0, 24.0, s);
            *q + inward(upper, i) * d
        })
        .collect();
    let mut out = resample(&moved, STEP);
    out[0].x = 0.0;
    for q in out.iter_mut() {
        q.y += p.lower_forward;
    }
    out
}

/// The point at chord distance `w` beyond `from` along the polyline, searching from segment `seg`.
fn march(c: &[Vec2], from: Vec2, mut seg: usize, w: f32) -> Option<(Vec2, usize)> {
    while seg + 1 < c.len() {
        let (a, b) = (c[seg], c[seg + 1]);
        if (b - from).length() >= w {
            let d = b - a;
            let f = a - from;
            let (qa, qb, qc) = (d.dot(d), 2.0 * f.dot(d), f.dot(f) - w * w);
            let disc = (qb * qb - 4.0 * qa * qc).max(0.0);
            let t = ((-qb + disc.sqrt()) / (2.0 * qa)).clamp(0.0, 1.0);
            return Some((a + d * t, seg));
        }
        seg += 1;
    }
    None
}

pub(crate) struct Slot {
    pub kind: ToothKind,
    pub mesial: Vec2,
    pub distal: Vec2,
    pub arc: [f32; 2],
}

/// The contact points of one quadrant along its curve, every tooth up to the last present one taking its width.
pub(crate) fn slots(c: &[Vec2], widths: &[(ToothKind, f32)], start: f32) -> Vec<Slot> {
    let mut out = Vec::new();
    let first = ((start / STEP) as usize).min(c.len() - 2);
    let mut at = c[first];
    let mut seg = first;
    let arc_of = |seg: usize, p: Vec2| seg as f32 * STEP + (p - c[seg]).length();
    for (kind, w) in widths {
        let Some((next, s)) = march(c, at, seg, *w) else { break };
        out.push(Slot { kind: *kind, mesial: at, distal: next, arc: [arc_of(seg, at), arc_of(s, next)] });
        at = next;
        seg = s;
    }
    out
}

pub(crate) struct Frame {
    pub origin: Vec3,
    pub u: Vec3,
    pub w: Vec3,
    pub h: Vec3,
}

fn frame(slot: &Slot, left: bool, upper: bool, t: &ToothParams, y_top: f32) -> Frame {
    let side = if left { 1.0 } else { -1.0 };
    let flip = |p: Vec2| Vec2::new(p.x * side, p.y);
    let (m, d) = (flip(slot.mesial), flip(slot.distal));
    let u2 = (d - m).normalize_or(Vec2::X);
    let w2 = if left { Vec2::new(-u2.y, u2.x) } else { Vec2::new(u2.y, -u2.x) };
    let c = (m + d) * 0.5;
    let mut u = Vec3::new(u2.x, 0.0, u2.y);
    let mut w = Vec3::new(w2.x, 0.0, w2.y);
    let mut h = if upper { Vec3::Y } else { Vec3::NEG_Y };
    let (st, ct) = t.torque.to_radians().sin_cos();
    (h, w) = (h * ct - w * st, w * ct + h * st);
    let (sp, cp) = t.tip.to_radians().sin_cos();
    (h, u) = (h * cp + u * sp, u * cp - h * sp);
    let (sr, cr) = t.rotation.to_radians().sin_cos();
    (u, w) = (u * cr + w * sr, w * cr - u * sr);
    Frame { origin: Vec3::new(c.x, y_top, c.y), u, w, h }
}

impl Frame {
    pub fn point(&self, p: Vec3) -> Vec3 {
        self.origin + self.u * p.x + self.w * p.y + self.h * p.z
    }
}

fn check(p: &TeethParams) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for t in &p.teeth {
        if parse_fdi(t.id).is_none() {
            return Err(format!("{} is not an FDI tooth number", t.id));
        }
        if !seen.insert(t.id) {
            return Err(format!("tooth {} is listed twice", t.id));
        }
        for (name, v, lo, hi) in [("width", t.width, 2.0, 16.0), ("height", t.height, 2.0, 16.0), ("depth", t.depth, 2.0, 16.0), ("offset", t.offset, -6.0, 6.0)] {
            if !(lo..=hi).contains(&v) {
                return Err(format!("tooth {} {name} {v} mm is outside {lo} to {hi}", t.id));
            }
        }
    }
    let a = &p.arch;
    if !(10.0..=40.0).contains(&a.half_width) || !(8.0..=40.0).contains(&a.depth) || !(2.0..=6.0).contains(&a.exponent) || !(-15.0..=20.0).contains(&a.divergence) {
        return Err("the arch form is outside its ranges (half width 10 to 40 mm, depth 8 to 40 mm, exponent 2 to 6, divergence -15 to 20 degrees)".into());
    }
    if !(0.0..=10.0).contains(&p.gap) || !(-2.0..=10.0).contains(&p.overjet) || !(-2.0..=8.0).contains(&p.posterior_offset) {
        return Err("gap, overjet or posterior offset is outside its range".into());
    }
    Ok(())
}

impl Dentition {
    /// Builds both arches from `p`: crowns from the templates placed along each arch by their contact widths, the
    /// gingival cuffs, and, with `p.seat`, the lower arch closed onto the upper by the exact occlusion contact.
    pub fn build(p: &TeethParams) -> Result<Dentition, String> {
        check(p)?;
        let upper = curve(&p.arch);
        let lower = lower_curve(&upper, p);
        let mut teeth = Vec::new();
        let mut arcs: Vec<(u8, [f32; 2])> = Vec::new();
        for (arch, c) in [(true, &upper), (false, &lower)] {
            for left in [false, true] {
                let row: Vec<(ToothKind, Option<&ToothParams>)> = ToothKind::ALL.iter().map(|k| (*k, p.tooth(fdi(arch, left, *k)))).collect();
                let last = row.iter().rposition(|(_, t)| t.is_some_and(|t| t.present));
                let Some(last) = last else { continue };
                let widths: Vec<(ToothKind, f32)> = row[..=last]
                    .iter()
                    .map(|(k, t)| (*k, t.map_or_else(|| template(arch, *k).map_or(7.0, |x| x.width), |t| t.width)))
                    .collect();
                for slot in slots(c, &widths, p.midline_gap * 0.5) {
                    let Some(t) = p.tooth(fdi(arch, left, slot.kind)).filter(|t| t.present) else { continue };
                    let Some(tpl) = template(arch, slot.kind) else { continue };
                    let y_top = if arch { -t.offset } else { -p.gap + t.offset };
                    let f = frame(&slot, left, arch, t, y_top);
                    let cr = crown(tpl, t.width, t.depth, t.height, p.segments as usize);
                    let mut mesh = Mesh { positions: cr.positions.iter().map(|q| f.point(*q).to_array()).collect(), normals: Vec::new(), indices: cr.indices.clone() };
                    mesh.orient_outward();
                    mesh.compute_normals();
                    let side = if left { 1.0 } else { -1.0 };
                    let at = |q: Vec2| [q.x * side, y_top, q.y];
                    let cervix: Vec<[f32; 3]> = cr.cervix.iter().map(|q| f.point(*q).to_array()).collect();
                    arcs.push((t.id, [slot.arc[0] * side, slot.arc[1] * side]));
                    teeth.push(Tooth {
                        id: t.id,
                        kind: slot.kind,
                        upper: arch,
                        left,
                        mesh,
                        level: cr.level,
                        top: f.origin.to_array(),
                        axes: [f.u.to_array(), f.w.to_array(), f.h.to_array()],
                        contacts: [at(slot.mesial), at(slot.distal)],
                        cervix,
                        width: t.width,
                        height: t.height,
                    });
                }
            }
        }
        if teeth.is_empty() {
            return Err("no tooth is present".into());
        }
        teeth.sort_by_key(|t| t.id);
        let mut d = Dentition {
            teeth,
            gums: [Mesh::default(), Mesh::default()],
            gum_level: [Vec::new(), Vec::new()],
            lift: 0.0,
            occlusion: None,
            curves: [upper.iter().map(|q| q.to_array()).collect(), lower.iter().map(|q| q.to_array()).collect()],
        };
        if p.seat {
            if let Some(o) = occlusion::contact(&d) {
                d.move_lower(o.lift);
            }
            if p.settle > 0.0 {
                d.settle(p.settle);
            }
            d.occlusion = occlusion::contact(&d);
        }
        let placed = |arch: bool| -> Vec<gum::Placed> {
            d.teeth
                .iter()
                .filter(|t| t.upper == arch)
                .filter_map(|t| {
                    let arc = arcs.iter().find(|a| a.0 == t.id)?.1;
                    Some(gum::Placed {
                        kind: t.kind,
                        center: Vec2::new(t.top[0], t.top[2]),
                        u: Vec2::new(t.axes[0][0], t.axes[0][2]).normalize_or(Vec2::X),
                        half_width: t.width * 0.5,
                        height: t.height,
                        cervix: t.cervix.iter().map(|q| Vec3::from(*q)).collect(),
                        arc,
                    })
                })
                .collect()
        };
        let (ug, ul) = gum::build(&upper, &placed(true), true, &p.gum);
        let (lg, ll) = gum::build(&lower, &placed(false), false, &p.gum);
        d.gums = [ug, lg];
        d.gum_level = [ul, ll];
        Ok(d)
    }

    /// Lifts each lower tooth on its own along the bite normal to its first contact with the upper arch, where that
    /// is no more than `limit` millimetres, so every tooth that nearly meets its antagonists meets them.
    pub fn settle(&mut self, limit: f32) {
        let upper: Vec<(u8, Mesh)> = self.teeth.iter().filter(|t| t.upper).map(|t| (t.id, t.mesh.clone())).collect();
        let up: Vec<(u8, &Mesh)> = upper.iter().map(|(i, m)| (*i, m)).collect();
        for t in self.teeth.iter_mut().filter(|t| !t.upper) {
            let Some(o) = occlusion::contact_meshes(&up, &[(t.id, &t.mesh)], None, 0.0) else { continue };
            if o.lift > 0.0 && o.lift <= limit {
                t.raise(o.lift);
            }
        }
    }

    /// Moves the lower arch (teeth and cuff) along the bite normal by `dy` millimetres.
    pub fn move_lower(&mut self, dy: f32) {
        for t in self.teeth.iter_mut().filter(|t| !t.upper) {
            t.raise(dy);
        }
        self.gums[1].translate(Vec3::new(0.0, dy, 0.0));
        self.lift += dy;
    }

    pub fn tooth(&self, id: u8) -> Option<&Tooth> {
        self.teeth.iter().find(|t| t.id == id)
    }

    /// How far the exposed upper crowns reach ahead of the incisal point (millimetres along z), for
    /// `PlacementParams::labial_reach`.
    pub fn labial_reach(&self) -> f32 {
        self.teeth
            .iter()
            .filter(|t| t.upper)
            .flat_map(|t| t.mesh.positions.iter().zip(&t.level).filter(|(_, l)| **l <= 1.0).map(|(p, _)| p[2]))
            .fold(0.0, f32::max)
    }

    /// One arch, its teeth and its cuff, as one mesh (for a renderer that draws an arch as one object).
    pub fn arch_mesh(&self, upper: bool) -> Mesh {
        let mut m = Mesh::default();
        for t in self.teeth.iter().filter(|t| t.upper == upper) {
            m.append(&t.mesh);
        }
        m.append(&self.gums[usize::from(!upper)]);
        m
    }
}
