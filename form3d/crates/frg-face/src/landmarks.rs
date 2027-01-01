use std::collections::HashMap;

use frg_core::Document;
use glam::Vec3;
use serde_json::{json, Value};

use crate::geom::mesh_world;
use crate::parts::{classify, scan, zone};
use crate::state::{head_region, set_landmarks, state, store, Landmark, LANDMARKS};

struct Profile {
    y0: f32,
    h: f32,
    z: Vec<f32>,
}

impl Profile {
    fn new(slab: &[Vec3], wide: &[Vec3], h: f32) -> Option<Profile> {
        let y0 = slab.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let y1 = slab.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        if !y0.is_finite() || y1 <= y0 || h <= 0.0 {
            return None;
        }
        let n = ((y1 - y0) / h) as usize + 1;
        let mut z = vec![f32::NAN; n];
        let mut count = vec![0u32; n];
        for p in slab {
            let b = ((p.y - y0) / h) as usize;
            count[b] += 1;
            if z[b].is_nan() || p.z > z[b] {
                z[b] = p.z;
            }
        }
        for p in wide {
            let b = ((p.y - y0) / h).floor();
            if b >= 0.0 && (b as usize) < n && count[b as usize] < 3 {
                let b = b as usize;
                if z[b].is_nan() || p.z > z[b] {
                    z[b] = p.z;
                }
            }
        }
        for i in 0..n {
            if z[i].is_nan() {
                let lo = (0..i).rev().find(|k| !z[*k].is_nan());
                let hi = (i + 1..n).find(|k| !z[*k].is_nan());
                z[i] = match (lo, hi) {
                    (Some(a), Some(b)) => z[a] + (z[b] - z[a]) * (i - a) as f32 / (b - a) as f32,
                    (Some(a), None) => z[a],
                    (None, Some(b)) => z[b],
                    _ => 0.0,
                };
            }
        }
        let sm: Vec<f32> = (0..n).map(|i| (z[i.saturating_sub(1)] + 2.0 * z[i] + z[(i + 1).min(n - 1)]) / 4.0).collect();
        Some(Profile { y0, h, z: sm })
    }

    fn y_of(&self, i: usize) -> f32 {
        self.y0 + (i as f32 + 0.5) * self.h
    }

    fn range(&self, lo: f32, hi: f32) -> std::ops::Range<usize> {
        let a = (((lo.min(hi) - self.y0) / self.h).floor().max(0.0)) as usize;
        let b = ((((lo.max(hi) - self.y0) / self.h).ceil()).max(0.0) as usize).min(self.z.len());
        a.min(b)..b
    }

    fn arg(&self, lo: f32, hi: f32, max: bool) -> Option<(f32, f32)> {
        let r = self.range(lo, hi);
        let mut best: Option<(usize, f32)> = None;
        for i in r {
            let z = self.z[i];
            if best.is_none_or(|(_, b)| if max { z > b } else { z < b }) {
                best = Some((i, z));
            }
        }
        best.map(|(i, z)| (self.y_of(i), z))
    }

    fn at(&self, y: f32) -> f32 {
        let i = (((y - self.y0) / self.h) as isize).clamp(0, self.z.len() as isize - 1) as usize;
        self.z[i]
    }
}

fn rim_of(pts: &[Vec3], x0: f32, half: f32, seam_y: f32, ipd: f32, maxz: f32) -> f32 {
    let z = [1.0f32, -1.0].iter().filter_map(|s| front(pts, x0 + s * half, seam_y, 0.1 * ipd)).fold(f32::NEG_INFINITY, f32::max);
    if z.is_finite() {
        z
    } else {
        maxz
    }
}

fn behind(z: f32, rim: f32, ipd: f32) -> f32 {
    if z < rim - 0.3 * ipd {
        rim
    } else {
        z
    }
}

fn front(pts: &[Vec3], x: f32, y: f32, rad: f32) -> Option<f32> {
    for k in 1..=5 {
        let r2 = (rad * k as f32).powi(2);
        let z = pts.iter().filter(|p| (p.x - x).powi(2) + (p.y - y).powi(2) <= r2).map(|p| p.z).fold(f32::NEG_INFINITY, f32::max);
        if z.is_finite() {
            return Some(z);
        }
    }
    None
}

fn extreme(pts: &[Vec3], left: bool, mut keep: impl FnMut(&Vec3) -> bool) -> Option<Vec3> {
    let mut best: Option<Vec3> = None;
    for p in pts.iter().filter(|p| (p.x >= 0.0) == left && keep(p)) {
        if best.is_none_or(|b| p.x.abs() > b.x.abs()) {
            best = Some(*p);
        }
    }
    best
}

pub type Found = Vec<(String, [f32; 3], f32)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stylized {
    Auto,
    Off,
    Force,
}

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub stylized: Stylized,
    pub min_confidence: f32,
}

impl Default for Options {
    fn default() -> Self {
        Options { stylized: Stylized::Auto, min_confidence: 0.3 }
    }
}

struct Styl {
    seam_y: f32,
    half: f32,
    up_y: f32,
    lo_y: f32,
    tip_y: f32,
    base_y: f32,
    chin_y: f32,
    source: &'static str,
    confidence: f32,
    lips: bool,
    nose_deviation: f32,
    nose_flagged: bool,
}

#[allow(clippy::too_many_arguments)]
fn stylized(doc: &Document, z: &crate::parts::Zone, pts: &[Vec3], prof: &Profile, x0: f32, eye_y: f32, ipd: f32, nose: Option<f32>) -> Styl {
    let mut ys: Vec<f32> = pts.iter().map(|p| p.y).collect();
    ys.sort_by(f32::total_cmp);
    let bottom = ys[(ys.len() as f32 * 0.02) as usize];
    let h = (eye_y - bottom).max(1e-4);
    let (mut lo_x, mut hi_x) = (f32::INFINITY, f32::NEG_INFINITY);
    for p in pts {
        lo_x = lo_x.min(p.x);
        hi_x = hi_x.max(p.x);
    }
    let width = hi_x - lo_x;
    let cue = scan(doc, z).into_iter().find(|c| {
        let named = ["mouth", "lip", "teeth", "tooth", "tongue"].iter().any(|w| c.label.contains(w));
        named && c.count >= 8 && (c.centroid.x - x0).abs() <= 0.3 * width && c.centroid.y < eye_y && c.centroid.y > bottom - 0.1 * h
    });
    let (seam_y, half, mut lo_y, mut up_y, source, mut confidence, mut lips) = match cue {
        Some(c) => {
            let lip_word = c.label.contains("lip") || c.label.contains("mouth");
            ((c.min.y + c.max.y) * 0.5, ((c.max.x - c.min.x) * 0.5).max(0.1 * ipd), c.min.y, c.max.y, "material", 0.85, lip_word)
        }
        None => {
            let top = ys[ys.len() - 1];
            let by_height = eye_y - 0.58 * h;
            let by_canon = eye_y - 0.4 * (top - eye_y).max(0.0);
            let seam = if top > eye_y { 0.5 * (by_height + by_canon) } else { by_height };
            let (mut a, mut b) = (f32::INFINITY, f32::NEG_INFINITY);
            for p in pts.iter().filter(|p| (p.y - seam).abs() <= 0.06 * h) {
                a = a.min(p.x);
                b = b.max(p.x);
            }
            let at_height = if b > a { b - a } else { width };
            let mouth_w = (0.8 * ipd).clamp(0.15 * at_height, 0.85 * at_height);
            (seam, 0.5 * mouth_w, seam - 0.03 * h, seam + 0.03 * h, "proportion", 0.5, false)
        }
    };
    if source == "proportion" {
        let band = prof.arg(seam_y - 0.35 * ipd, seam_y + 0.35 * ipd, true).map(|a| a.1);
        let floor = prof.arg(seam_y - 0.35 * ipd, seam_y + 0.35 * ipd, false).map(|a| a.1);
        if let (Some(a), Some(b)) = (band, floor) {
            lips = a - b >= 0.06 * ipd;
        }
        if lips {
            up_y = seam_y + 0.08 * h;
            lo_y = seam_y - 0.08 * h;
        }
    }
    let nose_y = nose.unwrap_or((eye_y + seam_y) * 0.5);
    let deviation = (nose_y - (eye_y + seam_y) * 0.5).abs() / ipd;
    let flagged = nose.is_some() && deviation > 0.5;
    if flagged {
        confidence *= 0.6;
    }
    let chin_y = (bottom + 0.02 * h).min(seam_y - 0.8 * (eye_y - seam_y));
    Styl { seam_y, half, up_y, lo_y, tip_y: nose_y, base_y: nose_y - 0.12 * h, chin_y, source, confidence, lips, nose_deviation: deviation, nose_flagged: flagged }
}

const SLIT_LIP: f32 = 0.15;
const SLIT_CHIN: f32 = 0.75;
const SLIT_REACH: f32 = 1.4;

fn slit(doc: &Document, region: &crate::state::HeadRegion, hy: f32, x0: f32, ipd: f32, tip_y: f32) -> Option<(f32, f32, f32)> {
    let mut cand: Vec<(Vec3, Vec3)> = Vec::new();
    for part in state(doc).parts.iter().filter(|p| p.role == "skin") {
        let Some(k) = region.meshes.iter().position(|m| *m == part.mesh) else { continue };
        let mesh = &doc.meshes[part.mesh];
        let w = mesh_world(doc, part.mesh);
        for (v, p) in w.iter().enumerate() {
            let Some(n) = mesh.normals.get(v) else { continue };
            if !(region.masks[k][v] || p.y >= hy) || (p.x - x0).abs() > 0.35 * ipd || p.y > tip_y - 0.15 * ipd || p.y < tip_y - 1.2 * ipd {
                continue;
            }
            cand.push((*p, Vec3::from(*n)));
        }
    }
    let mut hits: Vec<Vec3> = Vec::new();
    for i in 0..cand.len() {
        for j in i + 1..cand.len() {
            if cand[i].0.distance(cand[j].0) < 0.01 * ipd && cand[i].1.dot(cand[j].1) < -0.3 {
                hits.push((cand[i].0 + cand[j].0) * 0.5);
            }
        }
    }
    if hits.len() < 6 {
        return None;
    }
    let mut ys: Vec<f32> = hits.iter().map(|p| p.y).collect();
    ys.sort_by(f32::total_cmp);
    let med = ys[ys.len() / 2];
    let kept: Vec<Vec3> = hits.into_iter().filter(|p| (p.y - med).abs() <= 0.03 * ipd).collect();
    let span = kept.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max) - kept.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
    if kept.len() < 6 || span < 0.3 * ipd {
        return None;
    }
    let mid: Vec<f32> = kept.iter().filter(|p| (p.x - x0).abs() <= 0.12 * ipd).map(|p| p.z).collect();
    let pool: Vec<f32> = if mid.is_empty() { kept.iter().map(|p| p.z).collect() } else { mid };
    let y = kept.iter().map(|p| p.y).sum::<f32>() / kept.len() as f32;
    let reach = kept.iter().map(|p| (p.x - x0).abs()).fold(0.0f32, f32::max);
    Some((y, pool.iter().sum::<f32>() / pool.len() as f32, reach))
}

pub fn geometric(doc: &Document) -> Result<(Found, Value), String> {
    geometric_with(doc, &Options::default())
}

pub fn geometric_with(doc: &Document, opts: &Options) -> Result<(Found, Value), String> {
    let region = head_region(doc).ok_or("no face skin part is set: run face.parts first")?;
    let hy = zone(doc).map_or(f32::INFINITY, |z| z.hy);
    let mut skin: Vec<Vec3> = Vec::new();
    for part in state(doc).parts.iter().filter(|p| p.role == "skin") {
        let Some(k) = region.meshes.iter().position(|m| *m == part.mesh) else { continue };
        let ids = crate::state::components(&doc.meshes[part.mesh]);
        let w = mesh_world(doc, part.mesh);
        for (v, p) in w.iter().enumerate() {
            if part.component.is_some_and(|c| ids[v] as usize != c) || ids[v] == u32::MAX {
                continue;
            }
            if region.masks[k][v] || p.y >= hy {
                skin.push(*p);
            }
        }
    }
    if skin.len() < 200 {
        return Err("the face skin has too few vertices".into());
    }
    let s = state(doc);
    let z = zone(doc).ok_or("the model has no geometry")?;
    let mut cover: Vec<Vec3> = Vec::new();
    let mut bare: Vec<Vec3> = Vec::new();
    let mut meshes: HashMap<usize, (Vec<u32>, Vec<Vec3>)> = HashMap::new();
    for part in s.parts.iter().filter(|p| p.role == "skin" || p.role == "hair") {
        let (ids, w) = meshes.entry(part.mesh).or_insert_with(|| (crate::state::components(&doc.meshes[part.mesh]), mesh_world(doc, part.mesh)));
        let found = w.iter().enumerate().filter(|(v, _)| part.component.is_none_or(|c| ids[*v] as usize == c)).map(|(_, p)| *p);
        if part.role == "skin" {
            let kept: Vec<Vec3> = found.collect();
            bare.extend(kept.iter().copied());
            cover.extend(kept);
        } else {
            cover.extend(found);
        }
    }
    let comps = classify(doc, &z, scan(doc, &z));
    let mut eye_l: Option<(Vec3, f32)> = None;
    let mut eye_r: Option<(Vec3, f32)> = None;
    for p in s.parts.iter() {
        if let Some(c) = comps.iter().find(|c| c.mesh == p.mesh && Some(c.comp) == p.component) {
            if p.role == "eyeball_l" {
                eye_l = Some((c.centre, c.radius));
            } else if p.role == "eyeball_r" {
                eye_r = Some((c.centre, c.radius));
            }
        }
    }
    let head_pts: Vec<Vec3> = skin.iter().copied().filter(|p| p.y >= z.hy - 0.1 * z.s).collect();
    let use_pts = if head_pts.len() > 100 { &head_pts } else { &skin };
    let (mut minx, mut maxx, mut minz, mut maxz) = (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY);
    for p in use_pts {
        minx = minx.min(p.x);
        maxx = maxx.max(p.x);
        minz = minz.min(p.z);
        maxz = maxz.max(p.z);
    }
    let width = maxx - minx;
    let top_skin = use_pts.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
    let top_cover = cover.iter().map(|p| p.y).fold(top_skin, f32::max);
    let mut x0 = (minx + maxx) * 0.5;
    let have_eyes = eye_l.is_some() && eye_r.is_some();
    if let (Some((a, _)), Some((b, _))) = (eye_l, eye_r) {
        x0 = (a.x + b.x) * 0.5;
    }
    let ipd = match (eye_l, eye_r) {
        (Some((a, _)), Some((b, _))) => (a.x - b.x).abs(),
        _ => 0.40 * width,
    };
    let slab_of = |ipd: f32| -> Vec<Vec3> { use_pts.iter().copied().filter(|p| (p.x - x0).abs() <= 0.12 * ipd).collect() };
    let mut slab = slab_of(ipd);
    if slab.len() < 20 {
        let w = slab_of(ipd * 2.0);
        slab = w;
    }
    let prof = Profile::new(&slab, &[], ipd / 40.0).ok_or("the face has no midline profile")?;
    let hh = 1.55 * width;
    let (eye_y, rad) = match (eye_l, eye_r) {
        (Some((a, ra)), Some((b, rb))) => ((a.y + b.y) * 0.5, (ra + rb) * 0.5),
        _ => {
            match prof.arg(top_skin - 0.78 * hh, top_skin - 0.40 * hh, true) {
                Some((tip_y, _)) => (tip_y + 0.62 * ipd, 0.19 * ipd),
                None if matches!(opts.stylized, Stylized::Force) => {
                    let low = use_pts.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
                    (low + 0.55 * (top_skin - low), 0.19 * ipd)
                }
                None => return Err("no nose found".into()),
            }
        }
    };
    let (tip_y, tip_z) = match prof.arg(eye_y - 1.0 * ipd, eye_y - 0.2 * ipd, true) {
        Some(t) => t,
        None if matches!(opts.stylized, Stylized::Force) => (eye_y - 0.5 * ipd, maxz),
        None => return Err("no nose tip found".into()),
    };
    let slit_at = slit(doc, &region, hy, x0, ipd, tip_y);
    let base_lo = slit_at.map_or(tip_y - 0.32 * ipd, |s| (tip_y - 0.32 * ipd).max(s.0 + 0.1 * ipd).min(tip_y - 0.12 * ipd));
    let (base_y, base_z) = prof.arg(base_lo, tip_y - 0.08 * ipd, false).unwrap_or((tip_y - 0.3 * ipd, tip_z));
    let relief = tip_z - base_z;
    let use_styl = match opts.stylized {
        Stylized::Force => true,
        Stylized::Off => false,
        Stylized::Auto => (!have_eyes && !(0.1 * ipd..=0.6 * ipd).contains(&relief)) || relief < 0.05 * ipd,
    };
    if !use_styl && !have_eyes && !(0.1 * ipd..=0.6 * ipd).contains(&(tip_z - base_z)) {
        return Err(format!("this head has no face to find: no eyeball parts and the nose profile stands out {:.1} mm from its base (a face needs 10 to 60 percent of the eye distance, {:.1} to {:.1} mm)", (tip_z - base_z) * 1000.0 * doc.units.metres_per_unit, ipd * 100.0 * doc.units.metres_per_unit, ipd * 600.0 * doc.units.metres_per_unit));
    }
    let (up_y, up_z, lo_y, lo_z, seam_y, seam_z) = if let Some((sy, sz, _)) = slit_at {
        let (u, l) = (sy + SLIT_LIP * ipd, sy - SLIT_LIP * ipd);
        (u, sz, l, sz, sy, sz)
    } else {
        let (up_y, up_z) = prof.arg(base_y - 0.32 * ipd, base_y - 0.04 * ipd, true).unwrap_or((base_y - 0.25 * ipd, base_z));
        let (lo_y, lo_z) = prof.arg(up_y - 0.4 * ipd, up_y - 0.1 * ipd, true).unwrap_or((up_y - 0.3 * ipd, up_z));
        let (seam_y, seam_z) = prof.arg(lo_y + 0.0, up_y, false).unwrap_or(((up_y + lo_y) * 0.5, (up_z + lo_z) * 0.5));
        (up_y, up_z, lo_y, lo_z, seam_y, seam_z)
    };
    let low_slab: Vec<Vec3> = bare.iter().copied().filter(|p| (p.x - x0).abs() <= 0.12 * ipd && p.y >= eye_y - 2.8 * ipd && p.y <= eye_y + 0.5 * ipd).collect();
    let low_wide: Vec<Vec3> = bare.iter().copied().filter(|p| (p.x - x0).abs() <= 0.35 * ipd && p.y >= eye_y - 2.8 * ipd && p.y <= eye_y + 0.5 * ipd).collect();
    let low = Profile::new(&low_slab, &low_wide, ipd / 40.0).unwrap_or_else(|| Profile::new(&slab, &[], ipd / 40.0).expect("profile"));
    let neck_y = {
        let start = (((lo_y - low.y0) / low.h) as isize).clamp(0, low.z.len() as isize - 1) as usize;
        let floor = low.z[start] - 0.45 * ipd;
        (0..=start).rev().find(|i| low.z[*i] < floor).map_or(f32::NEG_INFINITY, |i| low.y_of(i) + low.h)
    };
    let sul_lo = (lo_y - 0.5 * ipd).max(neck_y).min(lo_y - 0.1 * ipd);
    let (sul_y, sul_z) = low.arg(sul_lo, lo_y - 0.05 * ipd, false).unwrap_or((lo_y - 0.25 * ipd, lo_z));
    let cf_lo = (sul_y - 0.8 * ipd).max(neck_y).min(sul_y - 0.05 * ipd - low.h);
    let (cf_y, cf_z) = low.arg(cf_lo, sul_y - 0.05 * ipd, true).unwrap_or((sul_y - 0.4 * ipd, sul_z));
    let mut at = low.range(cf_y - 1.5 * ipd, cf_y).end.saturating_sub(1);
    while at > 0 && low.y_of(at) > cf_y {
        at -= 1;
    }
    let floor_z = (cf_z - 0.25 * ipd).max(lo_z - 0.3 * ipd).max(tip_z - 0.55 * ipd);
    while at > 0 && low.z[at] >= floor_z && low.z[at - 1] >= low.z[at] - low.h {
        at -= 1;
    }
    if neck_y.is_finite() {
        at = at.max((((neck_y - low.y0) / low.h) as isize).clamp(0, low.z.len() as isize - 1) as usize);
    }
    if let Some((sy, sz, _)) = slit_at {
        if let Some(i) = low.range(sy - ipd, sy - 0.1 * ipd).find(|i| low.z[*i] >= sz - SLIT_CHIN * ipd) {
            at = i;
        }
    }
    let chin_y = low.y_of(at);
    let chin_p = Vec3::new(x0, chin_y, low.z[at]);
    let mut mouth_half = slit_at.map_or(0.40 * ipd, |s| (0.40 * ipd).max(SLIT_REACH * s.2));
    let mut mouth_conf = 0.7f32;
    let found_by = if slit_at.is_some() { "slit" } else { "profile" };
    let mut mouth = json!({"source": found_by, "lipsPresent": true, "confidence": 0.7, "needs_manual": false, "stylized": false});
    let (tip_y, tip_z, base_y, base_z, up_y, up_z, lo_y, lo_z, seam_y, seam_z, chin_p) = if use_styl {
        let st = stylized(doc, &z, use_pts, &prof, x0, eye_y, ipd, if relief >= 0.05 * ipd { Some(tip_y) } else { None });
        if st.confidence < opts.min_confidence {
            return Err(format!("mouth_manual: the mouth of this head could not be placed with enough confidence ({:.2}, needs {:.2}); place mouth_l, mouth_r and lip_lower_mid by hand with face.landmark.set", st.confidence, opts.min_confidence));
        }
        let rim = rim_of(use_pts, x0, st.half, st.seam_y, ipd, maxz);
        let zat = |y: f32, r: f32| behind(front(use_pts, x0, y, r).unwrap_or(maxz), rim, ipd);
        let (sz, uz, lz) = (zat(st.seam_y, 0.1 * ipd), zat(st.up_y, 0.1 * ipd), zat(st.lo_y, 0.1 * ipd));
        let (tz, bz) = (zat(st.tip_y, 0.1 * ipd), zat(st.base_y, 0.1 * ipd));
        mouth_half = st.half;
        mouth_conf = st.confidence;
        let corner = |sgn: f32| {
            let x = x0 + sgn * st.half;
            Vec3::new(x, st.seam_y, front(use_pts, x, st.seam_y, 0.1 * ipd).unwrap_or(maxz))
        };
        mouth = json!({
            "source": st.source,
            "lipsPresent": st.lips,
            "confidence": st.confidence,
            "needs_manual": false,
            "stylized": true,
            "placement": if st.source == "proportion" { "proportions" } else { "material" },
            "corners": [corner(1.0).to_array(), corner(-1.0).to_array()],
            "lower_mid": [x0, st.lo_y, lz],
            "width": st.half * 2.0,
            "nose_check": {"deviation_iod": st.nose_deviation, "flagged": st.nose_flagged},
        });
        (st.tip_y, tz, st.base_y, bz, st.up_y, uz, st.lo_y, lz, st.seam_y, sz, Vec3::new(x0, st.chin_y, zat(st.chin_y, 0.1 * ipd)))
    } else {
        (tip_y, tip_z, base_y, base_z, up_y, up_z, lo_y, lo_z, seam_y, seam_z, chin_p)
    };
    let surf = |x: f32, y: f32, r: f32| front(use_pts, x, y, r).unwrap_or(maxz);
    let nasion_y = eye_y + 0.05 * ipd;
    let nose_bridge_z = surf(x0, nasion_y, 0.08 * ipd);
    let mut out: Vec<(String, [f32; 3], f32)> = Vec::new();
    let mut put = |n: &str, p: Vec3, c: f32| out.push((n.to_string(), p.to_array(), c));
    let c_eye = if have_eyes { 0.9 } else { 0.45 };
    let c_prof = 0.7;
    let c_prop = 0.45;
    for (side, sgn, eye) in [("l", 1.0f32, eye_l), ("r", -1.0, eye_r)] {
        let (c, r) = match eye {
            Some((c, r)) => (c, r),
            None => {
                let ex = x0 + sgn * 0.5 * ipd;
                let sz = surf(ex, eye_y, 0.5 * rad);
                (Vec3::new(ex, eye_y, sz - 1.15 * rad), rad)
            }
        };
        let sz = |x: f32, y: f32| surf(x, y, 0.6 * r);
        let inner_x = c.x - sgn * 1.05 * r;
        let outer_x = c.x + sgn * 1.45 * r;
        put(&format!("eye_{side}_center"), c, c_eye);
        put(&format!("eye_{side}_inner"), Vec3::new(inner_x, c.y, sz(inner_x, c.y)), c_eye * 0.8);
        put(&format!("eye_{side}_outer"), Vec3::new(outer_x, c.y, sz(outer_x, c.y)), c_eye * 0.8);
        put(&format!("eye_{side}_upper"), Vec3::new(c.x, c.y + 0.55 * r, sz(c.x, c.y + 0.55 * r)), c_eye * 0.8);
        put(&format!("eye_{side}_lower"), Vec3::new(c.x, c.y - 0.5 * r, sz(c.x, c.y - 0.5 * r)), c_eye * 0.8);
        let by = c.y + 0.9 * r;
        for (name, x) in [("inner", inner_x + sgn * 0.1 * r), ("mid", c.x), ("outer", outer_x + sgn * 0.2 * r)] {
            put(&format!("brow_{side}_{name}"), Vec3::new(x, by, sz(x, by)), c_prop);
        }
        let ch = Vec3::new(x0 + sgn * 0.62 * ipd, eye_y - 0.4 * ipd, 0.0);
        put(&format!("cheek_{side}"), Vec3::new(ch.x, ch.y, surf(ch.x, ch.y, 0.15 * ipd)), c_prop);
        let nx = x0 + sgn * 0.24 * ipd;
        let ny = base_y + 0.3 * (tip_y - base_y);
        put(&format!("nostril_{side}"), Vec3::new(nx, ny, surf(nx, ny, 0.08 * ipd)), c_prop);
        let half = mouth_half;
        let c_mouth = if use_styl { mouth_conf } else { c_prop };
        put(&format!("mouth_{side}"), Vec3::new(x0 + sgn * half, seam_y, surf(x0 + sgn * half, seam_y, if slit_at.is_some() { 0.02 } else { 0.08 } * ipd)), c_mouth);
        let lx = x0 + sgn * 0.5 * half;
        let uy = seam_y + 0.35 * (up_y - seam_y);
        let ly = seam_y - 0.35 * (seam_y - lo_y);
        put(&format!("lip_upper_{side}"), Vec3::new(lx, uy, surf(lx, uy, 0.06 * ipd)), c_mouth);
        put(&format!("lip_lower_{side}"), Vec3::new(lx, ly, surf(lx, ly, 0.06 * ipd)), c_mouth);
        let ear = extreme(use_pts, sgn > 0.0, |p| p.y >= base_y - 0.1 * ipd && p.y <= eye_y + 0.1 * ipd && p.z <= maxz - 0.45 * (maxz - minz) && p.z >= maxz - 0.8 * (maxz - minz));
        if let Some(e) = ear {
            put(&format!("ear_{side}"), e, c_prop);
            put(&format!("jaw_pivot_{side}"), Vec3::new(e.x - sgn * 0.25 * ipd, e.y + 0.05 * ipd, e.z + 0.3 * ipd), c_prop);
        }
        let piv_z = ear.map_or(maxz - 0.7 * (maxz - minz), |e| e.z + 0.3 * ipd);
        let dz = (tip_z - piv_z).max(1e-4);
        let jaw = extreme(&skin, sgn > 0.0, |p| p.y >= seam_y - 0.2 * ipd && p.y <= seam_y && p.z >= piv_z + 0.45 * dz && p.z <= piv_z + 0.8 * dz);
        if let Some(j) = jaw {
            put(&format!("jaw_{side}"), j, c_prop);
        }
    }
    let c_nose = if use_styl { 0.4 } else { c_prof };
    put("nose_tip", Vec3::new(x0, tip_y, tip_z), c_nose);
    put("nose_base", Vec3::new(x0, base_y, base_z), c_nose);
    put("nose_bridge", Vec3::new(x0, nasion_y, nose_bridge_z), c_nose);
    put("mouth_center", Vec3::new(x0, seam_y, seam_z), mouth_conf);
    let uy = seam_y + 0.35 * (up_y - seam_y);
    let ly = seam_y - 0.35 * (seam_y - lo_y);
    let rim_z = rim_of(use_pts, x0, mouth_half, seam_y, ipd, maxz);
    let lip_z = |y: f32| if use_styl { behind(surf(x0, y, 0.06 * ipd), rim_z, ipd) } else { prof.at(y) };
    put("lip_upper_mid", Vec3::new(x0, uy, lip_z(uy)), mouth_conf);
    put("lip_lower_mid", Vec3::new(x0, ly, lip_z(ly)), mouth_conf);
    put("chin", chin_p, if use_styl { c_prop.min(mouth_conf) } else { c_prof });
    let fy = eye_y + 0.25 * ((top_skin - eye_y).max(0.0));
    put("forehead", Vec3::new(x0, fy, prof.at(fy)), c_prof);
    let top_p = cover.iter().copied().filter(|p| (p.x - x0).abs() <= 0.2 * ipd).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or(Vec3::new(x0, top_cover, minz + 0.5 * (maxz - minz)));
    put("head_top", top_p, c_prof);
    let have: Vec<String> = out.iter().map(|o| o.0.clone()).collect();
    let missing: Vec<&str> = LANDMARKS.iter().copied().filter(|n| !have.iter().any(|h| h == n)).collect();
    let report = json!({"mouth": mouth, "eyes": if have_eyes { "eyeball parts" } else { "proportions" }, "ipd": ipd, "midline_x": x0, "missing": missing, "nose_relief_mm": (tip_z - base_z) * 1000.0 * doc.units.metres_per_unit, "lip_groove_mm": (up_z.min(lo_z) - seam_z) * 1000.0 * doc.units.metres_per_unit, "chin_sulcus_mm": (cf_z - sul_z) * 1000.0 * doc.units.metres_per_unit});
    Ok((out, report))
}

pub fn apply_geometric(doc: &mut Document) -> Result<Value, String> {
    apply_with(doc, &Options::default())
}

pub fn apply_with(doc: &mut Document, opts: &Options) -> Result<Value, String> {
    let (pts, mut report) = geometric_with(doc, opts)?;
    let refs: Vec<(String, [f32; 3], f32, &str)> = pts.iter().map(|(n, p, c)| (n.clone(), *p, *c, "geometric")).collect();
    set_landmarks(doc, &refs);
    doc.dirty = true;
    let mut s = state(doc);
    if report["mouth"]["stylized"].as_bool() == Some(true) {
        s.mouth = Some(report["mouth"].clone());
        store(doc, &s);
    } else if s.mouth.is_some() {
        s.mouth = None;
        store(doc, &s);
    }
    report["landmarks"] = json!(s.landmarks.iter().map(|(k, v)| (k.clone(), json!({"p": v.p, "confidence": v.confidence, "source": v.source}))).collect::<serde_json::Map<String, Value>>());
    Ok(report)
}

pub fn set_one(doc: &mut Document, name: &str, p: [f32; 3], mirror: bool) -> Result<Value, String> {
    if !LANDMARKS.contains(&name) {
        return Err(format!("{name} is not a landmark name"));
    }
    if !p.iter().all(|x| x.is_finite()) {
        return Err("p must be three finite numbers".into());
    }
    let mut s = state(doc);
    s.landmarks.insert(name.to_string(), Landmark { p, confidence: 1.0, source: "user".into() });
    let mut moved = vec![name.to_string()];
    if mirror {
        if let Some(other) = mirror_name(name) {
            let x0 = midline(&s);
            s.landmarks.insert(other.clone(), Landmark { p: [2.0 * x0 - p[0], p[1], p[2]], confidence: 1.0, source: "user".into() });
            moved.push(other);
        }
    }
    store(doc, &s);
    doc.dirty = true;
    Ok(json!({"moved": moved}))
}

pub fn mirror_name(name: &str) -> Option<String> {
    let parts: Vec<&str> = name.split('_').collect();
    let at = parts.iter().position(|t| *t == "l" || *t == "r")?;
    let mut out: Vec<&str> = parts.clone();
    out[at] = if parts[at] == "l" { "r" } else { "l" };
    Some(out.join("_"))
}

pub fn midline(s: &crate::FaceState) -> f32 {
    let get = |n: &str| s.landmarks.get(n).map(|l| l.p[0]);
    match (get("eye_l_center"), get("eye_r_center")) {
        (Some(a), Some(b)) => (a + b) * 0.5,
        _ => ["nose_tip", "mouth_center", "chin"].iter().filter_map(|n| get(n)).next().unwrap_or(0.0),
    }
}
