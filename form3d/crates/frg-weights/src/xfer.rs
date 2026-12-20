use std::collections::{HashMap, HashSet, VecDeque};

use frg_core::{Document, Mesh};
use glam::{DQuat, DVec3, Mat4, Vec3};

use crate::infl::{self, finalize, read, Fill, Infl};
use crate::ops::{bad, close, fail, store, Fail, Stats};
use crate::sparse;
use crate::topo::{diagonal, Topo};
use crate::uvisl::{islands, Islands};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assoc {
    ClosestPoint,
    ClosestVertex,
    RayCast,
    UvSpace,
}

impl Assoc {
    pub fn parse(text: &str) -> Option<Assoc> {
        match text {
            "closest_point" => Some(Assoc::ClosestPoint),
            "closest_vertex" => Some(Assoc::ClosestVertex),
            "ray_cast" => Some(Assoc::RayCast),
            "uv_space" => Some(Assoc::UvSpace),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InpaintMode {
    Harmonic,
    Paper,
}

impl InpaintMode {
    pub fn parse(text: &str) -> Option<InpaintMode> {
        match text {
            "harmonic" => Some(InpaintMode::Harmonic),
            "paper" => Some(InpaintMode::Paper),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            InpaintMode::Harmonic => "harmonic",
            InpaintMode::Paper => "paper",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    Name,
    Hierarchy,
    ClosestJoint,
    ClosestBone,
}

impl Pass {
    pub fn parse(text: &str) -> Option<Pass> {
        match text {
            "name" => Some(Pass::Name),
            "hierarchy" => Some(Pass::Hierarchy),
            "closest_joint" => Some(Pass::ClosestJoint),
            "closest_bone" => Some(Pass::ClosestBone),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Auto,
    Off,
    Fit,
    Joints,
}

impl Align {
    pub fn parse(text: &str) -> Option<Align> {
        match text {
            "auto" => Some(Align::Auto),
            "none" => Some(Align::Off),
            "fit" => Some(Align::Fit),
            "joints" => Some(Align::Joints),
            _ => None,
        }
    }
}

#[allow(clippy::needless_range_loop)]
fn largest_eigenvector(mut a: [[f64; 4]; 4]) -> [f64; 4] {
    let mut v = [[0f64; 4]; 4];
    for (i, row) in v.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _ in 0..80 {
        let (mut p, mut q, mut big) = (0, 1, 0f64);
        for i in 0..4 {
            for j in i + 1..4 {
                if a[i][j].abs() > big {
                    big = a[i][j].abs();
                    (p, q) = (i, j);
                }
            }
        }
        if big < 1e-15 {
            break;
        }
        let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
        let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
        let c = 1.0 / (t * t + 1.0).sqrt();
        let s = t * c;
        for k in 0..4 {
            let (x, y) = (a[k][p], a[k][q]);
            a[k][p] = c * x - s * y;
            a[k][q] = s * x + c * y;
        }
        for k in 0..4 {
            let (x, y) = (a[p][k], a[q][k]);
            a[p][k] = c * x - s * y;
            a[q][k] = s * x + c * y;
        }
        for row in v.iter_mut() {
            let (x, y) = (row[p], row[q]);
            row[p] = c * x - s * y;
            row[q] = s * x + c * y;
        }
    }
    let best = (0..4).max_by(|i, j| a[*i][*i].total_cmp(&a[*j][*j])).unwrap_or(0);
    [v[0][best], v[1][best], v[2][best], v[3][best]]
}

fn similarity(pairs: &[(Vec3, Vec3)]) -> Option<(Mat4, f32)> {
    let n = pairs.len() as f64;
    let ca = pairs.iter().fold(DVec3::ZERO, |s, p| s + p.0.as_dvec3()) / n;
    let cb = pairs.iter().fold(DVec3::ZERO, |s, p| s + p.1.as_dvec3()) / n;
    let (mut saa, mut sbb) = (0f64, 0f64);
    let mut m = [[0f64; 3]; 3];
    for (a, b) in pairs {
        let (a, b) = (a.as_dvec3() - ca, b.as_dvec3() - cb);
        saa += a.length_squared();
        sbb += b.length_squared();
        for (i, row) in m.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                *x += a[i] * b[j];
            }
        }
    }
    if saa < 1e-18 || sbb < 1e-18 {
        return None;
    }
    let scale = (sbb / saa).sqrt();
    let (sxx, sxy, sxz, syx, syy, syz, szx, szy, szz) = (m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2], m[2][0], m[2][1], m[2][2]);
    let nm = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let q = largest_eigenvector(nm);
    let rot = DQuat::from_xyzw(q[1], q[2], q[3], q[0]).normalize();
    let apply = |p: Vec3| -> DVec3 { cb + rot * ((p.as_dvec3() - ca) * scale) };
    let rms = (pairs.iter().map(|(a, b)| (apply(*a) - b.as_dvec3()).length_squared()).sum::<f64>() / n).sqrt() as f32;
    let matrix = Mat4::from_translation(cb.as_vec3()) * Mat4::from_quat(rot.as_quat()) * Mat4::from_scale(Vec3::splat(scale as f32)) * Mat4::from_translation(-ca.as_vec3());
    Some((matrix, rms))
}

pub struct Options {
    pub source_mesh: usize,
    pub target_mesh: usize,
    pub association: Assoc,
    pub max_distance: Option<f32>,
    pub distance_fraction: f32,
    pub max_normal_angle: f32,
    pub flip_normals_pass: bool,
    pub inpaint: bool,
    pub inpaint_mode: InpaintMode,
    pub uv_islands: bool,
    pub smooth_iterations: usize,
    pub passes: Vec<Pass>,
    pub per_component: bool,
    pub respect_locks: bool,
    pub align: Align,
    pub vertices: Option<Vec<u32>>,
    pub nomatch: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct MapEntry {
    pub source: String,
    pub target: Option<String>,
    pub pass: &'static str,
}

#[derive(Debug, Clone, Default)]
pub struct CompReport {
    pub vertices: usize,
    pub matched: usize,
    pub unknown: usize,
    pub min_before_clamp: f32,
    pub rigid: bool,
}

#[derive(Debug, Clone, Default)]
pub struct UvReport {
    pub source_islands: usize,
    pub target_islands: usize,
    pub paired: usize,
    pub mirrored_islands: usize,
    pub overlapped_islands: usize,
    pub target_mirrored_islands: usize,
    pub ambiguous: usize,
    pub unmatched: usize,
    pub rejected_far: usize,
    pub overlap_decided: usize,
}

#[derive(Debug, Default)]
pub struct Report {
    pub inpaint_mode: &'static str,
    pub low_confidence: usize,
    pub components_detail: Vec<CompReport>,
    pub uv: Option<UvReport>,
    pub vertices: usize,
    pub matched: usize,
    pub matched_fraction: f32,
    pub inpainted: usize,
    pub fallback: usize,
    pub components: usize,
    pub orphan_components: usize,
    pub min_before_clamp: f32,
    pub max_distance: f32,
    pub aligned_scale: Option<f32>,
    pub aligned: &'static str,
    pub map: Vec<MapEntry>,
    pub unmapped: Vec<String>,
    pub warnings: Vec<String>,
    pub unmatched_vertices: Vec<u32>,
}

fn world_of(doc: &Document, mi: usize) -> Mat4 {
    if doc.meshes[mi].skinned() {
        return Mat4::IDENTITY;
    }
    let world = doc.world_matrices();
    doc.nodes.iter().enumerate().find(|(_, n)| n.meshes.contains(&mi)).map_or(Mat4::IDENTITY, |(i, _)| world[i])
}

fn is_identity(m: &Mat4) -> bool {
    m.abs_diff_eq(Mat4::IDENTITY, 1e-5)
}

fn tris_of(mesh: &Mesh) -> Vec<[u32; 3]> {
    let n = mesh.positions.len() as u32;
    mesh.indices.as_chunks::<3>().0.iter().filter(|t| t.iter().all(|i| *i < n)).copied().collect()
}

fn smooth_normals(pos: &[Vec3], tris: &[[u32; 3]], rep: &[u32]) -> Vec<Vec3> {
    let mut acc = vec![Vec3::ZERO; pos.len()];
    for t in tris {
        let p = [pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]];
        let face = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        if face == Vec3::ZERO {
            continue;
        }
        for k in 0..3 {
            let a = (p[(k + 1) % 3] - p[k]).normalize_or_zero();
            let b = (p[(k + 2) % 3] - p[k]).normalize_or_zero();
            let angle = a.dot(b).clamp(-1.0, 1.0).acos();
            acc[rep[t[k] as usize] as usize] += face * angle;
        }
    }
    (0..pos.len()).map(|i| acc[rep[i] as usize].normalize_or_zero()).collect()
}

fn closest_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (Vec3, [f32; 3]) {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, [1.0, 0.0, 0.0]);
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return (b, [0.0, 1.0, 0.0]);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return (a + ab * v, [1.0 - v, v, 0.0]);
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return (c, [0.0, 0.0, 1.0]);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return (a + ac * w, [1.0 - w, 0.0, w]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (b + (c - b) * w, [0.0, 1.0 - w, w]);
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    (a + ab * v + ac * w, [1.0 - v - w, v, w])
}

struct Hit {
    d: f32,
    tri: usize,
    bary: [f32; 3],
}

struct Surface {
    pos: Vec<Vec3>,
    tris: Vec<[u32; 3]>,
    vn: Vec<Vec3>,
    fnrm: Vec<Vec3>,
    grid: HashMap<[i32; 3], Vec<u32>>,
    cell: f32,
}

impl Surface {
    fn new(pos: Vec<Vec3>, tris: Vec<[u32; 3]>, rep: &[u32], coarse: bool) -> Surface {
        let vn = smooth_normals(&pos, &tris, rep);
        let mut fnrm = Vec::with_capacity(tris.len());
        let mut edge = 0f32;
        let mut count = 0usize;
        for t in &tris {
            let p = [pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]];
            fnrm.push((p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero());
            edge += (p[1] - p[0]).length() + (p[2] - p[1]).length() + (p[0] - p[2]).length();
            count += 3;
        }
        let flat: Vec<[f32; 3]> = pos.iter().map(|p| p.to_array()).collect();
        let cell = if coarse { diagonal(&flat) / 24.0 } else { ((edge / count.max(1) as f32) * 2.0).max(diagonal(&flat) / 400.0) }.max(1e-6);
        let mut surface = Surface { pos, tris, vn, fnrm, grid: HashMap::new(), cell };
        for ti in 0..surface.tris.len() {
            if surface.fnrm[ti] == Vec3::ZERO {
                continue;
            }
            let t = surface.tris[ti];
            let p = [surface.pos[t[0] as usize], surface.pos[t[1] as usize], surface.pos[t[2] as usize]];
            let (k0, k1) = (surface.key(p[0].min(p[1]).min(p[2])), surface.key(p[0].max(p[1]).max(p[2])));
            for x in k0[0]..=k1[0] {
                for y in k0[1]..=k1[1] {
                    for z in k0[2]..=k1[2] {
                        surface.grid.entry([x, y, z]).or_default().push(ti as u32);
                    }
                }
            }
        }
        surface
    }

    fn key(&self, p: Vec3) -> [i32; 3] {
        [(p.x / self.cell).floor() as i32, (p.y / self.cell).floor() as i32, (p.z / self.cell).floor() as i32]
    }

    fn tri_points(&self, ti: usize) -> [Vec3; 3] {
        let t = self.tris[ti];
        [self.pos[t[0] as usize], self.pos[t[1] as usize], self.pos[t[2] as usize]]
    }

    fn nearest(&self, p: Vec3, reach: f32, filter: &dyn Fn(usize) -> bool) -> Option<Hit> {
        let k = self.key(p);
        let maxr = (reach / self.cell).ceil() as i32 + 1;
        let mut best: Option<Hit> = None;
        for r in 0..=maxr {
            for x in -r..=r {
                for y in -r..=r {
                    let step = if x.abs() == r || y.abs() == r { 1 } else { (2 * r).max(1) };
                    for z in (-r..=r).step_by(step as usize) {
                        let Some(list) = self.grid.get(&[k[0] + x, k[1] + y, k[2] + z]) else { continue };
                        for ti in list {
                            let ti = *ti as usize;
                            let q = self.tri_points(ti);
                            let (c, bary) = closest_on_triangle(p, q[0], q[1], q[2]);
                            let d = (c - p).length();
                            if best.as_ref().is_some_and(|b| b.d <= d) || !filter(ti) {
                                continue;
                            }
                            best = Some(Hit { d, tri: ti, bary });
                        }
                    }
                }
            }
            if best.as_ref().is_some_and(|b| b.d <= r as f32 * self.cell) {
                break;
            }
        }
        best.filter(|b| b.d <= reach)
    }

    fn normal_at(&self, hit: &Hit) -> Vec3 {
        let t = self.tris[hit.tri];
        (self.vn[t[0] as usize] * hit.bary[0] + self.vn[t[1] as usize] * hit.bary[1] + self.vn[t[2] as usize] * hit.bary[2]).normalize_or_zero()
    }

    fn ray(&self, origin: Vec3, dir: Vec3, reach: f32) -> Option<Hit> {
        let step = self.cell * 0.5;
        let steps = (reach / step).ceil() as usize + 1;
        let mut seen: HashSet<u32> = HashSet::new();
        let mut best: Option<Hit> = None;
        for s in 0..=steps {
            let at = origin + dir * (step * s as f32).min(reach);
            let Some(list) = self.grid.get(&self.key(at)) else { continue };
            for ti in list {
                if !seen.insert(*ti) {
                    continue;
                }
                let q = self.tri_points(*ti as usize);
                let e1 = q[1] - q[0];
                let e2 = q[2] - q[0];
                let h = dir.cross(e2);
                let a = e1.dot(h);
                if a.abs() < 1e-12 {
                    continue;
                }
                let f = 1.0 / a;
                let sv = origin - q[0];
                let u = f * sv.dot(h);
                if !(-1e-4..=1.0001).contains(&u) {
                    continue;
                }
                let qv = sv.cross(e1);
                let v = f * dir.dot(qv);
                if v < -1e-4 || u + v > 1.0001 {
                    continue;
                }
                let t = f * e2.dot(qv);
                if t < 0.0 || t > reach || best.as_ref().is_some_and(|b| b.d <= t) {
                    continue;
                }
                best = Some(Hit { d: t, tri: *ti as usize, bary: [1.0 - u - v, u, v] });
            }
        }
        best
    }
}

fn tokens(name: &str) -> (u8, String) {
    let base = name.rsplit([':', '|']).next().unwrap_or(name);
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut last: Option<char> = None;
    for ch in base.chars() {
        let split = !ch.is_alphanumeric() || last.is_some_and(|l| (l.is_lowercase() && ch.is_uppercase()) || (l.is_alphabetic() != ch.is_alphabetic()));
        if split && !cur.is_empty() {
            parts.push(std::mem::take(&mut cur));
        }
        if ch.is_alphanumeric() {
            cur.extend(ch.to_lowercase());
        }
        last = Some(ch);
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    let mut side = 0u8;
    parts.retain(|p| match p.as_str() {
        "left" | "l" => {
            side = 1;
            false
        }
        "right" | "r" => {
            side = 2;
            false
        }
        _ => true,
    });
    (side, parts.join(""))
}

fn bind_position(m: &[f32; 16]) -> Vec3 {
    Mat4::from_cols_array(m).inverse().w_axis.truncate()
}

fn segment_distance(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let t = if ab.length_squared() > 1e-18 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    (p - (a + ab * t)).length()
}

struct JointMap {
    to: Vec<Option<u16>>,
    entries: Vec<MapEntry>,
    unmapped: Vec<String>,
}

fn map_joints(src: &Document, tgt: &Document, src_pos: &[Vec3], same: bool, passes: &[Pass]) -> Result<JointMap, Fail> {
    let (Some(ss), Some(ts)) = (src.skeleton.as_ref(), tgt.skeleton.as_ref()) else { return Err(fail("no_skeleton", "both documents need a skeleton")) };
    let (ns, nt) = (ss.joints.len(), ts.joints.len());
    let tpos: Vec<Vec3> = ts.joints.iter().map(|j| bind_position(&j.inverse_bind)).collect();
    let mut map: Vec<Option<(u16, &'static str)>> = vec![None; ns];
    let mut claimed = vec![false; nt];
    if same {
        for (j, slot) in map.iter_mut().enumerate().take(nt.min(ns)) {
            *slot = Some((j as u16, "same_skeleton"));
        }
    } else {
        for pass in passes {
            match pass {
                Pass::Name => {
                    let exact: HashMap<&str, usize> = ts.joints.iter().enumerate().rev().map(|(i, j)| (j.name.as_str(), i)).collect();
                    for (s, slot) in map.iter_mut().enumerate() {
                        if slot.is_none() {
                            if let Some(t) = exact.get(ss.joints[s].name.as_str()).filter(|t| !claimed[**t]) {
                                *slot = Some((*t as u16, "name"));
                                claimed[*t] = true;
                            }
                        }
                    }
                    let mut loose: HashMap<(u8, String), Vec<usize>> = HashMap::new();
                    for (i, j) in ts.joints.iter().enumerate() {
                        loose.entry(tokens(&j.name)).or_default().push(i);
                    }
                    for (s, slot) in map.iter_mut().enumerate() {
                        if slot.is_none() {
                            let found = loose.get(&tokens(&ss.joints[s].name)).and_then(|l| l.iter().find(|t| !claimed[**t]).copied());
                            if let Some(t) = found {
                                *slot = Some((t as u16, "label"));
                                claimed[t] = true;
                            }
                        }
                    }
                }
                Pass::Hierarchy => loop {
                    let mut progress = false;
                    for s in 0..ns {
                        if map[s].is_some() {
                            continue;
                        }
                        let parent = ss.joints[s].parent;
                        let pt = match parent {
                            Some(p) => match map[p] {
                                Some((t, _)) => Some(t as usize),
                                None => continue,
                            },
                            None => None,
                        };
                        let sibs: Vec<usize> = (0..ns).filter(|q| ss.joints[*q].parent == parent && map[*q].is_none()).collect();
                        let free: Vec<usize> = (0..nt).filter(|q| ts.joints[*q].parent == pt && !claimed[*q]).collect();
                        if sibs.len() == free.len() && !sibs.is_empty() {
                            for (a, b) in sibs.iter().zip(&free) {
                                map[*a] = Some((*b as u16, "hierarchy"));
                                claimed[*b] = true;
                            }
                            progress = true;
                        }
                    }
                    if !progress {
                        break;
                    }
                },
                Pass::ClosestJoint => {
                    for s in 0..ns {
                        if map[s].is_none() && nt > 0 {
                            let best = (0..nt).min_by(|a, b| (tpos[*a] - src_pos[s]).length_squared().total_cmp(&(tpos[*b] - src_pos[s]).length_squared()));
                            map[s] = best.map(|t| (t as u16, "closest_joint"));
                        }
                    }
                }
                Pass::ClosestBone => {
                    for s in 0..ns {
                        if map[s].is_none() && nt > 0 {
                            let dist = |t: usize| match ts.joints[t].parent {
                                Some(p) => segment_distance(src_pos[s], tpos[p], tpos[t]),
                                None => (tpos[t] - src_pos[s]).length(),
                            };
                            let best = (0..nt).min_by(|a, b| dist(*a).total_cmp(&dist(*b)));
                            map[s] = best.map(|t| (t as u16, "closest_bone"));
                        }
                    }
                }
            }
        }
        for s in 0..ns {
            if map[s].is_some() {
                continue;
            }
            let mut at = ss.joints[s].parent;
            let mut hops = 0;
            while let Some(p) = at {
                if let Some((t, _)) = map[p] {
                    map[s] = Some((t, "fold"));
                    break;
                }
                hops += 1;
                if hops > ns {
                    break;
                }
                at = ss.joints[p].parent;
            }
        }
    }
    let mut entries = Vec::with_capacity(ns);
    let mut unmapped = Vec::new();
    for (s, found) in map.iter().enumerate() {
        let name = ss.joints[s].name.clone();
        match *found {
            Some((t, pass)) => entries.push(MapEntry { source: name, target: ts.joints.get(t as usize).map(|j| j.name.clone()), pass }),
            None => {
                unmapped.push(name.clone());
                entries.push(MapEntry { source: name, target: None, pass: "none" });
            }
        }
    }
    Ok(JointMap { to: map.iter().map(|m| m.map(|e| e.0)).collect(), entries, unmapped })
}

fn mapped_row(row: &Infl, map: &[Option<u16>]) -> Infl {
    let mut out: Infl = Vec::new();
    for e in row {
        let Some(Some(t)) = map.get(e.0 as usize) else { continue };
        match out.iter_mut().find(|x| x.0 == *t) {
            Some(x) => x.1 += e.1,
            None => out.push((*t, e.1)),
        }
    }
    out
}

fn mix(rows: [&Infl; 3], bary: [f32; 3]) -> Infl {
    let mut out: Infl = Vec::new();
    for (r, b) in rows.iter().zip(bary) {
        for e in r.iter() {
            match out.iter_mut().find(|x| x.0 == e.0) {
                Some(x) => x.1 += e.1 * b,
                None => out.push((e.0, e.1 * b)),
            }
        }
    }
    out
}

struct UvGrid {
    bins: HashMap<[i32; 2], Vec<u32>>,
    res: f32,
}

impl UvGrid {
    fn new(uvs: &[[f32; 2]], tris: &[[u32; 3]]) -> UvGrid {
        let res = 64.0;
        let mut bins: HashMap<[i32; 2], Vec<u32>> = HashMap::new();
        for (ti, t) in tris.iter().enumerate() {
            let p = [uvs[t[0] as usize], uvs[t[1] as usize], uvs[t[2] as usize]];
            let lo = [p.iter().map(|q| q[0]).fold(f32::INFINITY, f32::min), p.iter().map(|q| q[1]).fold(f32::INFINITY, f32::min)];
            let hi = [p.iter().map(|q| q[0]).fold(f32::NEG_INFINITY, f32::max), p.iter().map(|q| q[1]).fold(f32::NEG_INFINITY, f32::max)];
            for x in (lo[0] * res).floor() as i32..=(hi[0] * res).floor() as i32 {
                for y in (lo[1] * res).floor() as i32..=(hi[1] * res).floor() as i32 {
                    bins.entry([x, y]).or_default().push(ti as u32);
                }
            }
        }
        UvGrid { bins, res }
    }

    fn find(&self, uvs: &[[f32; 2]], tris: &[[u32; 3]], uv: [f32; 2]) -> Vec<(usize, [f32; 3])> {
        let mut found = Vec::new();
        let Some(list) = self.bins.get(&[(uv[0] * self.res).floor() as i32, (uv[1] * self.res).floor() as i32]) else { return found };
        for ti in list {
            let t = tris[*ti as usize];
            let (a, b, c) = (uvs[t[0] as usize], uvs[t[1] as usize], uvs[t[2] as usize]);
            let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
            if d.abs() < 1e-14 {
                continue;
            }
            let l0 = ((b[1] - c[1]) * (uv[0] - c[0]) + (c[0] - b[0]) * (uv[1] - c[1])) / d;
            let l1 = ((c[1] - a[1]) * (uv[0] - c[0]) + (a[0] - c[0]) * (uv[1] - c[1])) / d;
            let l2 = 1.0 - l0 - l1;
            if l0 >= -1e-4 && l1 >= -1e-4 && l2 >= -1e-4 {
                found.push((*ti as usize, [l0, l1, l2]));
            }
        }
        found
    }
}

struct UvJob<'a> {
    grid: &'a UvGrid,
    suvs: &'a [[f32; 2]],
    stris: &'a [[u32; 3]],
    surf: &'a Surface,
    sisl: &'a Islands,
    tisl: &'a Islands,
    tuvs: &'a [[f32; 2]],
    tpos: &'a [Vec3],
    tn: &'a [Vec3],
    maxd: f32,
    diag: f32,
}

fn uv_match(job: &UvJob, reps: &[usize]) -> (HashMap<usize, (usize, [f32; 3])>, UvReport) {
    let mut report = UvReport {
        source_islands: job.sisl.count,
        target_islands: job.tisl.count,
        mirrored_islands: job.sisl.mirrored.iter().filter(|m| **m).count(),
        overlapped_islands: job.sisl.overlapped.iter().filter(|m| **m).count(),
        target_mirrored_islands: job.tisl.mirrored.iter().filter(|m| **m).count(),
        ..UvReport::default()
    };
    let point = |ti: usize, b: [f32; 3]| -> Vec3 {
        let q = job.surf.tri_points(ti);
        q[0] * b[0] + q[1] * b[1] + q[2] * b[2]
    };
    let cands: Vec<Vec<(usize, [f32; 3], f32)>> = reps
        .iter()
        .map(|r| job.grid.find(job.suvs, job.stris, job.tuvs[*r]).into_iter().map(|(ti, b)| (ti, b, (point(ti, b) - job.tpos[*r]).length())).collect())
        .collect();
    let mut stat: HashMap<(u32, u32), (f64, u32)> = HashMap::new();
    for (k, r) in reps.iter().enumerate() {
        let t = job.tisl.of_vertex[*r];
        for (ti, _, d) in &cands[k] {
            let e = stat.entry((t, job.sisl.of_tri[*ti])).or_insert((0.0, 0));
            e.0 += f64::from(*d);
            e.1 += 1;
        }
    }
    let mut pair: HashMap<u32, u32> = HashMap::new();
    let mut by_target: HashMap<u32, Vec<(u32, f64, u32)>> = HashMap::new();
    for ((t, s), (sum, count)) in &stat {
        by_target.entry(*t).or_default().push((*s, sum / f64::from(*count), *count));
    }
    for (t, list) in &by_target {
        let top = list.iter().map(|e| e.2).max().unwrap_or(0);
        let best = list.iter().filter(|e| e.2 * 2 >= top).min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        if let Some(e) = best.filter(|e| e.1 <= f64::from(job.maxd)) {
            pair.insert(*t, e.0);
        }
    }
    report.paired = pair.len();
    let tie = 1e-6 * job.diag;
    let mut picks = HashMap::new();
    for (k, r) in reps.iter().enumerate() {
        let all = &cands[k];
        if all.is_empty() {
            report.unmatched += 1;
            continue;
        }
        let dmin = all.iter().map(|e| e.2).fold(f32::INFINITY, f32::min);
        let mut near: Vec<u32> = all.iter().filter(|e| e.2 <= dmin * 1.05 + tie).map(|e| job.sisl.of_tri[e.0]).collect();
        near.sort_unstable();
        near.dedup();
        if near.len() > 1 {
            report.ambiguous += 1;
        }
        let mut islands: Vec<u32> = all.iter().map(|e| job.sisl.of_tri[e.0]).collect();
        islands.sort_unstable();
        islands.dedup();
        if islands.len() > 1 {
            report.overlap_decided += 1;
        }
        let want = pair.get(&job.tisl.of_vertex[*r]).copied();
        let mut set: Vec<&(usize, [f32; 3], f32)> = all.iter().filter(|e| Some(job.sisl.of_tri[e.0]) == want).collect();
        if set.is_empty() {
            set = all.iter().collect();
        }
        let best = set.into_iter().min_by(|a, b| {
            if (a.2 - b.2).abs() <= tie {
                let (na, nb) = (job.surf.fnrm[a.0].dot(job.tn[*r]), job.surf.fnrm[b.0].dot(job.tn[*r]));
                nb.total_cmp(&na).then(a.0.cmp(&b.0))
            } else {
                a.2.total_cmp(&b.2)
            }
        });
        match best {
            Some(e) if e.2 <= job.maxd => {
                picks.insert(*r, (e.0, e.1));
            }
            Some(_) => report.rejected_far += 1,
            None => report.unmatched += 1,
        }
    }
    (picks, report)
}

fn components(topo: &Topo, n: usize) -> Vec<Vec<u32>> {
    let mut seen = vec![false; n];
    let mut out = Vec::new();
    for s in 0..n as u32 {
        if topo.rep[s as usize] != s || seen[s as usize] {
            continue;
        }
        let mut comp = vec![s];
        seen[s as usize] = true;
        let mut queue = VecDeque::from([s]);
        while let Some(u) = queue.pop_front() {
            for q in &topo.nbr[u as usize] {
                if !seen[*q as usize] {
                    seen[*q as usize] = true;
                    comp.push(*q);
                    queue.push_back(*q);
                }
            }
        }
        out.push(comp);
    }
    out
}

fn nearest_joint_row(p: Vec3, joints: &[Vec3], map: &[Option<u16>]) -> Option<Infl> {
    let mut order: Vec<usize> = (0..joints.len()).collect();
    order.sort_by(|a, b| (joints[*a] - p).length_squared().total_cmp(&(joints[*b] - p).length_squared()));
    order.into_iter().find_map(|j| map.get(j).copied().flatten()).map(|t| vec![(t, 1.0)])
}

pub fn transfer(doc: &mut Document, src: &Document, same_skeleton: bool, o: &Options) -> Result<(Stats, Report), Fail> {
    let tskel_len = doc.skeleton.as_ref().map_or(0, |s| s.joints.len());
    if tskel_len == 0 {
        return Err(fail("no_skeleton", "the target document needs a skeleton"));
    }
    let Some(smesh) = src.meshes.get(o.source_mesh).filter(|m| m.skinned()) else { return Err(bad(format!("source mesh {} is not a skinned mesh", o.source_mesh))) };
    if o.target_mesh >= doc.meshes.len() {
        return Err(bad(format!("target mesh {} does not exist", o.target_mesh)));
    }
    let mut flattened = false;
    if !doc.meshes[o.target_mesh].skinned() && !is_identity(&world_of(doc, o.target_mesh)) {
        frg_skin::flatten(doc);
        flattened = true;
    }
    let tspace = world_of(doc, o.target_mesh);
    let mut locked = vec![false; tskel_len];
    if o.respect_locks {
        for j in &doc.skin_locks {
            if *j < tskel_len {
                locked[*j] = true;
            }
        }
    }
    let tmesh = &doc.meshes[o.target_mesh];
    let n = tmesh.positions.len();
    let ttopo = Topo::build(tmesh);
    let tpos: Vec<Vec3> = tmesh.positions.iter().map(|p| tspace.transform_point3(Vec3::from(*p))).collect();
    let ttris = tris_of(tmesh);
    let tflat: Vec<[f32; 3]> = tpos.iter().map(|p| p.to_array()).collect();
    let diag = diagonal(&tflat);

    let sspace = world_of(src, o.source_mesh);
    let mut spos: Vec<Vec3> = smesh.positions.iter().map(|p| sspace.transform_point3(Vec3::from(*p))).collect();
    let raw_joints: Vec<Vec3> = src.skeleton.as_ref().map_or(Vec::new(), |s| s.joints.iter().map(|j| bind_position(&j.inverse_bind)).collect());
    let tgt_joints: Vec<Vec3> = doc.skeleton.as_ref().map_or(Vec::new(), |s| s.joints.iter().map(|j| bind_position(&j.inverse_bind)).collect());
    let bounds = |v: &[Vec3]| v.iter().fold((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)), |a, p| (a.0.min(*p), a.1.max(*p)));
    let (slo, shi) = bounds(&spos);
    let (tlo, thi) = bounds(&tpos);
    let height_ratio = if shi.y - slo.y > 1e-9 { (thi.y - tlo.y) / (shi.y - slo.y) } else { 1.0 };
    let by_fit = Mat4::from_translation(Vec3::new((tlo.x + thi.x) * 0.5, tlo.y, (tlo.z + thi.z) * 0.5) - Vec3::new((slo.x + shi.x) * 0.5, slo.y, (slo.z + shi.z) * 0.5) * height_ratio) * Mat4::from_scale(Vec3::splat(height_ratio));
    let by_joints = || -> Option<(Mat4, f32)> {
        let named = map_joints(src, doc, &raw_joints, false, &[Pass::Name]).ok()?;
        let pairs: Vec<(Vec3, Vec3)> = named.entries.iter().enumerate().filter(|(_, e)| e.pass == "name" || e.pass == "label").filter_map(|(s, _)| named.to[s].map(|t| (raw_joints[s], tgt_joints[t as usize]))).collect();
        if pairs.len() < 4 {
            return None;
        }
        similarity(&pairs)
    };
    let (align, aligned) = match o.align {
        Align::Off => (Mat4::IDENTITY, "none"),
        Align::Fit => (by_fit, "fit"),
        Align::Joints => by_joints().map_or((Mat4::IDENTITY, "none"), |(m, _)| (m, "joints")),
        Align::Auto if same_skeleton => (Mat4::IDENTITY, "none"),
        Align::Auto => match by_joints() {
            Some((m, residual)) => {
                let (s, r, t) = m.to_scale_rotation_translation();
                let angle = 2.0 * r.w.abs().min(1.0).acos();
                let near = (s.x - 1.0).abs() < 0.02 && angle.to_degrees() < 1.0 && t.length() < 0.002 * diag.max(1e-9) && residual < 0.002 * diag.max(1e-9);
                if near { (Mat4::IDENTITY, "none") } else { (m, "joints") }
            }
            None if !(0.67..=1.5).contains(&height_ratio) => (by_fit, "fit"),
            None => (Mat4::IDENTITY, "none"),
        },
    };
    if aligned != "none" {
        spos.iter_mut().for_each(|p| *p = align.transform_point3(*p));
    }
    let src_joint_pos: Vec<Vec3> = raw_joints.iter().map(|p| align.transform_point3(*p)).collect();

    let jm = map_joints(src, doc, &src_joint_pos, same_skeleton, &o.passes)?;
    let mut report = Report { vertices: n, map: jm.entries.clone(), unmapped: jm.unmapped.clone(), min_before_clamp: 0.0, aligned, ..Report::default() };
    if aligned != "none" {
        let (s, _, _) = align.to_scale_rotation_translation();
        report.aligned_scale = Some(s.x);
        if o.align == Align::Auto {
            report.warnings.push(format!("the source was aligned to the target by {aligned} (scale {:.4}) before matching because the two did not coincide", s.x));
        }
    }
    if flattened {
        report.warnings.push("the target mesh sat under a node transform, so unskinned meshes were moved into world space first".to_string());
    }
    if !jm.unmapped.is_empty() {
        report.warnings.push(format!("{} source joints could not be mapped: {}", jm.unmapped.len(), jm.unmapped.join(", ")));
    }
    let srows: Vec<Infl> = (0..smesh.positions.len()).map(|v| mapped_row(&read(smesh, v), &jm.to)).collect();
    let stopo = Topo::build(smesh);
    let surf = Surface::new(spos, tris_of(smesh), &stopo.rep, false);
    let tn = smooth_normals(&tpos, &ttris, &ttopo.rep);
    let maxd = o.max_distance.unwrap_or(o.distance_fraction * diag).max(1e-9);
    report.max_distance = maxd;
    let cos_limit = o.max_normal_angle.to_radians().cos();

    let uv_data = if o.association == Assoc::UvSpace {
        if smesh.uvs.len() != smesh.positions.len() || tmesh.uvs.len() != n {
            return Err(fail("no_uv", "uv_space needs UV coordinates on both meshes"));
        }
        let tris = tris_of(smesh);
        Some((UvGrid::new(&smesh.uvs, &tris), tris))
    } else {
        None
    };

    let row_at = |hit: &Hit| -> Infl {
        let t = surf.tris[hit.tri];
        if o.association == Assoc::ClosestVertex {
            let k = (0..3).max_by(|a, b| hit.bary[*a].total_cmp(&hit.bary[*b])).unwrap_or(0);
            return srows[t[k] as usize].clone();
        }
        mix([&srows[t[0] as usize], &srows[t[1] as usize], &srows[t[2] as usize]], hit.bary)
    };
    let forced: HashSet<u32> = o.nomatch.iter().flat_map(|v| ttopo.members(*v)).map(|v| ttopo.rep[v as usize]).collect();
    let uv_pick = match (&uv_data, o.uv_islands) {
        (Some((grid, stris)), true) => {
            let sflat: Vec<[f32; 3]> = surf.pos.iter().map(|p| p.to_array()).collect();
            let sisl = islands(&surf.pos, &smesh.uvs, stris, diagonal(&sflat));
            let tisl = islands(&tpos, &tmesh.uvs, &ttris, diag);
            let reps: Vec<usize> = (0..n).filter(|r| ttopo.rep[*r] as usize == *r && !forced.contains(&(*r as u32))).collect();
            let job = UvJob { grid, suvs: &smesh.uvs, stris, surf: &surf, sisl: &sisl, tisl: &tisl, tuvs: &tmesh.uvs, tpos: &tpos, tn: &tn, maxd, diag };
            let (picks, uv_report) = uv_match(&job, &reps);
            report.uv = Some(uv_report);
            Some(picks)
        }
        _ => None,
    };
    let mut rows: Vec<Infl> = vec![Vec::new(); n];
    let mut matched = vec![false; n];
    for r in 0..n {
        if ttopo.rep[r] as usize != r || forced.contains(&(r as u32)) {
            continue;
        }
        let hit = match o.association {
            Assoc::ClosestPoint | Assoc::ClosestVertex => surf.nearest(tpos[r], maxd, &|_| true).filter(|h| tn[r] == Vec3::ZERO || surf.normal_at(h).dot(tn[r]) >= cos_limit),
            Assoc::RayCast => {
                let a = surf.ray(tpos[r], tn[r], maxd);
                let b = surf.ray(tpos[r], -tn[r], maxd);
                let pick = match (a, b) {
                    (Some(x), Some(y)) => Some(if x.d <= y.d { x } else { y }),
                    (x, y) => x.or(y),
                };
                pick.filter(|h| surf.normal_at(h).dot(tn[r]) >= cos_limit)
            }
            Assoc::UvSpace => None,
        };
        if let Some(h) = hit {
            rows[r] = row_at(&h);
            matched[r] = true;
        } else if let Some((grid, tris)) = &uv_data {
            let nearest = match &uv_pick {
                Some(picks) => picks.get(&r).copied(),
                None => grid.find(&smesh.uvs, tris, tmesh.uvs[r]).into_iter().min_by(|a, b| {
                    let dist = |ti: usize| {
                        let q = surf.tri_points(ti);
                        (closest_on_triangle(tpos[r], q[0], q[1], q[2]).0 - tpos[r]).length()
                    };
                    dist(a.0).total_cmp(&dist(b.0))
                }),
            };
            if let Some((ti, bary)) = nearest {
                let t = tris[ti];
                rows[r] = mix([&srows[t[0] as usize], &srows[t[1] as usize], &srows[t[2] as usize]], bary);
                matched[r] = true;
            }
        } else if o.flip_normals_pass && tn[r] != Vec3::ZERO {
            let flipped = -tn[r];
            let hit = surf.nearest(tpos[r], maxd, &|ti| surf.fnrm[ti].dot(flipped) >= cos_limit);
            if let Some(h) = hit {
                rows[r] = row_at(&h);
                matched[r] = true;
            }
        }
    }

    let comps = if o.per_component { components(&ttopo, n) } else { vec![(0..n as u32).filter(|v| ttopo.rep[*v as usize] == *v).collect()] };
    report.components = comps.len();
    let mut tri_bucket: Vec<Vec<[u32; 3]>> = vec![Vec::new(); comps.len()];
    let mut comp_of = vec![0usize; n];
    for (ci, c) in comps.iter().enumerate() {
        for v in c {
            comp_of[*v as usize] = ci;
        }
    }
    for t in &ttris {
        let r = [ttopo.rep[t[0] as usize], ttopo.rep[t[1] as usize], ttopo.rep[t[2] as usize]];
        if r[0] != r[1] && r[1] != r[2] && r[0] != r[2] {
            tri_bucket[comp_of[r[0] as usize]].push(r);
        }
    }
    let mut min_before = f32::INFINITY;
    let mut fallback_reps: Vec<u32> = Vec::new();
    let mut gave_up = vec![false; n];
    let mut inpainted_reps: Vec<u32> = Vec::new();
    let mut rigid_pieces: Vec<Vec<u32>> = Vec::new();
    for (ci, comp) in comps.iter().enumerate() {
        let unknown: Vec<u32> = comp.iter().copied().filter(|v| !matched[*v as usize]).collect();
        if unknown.is_empty() {
            continue;
        }
        let known: Vec<u32> = comp.iter().copied().filter(|v| matched[*v as usize]).collect();
        if known.is_empty() {
            report.orphan_components += 1;
            report.low_confidence += 1;
            report.components_detail.push(CompReport { vertices: comp.len(), matched: 0, unknown: unknown.len(), min_before_clamp: 0.0, rigid: o.inpaint_mode == InpaintMode::Harmonic });
            if o.inpaint_mode == InpaintMode::Harmonic {
                rigid_pieces.push(unknown.clone());
            }
            fallback_reps.extend(unknown);
            continue;
        }
        if !o.inpaint {
            continue;
        }
        let mut local = vec![u32::MAX; n];
        for (i, v) in comp.iter().enumerate() {
            local[*v as usize] = i as u32;
        }
        let lpos: Vec<Vec3> = comp.iter().map(|v| tpos[*v as usize]).collect();
        let ltris: Vec<[u32; 3]> = tri_bucket[ci].iter().map(|t| [local[t[0] as usize], local[t[1] as usize], local[t[2] as usize]]).collect();
        let paper = o.inpaint_mode == InpaintMode::Paper;
        let ops = paper.then(|| sparse::operators(&lpos, &ltris));
        let clamped = (!paper).then(|| sparse::clamped_laplacian(&lpos, &ltris));
        let lap: &sparse::Csr = ops.as_ref().map(|p| &p.lap).or(clamped.as_ref()).ok_or_else(|| fail("internal", "no Laplacian was built"))?;
        let mut uidx = vec![u32::MAX; comp.len()];
        let ulist: Vec<usize> = (0..comp.len()).filter(|i| !matched[comp[*i] as usize]).collect();
        for (k, i) in ulist.iter().enumerate() {
            uidx[*i] = k as u32;
        }
        let dinv: Vec<f64> = ops.as_ref().map_or(Vec::new(), |p| p.mass.iter().map(|m| 1.0 / m).collect());
        let mut t: Vec<(u32, u32, f64)> = Vec::new();
        for (ui, i) in ulist.iter().enumerate() {
            for (j, v) in lap.row(*i) {
                if uidx[j] != u32::MAX {
                    t.push((ui as u32, uidx[j], v));
                }
            }
            if paper {
                for (k, lik) in lap.row(*i) {
                    let f = lik * dinv[k];
                    for (j, lkj) in lap.row(k) {
                        if uidx[j] != u32::MAX {
                            t.push((ui as u32, uidx[j], f * lkj));
                        }
                    }
                }
            }
        }
        let q = sparse::Csr::from_triplets(ulist.len(), t);
        let mut cols: Vec<u16> = known.iter().flat_map(|v| rows[*v as usize].iter().filter(|e| e.1 > 1e-7).map(|e| e.0)).collect();
        cols.sort_unstable();
        cols.dedup();
        let mut rhs: Vec<Vec<f64>> = Vec::with_capacity(cols.len());
        for c in &cols {
            let mut w = vec![0f64; comp.len()];
            for v in &known {
                w[local[*v as usize] as usize] = infl::channel(&rows[*v as usize], *c) as f64;
            }
            let mut lw = vec![0f64; comp.len()];
            lap.mul(&w, &mut lw);
            if paper {
                let s: Vec<f64> = lw.iter().zip(&dinv).map(|(a, b)| a * b).collect();
                let mut ls = vec![0f64; comp.len()];
                lap.mul(&s, &mut ls);
                rhs.push(ulist.iter().map(|i| -(lw[*i] + ls[*i])).collect());
            } else {
                rhs.push(ulist.iter().map(|i| -lw[*i]).collect());
            }
        }
        let sol = sparse::solve(&q, &rhs);
        let mut here = f32::INFINITY;
        let mut fresh: Vec<Infl> = vec![Vec::new(); ulist.len()];
        for (ci2, c) in cols.iter().enumerate() {
            for (k, x) in sol[ci2].iter().enumerate() {
                here = here.min(*x as f32);
                if *x > 0.0 {
                    fresh[k].push((*c, *x as f32));
                }
            }
        }
        min_before = min_before.min(here);
        if known.len() < 3 {
            report.low_confidence += 1;
        }
        report.components_detail.push(CompReport { vertices: comp.len(), matched: known.len(), unknown: ulist.len(), min_before_clamp: if here.is_finite() { here } else { 0.0 }, rigid: false });
        for (k, i) in ulist.iter().enumerate() {
            let v = comp[*i];
            let sum: f32 = fresh[k].iter().map(|e| e.1).sum();
            if sum > 1e-6 && sum.is_finite() {
                rows[v as usize] = std::mem::take(&mut fresh[k]);
                inpainted_reps.push(v);
            } else {
                fallback_reps.push(v);
                gave_up[v as usize] = true;
            }
        }
        for _ in 0..o.smooth_iterations {
            let mut next: Vec<(u32, Infl)> = Vec::new();
            for v in comp.iter().filter(|v| !matched[**v as usize] && !gave_up[**v as usize]) {
                let nb = &ttopo.nbr[*v as usize];
                if nb.is_empty() {
                    continue;
                }
                let mut acc: HashMap<u16, f32> = HashMap::new();
                for q in nb {
                    for e in &rows[*q as usize] {
                        *acc.entry(e.0).or_insert(0.0) += 0.5 * e.1 / nb.len() as f32;
                    }
                }
                for e in &rows[*v as usize] {
                    *acc.entry(e.0).or_insert(0.0) += 0.5 * e.1;
                }
                next.push((*v, acc.into_iter().collect()));
            }
            for (v, row) in next {
                rows[v as usize] = row;
            }
        }
    }
    if min_before.is_finite() {
        report.min_before_clamp = min_before;
    }
    fallback_reps.sort_unstable();
    fallback_reps.dedup();
    if !fallback_reps.is_empty() {
        let coarse = Surface::new(surf.pos.clone(), surf.tris.clone(), &stopo.rep, true);
        let src_flat: Vec<[f32; 3]> = surf.pos.iter().map(|p| p.to_array()).collect();
        let reach = (diag * 0.5).min(diagonal(&src_flat) * 0.25);
        for (k, v) in fallback_reps.iter().enumerate() {
            let p = tpos[*v as usize];
            let hit = if k < 5000 { coarse.nearest(p, reach, &|_| true) } else { None };
            rows[*v as usize] = match hit {
                Some(h) => row_at(&h),
                None => nearest_joint_row(p, &src_joint_pos, &jm.to).unwrap_or_default(),
            };
        }
        for piece in &rigid_pieces {
            let mut acc: HashMap<u16, f32> = HashMap::new();
            for v in piece {
                for e in &rows[*v as usize] {
                    *acc.entry(e.0).or_insert(0.0) += e.1;
                }
            }
            let mut one: Infl = acc.into_iter().collect();
            one.sort_by_key(|e| e.0);
            if !one.is_empty() {
                for v in piece {
                    rows[*v as usize] = one.clone();
                }
            }
        }
    }
    report.fallback = fallback_reps.len();
    report.inpainted = inpainted_reps.len();

    let allowed: Option<HashSet<u32>> = o.vertices.as_ref().map(|vs| vs.iter().flat_map(|v| ttopo.members(*v)).collect());
    let was_skinned = doc.meshes[o.target_mesh].skinned();
    let mut stats = Stats::default();
    for v in 0..n {
        let r = ttopo.rep[v] as usize;
        if report_matched(&matched, &ttopo, v) {
            report.matched += 1;
        } else {
            report.unmatched_vertices.push(v as u32);
        }
        if allowed.as_ref().is_some_and(|a| !a.contains(&(v as u32))) || rows[r].is_empty() {
            continue;
        }
        let old = read(&doc.meshes[o.target_mesh], v);
        let held: f64 = old.iter().filter(|e| infl::is_locked(&locked, e.0)).map(|e| e.1 as f64).sum();
        if held >= 1.0 - 1e-6 {
            stats.skipped += 1;
            continue;
        }
        if old.is_empty() {
            stats.unweighted += 1;
        }
        let mut row = rows[r].clone();
        row.retain(|e| e.1.is_finite() && e.1 > 0.0);
        let new = finalize(&old, row, &locked, Fill::Proportional);
        if store(doc, o.target_mesh, v, &old, &new) {
            stats.changed += 1;
        }
    }
    if !was_skinned && doc.meshes[o.target_mesh].skinned() {
        for node in doc.nodes.iter_mut().filter(|nd| nd.meshes.contains(&o.target_mesh)) {
            node.skinned = true;
        }
    }
    close(doc, &stats);
    report.matched_fraction = if n > 0 { report.matched as f32 / n as f32 } else { 0.0 };
    report.inpaint_mode = o.inpaint_mode.name();
    report.components_detail.sort_by_key(|c| std::cmp::Reverse(c.vertices));
    if report.low_confidence > 0 {
        report.warnings.push(format!("{} {} fewer than three matched vertices, so their weights are low confidence", report.low_confidence, if report.low_confidence == 1 { "component had" } else { "components had" }));
    }
    if let Some(uv) = report.uv.as_ref().filter(|u| u.overlap_decided > 0) {
        report.warnings.push(format!("{} target vertices sit in UV islands that overlap another island; the 3D distance chose the side", uv.overlap_decided));
    }
    if report.min_before_clamp < -0.03 {
        report.warnings.push(format!("inpainting produced weights as low as {:.4} before clamping, below the -0.03 expected for a clean region", report.min_before_clamp));
    }
    if report.matched_fraction < 0.5 {
        report.warnings.push("fewer than half of the vertices matched; the meshes may differ in position or scale, so try aligning them (fit) or raising the distance".to_string());
    }
    Ok((stats, report))
}

fn report_matched(matched: &[bool], topo: &Topo, v: usize) -> bool {
    matched[topo.rep[v] as usize]
}
