use std::collections::BTreeMap;

use frg_body::{BodyModel, Shape};
use frg_facesolve::{fair, Face};
use glam::{DMat3, DMat4, DVec3, Mat4, Vec3};
use serde::{Deserialize, Serialize};

use crate::atlas::SkullAtlas;
use crate::fem::{outer, Material};
use crate::prism::{normals, Layers, DEEP, MID, SKIN};
use crate::register::Registration;
use crate::sparse::{invert_blocks, pcg, BlockMatrix};

/// How the facial tissue cage is built: the farthest bone may lie from the skin for a column to be in the cage, the
/// farthest it may lie for the deep node to be held by it, where between skin and bone the deep node sits, where
/// the two layers meet, the two materials, the inner material over the cranial vault above the brow ridge (the
/// loose areolar layer the scalp, forehead and brow slide on), the height relative to the bony brow landmarks
/// where that layer begins (negative is below them, so the brow over the ridge slides too), the cable
/// stiffness at relative stiffness 1 (newtons per unit strain), the radius over which each cable point spreads
/// into the tissue (a muscle inserts over an area, not a node), how many rings of mesh edges the result fades
/// over outside the cage, and how many fairing passes smooth the skin's displacement (the skin's own bending
/// stiffness, which the tetrahedra under it do not carry).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CageSpec {
    pub reach_m: f64,
    pub attach_m: f64,
    pub deep: f64,
    pub split: f64,
    pub outer: Material,
    pub inner: Material,
    pub areolar: Material,
    pub areolar_from_m: f64,
    pub cable_n: f64,
    pub spread_m: f64,
    pub fade_rings: usize,
    pub smooth_passes: usize,
}

impl Default for CageSpec {
    fn default() -> CageSpec {
        CageSpec {
            reach_m: 0.04,
            attach_m: 0.018,
            deep: 0.92,
            split: 0.4,
            outer: Material { young_pa: 10_000.0, poisson: 0.45, density: 1050.0 },
            inner: Material { young_pa: 25_000.0, poisson: 0.45, density: 1050.0 },
            areolar: Material { young_pa: 1_500.0, poisson: 0.45, density: 1050.0 },
            areolar_from_m: -0.008,
            cable_n: 25.0,
            spread_m: 0.013,
            fade_rings: 4,
            smooth_passes: 8,
        }
    }
}

/// A point of a cable: a weighted mean of cage nodes (weights sum to 1), spread over the columns around it.
#[derive(Debug, Clone, PartialEq)]
pub struct Embedded {
    pub nodes: Vec<u32>,
    pub weights: Vec<f64>,
}

impl Embedded {
    pub fn at(&self, x: &[DVec3]) -> DVec3 {
        self.nodes.iter().zip(&self.weights).map(|(n, w)| x[*n as usize] * *w).sum()
    }
}

type Taut<'a> = (f64, f64, Vec<(u32, DVec3)>, &'a Cable);

/// A muscle cable embedded in the cage: tension-only, its rest length, stiffness and largest contraction.
#[derive(Debug, Clone, PartialEq)]
pub struct Cable {
    pub name: String,
    pub group: String,
    pub points: Vec<Embedded>,
    pub rest_length: f64,
    pub stiffness: f64,
    pub contraction: f64,
}

impl Cable {
    pub fn length(&self, x: &[DVec3]) -> f64 {
        self.points.windows(2).map(|w| w[0].at(x).distance(w[1].at(x))).sum()
    }

    /// The derivative of the length by every node it touches.
    pub fn gradient(&self, x: &[DVec3]) -> Vec<(u32, DVec3)> {
        let mut out: BTreeMap<u32, DVec3> = BTreeMap::new();
        for w in self.points.windows(2) {
            let d = (w[1].at(x) - w[0].at(x)).normalize_or_zero();
            for (e, sign) in [(&w[0], -1.0), (&w[1], 1.0)] {
                for (n, wt) in e.nodes.iter().zip(&e.weights) {
                    *out.entry(*n).or_insert(DVec3::ZERO) += d * (sign * *wt);
                }
            }
        }
        out.into_iter().collect()
    }

    /// The activated rest length for activation `a` in 0..1.
    pub fn target(&self, a: f64) -> f64 {
        self.rest_length * (1.0 - self.contraction * a.clamp(0.0, 1.0))
    }
}

/// Who moves the skin with the jaw in `FaceTissue::solve_jaw`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum JawCount {
    /// The face rig already moves the skin with the jaw; the tissue adds only its own response.
    #[default]
    Rig,
    /// Nothing else moves the skin with the jaw; the tissue's displacement is the whole.
    Tissue,
}

/// What a facial solve did: Newton iterations, conjugate gradient iterations, each cable's tension in newtons, and
/// the largest skin displacement in millimetres.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Solved {
    pub newton: usize,
    pub cg: usize,
    pub tensions: BTreeMap<String, f64>,
    pub largest_mm: f64,
}

/// Facial soft tissue on a body's head: a two-layer cage of prism tetrahedra between the skin and the registered
/// skull atlas, the deep nodes held by the bone, small-strain linear elasticity, and tension-only muscle cables
/// embedded in the cage. A solve is quasi-static: the rest state plus the displacement that balances the cables.
#[derive(Debug, Clone)]
pub struct FaceTissue {
    pub layers: Layers,
    pub cables: Vec<Cable>,
    pub held: Vec<bool>,
    /// The held deep nodes attached to the atlas mandible, which follow the jaw in `solve_jaw`.
    pub mandible: Vec<bool>,
    /// The model's rest space and units (where frg-facesolve's `JawMotion` lives) to the cage's metres.
    pub rest_map: DMat4,
    pub bone_distance_m: Vec<f64>,
    stiffness: BlockMatrix,
    inverse_diagonal: Vec<DMat3>,
    neighbours: Vec<Vec<u32>>,
    mesh_rest: Vec<Vec3>,
    mesh_triangles: Vec<[u32; 3]>,
    vertex_count: usize,
    metres_per_unit: f64,
    spec: CageSpec,
}

struct SkullIndex<'a> {
    p: &'a [DVec3],
    tris: &'a [[u32; 3]],
    of_vertex: Vec<Vec<u32>>,
    cell: f64,
    grid: BTreeMap<(i64, i64, i64), Vec<u32>>,
}

fn closest_on_triangle(p: DVec3, a: DVec3, b: DVec3, c: DVec3) -> DVec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}

impl<'a> SkullIndex<'a> {
    fn new(p: &'a [DVec3], tris: &'a [[u32; 3]], cell: f64) -> SkullIndex<'a> {
        let mut of_vertex = vec![Vec::new(); p.len()];
        for (t, tri) in tris.iter().enumerate() {
            for v in tri {
                of_vertex[*v as usize].push(t as u32);
            }
        }
        let mut grid: BTreeMap<(i64, i64, i64), Vec<u32>> = BTreeMap::new();
        for (v, q) in p.iter().enumerate() {
            grid.entry(Self::key(*q, cell)).or_default().push(v as u32);
        }
        SkullIndex { p, tris, of_vertex, cell, grid }
    }

    fn key(q: DVec3, cell: f64) -> (i64, i64, i64) {
        ((q.x / cell).floor() as i64, (q.y / cell).floor() as i64, (q.z / cell).floor() as i64)
    }

    fn closest(&self, q: DVec3, reach: f64) -> Option<(DVec3, u32)> {
        let k = Self::key(q, self.cell);
        let rings = (reach / self.cell).ceil() as i64 + 1;
        let mut near: Vec<(f64, u32)> = Vec::new();
        for r in 0..=rings {
            for dx in -r..=r {
                for dy in -r..=r {
                    for dz in -r..=r {
                        if dx.abs().max(dy.abs()).max(dz.abs()) != r {
                            continue;
                        }
                        if let Some(list) = self.grid.get(&(k.0 + dx, k.1 + dy, k.2 + dz)) {
                            near.extend(list.iter().map(|v| (self.p[*v as usize].distance(q), *v)));
                        }
                    }
                }
            }
            if near.len() >= 8 && near.iter().map(|n| n.0).fold(f64::INFINITY, f64::min) < r as f64 * self.cell {
                break;
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<(f64, DVec3, u32)> = None;
        for (_, v) in near.iter().take(8) {
            for t in &self.of_vertex[*v as usize] {
                let tri = self.tris[*t as usize];
                let c = closest_on_triangle(q, self.p[tri[0] as usize], self.p[tri[1] as usize], self.p[tri[2] as usize]);
                let d = c.distance(q);
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, c, tri[0]));
                }
            }
        }
        best.filter(|b| b.0 <= reach).map(|b| (b.1, b.2))
    }
}

impl FaceTissue {
    /// Builds the cage on the head of `model` with `shape`, against the skull `registration` placed, and embeds the
    /// atlas cables.
    pub fn new(model: &BodyModel, shape: &Shape, atlas: &SkullAtlas, registration: &Registration, spec: &CageSpec) -> Result<FaceTissue, String> {
        let face = Face::new(model)?;
        let mpu = model.metres_per_unit as f64;
        let rest: Vec<DVec3> = model.rest_standing(shape)?.iter().map(|p| p.as_dvec3() * mpu).collect();
        let tris = model.triangles();
        let normal = normals(&rest, tris);
        let index = SkullIndex::new(&registration.skull, &atlas.triangles, 0.01);
        let front = face.head.joint.z as f64 * mpu - 0.15 * face.head.height as f64 * mpu;
        let vault: Vec<(u32, u32)> = atlas.bones.iter().filter(|b| ["frontal", "parietal_l", "parietal_r", "occipital", "temporal_l", "temporal_r"].contains(&b.name.as_str())).map(|b| (b.first_vertex, b.first_vertex + b.vertices)).collect();
        let ridge = atlas.landmarks.iter().filter(|l| l.name.starts_with("supraorbital")).map(|l| registration.map(Vec3::from(l.point)).y).fold(f64::NEG_INFINITY, f64::max) + spec.areolar_from_m;
        let jaw_bone = atlas.bone("mandible").map(|b| (b.first_vertex, b.first_vertex + b.vertices));
        let mut vertices = Vec::new();
        let mut deep = Vec::new();
        let mut distance = Vec::new();
        let mut loose = Vec::new();
        let mut on_jaw = Vec::new();
        let at = |name: &str| face.marker(name).map(|m| rest[face.landmarks[m].vertex as usize]);
        let inside_mouth = match (at("mouth_l"), at("mouth_r"), at("nose_base"), at("chin")) {
            (Some(l), Some(r), Some(nose), Some(chin)) => Some((0.575 * (l.x - r.x).abs(), nose.y, chin.y, l.z.min(r.z) - 0.003)),
            _ => None,
        };
        for v in &face.head.skin {
            let s = rest[*v as usize];
            if s.z < front {
                continue;
            }
            if let Some((half, top, bottom, behind)) = inside_mouth {
                if s.x.abs() < half && s.y < top && s.y > bottom && s.z < behind {
                    continue;
                }
            }
            let Some((b, bone_vertex)) = index.closest(s, spec.reach_m) else { continue };
            let gap = s - b;
            if gap.dot(normal[*v as usize]) <= 0.2 * gap.length() || gap.length() < 1e-4 {
                continue;
            }
            vertices.push(*v);
            deep.push(s + (b - s) * spec.deep);
            distance.push(gap.length());
            loose.push(b.y > ridge && vault.iter().any(|(lo, hi)| bone_vertex >= *lo && bone_vertex < *hi));
            on_jaw.push(jaw_bone.is_some_and(|(lo, hi)| bone_vertex >= lo && bone_vertex < hi));
        }
        if vertices.len() < 16 {
            return Err(format!("{}: only {} head vertices lie over the registered skull", model.name, vertices.len()));
        }
        let layers = Layers::build(&vertices, &rest, tris, &deep, spec.split, 1e-12);
        if layers.elements.is_empty() {
            return Err("the facial cage has no elements".into());
        }
        let mut held = vec![false; layers.rest.len()];
        let mut mandible = vec![false; layers.rest.len()];
        for (c, d) in distance.iter().enumerate() {
            if *d <= spec.attach_m {
                held[Layers::node(c, DEEP)] = true;
                mandible[Layers::node(c, DEEP)] = on_jaw[c];
            }
        }
        let rest_map = {
            let model_rest = model.rest(shape);
            let pairs: Vec<(DVec3, DVec3)> = vertices.iter().filter_map(|v| model_rest.positions.get(*v as usize).map(|p| (p.as_dvec3(), rest[*v as usize]))).collect();
            let n = pairs.len().max(1) as f64;
            let (xm, ym) = pairs.iter().fold((DVec3::ZERO, DVec3::ZERO), |(a, b), (x, y)| (a + *x / n, b + *y / n));
            let (num, den) = pairs.iter().fold((0.0, 0.0), |(u, w), (x, y)| (u + (*x - xm).dot(*y - ym), w + (*x - xm).length_squared()));
            let s = if den > 0.0 { num / den } else { mpu };
            DMat4::from_translation(ym - xm * s) * DMat4::from_scale(DVec3::splat(s))
        };
        let lame = [spec.outer.lame(), spec.inner.lame(), spec.areolar.lame()];
        let mut stiffness = BlockMatrix::pattern(layers.rest.len(), &layers.elements.iter().map(|e| e.nodes).collect::<Vec<_>>());
        for e in &layers.elements {
            let sliding = e.layer == 1 && e.nodes.iter().all(|n| loose[*n as usize / 3]);
            let (mu, la) = lame[if sliding { 2 } else { e.layer as usize }];
            for a in 0..4 {
                for b in 0..4 {
                    stiffness.add(e.nodes[a] as usize, e.nodes[b] as usize, e.linear_block(a, b, mu, la));
                }
            }
        }
        let n = layers.rest.len();
        let mean = (0..n).map(|i| stiffness.diagonal(i).x_axis.x).sum::<f64>() / n.max(1) as f64;
        for i in 0..n {
            stiffness.add(i, i, DMat3::from_diagonal(DVec3::splat(1e-4 * mean)));
        }
        let inverse_diagonal = invert_blocks(&(0..n).map(|i| stiffness.diagonal(i)).collect::<Vec<_>>());
        let mut cables = Vec::new();
        let spread = spec.spread_m * registration.scale;
        for def in &atlas.cables {
            let mut points = Vec::new();
            for p in &def.points {
                let q = registration.map(Vec3::new(p[0], p[1], p[2]));
                let along = |c: usize| {
                    let (s, d) = (layers.rest[Layers::node(c, SKIN)], layers.rest[Layers::node(c, DEEP)]);
                    let t = ((q - s).dot(d - s) / (d - s).length_squared().max(1e-18)).clamp(0.0, 1.0);
                    (s + (d - s) * t).distance(q)
                };
                let centre = (0..layers.columns()).min_by(|a, b| along(*a).total_cmp(&along(*b))).unwrap_or(0);
                let t = (1.0 - p[3] as f64).clamp(0.0, 1.0);
                let (lower, upper, frac) = if t <= spec.split { (SKIN, MID, t / spec.split) } else { (MID, DEEP, (t - spec.split) / (1.0 - spec.split)) };
                let hub = layers.rest[Layers::node(centre, SKIN)];
                let mut weights: BTreeMap<u32, f64> = BTreeMap::new();
                for c in 0..layers.columns() {
                    let r = layers.rest[Layers::node(c, SKIN)].distance(hub) / spread;
                    if r >= 1.0 {
                        continue;
                    }
                    let w = (1.0 - r * r) * (1.0 - r * r);
                    *weights.entry(Layers::node(c, lower) as u32).or_insert(0.0) += w * (1.0 - frac);
                    *weights.entry(Layers::node(c, upper) as u32).or_insert(0.0) += w * frac;
                }
                let total: f64 = weights.values().sum();
                if total > 0.0 {
                    points.push(Embedded { nodes: weights.keys().copied().collect(), weights: weights.values().map(|w| w / total).collect() });
                }
            }
            if points.len() < 2 {
                continue;
            }
            let mut cable = Cable { name: def.name.clone(), group: def.group.clone(), points, rest_length: 0.0, stiffness: spec.cable_n * def.stiffness as f64, contraction: def.contraction as f64 };
            cable.rest_length = cable.length(&layers.rest);
            if cable.rest_length > 1e-5 {
                cables.push(cable);
            }
        }
        let mut neighbours = vec![Vec::new(); rest.len()];
        for t in tris {
            for e in 0..3 {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                neighbours[a as usize].push(b);
                neighbours[b as usize].push(a);
            }
        }
        for list in &mut neighbours {
            list.sort_unstable();
            list.dedup();
        }
        let mesh_rest = rest.iter().map(|p| (*p / mpu).as_vec3()).collect();
        Ok(FaceTissue { layers, cables, held, mandible, rest_map, bone_distance_m: distance, stiffness, inverse_diagonal, neighbours, mesh_rest, mesh_triangles: tris.to_vec(), vertex_count: rest.len(), metres_per_unit: mpu, spec: *spec })
    }

    /// The cable names, in order.
    pub fn cable_names(&self) -> Vec<String> {
        self.cables.iter().map(|c| c.name.clone()).collect()
    }

    pub(crate) fn free(&self) -> Vec<bool> {
        self.held.iter().map(|h| !*h).collect()
    }

    pub(crate) fn solve_stiffness(&self, b: &[DVec3], x: &mut [DVec3], iterations: usize, tolerance: f64) -> usize {
        let free = self.free();
        let apply = |v: &[DVec3], out: &mut [DVec3]| self.stiffness.mul(v, out);
        pcg(&apply, &self.inverse_diagonal, b, &free, x, iterations, tolerance).0
    }

    fn energy(&self, u: &[DVec3], targets: &[f64]) -> f64 {
        let mut ku = vec![DVec3::ZERO; u.len()];
        self.stiffness.mul(u, &mut ku);
        let mut e = 0.5 * u.iter().zip(&ku).map(|(a, b)| a.dot(*b)).sum::<f64>();
        let x: Vec<DVec3> = self.layers.rest.iter().zip(u).map(|(r, d)| *r + *d).collect();
        for (c, t) in self.cables.iter().zip(targets) {
            let s = (c.length(&x) - t).max(0.0);
            e += 0.5 * c.stiffness / c.rest_length * s * s;
        }
        e
    }

    /// Solves the cage for cable activations by name (0..1, a missing name is 0): a quasi-static equilibrium of the
    /// linear tissue and the tension-only cables by Newton iterations with conjugate gradients and a line search.
    /// Returns the rest-space offset of every mesh vertex in the model's own units (for `evaluate_with`).
    pub fn solve(&self, activations: &BTreeMap<String, f32>) -> (Vec<Vec3>, Solved) {
        let (u, report) = self.solve_from(activations, vec![DVec3::ZERO; self.layers.rest.len()], None);
        self.report(u, report)
    }

    /// The held mandible nodes' displacement (metres) for a lower-jaw rigid motion given in the model's rest space
    /// and units (frg-facesolve's `JawMotion::total`); every other node zero.
    pub fn jaw_displacement(&self, jaw: &Mat4) -> Vec<DVec3> {
        let m = self.rest_map * jaw.as_dmat4() * self.rest_map.inverse();
        self.layers.rest.iter().zip(&self.mandible).map(|(p, on)| if *on { m.transform_point3(*p) - *p } else { DVec3::ZERO }).collect()
    }

    /// `solve` with the cage's mandible nodes moved by the lower jaw (`jaw`, frg-facesolve's `JawMotion::total` in
    /// the model's rest space and units) as prescribed held displacements, the rest of the cage in equilibrium with
    /// them and the cables. `JawCount::Rig` (the face rig already moves the skin with the jaw, as its expressions and
    /// jaw edits do) counts the jaw once: the cage first follows the jaw elastically with every cable slack, the
    /// cables take their lengths there as their rest (the rig's jaw already holds the muscles' state), and what is
    /// returned is only the change from that follow. `JawCount::Tissue` returns the whole displacement, the cables
    /// measured from the neutral face, for a face whose skin nothing else moves with the jaw.
    pub fn solve_jaw(&self, activations: &BTreeMap<String, f32>, jaw: &Mat4, count: JawCount) -> (Vec<Vec3>, Solved) {
        let start = self.jaw_displacement(jaw);
        if count == JawCount::Tissue {
            let (u, report) = self.solve_from(activations, start, None);
            return self.report(u, report);
        }
        let mut b = vec![DVec3::ZERO; start.len()];
        self.stiffness.mul(&start, &mut b);
        for v in b.iter_mut() {
            *v = -*v;
        }
        let mut x = vec![DVec3::ZERO; start.len()];
        self.solve_stiffness(&b, &mut x, 800, 1e-8);
        let follow: Vec<DVec3> = start.iter().zip(&x).map(|(s, d)| *s + *d).collect();
        let placed: Vec<DVec3> = self.layers.rest.iter().zip(&follow).map(|(r, d)| *r + *d).collect();
        let lengths: Vec<f64> = self.cables.iter().map(|c| c.length(&placed)).collect();
        let (mut u, report) = self.solve_from(activations, follow.clone(), Some(&lengths));
        for (ui, f) in u.iter_mut().zip(&follow) {
            *ui -= *f;
        }
        self.report(u, report)
    }

    fn report(&self, u: Vec<DVec3>, mut report: Solved) -> (Vec<Vec3>, Solved) {
        let offsets = self.offsets(&u);
        report.largest_mm = offsets.iter().map(|o| o.length() as f64).fold(0.0, f64::max) * self.metres_per_unit * 1000.0;
        (offsets, report)
    }

    fn solve_from(&self, activations: &BTreeMap<String, f32>, start: Vec<DVec3>, lengths: Option<&[f64]>) -> (Vec<DVec3>, Solved) {
        let n = self.layers.rest.len();
        let targets: Vec<f64> = self
            .cables
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let t = c.target(activations.get(&c.name).copied().unwrap_or(0.0) as f64);
                match lengths.and_then(|l| l.get(i)) {
                    Some(l) if c.rest_length > 0.0 => t * l / c.rest_length,
                    _ => t,
                }
            })
            .collect();
        let mut u = start;
        let free = self.free();
        let mut report = Solved::default();
        let mut energy = self.energy(&u, &targets);
        for _ in 0..20 {
            let x: Vec<DVec3> = self.layers.rest.iter().zip(&u).map(|(r, d)| *r + *d).collect();
            let mut grad = vec![DVec3::ZERO; n];
            self.stiffness.mul(&u, &mut grad);
            let mut taut: Vec<Taut> = Vec::new();
            for (c, t) in self.cables.iter().zip(&targets) {
                let stretch = c.length(&x) - t;
                if stretch <= 0.0 {
                    continue;
                }
                let k = c.stiffness / c.rest_length;
                let g = c.gradient(&x);
                for (node, d) in &g {
                    grad[*node as usize] += *d * (k * stretch);
                }
                taut.push((k, k * stretch, g, c));
            }
            let b: Vec<DVec3> = grad.iter().map(|g| -*g).collect();
            let gnorm = b.iter().zip(&free).filter(|(_, f)| **f).map(|(v, _)| v.length_squared()).sum::<f64>().sqrt();
            if gnorm < 1e-10 {
                break;
            }
            let apply = |v: &[DVec3], out: &mut [DVec3]| {
                self.stiffness.mul(v, out);
                for (k, tension, g, cable) in &taut {
                    let s: f64 = g.iter().map(|(node, d)| d.dot(v[*node as usize])).sum();
                    for (node, d) in g {
                        out[*node as usize] += *d * (k * s);
                    }
                    for w in cable.points.windows(2) {
                        let (pa, pb) = (w[0].at(&x), w[1].at(&x));
                        let len = pa.distance(pb).max(1e-9);
                        let dir = (pb - pa) / len;
                        let dv = w[1].at(v) - w[0].at(v);
                        let f = (dv - dir * dir.dot(dv)) * (tension / len);
                        for (node, wt) in w[1].nodes.iter().zip(&w[1].weights) {
                            out[*node as usize] += f * *wt;
                        }
                        for (node, wt) in w[0].nodes.iter().zip(&w[0].weights) {
                            out[*node as usize] -= f * *wt;
                        }
                    }
                }
            };
            let mut diag: Vec<DMat3> = (0..n).map(|i| self.stiffness.diagonal(i)).collect();
            for (k, _, g, _) in &taut {
                for (node, d) in g {
                    diag[*node as usize] += outer(*d, *d) * *k;
                }
            }
            let inv = invert_blocks(&diag);
            let mut d = vec![DVec3::ZERO; n];
            report.cg += pcg(&apply, &inv, &b, &free, &mut d, 400, 1e-6).0;
            report.newton += 1;
            let mut alpha = 1.0;
            let mut moved = false;
            for _ in 0..12 {
                let trial: Vec<DVec3> = u.iter().zip(&d).map(|(a, b)| *a + *b * alpha).collect();
                let e = self.energy(&trial, &targets);
                if e <= energy {
                    let step = d.iter().map(|v| v.length()).fold(0.0, f64::max) * alpha;
                    u = trial;
                    energy = e;
                    moved = step > 1e-8;
                    break;
                }
                alpha *= 0.5;
            }
            if !moved {
                break;
            }
        }
        let x: Vec<DVec3> = self.layers.rest.iter().zip(&u).map(|(r, d)| *r + *d).collect();
        for (c, t) in self.cables.iter().zip(&targets) {
            report.tensions.insert(c.name.clone(), c.stiffness / c.rest_length * (c.length(&x) - t).max(0.0));
        }
        (u, report)
    }

    /// Turns a displacement of the cage nodes (metres) into rest-space offsets of every mesh vertex in model units:
    /// the skin nodes give their vertices' offsets, which then fade over a few rings of mesh edges outside the cage
    /// so the edge of the cage leaves no step, and the whole is faired over the welded mesh (frg-facesolve's
    /// hinge-weighted fairing of a displacement layer, never of posed positions).
    pub fn offsets(&self, u: &[DVec3]) -> Vec<Vec3> {
        let mut out = vec![DVec3::ZERO; self.vertex_count];
        let mut set = vec![false; self.vertex_count];
        for (c, v) in self.layers.vertices.iter().enumerate() {
            out[*v as usize] = u[Layers::node(c, SKIN)];
            set[*v as usize] = true;
        }
        let mut front: Vec<u32> = self.layers.vertices.clone();
        for ring in 0..self.spec.fade_rings {
            let left = (self.spec.fade_rings - ring) as f64;
            let fade = left / (left + 1.0);
            let mut next: BTreeMap<u32, (DVec3, f64)> = BTreeMap::new();
            for v in &front {
                for w in &self.neighbours[*v as usize] {
                    if !set[*w as usize] {
                        let e = next.entry(*w).or_insert((DVec3::ZERO, 0.0));
                        e.0 += out[*v as usize];
                        e.1 += 1.0;
                    }
                }
            }
            front.clear();
            for (w, (sum, count)) in next {
                out[w as usize] = sum / count * fade;
                set[w as usize] = true;
                front.push(w);
            }
        }
        let mut field: Vec<Vec3> = out.into_iter().map(|d| (d / self.metres_per_unit).as_vec3()).collect();
        let mask: Vec<f32> = set.iter().map(|s| if *s { 1.0 } else { 0.0 }).collect();
        fair(&self.mesh_rest, &self.mesh_triangles, &mut field, &mask, self.spec.smooth_passes, 0.5);
        field
    }

    pub fn metres_per_unit(&self) -> f64 {
        self.metres_per_unit
    }
}
