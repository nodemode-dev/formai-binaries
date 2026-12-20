use std::collections::HashMap;

use frg_core::{Document, Template};
use glam::Vec3;

use crate::cloud::{bbox, world_triangles, Cloud};

pub type Found = Vec<(String, [f32; 3], f32)>;

fn mean<'a>(it: impl Iterator<Item = &'a Vec3>) -> Option<Vec3> {
    let (mut s, mut n) = (Vec3::ZERO, 0.0f32);
    for p in it {
        s += *p;
        n += 1.0;
    }
    (n > 0.0).then(|| s / n)
}

fn zrange(c: &Cloud) -> (f32, f32) {
    c.pts.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |a, p| (a.0.min(p.z), a.1.max(p.z)))
}

fn largest_gap(sorted: &[f32], min_gap: f32) -> Option<f32> {
    let mut best = (0.0f32, 0.0f32);
    for w in sorted.windows(2) {
        if w[1] - w[0] > best.0 {
            best = (w[1] - w[0], (w[0] + w[1]) * 0.5);
        }
    }
    (best.0 > min_gap).then_some(best.1)
}

fn mid_y(c: &Cloud, z: f32, band: f32, max_x: f32, min_y: f32) -> Option<f32> {
    bbox(c.pts.iter().filter(|p| (p.z - z).abs() < band && p.x.abs() <= max_x && p.y > min_y)).map(|b| (b.0.y + b.1.y) * 0.5)
}

fn world(c: &Cloud, out: Vec<(String, Vec3, f32)>) -> Found {
    out.into_iter().map(|(id, p, conf)| (id, c.to_world(p).to_array(), conf)).collect()
}

pub fn quadruped(c: &Cloud, t: &Template) -> Found {
    let h = c.h;
    let (zmin, zmax) = zrange(c);
    let len = (zmax - zmin).max(1e-4);
    let feet = c.range(0.0, 0.06 * h);
    let mut zs: Vec<f32> = feet.iter().map(|p| p.z).collect();
    zs.sort_by(f32::total_cmp);
    let split = largest_gap(&zs, 0.04 * len).unwrap_or((zmin + zmax) * 0.5);
    let cluster = |sx: f32, front: bool| -> Option<Vec3> { mean(feet.iter().filter(|p| (p.z > split) == front && p.x * sx > 0.0)) };
    let foot = |sx: f32, front: bool| -> Vec3 {
        cluster(sx, front)
            .or_else(|| cluster(-sx, front).map(|m| Vec3::new(-m.x, m.y, m.z)))
            .unwrap_or(Vec3::new(sx * 0.07 * h, 0.0, if front { zmin + 0.7 * len } else { zmin + 0.3 * len }))
    };
    let sym = |a: Vec3, c: Vec3| -> [Vec3; 2] {
        let m = (a.x.abs() + c.x.abs()) * 0.5;
        let (y, z) = ((a.y + c.y) * 0.5, (a.z + c.z) * 0.5);
        [Vec3::new(m, y, z), Vec3::new(-m, y, z)]
    };
    let f = sym(foot(1.0, true), foot(-1.0, true));
    let b = sym(foot(1.0, false), foot(-1.0, false));
    let front_z = (f[0].z + f[1].z) * 0.5;
    let hind_z = (b[0].z + b[1].z) * 0.5;
    let (z0, z1) = (hind_z + 0.25 * (front_z - hind_z), hind_z + 0.75 * (front_z - hind_z));
    let inner: Vec<f32> = c.pts.iter().filter(|p| p.z >= z0 && p.z <= z1 && p.y > 0.12 * h).map(|p| p.y).collect();
    let (belly, back) = if inner.len() > 8 { (inner[inner.len() / 50], inner[inner.len() - 1 - inner.len() / 50]) } else { (0.35 * h, 0.65 * h) };
    let depth = (back - belly).max(0.02 * h);
    let hs = belly + 0.48 * depth;
    let hh = belly + 0.5 * depth;
    let pelvis_z = (b[0].z + b[1].z) * 0.5 + 0.105 * hh;
    let pelvis = Vec3::new(0.0, belly + 0.30 * depth, pelvis_z);
    let chest = Vec3::new(0.0, belly + 0.63 * depth, pelvis.z + 0.56 * (front_z - pelvis.z));
    let neck_z = front_z + 0.11 * (front_z - pelvis.z);
    let neck = Vec3::new(0.0, belly + 0.61 * depth, neck_z);
    let blob = mean(c.pts.iter().filter(|p| p.z > neck_z + 0.04 * len && p.y > belly + 0.5 * depth));
    let head = blob.map_or(Vec3::new(0.0, belly + 0.84 * depth, neck_z + 0.11 * len), |m| Vec3::new(0.0, m.y - 0.02 * h, m.z - 0.31 * (zmax - neck_z - 0.04 * len).max(0.0)));
    let snout_y = mean(c.pts.iter().filter(|p| p.z > zmax - 0.04 * len)).map_or(head.y, |m| m.y);
    let snout = Vec3::new(0.0, snout_y, zmax - 0.01 * len);
    let tail_y = mean(c.pts.iter().filter(|p| p.z < zmin + 0.04 * len)).map_or(0.5 * h, |m| m.y);
    let conf = 0.5;
    let mut out: Vec<(String, Vec3, f32)> = vec![("head".into(), head, conf), ("neck".into(), neck, conf), ("chest".into(), chest, conf), ("pelvis".into(), pelvis, conf), ("snout".into(), snout, conf)];
    if t.tail > 0 {
        out.push(("tail_tip".into(), Vec3::new(0.0, tail_y, zmin + 0.01 * len), 0.4));
    }
    let m = t.neck as usize;
    for k in 1..m {
        let u = k as f32 / m as f32;
        let p = neck.lerp(head, u);
        let y = mid_y(c, p.z, 0.03 * len, 0.5 * len, belly).map_or(p.y, |y| 0.5 * (y + p.y));
        out.push((format!("neck_mid_{k:02}"), Vec3::new(0.0, y, p.z), 0.35));
    }
    if t.jaw {
        out.push(("jaw".into(), Vec3::new(0.0, head.y - 0.03 * h, head.z + 0.25 * (snout.z - head.z)), 0.3));
    }
    let head_top = bbox(c.pts.iter().filter(|p| (p.z - head.z).abs() < 0.05 * len && p.y > belly)).map_or(head.y + 0.08 * h, |b| b.1.y);
    let head_w = bbox(c.pts.iter().filter(|p| (p.z - head.z).abs() < 0.05 * len && p.y > belly)).map_or(0.05 * h, |b| b.1.x.max(0.02 * h));
    for (i, (sfx, sx)) in [("l", 1.0f32), ("r", -1.0)].into_iter().enumerate() {
        let (fx, bx) = (f[i], b[i]);
        let toe_z = bx.z - 0.02 * hh;
        let fz = fx.z - 0.04 * hs;
        out.push((format!("shoulder_{sfx}"), Vec3::new(fx.x, hs, fz), conf));
        out.push((format!("elbow_{sfx}"), Vec3::new(fx.x, 0.53 * hs, fz - 0.01 * hs), conf));
        out.push((format!("front_ankle_{sfx}"), Vec3::new(fx.x, 0.14 * hs, fz), conf));
        out.push((format!("front_toe_{sfx}"), Vec3::new(fx.x, 0.02 * hs, fz + 0.10 * hs), conf));
        out.push((format!("hip_{sfx}"), Vec3::new(bx.x, hh, toe_z + 0.06 * hh), conf));
        if t.digitigrade {
            out.push((format!("stifle_{sfx}"), Vec3::new(bx.x, 0.62 * hh, toe_z + 0.11 * hh), conf));
            out.push((format!("hock_{sfx}"), Vec3::new(bx.x, 0.32 * hh, toe_z - 0.10 * hh), conf));
            out.push((format!("hind_toe_{sfx}"), Vec3::new(bx.x, 0.02 * hh, toe_z), conf));
        } else {
            out.push((format!("stifle_{sfx}"), Vec3::new(bx.x, 0.55 * hh, toe_z + 0.10 * hh), conf));
            out.push((format!("hock_{sfx}"), Vec3::new(bx.x, 0.12 * hh, toe_z - 0.10 * hh), conf));
            out.push((format!("hind_toe_{sfx}"), Vec3::new(bx.x, 0.02 * hh, toe_z + 0.12 * hh), conf));
        }
        if t.ears {
            let base = Vec3::new(sx * 0.5 * head_w, head_top - 0.1 * (head_top - head.y), head.z - 0.01 * len);
            out.push((format!("ear_base_{sfx}"), base, 0.3));
            out.push((format!("ear_tip_{sfx}"), base + Vec3::new(sx * 0.1 * head_w, 0.06 * h, -0.01 * len), 0.3));
        }
    }
    world(c, out)
}

pub fn bird(c: &Cloud, t: &Template) -> Found {
    let h = c.h;
    let (zmin, zmax) = zrange(c);
    let len = (zmax - zmin).max(1e-4);
    let span = c.pts.iter().fold(0.0f32, |a, p| a.max(p.x.abs())).max(1e-4);
    let band = |a: f32, b: f32| bbox(c.pts.iter().filter(|p| p.x.abs() >= a * span && p.x.abs() <= b * span));
    let mid = |b: Option<(Vec3, Vec3)>, f: f32, fallback: Vec3| b.map_or(fallback, |b| Vec3::new(f * span, (b.0.y + b.1.y) * 0.5, (b.0.z + b.1.z) * 0.5));
    let root_b = band(0.1, 0.22);
    let chord = root_b.map_or(0.15 * len, |b| b.1.z - b.0.z).max(0.05 * len);
    let wz = root_b.map_or((zmin + zmax) * 0.5, |b| (b.0.z + b.1.z) * 0.5);
    let core = |z: f32, w: f32| bbox(c.pts.iter().filter(|p| p.x.abs() < 0.12 * span && (p.z - z).abs() < w));
    let chest_y = core(wz, 0.5 * chord).map_or(0.5 * h, |b| b.1.y - 0.1 * chord);
    let chest = Vec3::new(0.0, chest_y, wz);
    let tip_b = band(0.93, 1.0);
    let root = mid(root_b, 0.08, Vec3::new(0.08 * span, chest_y, wz));
    let tip = mid(tip_b, 1.0, Vec3::new(span, chest_y, wz));
    let elbow = mid(band(0.34, 0.46), 0.4, root.lerp(tip, 0.4));
    let wrist = mid(band(0.64, 0.76), 0.7, root.lerp(tip, 0.7));
    let head_blob = mean(c.pts.iter().filter(|p| p.x.abs() < 0.12 * span && p.z > zmax - 0.22 * len));
    let head = head_blob.map_or(Vec3::new(0.0, chest_y, zmax - 0.1 * len), |m| Vec3::new(0.0, m.y, m.z - 0.03 * len));
    let beak_y = mean(c.pts.iter().filter(|p| p.z > zmax - 0.03 * len)).map_or(head.y, |m| m.y);
    let beak = Vec3::new(0.0, beak_y, zmax - 0.005 * len);
    let body_len = (chord * 1.1).clamp(0.08 * len, 0.35 * len);
    let pelvis = Vec3::new(0.0, chest_y, wz - 0.5 * body_len);
    let tail_y = mean(c.pts.iter().filter(|p| p.z < zmin + 0.04 * len)).map_or(chest_y, |m| m.y);
    let conf = 0.35;
    let mut out: Vec<(String, Vec3, f32)> = vec![
        ("head".into(), head, conf),
        ("beak".into(), beak, conf),
        ("neck".into(), chest.lerp(head, 0.12), conf),
        ("chest".into(), chest, conf),
        ("pelvis".into(), pelvis, conf),
        ("tail_tip".into(), Vec3::new(0.0, tail_y, zmin + 0.01 * len), 0.3),
    ];
    let m = t.neck as usize;
    let base = chest.lerp(head, 0.12);
    for k in 1..m {
        let p = base.lerp(head, k as f32 / m as f32);
        let y = core(p.z, 0.02 * len).map_or(p.y, |b| (b.0.y + b.1.y) * 0.5);
        out.push((format!("neck_mid_{k:02}"), Vec3::new(0.0, y, p.z), 0.3));
    }
    if t.jaw {
        out.push(("jaw".into(), Vec3::new(0.0, head.y - 0.02 * h, head.z + 0.3 * (beak.z - head.z)), 0.3));
    }
    let hangs = h > 0.4 * len;
    let thick = 0.4 * chord;
    let bw = core(pelvis.z, 0.05 * len).map_or(0.03 * len, |b| b.1.x.max(0.01 * len));
    let low = c.range(0.0, 0.1 * h);
    for (sfx, sx) in [("l", 1.0f32), ("r", -1.0)] {
        out.push((format!("wing_root_{sfx}"), Vec3::new(sx * root.x, root.y, root.z), conf));
        out.push((format!("wing_elbow_{sfx}"), Vec3::new(sx * elbow.x, elbow.y, elbow.z), conf));
        out.push((format!("wing_wrist_{sfx}"), Vec3::new(sx * wrist.x, wrist.y, wrist.z), conf));
        out.push((format!("wing_tip_{sfx}"), Vec3::new(sx * tip.x, tip.y, tip.z), conf));
        let mut hip = Vec3::new(sx * 0.5 * bw, pelvis.y - 0.5 * thick, pelvis.z);
        let toe = if hangs {
            let foot = mean(low.iter().filter(|p| p.x * sx > 0.0 && p.z < zmax - 0.25 * len)).unwrap_or(Vec3::new(sx * 0.5 * bw, 0.0, pelvis.z));
            hip.z = pelvis.z + 0.3 * (foot.z - pelvis.z);
            Vec3::new(foot.x, 0.02 * h, foot.z)
        } else {
            let leg = (0.38 * len).min(pelvis.z - zmin - 0.02 * len).max(0.05 * len);
            Vec3::new(sx * 0.5 * bw, hip.y, pelvis.z - leg)
        };
        let leg = toe - hip;
        let fwd = Vec3::Z * (0.03 * len);
        out.push((format!("hip_{sfx}"), hip, conf));
        out.push((format!("knee_{sfx}"), hip + leg * 0.3 + if hangs { fwd } else { Vec3::Y * (0.02 * len) }, conf));
        out.push((format!("ankle_{sfx}"), hip + leg * 0.72 - if hangs { fwd * 0.5 } else { Vec3::ZERO }, conf));
        out.push((format!("toe_{sfx}"), toe, conf));
    }
    world(c, out)
}

fn axis_of(c: &Cloud) -> usize {
    let (lo, hi) = bbox(c.pts.iter()).unwrap_or((Vec3::ZERO, Vec3::ONE));
    let d = hi - lo;
    if d.y >= d.x && d.y >= d.z {
        1
    } else if d.z >= d.x {
        2
    } else {
        0
    }
}

pub fn tentacle(c: &Cloud, t: &Template) -> Found {
    let n = (if t.segments > 0 { t.segments as usize } else { t.spine as usize }).clamp(2, 64);
    let (lo, hi) = bbox(c.pts.iter()).unwrap_or((Vec3::ZERO, Vec3::ONE));
    let a = axis_of(c);
    let (a0, a1) = (lo[a], hi[a]);
    let span = (a1 - a0).max(1e-5);
    let mut slabs: Vec<Option<Vec3>> = vec![None; n + 1];
    let mut sums = vec![(Vec3::ZERO, 0.0f32); n + 1];
    for p in &c.pts {
        let k = (((p[a] - a0) / span) * n as f32).round().clamp(0.0, n as f32) as usize;
        sums[k].0 += *p;
        sums[k].1 += 1.0;
    }
    for (k, s) in sums.iter().enumerate() {
        if s.1 > 0.0 {
            slabs[k] = Some(s.0 / s.1);
        }
    }
    let spread = |range: std::ops::Range<usize>| -> f32 {
        let mut total = 0.0;
        let mut cnt = 0.0;
        for k in range {
            if let Some(m) = slabs[k] {
                for p in c.pts.iter().filter(|p| ((p[a] - a0) / span * n as f32).round() as usize == k) {
                    total += (*p - m).length();
                    cnt += 1.0;
                }
            }
        }
        if cnt > 0.0 {
            total / cnt
        } else {
            0.0
        }
    };
    let edge = (n / 8).max(1);
    let rev = spread(n + 1 - edge..n + 1) > spread(0..edge);
    let mut line: Vec<Vec3> = Vec::with_capacity(n + 1);
    let mut last = Vec3::ZERO;
    for (k, slab) in slabs.iter().enumerate() {
        let mut p = slab.unwrap_or(last);
        p[a] = a0 + span * k as f32 / n as f32;
        last = p;
        line.push(p);
    }
    for k in (0..=n).rev() {
        if slabs[k].is_none() {
            let nearest = (0..=n).filter(|j| slabs[*j].is_some()).min_by_key(|j| j.abs_diff(k));
            if let Some(j) = nearest {
                let mut p = slabs[j].unwrap_or(line[k]);
                p[a] = line[k][a];
                line[k] = p;
            }
        }
    }
    if rev {
        line.reverse();
    }
    let mut out: Vec<(String, Vec3, f32)> = vec![("root".into(), line[0], 0.45), ("tip".into(), line[n], 0.45)];
    for (k, p) in line.iter().enumerate().take(n).skip(1) {
        out.push((format!("mid_{k:02}"), *p, 0.4));
    }
    world(c, out)
}

pub fn multileg(c: &Cloud, t: &Template) -> Found {
    let h = c.h;
    let (zmin, zmax) = zrange(c);
    let len = (zmax - zmin).max(1e-4);
    let pairs = (t.legs as usize).clamp(2, 8);
    let segs = (t.segments as usize).clamp(3, 4);
    let top: Vec<&Vec3> = c.pts.iter().filter(|p| p.y > 0.55 * h).collect();
    let (mut zlo, mut zhi) = top.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |a, p| (a.0.min(p.z), a.1.max(p.z)));
    if !zlo.is_finite() || zhi - zlo < 0.1 * len {
        (zlo, zhi) = (zmin, zmax);
    }
    let shrink = 0.08 * (zhi - zlo);
    let (zlo, zhi) = (zlo + shrink, zhi - shrink);
    let pitch = (zhi - zlo) / pairs as f32;
    let body_y = mean(top.iter().copied()).map_or(0.6 * h, |m| m.y);
    let mut out: Vec<(String, Vec3, f32)> = vec![("root".into(), Vec3::new(0.0, body_y, zmin + 0.02 * len), 0.35), ("tip".into(), Vec3::new(0.0, body_y, zmax - 0.02 * len), 0.35)];
    for p in 1..=pairs {
        let zp = zlo + (p as f32 - 0.5) * pitch;
        let bw = top.iter().filter(|q| (q.z - zp).abs() < 0.5 * pitch).fold(0.0f32, |a, q| a.max(q.x.abs())).max(0.02 * h);
        for (sfx, sx) in [("l", 1.0f32), ("r", -1.0)] {
            let attach = Vec3::new(sx * 0.9 * bw, body_y, zp);
            let tip = c
                .pts
                .iter()
                .filter(|q| q.x * sx > 0.0 && (q.z - zp).abs() < 0.6 * pitch)
                .max_by(|a, b| {
                    let s = |q: &Vec3| Vec3::new(q.x - attach.x, 0.0, q.z - attach.z).length() - 0.5 * q.y;
                    s(a).total_cmp(&s(b))
                })
                .copied()
                .unwrap_or(Vec3::new(sx * 0.6 * h, 0.0, zp));
            let bump = (attach.y - tip.y).max(0.05 * h) * 0.3;
            for j in 1..=segs + 1 {
                let u = (j - 1) as f32 / segs as f32;
                let mut q = attach.lerp(tip, u);
                q.y += bump * (std::f32::consts::PI * u).sin();
                out.push((format!("leg_{p:02}_{j}_{sfx}"), q, 0.3));
            }
        }
    }
    world(c, out)
}

struct Comp {
    lo: Vec3,
    hi: Vec3,
}

impl Comp {
    fn centre(&self) -> Vec3 {
        (self.lo + self.hi) * 0.5
    }

    fn dims(&self) -> Vec3 {
        self.hi - self.lo
    }

    fn diag(&self) -> f32 {
        self.dims().length()
    }
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

fn components(doc: &Document) -> Vec<Comp> {
    let tris = world_triangles(doc);
    let Some((lo, hi)) = bbox(tris.iter().flatten()) else { return Vec::new() };
    let q = ((hi - lo).length() * 1e-4).max(1e-9);
    let mut ids: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let mut pts: Vec<Vec3> = Vec::new();
    let mut key = |p: Vec3, pts: &mut Vec<Vec3>| -> usize {
        let k = ((p.x / q).round() as i64, (p.y / q).round() as i64, (p.z / q).round() as i64);
        *ids.entry(k).or_insert_with(|| {
            pts.push(p);
            pts.len() - 1
        })
    };
    let mut corner: Vec<[usize; 3]> = Vec::with_capacity(tris.len());
    for t in &tris {
        corner.push([key(t[0], &mut pts), key(t[1], &mut pts), key(t[2], &mut pts)]);
    }
    let mut parent: Vec<usize> = (0..pts.len()).collect();
    for c in &corner {
        let (a, b) = (find(&mut parent, c[0]), find(&mut parent, c[1]));
        parent[a] = b;
        let (a, b) = (find(&mut parent, c[1]), find(&mut parent, c[2]));
        parent[a] = b;
    }
    let mut boxes: HashMap<usize, Comp> = HashMap::new();
    for (i, p) in pts.iter().enumerate() {
        let r = find(&mut parent, i);
        let e = boxes.entry(r).or_insert(Comp { lo: *p, hi: *p });
        e.lo = e.lo.min(*p);
        e.hi = e.hi.max(*p);
    }
    let mut list: Vec<Comp> = boxes.into_values().collect();
    list.sort_by(|a, b| b.diag().total_cmp(&a.diag()));
    list
}

fn sorted(v: Vec3) -> [f32; 3] {
    let mut a = v.to_array();
    a.sort_by(f32::total_cmp);
    a
}

fn floor_centre(comps: &[Comp]) -> (Vec3, Vec3, f32) {
    let lo = comps.iter().fold(Vec3::splat(f32::INFINITY), |a, c| a.min(c.lo));
    let hi = comps.iter().fold(Vec3::splat(f32::NEG_INFINITY), |a, c| a.max(c.hi));
    ((lo + hi) * 0.5, Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5), (hi - lo).length())
}

pub fn mechanical(doc: &Document, t: &Template) -> Found {
    let comps = components(doc);
    if comps.is_empty() {
        return Vec::new();
    }
    let (centre, floor, diag) = floor_centre(&comps);
    let mut out: Vec<(String, Vec3, f32)> = vec![("root".into(), floor, 0.4), ("body".into(), comps[0].centre(), 0.4)];
    let mut used = vec![false; comps.len()];
    used[0] = true;
    let mut wheels: Vec<usize> = Vec::new();
    let mut pistons: Vec<usize> = Vec::new();
    for (i, c) in comps.iter().enumerate().skip(1) {
        let d = sorted(c.dims());
        if c.diag() < 0.01 * diag {
            continue;
        }
        if d[2] > 0.0 && d[1] / d[2] > 0.7 && d[0] / d[2] < 0.65 {
            wheels.push(i);
        } else if d[1] > 0.0 && d[2] / d[1] > 2.5 {
            pistons.push(i);
        }
    }
    for (k, i) in wheels.iter().take(t.tail as usize).enumerate() {
        let c = &comps[*i];
        let d = c.dims();
        let ax = if d.x <= d.y && d.x <= d.z {
            Vec3::X
        } else if d.y <= d.z {
            Vec3::Y
        } else {
            Vec3::Z
        };
        let r = 0.5 * sorted(d)[2];
        used[*i] = true;
        out.push((format!("wheel_{:02}", k + 1), c.centre(), 0.4));
        out.push((format!("wheel_{:02}_axis", k + 1), c.centre() + ax * r, 0.4));
    }
    for (k, i) in pistons.iter().take(t.legs as usize).enumerate() {
        let c = &comps[*i];
        let d = c.dims();
        let ax = if d.x >= d.y && d.x >= d.z {
            Vec3::X
        } else if d.y >= d.z {
            Vec3::Y
        } else {
            Vec3::Z
        };
        let half = 0.5 * d.dot(ax);
        let (a, b) = (c.centre() - ax * half, c.centre() + ax * half);
        let (base, rod) = if a.distance(centre) <= b.distance(centre) { (a, b) } else { (b, a) };
        used[*i] = true;
        out.push((format!("piston_{:02}_base", k + 1), base, 0.4));
        out.push((format!("piston_{:02}_rod", k + 1), rod, 0.4));
    }
    let mut k = 1;
    for (i, c) in comps.iter().enumerate() {
        if k > t.segments as usize {
            break;
        }
        if used[i] || c.diag() < 0.01 * diag {
            continue;
        }
        out.push((format!("part_{k:02}"), c.centre(), 0.4));
        k += 1;
    }
    out.into_iter().map(|(id, p, conf)| (id, p.to_array(), conf)).collect()
}

pub fn prop(doc: &Document, t: &Template) -> Found {
    let comps = components(doc);
    if comps.is_empty() {
        return Vec::new();
    }
    let (centre, floor, diag) = floor_centre(&comps);
    let mut out: Vec<(String, Vec3, f32)> = vec![("root".into(), floor, 0.4), ("body".into(), centre, 0.4)];
    let extra: Vec<&Comp> = comps.iter().skip(1).filter(|c| c.diag() >= 0.01 * diag).collect();
    let n = t.segments as usize;
    let top = comps.iter().fold(f32::NEG_INFINITY, |a, c| a.max(c.hi.y));
    let width = comps.iter().fold(0.0f32, |a, c| a.max(c.hi.x - c.lo.x));
    for k in 0..n {
        let p = match extra.get(k) {
            Some(c) => c.centre(),
            None => Vec3::new(centre.x + (k as f32 + 0.5 - n as f32 * 0.5) * 0.6 * width / n.max(1) as f32, top, centre.z),
        };
        out.push((format!("socket_{:02}", k + 1), p, 0.3));
    }
    out.into_iter().map(|(id, p, conf)| (id, p.to_array(), conf)).collect()
}
