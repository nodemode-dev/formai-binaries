use std::sync::{Arc, Mutex};

use frg_core::Document;
use frg_face::{head_region, state, FaceState};
use glam::{Mat3, Vec3};

use crate::fit::{default_steps, nricp, similarity, Input};
use crate::geom::{adjacency, tri_normals, vertex_normals, TriGrid};
use crate::regions::{landmark, mirror_map, Frame};
use crate::template::template;

pub const FIT_LANDMARKS: &[&str] = &[
    "brow_l_inner",
    "brow_l_mid",
    "brow_l_outer",
    "brow_r_inner",
    "brow_r_mid",
    "brow_r_outer",
    "eye_l_inner",
    "eye_l_outer",
    "eye_l_upper",
    "eye_l_lower",
    "eye_r_inner",
    "eye_r_outer",
    "eye_r_upper",
    "eye_r_lower",
    "nose_bridge",
    "nose_tip",
    "nose_base",
    "nostril_l",
    "nostril_r",
    "mouth_l",
    "mouth_r",
    "mouth_center",
    "lip_upper_mid",
    "lip_lower_mid",
    "lip_upper_l",
    "lip_upper_r",
    "lip_lower_l",
    "lip_lower_r",
    "chin",
];

const ALIGN_ONLY: &[&str] = &["eye_l_center", "eye_r_center"];

pub struct Seam {
    a: f32,
    half_w: f32,
    b: f32,
    half_h: f32,
}

pub struct Seams(Vec<Seam>);

impl Seams {
    pub fn from_state(s: &FaceState, f: &Frame) -> Seams {
        let mut out = Vec::new();
        let local = |n: &str| landmark(s, n).map(|p| f.local(p));
        let lip_b = match (local("lip_upper_mid"), local("lip_lower_mid")) {
            (Some(u), Some(l)) => Some((u.y + l.y) * 0.5),
            _ => local("mouth_center").map(|m| m.y),
        };
        if let (Some(b), Some(l), Some(r)) = (lip_b, local("mouth_l"), local("mouth_r")) {
            out.push(Seam { a: (l.x + r.x) * 0.5, half_w: (l.x - r.x).abs() * 0.6, b, half_h: 0.4 });
        }
        for side in ["l", "r"] {
            let (Some(i), Some(o)) = (local(&format!("eye_{side}_inner")), local(&format!("eye_{side}_outer"))) else { continue };
            let b = match (local(&format!("eye_{side}_upper")), local(&format!("eye_{side}_lower"))) {
                (Some(u), Some(l)) => (u.y + l.y) * 0.5,
                _ => (i.y + o.y) * 0.5,
            };
            out.push(Seam { a: (i.x + o.x) * 0.5, half_w: (i.x - o.x).abs() * 0.6, b, half_h: 0.3 });
        }
        Seams(out)
    }

    pub fn side(&self, f: &Frame, p: Vec3) -> i8 {
        let q = f.local(p);
        for s in &self.0 {
            if (q.x - s.a).abs() <= s.half_w && (q.y - s.b).abs() <= s.half_h {
                return if q.y >= s.b { 1 } else { -1 };
            }
        }
        0
    }
}

#[derive(Clone, Copy)]
pub struct Corr {
    pub tri: u32,
    pub bary: [f32; 3],
    pub w: f32,
}

pub struct Fitted {
    pub key: u64,
    pub meshes: Vec<usize>,
    pub index: Vec<Vec<u32>>,
    pub from: Vec<(u32, u32)>,
    pub core: Vec<bool>,
    pub neck: usize,
    pub pos: Vec<Vec3>,
    pub tris: Vec<[u32; 3]>,
    pub adj: Vec<Vec<u32>>,
    pub frame: Frame,
    pub seams: Seams,
    pub mirror: Vec<u32>,
    pub side: Vec<i8>,
    pub corr: Vec<Corr>,
    pub ctris: Vec<[u32; 3]>,
    pub lin: Vec<Mat3>,
    pub limit: usize,
    pub rms: f32,
    pub max: f32,
    pub coverage: f32,
    pub covered: f32,
    pub landmarks_used: usize,
    pub warnings: Vec<String>,
    pub seconds: f32,
    pub state: FaceState,
}

static CACHE: Mutex<Option<Arc<Fitted>>> = Mutex::new(None);

fn mix(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h ^= *b as u64;
        *h = h.wrapping_mul(0x100000001b3);
    }
}

fn fingerprint(doc: &Document, meshes: &[usize], masks: &[Vec<bool>], s: &FaceState) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for (mi, mask) in meshes.iter().zip(masks) {
        mix(&mut h, &(*mi as u64).to_le_bytes());
        let mesh = &doc.meshes[*mi];
        for (v, p) in mesh.positions.iter().enumerate() {
            if mask[v] {
                for c in p {
                    mix(&mut h, &c.to_le_bytes());
                }
            }
        }
        mix(&mut h, &(mesh.indices.len() as u64).to_le_bytes());
    }
    for (name, l) in &s.landmarks {
        mix(&mut h, name.as_bytes());
        for c in &l.p {
            mix(&mut h, &c.to_le_bytes());
        }
    }
    h
}

pub fn cached(doc: &Document) -> Option<Arc<Fitted>> {
    let hr = head_region(doc)?;
    let s = state(doc);
    let key = fingerprint(doc, &hr.meshes, &hr.masks, &s);
    CACHE.lock().ok()?.as_ref().filter(|f| f.key == key).cloned()
}

pub fn invalidate() {
    if let Ok(mut c) = CACHE.lock() {
        *c = None;
    }
}

pub fn ensure(doc: &Document) -> Result<Arc<Fitted>, String> {
    match cached(doc) {
        Some(f) => Ok(f),
        None => fit(doc),
    }
}

fn sm(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

const NECK_DEPTH: f32 = 1.0;
const NECK_NEED: f32 = 0.5;
const NECK_WIDTH: f32 = 1.0;
fn neck_extension(doc: &Document, s: &FaceState, frame: &Frame, meshes: &[usize], masks: &[Vec<bool>]) -> Vec<Vec<bool>> {
    let mut out = masks.to_vec();
    let Some(chin) = s.landmarks.get("chin") else { return out };
    let c = frame.local(Vec3::from(chin.p)).y;
    let mut lowest = f32::INFINITY;
    for (mi, mask) in meshes.iter().zip(masks) {
        for (v, p) in doc.meshes[*mi].positions.iter().enumerate() {
            if mask[v] {
                let q = frame.local(Vec3::from(*p));
                if q.x.abs() <= 0.5 {
                    lowest = lowest.min(q.y);
                }
            }
        }
    }
    if !lowest.is_finite() || c - lowest >= NECK_NEED {
        return out;
    }
    for (slot, mi) in meshes.iter().enumerate() {
        let mesh = &doc.meshes[*mi];
        let comp = frg_face::components(mesh);
        let skin: Vec<Option<usize>> = s.parts.iter().filter(|p| p.role == "skin" && p.mesh == *mi).map(|p| p.component).collect();
        for (v, p) in mesh.positions.iter().enumerate() {
            if out[slot][v] || !skin.iter().any(|k| k.is_none_or(|k| comp[v] as usize == k)) {
                continue;
            }
            let q = frame.local(Vec3::from(*p));
            if q.y >= c - NECK_DEPTH && q.y <= c + 0.3 && q.x.abs() <= NECK_WIDTH {
                out[slot][v] = true;
            }
        }
    }
    out
}

pub fn fit(doc: &Document) -> Result<Arc<Fitted>, String> {
    let started = std::time::Instant::now();
    let s = state(doc);
    let hr = head_region(doc).ok_or("no face skin part: run face.parts and give a part the role skin")?;
    let frame = Frame::from_landmarks(&s).ok_or("face landmarks are missing: run face.landmarks first")?;
    let key = fingerprint(doc, &hr.meshes, &hr.masks, &s);

    let wide = neck_extension(doc, &s, &frame, &hr.meshes, &hr.masks);
    let mut index = Vec::new();
    let mut from = Vec::new();
    let mut core = Vec::new();
    let mut pos = Vec::new();
    let mut tris = Vec::new();
    for (slot, (mi, mask)) in hr.meshes.iter().zip(&wide).enumerate() {
        let mesh = &doc.meshes[*mi];
        let mut map = vec![u32::MAX; mesh.positions.len()];
        for (v, p) in mesh.positions.iter().enumerate() {
            if mask[v] {
                map[v] = pos.len() as u32;
                pos.push(Vec3::from(*p));
                from.push((slot as u32, v as u32));
                core.push(hr.masks[slot][v]);
            }
        }
        for t in mesh.indices.as_chunks::<3>().0 {
            let m = [map[t[0] as usize], map[t[1] as usize], map[t[2] as usize]];
            if m.iter().all(|x| *x != u32::MAX) && m[0] != m[1] && m[1] != m[2] && m[0] != m[2] {
                tris.push(m);
            }
        }
        index.push(map);
    }
    if tris.len() < 100 {
        return Err("the face skin has fewer than 100 triangles".into());
    }

    let t = template();
    let limit = t.part("eye_socket_r").map(|r| r.end as usize).ok_or("template has no eye sockets")?;
    let mut warnings = Vec::new();

    let mut from_pts = Vec::new();
    let mut to_pts = Vec::new();
    let mut lms: Vec<(usize, Vec3)> = Vec::new();
    for name in FIT_LANDMARKS.iter().chain(ALIGN_ONLY.iter()) {
        let (Some(tp), Some(l)) = (t.landmark(name), s.landmarks.get(*name)) else { continue };
        if l.confidence < 0.2 {
            continue;
        }
        from_pts.push(Vec3::from(tp));
        to_pts.push(Vec3::from(l.p));
        if let Some(i) = t.landmark_index(name) {
            if (i as usize) < limit {
                lms.push((i as usize, Vec3::from(l.p)));
            }
        }
    }
    let (sc, rot, tr) = if from_pts.len() >= 6 {
        similarity(&from_pts, &to_pts)
    } else {
        warnings.push(format!("only {} landmark pairs, aligned by bounding box", from_pts.len()));
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for p in &pos {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        let (mut tlo, mut thi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for p in t.verts.iter().take(limit) {
            tlo = tlo.min(Vec3::from(*p));
            thi = thi.max(Vec3::from(*p));
        }
        let k = (hi.y - lo.y) / (thi.y - tlo.y).max(1e-6);
        (k, Mat3::IDENTITY, (lo + hi) * 0.5 - (tlo + thi) * 0.5 * k)
    };
    let src: Vec<Vec3> = t.verts.iter().take(limit).map(|p| rot * Vec3::from(*p) * sc + tr).collect();
    let src_tris: Vec<[u32; 3]> = t.tris.iter().filter(|x| x.iter().all(|v| (*v as usize) < limit)).copied().collect();
    let mut data = vec![false; limit];
    for part in ["skin", "head_neck"] {
        if let Some(r) = t.part(part) {
            for v in r {
                data[v as usize] = true;
            }
        }
    }
    let result = nricp(&Input { src: &src, src_tris: &src_tris, data: &data, dst: &pos, dst_tris: &tris, landmarks: &lms }, &default_steps());
    let shape = rot * sc;
    let lin: Vec<Mat3> = result.linear.iter().map(|m| *m * shape).collect();

    let skin_end = t.part("head_neck").map(|r| r.end).unwrap_or(0);
    let ctris: Vec<[u32; 3]> = src_tris.iter().filter(|x| x.iter().all(|v| *v < skin_end)).copied().collect();
    let cgrid = TriGrid::new(&result.fitted, &ctris);
    let cnormals = tri_normals(&result.fitted, &ctris);
    let seams = Seams::from_state(&s, &frame);
    let cside: Vec<i8> = ctris
        .iter()
        .map(|x| {
            let c = (result.fitted[x[0] as usize] + result.fitted[x[1] as usize] + result.fitted[x[2] as usize]) / 3.0;
            seams.side(&frame, c)
        })
        .collect();
    let vnormals = vertex_normals(&pos, &tris);
    let side: Vec<i8> = pos.iter().map(|p| seams.side(&frame, *p)).collect();
    let reach = frame.iod * 0.6;
    let mut covered = 0usize;
    let corr: Vec<Corr> = (0..pos.len())
        .map(|v| {
            let n = vnormals[v];
            let sv = side[v];
            let strict = cgrid.closest(&result.fitted, &ctris, pos[v], reach, &|ti, _| cnormals[ti as usize].dot(n) > 0.15 && (cside[ti as usize] == 0 || sv == 0 || cside[ti as usize] == sv));
            let hit = strict.or_else(|| cgrid.closest(&result.fitted, &ctris, pos[v], reach, &|ti, _| cnormals[ti as usize].dot(n) > 0.0));
            match hit {
                Some(h) => {
                    let w = 1.0 - sm(0.12, 0.6, h.d2.sqrt() / frame.iod);
                    if w > 0.99 {
                        covered += 1;
                    }
                    Corr { tri: h.tri, bary: h.bary, w }
                }
                None => Corr { tri: 0, bary: [1.0, 0.0, 0.0], w: 0.0 },
            }
        })
        .collect();

    let mirror = mirror_map(&frame, &pos, &tris, frame.iod * 0.15);
    let adj = adjacency(pos.len(), &tris);
    if result.coverage < 0.6 {
        warnings.push(format!("only {:.0} percent of the template skin found a matching surface", result.coverage * 100.0));
    }
    let fitted = Arc::new(Fitted {
        key,
        meshes: hr.meshes.clone(),
        index,
        from,
        neck: core.iter().filter(|c| !**c).count(),
        core,
        covered: covered as f32 / pos.len().max(1) as f32,
        pos,
        tris,
        adj,
        frame,
        seams,
        mirror,
        side,
        corr,
        ctris,
        lin,
        limit,
        rms: result.rms,
        max: result.max,
        coverage: result.coverage,
        landmarks_used: lms.len(),
        warnings,
        seconds: started.elapsed().as_secs_f32(),
        state: s,
    });
    if let Ok(mut c) = CACHE.lock() {
        *c = Some(fitted.clone());
    }
    Ok(fitted)
}

pub fn transfer(fit: &Fitted, name: &str) -> Option<Vec<Vec3>> {
    let t = template();
    let shape = t.shape(name)?;
    let mut d = vec![Vec3::ZERO; fit.limit];
    for (i, v) in shape {
        let i = *i as usize;
        if i < fit.limit {
            d[i] = fit.lin[i] * Vec3::from(*v);
        }
    }
    Some(
        fit.corr
            .iter()
            .map(|c| {
                if c.w <= 0.0 {
                    return Vec3::ZERO;
                }
                let t = fit.ctris[c.tri as usize];
                (d[t[0] as usize] * c.bary[0] + d[t[1] as usize] * c.bary[1] + d[t[2] as usize] * c.bary[2]) * c.w
            })
            .collect(),
    )
}

pub fn smooth(fit: &Fitted, d: &mut [Vec3], iterations: usize, lambda: f32) {
    let mut next = d.to_vec();
    for _ in 0..iterations {
        for i in 0..d.len() {
            let mut acc = Vec3::ZERO;
            let mut n = 0.0;
            for j in &fit.adj[i] {
                let j = *j as usize;
                let (si, sj) = (fit.side[i], fit.side[j]);
                if si != 0 && sj != 0 && si != sj {
                    continue;
                }
                acc += d[j];
                n += 1.0;
            }
            next[i] = if n > 0.0 { d[i] + (acc / n - d[i]) * lambda } else { d[i] };
        }
        d.copy_from_slice(&next);
    }
}
