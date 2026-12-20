use frg_core::{Document, TemplateKind};
use glam::{Mat4, Vec3};

pub struct Cloud {
    pub pts: Vec<Vec3>,
    pub h: f32,
    floor: f32,
    origin: Vec3,
    fwd: Vec3,
    left: Vec3,
}

pub fn world_triangles(doc: &Document) -> Vec<[Vec3; 3]> {
    let world = doc.world_matrices();
    let mut at: Vec<Option<usize>> = vec![None; doc.meshes.len()];
    for (ni, n) in doc.nodes.iter().enumerate() {
        for m in &n.meshes {
            if let Some(slot) = at.get_mut(*m) {
                slot.get_or_insert(ni);
            }
        }
    }
    let mut out = Vec::new();
    for (mi, mesh) in doc.meshes.iter().enumerate() {
        let m = match at[mi] {
            Some(ni) if !mesh.skinned() => world[ni],
            _ => Mat4::IDENTITY,
        };
        for t in mesh.indices.as_chunks::<3>().0 {
            let get = |i: u32| mesh.positions.get(i as usize).map(|p| m.transform_point3(Vec3::from(*p)));
            if let (Some(a), Some(b), Some(c)) = (get(t[0]), get(t[1]), get(t[2])) {
                out.push([a, b, c]);
            }
        }
    }
    out
}

fn sample(tris: &[[Vec3; 3]], spacing: f32) -> Vec<Vec3> {
    let count = |s: f32| -> f64 {
        tris.iter()
            .map(|t| {
                let area = 0.5 * (t[1] - t[0]).cross(t[2] - t[0]).length();
                let k = (area.sqrt() / s).ceil().max(1.0) as f64;
                (k + 1.0) * (k + 2.0) * 0.5
            })
            .sum()
    };
    let mut s = spacing;
    while count(s) > 3.0e6 && s < spacing * 20.0 {
        s *= 1.25;
    }
    let mut out = Vec::new();
    for t in tris {
        let area = 0.5 * (t[1] - t[0]).cross(t[2] - t[0]).length();
        let k = ((area.sqrt() / s).ceil().max(1.0) as usize).min(400);
        for i in 0..=k {
            for j in 0..=(k - i) {
                let (u, v) = (i as f32 / k as f32, j as f32 / k as f32);
                out.push(t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * v);
            }
        }
    }
    out
}

fn symmetric_centre(values: impl Iterator<Item = f32> + Clone, lo: f32, hi: f32, span: f32) -> f32 {
    let mid = (lo + hi) * 0.5;
    let width = (span / 500.0).max(1e-6);
    let half = (((hi - lo) * 0.5) / width).ceil() as i64 + 4;
    let bins = (half * 2 + 1) as usize;
    let mut hist = vec![0f32; bins];
    for v in values {
        let b = (((v - mid) / width).round() as i64 + half).clamp(0, bins as i64 - 1) as usize;
        hist[b] += 1.0;
    }
    let reach = (0.04 * span / width) as i64;
    let mut best = (f64::NEG_INFINITY, 0i64);
    for shift in -reach..=reach {
        let mut score = 0.0f64;
        for (b, h) in hist.iter().enumerate() {
            if *h == 0.0 {
                continue;
            }
            let m = (2 * shift + 2 * half) - b as i64;
            if m >= 0 && (m as usize) < bins {
                score += (*h * hist[m as usize]) as f64;
            }
        }
        if score > best.0 {
            best = (score, shift);
        }
    }
    mid + best.1 as f32 * width
}

fn mirror_score(world: &[Vec3], lat: usize, body: usize, lo: Vec3, hi: Vec3) -> f32 {
    const N: usize = 32;
    let (la, lb) = (lo[lat], hi[lat]);
    let (ba, bb) = (lo[body], hi[body]);
    let mut hist = vec![0f32; N * N];
    for p in world {
        let i = (((p[lat] - la) / (lb - la).max(1e-9)) * N as f32).clamp(0.0, N as f32 - 1.0) as usize;
        let j = (((p[body] - ba) / (bb - ba).max(1e-9)) * N as f32).clamp(0.0, N as f32 - 1.0) as usize;
        hist[i * N + j] += 1.0;
    }
    let mut same = 0.0;
    for i in 0..N {
        for j in 0..N {
            same += hist[i * N + j].min(hist[(N - 1 - i) * N + j]);
        }
    }
    same / world.len().max(1) as f32
}

fn bird_axis_sign(tris: &[[Vec3; 3]], world: &[Vec3], lo: Vec3, hi: Vec3) -> (usize, f32) {
    let body = if mirror_score(world, 0, 2, lo, hi) >= mirror_score(world, 2, 0, lo, hi) { 2 } else { 0 };
    let span = (hi[body] - lo[body]).max(1e-9);
    let (mut first, mut last) = (0u32, 0u32);
    for p in tris.iter().flatten() {
        let t = (p[body] - lo[body]) / span;
        if t < 0.25 {
            first += 1;
        } else if t > 0.75 {
            last += 1;
        }
    }
    (body, if last >= first { 1.0 } else { -1.0 })
}

impl Cloud {
    pub fn from_document(doc: &Document, kind: TemplateKind) -> Option<Cloud> {
        let tris = world_triangles(doc);
        if tris.is_empty() {
            return None;
        }
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for t in &tris {
            for p in t {
                lo = lo.min(*p);
                hi = hi.max(*p);
            }
        }
        let h = hi.y - lo.y;
        if !h.is_finite() || h <= 1e-6 {
            return None;
        }
        let world = sample(&tris, h / 400.0);
        let band = |a: f32, b: f32| world.iter().filter(move |p| p.y >= lo.y + a * h && p.y <= lo.y + b * h);
        let mean_of = |it: &mut dyn Iterator<Item = &Vec3>, ax: usize| {
            let (mut s, mut n) = (0.0f64, 0u64);
            for p in it {
                s += p[ax] as f64;
                n += 1;
            }
            if n == 0 {
                0.0
            } else {
                (s / n as f64) as f32
            }
        };
        let fwd = if kind == TemplateKind::Humanoid {
            let (mut mnx, mut mxx, mut mnz, mut mxz) = (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY);
            for p in band(0.65, 0.9) {
                mnx = mnx.min(p.x);
                mxx = mxx.max(p.x);
                mnz = mnz.min(p.z);
                mxz = mxz.max(p.z);
            }
            let lateral_x = (mxx - mnx) >= (mxz - mnz) * 0.9;
            let ax = if lateral_x { 2 } else { 0 };
            let feet = mean_of(&mut band(0.0, 0.04), ax);
            let legs = mean_of(&mut band(0.15, 0.30), ax);
            let sign = if feet >= legs { 1.0 } else { -1.0 };
            if lateral_x { Vec3::new(0.0, 0.0, sign) } else { Vec3::new(sign, 0.0, 0.0) }
        } else if kind == TemplateKind::Bird {
            let (ax, sign) = bird_axis_sign(&tris, &world, lo, hi);
            if ax == 2 { Vec3::new(0.0, 0.0, sign) } else { Vec3::new(sign, 0.0, 0.0) }
        } else {
            let along_z = (hi.z - lo.z) >= (hi.x - lo.x);
            let ax = if along_z { 2 } else { 0 };
            let (a, b) = (lo[ax], hi[ax]);
            let span = b - a;
            let mean_top = |from: bool| {
                let (mut s, mut n) = (0.0f64, 0u64);
                for p in &world {
                    let t = (p[ax] - a) / span;
                    if (from && t < 0.15) || (!from && t > 0.85) {
                        s += p.y as f64;
                        n += 1;
                    }
                }
                if n == 0 {
                    0.0
                } else {
                    s / n as f64
                }
            };
            let sign = if mean_top(false) >= mean_top(true) { 1.0 } else { -1.0 };
            if along_z { Vec3::new(0.0, 0.0, sign) } else { Vec3::new(sign, 0.0, 0.0) }
        };
        let left = Vec3::Y.cross(fwd);
        let lat = |p: &Vec3| p.dot(left);
        let (mut a, mut b) = (f32::INFINITY, f32::NEG_INFINITY);
        for p in &world {
            a = a.min(lat(p));
            b = b.max(lat(p));
        }
        let c_lat = symmetric_centre(world.iter().map(lat), a, b, h);
        let (mut fa, mut fb) = (f32::INFINITY, f32::NEG_INFINITY);
        for p in &world {
            fa = fa.min(p.dot(fwd));
            fb = fb.max(p.dot(fwd));
        }
        let origin = left * c_lat + fwd * ((fa + fb) * 0.5);
        let mut pts: Vec<Vec3> = world.iter().map(|p| Vec3::new((*p - origin).dot(left), p.y - lo.y, (*p - origin).dot(fwd))).collect();
        pts.sort_by(|a, b| a.y.total_cmp(&b.y));
        Some(Cloud { pts, h, floor: lo.y, origin, fwd, left })
    }

    pub fn to_world(&self, p: Vec3) -> Vec3 {
        self.origin + self.left * p.x + self.fwd * p.z + Vec3::Y * (p.y + self.floor)
    }

    pub fn range(&self, y0: f32, y1: f32) -> &[Vec3] {
        let a = self.pts.partition_point(|p| p.y < y0);
        let b = self.pts.partition_point(|p| p.y <= y1);
        &self.pts[a..b.max(a)]
    }
}

pub fn bbox<'a>(it: impl Iterator<Item = &'a Vec3>) -> Option<(Vec3, Vec3)> {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let mut any = false;
    for p in it {
        lo = lo.min(*p);
        hi = hi.max(*p);
        any = true;
    }
    any.then_some((lo, hi))
}
