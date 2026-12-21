use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// The eyes, lengths in head heights: where the eye line sits, the spacing of the two centres, each almond's
/// half-width, upper and lower arch and tilt, how far the eyeball sits behind the opening and its radius.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EyeParams {
    pub line: f32,
    pub spacing: f32,
    pub half_width: f32,
    pub upper: f32,
    pub lower: f32,
    pub tilt_deg: f32,
    pub inset: f32,
    pub ball: f32,
}

impl Default for EyeParams {
    fn default() -> Self {
        EyeParams { line: 0.45, spacing: 0.3, half_width: 0.085, upper: 0.075, lower: 0.04, tilt_deg: 5.0, inset: 0.012, ball: 0.1 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoseParams {
    pub height: f32,
    pub length: f32,
    pub width: f32,
    pub protrusion: f32,
}

impl Default for NoseParams {
    fn default() -> Self {
        NoseParams { height: 0.29, length: 0.11, width: 0.045, protrusion: 0.03 }
    }
}

/// The painted mouth: its height and half-width in head heights, the smile (corners up for positive), how far it
/// opens, the line's width, and the line and inner colours (sRGB, alpha).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MouthParams {
    pub height: f32,
    pub half_width: f32,
    pub smile: f32,
    pub open: f32,
    pub line_width: f32,
    pub line_color: [u8; 4],
    pub inner_color: [u8; 4],
}

impl Default for MouthParams {
    fn default() -> Self {
        MouthParams { height: 0.17, half_width: 0.075, smile: 0.3, open: 0.0, line_width: 0.008, line_color: [70, 28, 30, 255], inner_color: [120, 36, 40, 255] }
    }
}

/// The stylised head's shape. Lengths are in head heights (chin to crown) unless named in metres.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeadParams {
    pub height_m: f32,
    pub width: f32,
    pub depth: f32,
    pub jaw: f32,
    pub chin_forward: f32,
    pub cheek: f32,
    pub forehead: f32,
    pub crown: f32,
    pub ears: f32,
    pub neck_length: f32,
    pub neck_radius: f32,
    pub eyes: EyeParams,
    pub nose: NoseParams,
    pub mouth: MouthParams,
    pub rings: usize,
    pub segments: usize,
    pub paint_size: [usize; 2],
}

impl Default for HeadParams {
    fn default() -> Self {
        HeadParams {
            height_m: 0.23,
            width: 1.0,
            depth: 1.0,
            jaw: 0.85,
            chin_forward: 0.0,
            cheek: 0.3,
            forehead: 0.3,
            crown: 0.2,
            ears: 0.5,
            neck_length: 0.35,
            neck_radius: 0.14,
            eyes: EyeParams::default(),
            nose: NoseParams::default(),
            mouth: MouthParams::default(),
            rings: 72,
            segments: 112,
            paint_size: [1024, 512],
        }
    }
}

/// What a triangle of the head is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Region {
    Skin,
    Eye,
    Neck,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ToonMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub regions: Vec<Region>,
}

impl ToonMesh {
    /// The triangles of the given regions as a mesh of their own, unused vertices dropped, order kept. Draw
    /// `only(&[Region::Skin, Region::Neck])` with an eyeball of your own at each `ToonEye`, or the whole mesh, never
    /// both: the mesh's `Eye` caps lie exactly on `ToonEye::center` and `radius`, so a second ball there depth-fights.
    /// On a mesh put together by hand, a triangle that names a vertex past `positions` is left out, and normals or
    /// texture coordinates that are not one per vertex are left out whole, so the result's arrays always agree.
    pub fn only(&self, regions: &[Region]) -> ToonMesh {
        let count = self.positions.len();
        let (normals, uvs) = (self.normals.len() == count, self.uvs.len() == count);
        let mut map = vec![u32::MAX; count];
        let mut out = ToonMesh::default();
        for (t, r) in self.indices.as_chunks::<3>().0.iter().zip(&self.regions) {
            if !regions.contains(r) || t.iter().any(|v| *v as usize >= count) {
                continue;
            }
            for v in t {
                let vi = *v as usize;
                if map[vi] == u32::MAX {
                    map[vi] = out.positions.len() as u32;
                    out.positions.push(self.positions[vi]);
                    if normals {
                        out.normals.push(self.normals[vi]);
                    }
                    if uvs {
                        out.uvs.push(self.uvs[vi]);
                    }
                }
                out.indices.push(map[vi]);
            }
            out.regions.push(*r);
        }
        out
    }
}

/// One eye: the aperture's closed outline on the skin, the eyeball's centre and radius (metres). The eyeball's
/// texture coordinates follow frg-look's eye texture: the front hemisphere about the optical axis, radius 0.5 at 90
/// degrees. Seating: the skin is open inside the aperture (its rim is an open boundary of the skin), the eyeball's
/// front is `EyeParams::inset` head heights behind the skin surface at the aperture's centre, and outside the aperture
/// the skin stays in front of the ball (2.5 mm or more at the default head, 0.23 m). The head's mesh already holds this
/// eyeball as its `Eye` region; see `ToonMesh::only`.
#[derive(Debug, Clone, PartialEq)]
pub struct ToonEye {
    pub aperture: Vec<[f32; 3]>,
    pub center: [f32; 3],
    pub radius: f32,
}

/// An RGBA8 image, rows top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct Paint {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// A generated stylised head: the mesh (skin, eyeballs, neck, told apart by `ToonMesh::regions`), the eyes, the
/// painted mouth as a texture in the skin's texture coordinates and as a line on the surface. Colour the mesh by
/// region: the `Eye` triangles carry the eye texture's coordinates, not the skin's.
#[derive(Debug, Clone, PartialEq)]
pub struct ToonHead {
    pub mesh: ToonMesh,
    pub eyes: [ToonEye; 2],
    pub mouth_line: Vec<[f32; 3]>,
    pub mouth_paint: Paint,
    pub chin_y: f32,
    pub height_m: f32,
}

const SECTIONS: [[f32; 6]; 14] = [
    [0.000, 0.060, 0.030, 0.030, 0.200, 2.0],
    [0.040, 0.120, 0.060, 0.080, 0.170, 2.0],
    [0.120, 0.190, 0.100, 0.160, 0.130, 2.0],
    [0.220, 0.250, 0.160, 0.240, 0.090, 2.1],
    [0.340, 0.300, 0.200, 0.320, 0.050, 2.1],
    [0.480, 0.335, 0.220, 0.370, 0.020, 2.1],
    [0.620, 0.345, 0.235, 0.410, 0.000, 2.0],
    [0.700, 0.337, 0.230, 0.420, 0.000, 2.0],
    [0.760, 0.316, 0.220, 0.420, 0.000, 2.0],
    [0.880, 0.257, 0.190, 0.360, -0.010, 2.0],
    [0.920, 0.210, 0.170, 0.300, -0.020, 2.0],
    [0.960, 0.135, 0.140, 0.180, -0.040, 2.0],
    [0.985, 0.070, 0.090, 0.080, -0.040, 2.0],
    [1.000, 0.000, 0.000, 0.000, -0.040, 2.0],
];

fn pchip(xs: &[f32], ys: &[f32], x: f32) -> f32 {
    let n = xs.len();
    if x <= xs[0] {
        return ys[0];
    }
    if x >= xs[n - 1] {
        return ys[n - 1];
    }
    let i = (0..n - 1).find(|i| x < xs[i + 1]).unwrap_or(n - 2);
    let slope = |k: usize| (ys[k + 1] - ys[k]) / (xs[k + 1] - xs[k]);
    let tangent = |k: usize| -> f32 {
        if k == 0 {
            return slope(0);
        }
        if k == n - 1 {
            return slope(n - 2);
        }
        let (a, b) = (slope(k - 1), slope(k));
        if a * b <= 0.0 {
            0.0
        } else {
            let (h0, h1) = (xs[k] - xs[k - 1], xs[k + 1] - xs[k]);
            let (w1, w2) = (2.0 * h1 + h0, h1 + 2.0 * h0);
            (w1 + w2) / (w1 / a + w2 / b)
        }
    };
    let h = xs[i + 1] - xs[i];
    let t = (x - xs[i]) / h;
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * ys[i] + (t3 - 2.0 * t2 + t) * h * tangent(i) + (-2.0 * t3 + 3.0 * t2) * ys[i + 1] + (t3 - t2) * h * tangent(i + 1)
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn bump(t: f32) -> f32 {
    if t.abs() >= 1.0 {
        0.0
    } else {
        (1.0 - t * t).powi(2)
    }
}

/// The head's surface as a function of angle round the vertical axis (0 at the front, increasing towards the
/// subject's left, +x) and height in head heights (0 at the chin, 1 at the crown).
pub struct Surface {
    p: HeadParams,
    h_m: f32,
    y0: f32,
    columns: [Vec<f32>; 6],
}

impl Surface {
    pub fn new(p: &HeadParams) -> Surface {
        let columns: [Vec<f32>; 6] = std::array::from_fn(|k| SECTIONS.iter().map(|s| s[k]).collect());
        let h_m = p.height_m.max(0.01);
        Surface { p: *p, h_m, y0: p.neck_length * h_m, columns }
    }

    fn section(&self, h: f32) -> (f32, f32, f32, f32, f32) {
        let c = &self.columns;
        let v = |k: usize| pchip(&c[0], &c[k], h);
        let p = &self.p;
        let mut a = v(1) * p.width;
        a *= 1.0 + (p.jaw - 1.0) * (1.0 - smoothstep(0.0, 0.38, h));
        a += p.cheek * 0.035 * bump((h - 0.3) / 0.2) * p.width;
        let mut f = v(2) * p.depth;
        f += p.forehead * 0.03 * bump((h - 0.72) / 0.16);
        let mut b = v(3) * p.depth;
        b *= 1.0 + p.crown * 0.2 * smoothstep(0.45, 0.95, h);
        let zc = v(4) + p.chin_forward * 0.05 * (1.0 - smoothstep(0.0, 0.22, h));
        (a.max(0.0), f.max(0.0), b.max(0.0), zc, v(5))
    }

    pub fn eye_center(&self, side: f32) -> Vec2 {
        Vec2::new(side * 0.5 * self.p.eyes.spacing * self.h_m, self.y0 + self.p.eyes.line * self.h_m)
    }

    /// A point on the surface, metres.
    pub fn point(&self, phi: f32, h: f32) -> Vec3 {
        let (a, f, b, zc, n) = self.section(h.clamp(0.0, 1.0));
        let e = 2.0 / n.max(1.0);
        let (s, c) = phi.sin_cos();
        let mut x = a * s.signum() * s.abs().powf(e);
        let mut z = zc + if c >= 0.0 { f } else { b } * c.signum() * c.abs().powf(e);
        let p = &self.p;
        let nose = &p.nose;
        if c > 0.0 {
            let length = nose.length.max(1e-3);
            let nx = x / nose.width.max(1e-3);
            let bulb = bump(Vec2::new(nx, (h - nose.height - 0.25 * length) / (0.3 * length)).length());
            let along = ((h - nose.height) / length).clamp(0.0, 1.0);
            let ridge = bump(nx * 1.6) * (1.0 - along) * smoothstep(0.0, 0.15, along);
            z += nose.protrusion * bulb.max(0.55 * ridge);
        }
        let side = s.abs();
        if side > 0.85 {
            let ear = bump((h - 0.4) / 0.13) * smoothstep(0.85, 0.98, side) * bump(c / 0.35);
            x += s.signum() * p.ears * 0.04 * ear;
        }
        Vec3::new(x * self.h_m, self.y0 + h * self.h_m, z * self.h_m)
    }

    /// The surface point on the front whose front-view position is (x, y), metres; None off the front.
    pub fn front(&self, xy: Vec2) -> Option<(f32, f32, Vec3)> {
        let h = (xy.y - self.y0) / self.h_m;
        if !(0.0..=1.0).contains(&h) {
            return None;
        }
        let (mut lo, mut hi) = (-1.2f32, 1.2f32);
        if xy.x < self.point(lo, h).x || xy.x > self.point(hi, h).x {
            return None;
        }
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if self.point(mid, h).x < xy.x {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let phi = 0.5 * (lo + hi);
        Some((phi, h, self.point(phi, h)))
    }

    pub fn normal(&self, phi: f32, h: f32) -> Vec3 {
        let d = 1e-3;
        let du = self.point(phi + d, h) - self.point(phi - d, h);
        let dv = self.point(phi, (h + d).min(1.0)) - self.point(phi, (h - d).max(0.0));
        du.cross(dv).normalize_or_zero()
    }
}

struct Almond {
    center: Vec2,
    half: f32,
    upper: f32,
    lower: f32,
    angle: f32,
}

impl Almond {
    fn local(&self, p: Vec2) -> Vec2 {
        let d = p - self.center;
        let (s, c) = self.angle.sin_cos();
        Vec2::new(d.x * c + d.y * s, -d.x * s + d.y * c)
    }

    fn inside(&self, p: Vec2) -> bool {
        let l = self.local(p);
        let t = l.x / self.half;
        if t.abs() >= 1.0 {
            return false;
        }
        let w = 1.0 - t * t;
        l.y < self.upper * w.powf(0.8) && l.y > -self.lower * w.powf(0.9)
    }

    fn outline(&self, n: usize) -> Vec<Vec2> {
        let (s, c) = self.angle.sin_cos();
        let world = |l: Vec2| self.center + Vec2::new(l.x * c - l.y * s, l.x * s + l.y * c);
        let mut out = Vec::with_capacity(2 * n);
        for i in 0..n {
            let t = -1.0 + 2.0 * i as f32 / n as f32;
            out.push(world(Vec2::new(t * self.half, -self.lower * (1.0 - t * t).powf(0.9))));
        }
        for i in 0..n {
            let t = 1.0 - 2.0 * i as f32 / n as f32;
            out.push(world(Vec2::new(t * self.half, self.upper * (1.0 - t * t).powf(0.8))));
        }
        out
    }

    fn nearest_on_outline(&self, p: Vec2, outline: &[Vec2]) -> Vec2 {
        let mut best = (f32::MAX, p);
        for i in 0..outline.len() {
            let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
            let q = a + ab * t;
            let d = q.distance_squared(p);
            if d < best.0 {
                best = (d, q);
            }
        }
        best.1
    }
}

fn mouth_curve(m: &MouthParams, h_m: f32, y: f32, x: f32) -> f32 {
    let w = m.half_width * h_m;
    let t = (x / w.max(1e-6)).clamp(-1.0, 1.0);
    y + m.smile * 0.35 * w * t * t
}

/// Generates the stylised head.
pub fn generate(p: &HeadParams) -> ToonHead {
    let surf = Surface::new(p);
    let h_m = surf.h_m;
    let (rings, segs) = (p.rings.max(8), p.segments.max(12));
    let mut mesh = ToonMesh::default();
    let mut params: Vec<(f32, f32)> = Vec::new();
    for r in 0..rings {
        let h = r as f32 / rings as f32;
        for c in 0..=segs {
            let phi = -std::f32::consts::PI + std::f32::consts::TAU * c as f32 / segs as f32;
            params.push((phi, h));
            mesh.positions.push(surf.point(phi, h).to_array());
            mesh.uvs.push([c as f32 / segs as f32, 1.0 - h]);
        }
    }
    let bottom = mesh.positions.len() as u32;
    let b = surf.point(0.0, 0.0);
    let back = surf.point(std::f32::consts::PI, 0.0);
    mesh.positions.push(((b + back) * 0.5).to_array());
    mesh.uvs.push([0.5, 1.0]);
    params.push((0.0, 0.0));
    let top = mesh.positions.len() as u32;
    mesh.positions.push(surf.point(0.0, 1.0).to_array());
    mesh.uvs.push([0.5, 0.0]);
    params.push((0.0, 1.0));

    let almonds: Vec<Almond> = [1.0f32, -1.0]
        .iter()
        .map(|side| Almond { center: surf.eye_center(*side), half: p.eyes.half_width * h_m, upper: p.eyes.upper * h_m, lower: p.eyes.lower * h_m, angle: side * p.eyes.tilt_deg.to_radians() })
        .collect();
    let id = |r: usize, c: usize| (r * (segs + 1) + c) as u32;
    let mut tris: Vec<[u32; 3]> = Vec::new();
    for r in 0..rings - 1 {
        for c in 0..segs {
            tris.push([id(r, c), id(r, c + 1), id(r + 1, c + 1)]);
            tris.push([id(r, c), id(r + 1, c + 1), id(r + 1, c)]);
        }
    }
    for c in 0..segs {
        tris.push([id(rings - 1, c), id(rings - 1, c + 1), top]);
        tris.push([bottom, id(0, c + 1), id(0, c)]);
    }
    let front_xy = |v: u32| {
        let q = mesh.positions[v as usize];
        Vec2::new(q[0], q[1])
    };
    let mut kept = Vec::new();
    let mut cut = Vec::new();
    for t in tris {
        let facing = t.iter().all(|v| params[*v as usize].0.cos() > 0.2);
        let centre = (front_xy(t[0]) + front_xy(t[1]) + front_xy(t[2])) / 3.0;
        if facing && almonds.iter().any(|a| a.inside(centre)) {
            cut.push(t);
        } else {
            kept.push(t);
        }
    }
    let mut on_cut = vec![false; mesh.positions.len()];
    for t in &cut {
        for v in t {
            on_cut[*v as usize] = true;
        }
    }
    let outlines: Vec<Vec<Vec2>> = almonds.iter().map(|a| a.outline(48)).collect();
    let mut seen = vec![false; mesh.positions.len()];
    for t in &kept {
        for v in t {
            let vi = *v as usize;
            if on_cut[vi] && !seen[vi] {
                seen[vi] = true;
                let xy = Vec2::new(mesh.positions[vi][0], mesh.positions[vi][1]);
                let k = if almonds[0].center.distance(xy) < almonds[1].center.distance(xy) { 0 } else { 1 };
                let target = almonds[k].nearest_on_outline(xy, &outlines[k]);
                if let Some((phi, h, q)) = surf.front(target) {
                    mesh.positions[vi] = q.to_array();
                    params[vi] = (phi, h);
                }
            }
        }
    }
    for t in &kept {
        mesh.indices.extend_from_slice(t);
        mesh.regions.push(Region::Skin);
    }

    let mut eyes = Vec::new();
    for (k, a) in almonds.iter().enumerate() {
        let aperture: Vec<[f32; 3]> = outlines[k].iter().filter_map(|q| surf.front(*q).map(|(_, _, v)| v.to_array())).collect();
        let surface_z = surf.front(a.center).map(|(_, _, v)| v.z).unwrap_or(0.0);
        let radius = p.eyes.ball * h_m;
        let center = Vec3::new(a.center.x, a.center.y, surface_z - p.eyes.inset * h_m - radius);
        add_eyeball(&mut mesh, center, radius, 24, 32);
        eyes.push(ToonEye { aperture, center: center.to_array(), radius });
    }
    add_neck(&mut mesh, p, &surf, 24, 8);
    mesh.normals = normals(&mesh, rings, segs);

    let y_m = surf.y0 + p.mouth.height * h_m;
    let mut mouth_line = Vec::new();
    let w = p.mouth.half_width * h_m;
    for i in 0..=32 {
        let x = -w + 2.0 * w * i as f32 / 32.0;
        if let Some((phi, h, q)) = surf.front(Vec2::new(x, mouth_curve(&p.mouth, h_m, y_m, x))) {
            mouth_line.push((q + surf.normal(phi, h) * 0.002 * h_m).to_array());
        }
    }
    let mouth_paint = paint_mouth(p, &surf);
    let [e0, e1]: [ToonEye; 2] = eyes.try_into().unwrap_or_else(|_| unreachable!());
    ToonHead { mesh, eyes: [e0, e1], mouth_line, mouth_paint, chin_y: surf.y0, height_m: h_m }
}

fn add_eyeball(mesh: &mut ToonMesh, center: Vec3, radius: f32, rings: usize, segs: usize) {
    let base = mesh.positions.len() as u32;
    let max = 100f32.to_radians();
    mesh.positions.push((center + Vec3::Z * radius).to_array());
    mesh.uvs.push([0.5, 0.5]);
    for r in 1..=rings {
        let theta = max * r as f32 / rings as f32;
        for c in 0..segs {
            let psi = std::f32::consts::TAU * c as f32 / segs as f32;
            let dir = Vec3::new(theta.sin() * psi.cos(), theta.sin() * psi.sin(), theta.cos());
            mesh.positions.push((center + dir * radius).to_array());
            let k = (theta / std::f32::consts::FRAC_PI_2 * 0.5).min(0.5);
            mesh.uvs.push([0.5 + k * psi.cos(), 0.5 - k * psi.sin()]);
        }
    }
    let at = |r: usize, c: usize| base + 1 + ((r - 1) * segs + c % segs) as u32;
    for c in 0..segs {
        mesh.indices.extend_from_slice(&[base, at(1, c), at(1, c + 1)]);
        mesh.regions.push(Region::Eye);
    }
    for r in 1..rings {
        for c in 0..segs {
            mesh.indices.extend_from_slice(&[at(r, c), at(r + 1, c), at(r + 1, c + 1)]);
            mesh.indices.extend_from_slice(&[at(r, c), at(r + 1, c + 1), at(r, c + 1)]);
            mesh.regions.push(Region::Eye);
            mesh.regions.push(Region::Eye);
        }
    }
}

fn add_neck(mesh: &mut ToonMesh, p: &HeadParams, surf: &Surface, segs: usize, rings: usize) {
    let h_m = surf.h_m;
    let base = mesh.positions.len() as u32;
    let r = p.neck_radius * h_m;
    let zc = -0.04 * h_m;
    let top = surf.y0 + 0.22 * h_m;
    for k in 0..=rings {
        let y = top * k as f32 / rings as f32;
        for c in 0..=segs {
            let a = std::f32::consts::TAU * c as f32 / segs as f32;
            mesh.positions.push([r * a.sin(), y, zc + r * 1.05 * a.cos()]);
            mesh.uvs.push([c as f32 / segs as f32, 1.0]);
        }
    }
    let id = |k: usize, c: usize| base + (k * (segs + 1) + c) as u32;
    for k in 0..rings {
        for c in 0..segs {
            mesh.indices.extend_from_slice(&[id(k, c), id(k, c + 1), id(k + 1, c + 1)]);
            mesh.indices.extend_from_slice(&[id(k, c), id(k + 1, c + 1), id(k + 1, c)]);
            mesh.regions.push(Region::Neck);
            mesh.regions.push(Region::Neck);
        }
    }
}

fn normals(mesh: &ToonMesh, rings: usize, segs: usize) -> Vec<[f32; 3]> {
    let mut acc = vec![Vec3::ZERO; mesh.positions.len()];
    for t in mesh.indices.as_chunks::<3>().0 {
        let (a, b, c) = (Vec3::from(mesh.positions[t[0] as usize]), Vec3::from(mesh.positions[t[1] as usize]), Vec3::from(mesh.positions[t[2] as usize]));
        let n = (b - a).cross(c - a);
        for v in t {
            acc[*v as usize] += n;
        }
    }
    for r in 0..rings {
        let (first, last) = (r * (segs + 1), r * (segs + 1) + segs);
        let sum = acc[first] + acc[last];
        acc[first] = sum;
        acc[last] = sum;
    }
    acc.into_iter().map(|n| n.try_normalize().unwrap_or(Vec3::Y).to_array()).collect()
}

fn paint_mouth(p: &HeadParams, surf: &Surface) -> Paint {
    let [w, h] = [p.paint_size[0].max(16), p.paint_size[1].max(8)];
    let m = &p.mouth;
    let h_m = surf.h_m;
    let y_m = surf.y0 + m.height * h_m;
    let half = m.half_width * h_m;
    let line = 0.5 * m.line_width * h_m;
    let open = m.open.clamp(0.0, 1.0) * 0.06 * h_m;
    let mut rgba = vec![0u8; w * h * 4];
    let texel = std::f32::consts::TAU / w as f32 * 0.3 * h_m;
    for y in 0..h {
        let hh = 1.0 - (y as f32 + 0.5) / h as f32;
        if (hh - m.height).abs() > 0.15 {
            continue;
        }
        for x in 0..w {
            let phi = -std::f32::consts::PI + std::f32::consts::TAU * (x as f32 + 0.5) / w as f32;
            if phi.cos() < 0.3 {
                continue;
            }
            let q = surf.point(phi, hh);
            let t = q.x / half;
            if t.abs() > 1.3 {
                continue;
            }
            let curve = mouth_curve(m, h_m, y_m, q.x.clamp(-half, half));
            let taper = (1.0 - t.abs().powi(4)).max(0.0).sqrt();
            let lower = curve - open * (1.0 - (t.clamp(-1.0, 1.0)).powi(2));
            let d_line = if t.abs() <= 1.0 { (q.y - curve).abs() } else { (Vec2::new(q.x, q.y) - Vec2::new(q.x.signum() * half, curve)).length() };
            let mut a_line = ((line * (0.35 + 0.65 * taper) + 0.5 * texel - d_line) / texel).clamp(0.0, 1.0);
            let mut a_inner = 0.0;
            if open > 0.0 && t.abs() < 1.0 {
                a_inner = (((curve - q.y).min(q.y - lower) + 0.5 * texel) / texel).clamp(0.0, 1.0);
                let d_lower = (q.y - lower).abs();
                a_line = a_line.max(((line * taper + 0.5 * texel - d_lower) / texel).clamp(0.0, 1.0));
            }
            let px = &mut rgba[(y * w + x) * 4..(y * w + x) * 4 + 4];
            let mut out = [0.0f32; 4];
            for (layer, colour) in [(a_inner, m.inner_color), (a_line, m.line_color)] {
                let a = layer * colour[3] as f32 / 255.0;
                for c in 0..3 {
                    out[c] = out[c] * (1.0 - a) + colour[c] as f32 * a;
                }
                out[3] = out[3] + a * (1.0 - out[3]);
            }
            if out[3] > 0.0 {
                for c in 0..3 {
                    px[c] = (out[c] / out[3].max(1e-6)).round().clamp(0.0, 255.0) as u8;
                }
                px[3] = (out[3] * 255.0).round() as u8;
            }
        }
    }
    Paint { width: w, height: h, rgba }
}
