use std::collections::{BTreeMap, BTreeSet};

use frg_body::{BodyModel, Evaluated, Options, Pose, RenderMesh, Shape};
use frg_facesolve::{landmarks, FaceInput, FaceRig, Head};
use glam::{Mat4, Quat, Vec3};

use crate::mesh::Mesh;

pub const BAG_DEPTH_MM: f32 = 62.0;
pub const BAG_HALF_HEIGHT_MM: f32 = 22.0;
pub const BAG_RINGS: usize = 10;
const REGION_REACH: f32 = 0.35;
const REGION_DEPTH_MM: f32 = 30.0;

/// The lips of a head whose mouth is one closed surface (MHR's LOD 1: no slit; its jaw-opening shape pulls a band
/// of skin between the upper and lower lip into a cup). `find` measures how far each vertex moves when the face
/// rig opens the jaw fully: the upper lip's rows barely move, the lower lip's move with the chin, and the band of
/// triangles that joins a row that moves less than half way to a row that moves more is where the lips part. Those
/// triangles are left out, and a mouth bag is hung from the edge of the hole, so the lips part over the teeth and
/// tongue. Body triangle and vertex ids; display only: the body's evaluation, vertex count and skinning are
/// unchanged.
#[derive(Debug, Clone, PartialEq)]
pub struct MouthOpening {
    /// The triangles (index into the body's triangle list) left out where the lips part.
    pub removed: Vec<u32>,
    /// The edge of the hole, a closed loop of body vertex ids, and per vertex 1 on the upper lip, -1 on the lower.
    pub rim: Vec<u32>,
    pub side: Vec<f32>,
    head: usize,
    head_rest: Mat4,
    scale: f32,
}

/// A body with its lips parted: the posed positions and normals as they were and the triangles without the band
/// where the lips part, with the mouth bag as its own mesh.
#[derive(Debug, Clone, Default)]
pub struct OpenMouth {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub bag: Mesh,
}

impl MouthOpening {
    /// Finds where the lips part on `model`'s rest body at `shape` and `options` (see the type). The band is
    /// looked for between the mouth corners (up to `REGION_REACH` of the mouth's width beyond each), within that
    /// share of the width above and below the mouth line, and no more than `REGION_DEPTH_MM` behind the lips. Needs
    /// a body with an expression basis (MHR); MPFB2's head has its own mouth pocket.
    pub fn find(model: &BodyModel, shape: &Shape, options: &Options) -> Result<MouthOpening, String> {
        let rest = model.evaluate(shape, &Pose::default(), options)?;
        let rig = FaceRig::new(model)?;
        if !rig.has_expressions() {
            return Err(format!("{}: no expression basis to find where the lips part", model.name));
        }
        let input = FaceInput { expression: [("jaw_open".to_string(), 1.0)].into_iter().collect(), ..Default::default() };
        let opened = rig.evaluate(model, shape, &Pose::default(), options, &input, None)?;
        let head_info = Head::new(model)?;
        let marks = landmarks(model, &head_info)?;
        let mark = |name: &str| marks.iter().find(|l| l.name == name).map(|l| l.vertex).ok_or_else(|| format!("{}: no {name} landmark", model.name));
        let (cl, cr) = (mark("mouth_l")?, mark("mouth_r")?);
        let (lip_up, lip_low, mouth) = (mark("lip_upper")?, mark("lip_lower")?, mark("mouth")?);
        let p = |v: u32| Vec3::from(rest.positions[v as usize]);
        let moved = |v: u32| Vec3::from(opened.positions[v as usize]).distance(p(v));
        let half = 0.5 * (moved(lip_up) + moved(lip_low));
        if half <= 1e-5 {
            return Err(format!("{}: opening the jaw does not move the lips", model.name));
        }
        let (a, b, m) = (p(cl), p(cr), p(mouth));
        let width = (a - b).length().max(1e-6);
        let reach = REGION_REACH * width;
        let (x_lo, x_hi) = (a.x.min(b.x), a.x.max(b.x));
        let front = a.z.max(b.z).max(m.z);
        let inside = |v: u32| {
            let q = p(v);
            q.x >= x_lo && q.x <= x_hi && (q.y - m.y).abs() <= reach && q.z >= front - REGION_DEPTH_MM * 0.001 * width / 0.047
        };
        let tris = rest.indices.as_chunks::<3>().0;
        let band: BTreeSet<u32> = tris
            .iter()
            .enumerate()
            .filter(|(_, t)| t.iter().all(|v| inside(*v)))
            .filter(|(_, t)| {
                let ms: Vec<f32> = t.iter().map(|v| moved(*v)).collect();
                ms.iter().any(|x| *x < half) && ms.iter().any(|x| *x >= half)
            })
            .map(|(f, _)| f as u32)
            .collect();
        let seed = band.iter().copied().min_by(|f, g| {
            let c = |f: u32| tris[f as usize].iter().map(|v| p(*v)).sum::<Vec3>() / 3.0;
            c(*f).distance(m).total_cmp(&c(*g).distance(m))
        });
        let mut by_vertex: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for f in &band {
            for v in tris[*f as usize] {
                by_vertex.entry(v).or_default().push(*f);
            }
        }
        let mut removed: Vec<u32> = Vec::new();
        let mut seen: BTreeSet<u32> = BTreeSet::new();
        let mut stack: Vec<u32> = seed.into_iter().collect();
        while let Some(f) = stack.pop() {
            if !seen.insert(f) {
                continue;
            }
            removed.push(f);
            for v in tris[f as usize] {
                stack.extend(by_vertex.get(&v).into_iter().flatten().copied().filter(|g| !seen.contains(g)));
            }
        }
        removed.sort_unstable();
        if removed.is_empty() {
            return Err(format!("{}: no band where the lips part", model.name));
        }
        let mut count: BTreeMap<(u32, u32), (usize, (u32, u32))> = BTreeMap::new();
        for f in &removed {
            let t = tris[*f as usize];
            for k in 0..3 {
                let (x, y) = (t[k], t[(k + 1) % 3]);
                let e = count.entry((x.min(y), x.max(y))).or_insert((0, (x, y)));
                e.0 += 1;
            }
        }
        let mut next: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for (n, (x, y)) in count.values() {
            if *n == 1 {
                next.entry(*x).or_default().push(*y);
            }
        }
        let mut used: BTreeSet<(u32, u32)> = BTreeSet::new();
        let mut best: Vec<u32> = Vec::new();
        for start in next.keys().copied().collect::<Vec<_>>() {
            let mut loop_ = vec![start];
            let mut at = start;
            while let Some(n) = next.get(&at).and_then(|ns| ns.iter().copied().find(|n| !used.contains(&(at, *n)))) {
                used.insert((at, n));
                if n == start {
                    break;
                }
                loop_.push(n);
                at = n;
            }
            if loop_.len() > best.len() {
                best = loop_;
            }
        }
        if best.len() < 4 {
            return Err(format!("{}: the band where the lips part has no closed edge", model.name));
        }
        let side = best.iter().map(|v| if moved(*v) < half { 1.0 } else { -1.0 }).collect();
        let head = *model.role("head").and_then(|r| r.first()).ok_or("the body has no head joint")?;
        Ok(MouthOpening { removed, rim: best, side, head, head_rest: rest.joints[head], scale: width * 1000.0 / 47.0 })
    }

    /// The mouth bag for a posed body: rings from the edge of the hole back to a rounded end `BAG_DEPTH_MM` behind
    /// it (scaled by the mouth's width over 47 mm), at least `BAG_HALF_HEIGHT_MM` above and below the hole's middle
    /// in its middle, in the head's posed frame; the lower half starts on the lower lip, so it follows the jaw.
    pub fn bag(&self, posed: &Evaluated) -> Mesh {
        let q = |i: u32| Vec3::from(posed.positions[i as usize]);
        let rim: Vec<Vec3> = self.rim.iter().map(|v| q(*v)).collect();
        let turn: Quat = posed.joints.get(self.head).map_or(Quat::IDENTITY, |h| (*h * self.head_rest.inverse()).to_scale_rotation_translation().1);
        let centre = rim.iter().copied().sum::<Vec3>() / rim.len() as f32;
        let local: Vec<Vec3> = rim.iter().map(|r| turn.inverse() * (*r - centre)).collect();
        let half = local.iter().map(|u| u.x.abs()).fold(1e-6f32, f32::max);
        let mm = 0.001 * self.scale;
        let mut positions: Vec<[f32; 3]> = rim.iter().map(|r| r.to_array()).collect();
        let n = rim.len();
        for k in 1..=BAG_RINGS {
            let t = k as f32 / BAG_RINGS as f32;
            let bulge = (std::f32::consts::PI * t).sin();
            let widen = if t > 0.3 { (std::f32::consts::PI * (t - 0.3) / 0.7).sin() } else { 0.0 };
            let close = 1.0 - t.powi(4);
            for (u, side) in local.iter().zip(&self.side) {
                let across = (1.0 - (u.x / half).powi(2)).max(0.0).sqrt();
                let x = u.x * (1.0 + 0.3 * widen) * close;
                let y = side * (u.y * side).max(BAG_HALF_HEIGHT_MM * mm * bulge * across) * close;
                let z = -BAG_DEPTH_MM * mm * t;
                positions.push((centre + turn * Vec3::new(x, y, z)).to_array());
            }
        }
        let mut indices = Vec::with_capacity(6 * n * BAG_RINGS);
        for k in 0..BAG_RINGS {
            for i in 0..n {
                let (a, b) = ((k * n + i) as u32, (k * n + (i + 1) % n) as u32);
                let (c, d) = (a + n as u32, b + n as u32);
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
        let normals = smooth_normals(&positions, &indices);
        Mesh { positions, normals, indices }
    }

    /// The posed body with the band left out and the mouth bag.
    pub fn open(&self, posed: &Evaluated) -> OpenMouth {
        let gone: BTreeSet<u32> = self.removed.iter().copied().collect();
        let indices = posed.indices.as_chunks::<3>().0.iter().enumerate().filter(|(f, _)| !gone.contains(&(*f as u32))).flat_map(|(_, t)| *t).collect();
        OpenMouth { positions: posed.positions.clone(), normals: posed.normals.clone(), indices, bag: self.bag(posed) }
    }

    /// `open` on the renderer's seam-split mesh (`BodyModel::render_mesh` of `posed`), whose triangles are the
    /// body's in the same order: the band's triangles are left out.
    pub fn open_render(&self, posed: &Evaluated, render: &RenderMesh) -> (RenderMesh, Mesh) {
        let gone: BTreeSet<u32> = self.removed.iter().copied().collect();
        let mut out = render.clone();
        out.indices = render.indices.as_chunks::<3>().0.iter().enumerate().filter(|(f, _)| !gone.contains(&(*f as u32))).flat_map(|(_, t)| *t).collect();
        (out, self.bag(posed))
    }
}

fn smooth_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut acc = vec![Vec3::ZERO; positions.len()];
    for t in indices.as_chunks::<3>().0 {
        let p = |i: u32| Vec3::from(positions[i as usize]);
        let n = (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0]));
        for v in t {
            acc[*v as usize] += n;
        }
    }
    acc.into_iter().map(|n| n.normalize_or_zero().to_array()).collect()
}
