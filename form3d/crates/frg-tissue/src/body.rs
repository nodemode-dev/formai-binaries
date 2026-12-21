use frg_body::{BodyModel, Evaluated};
use glam::{DMat3, DVec3, Vec3};
use serde::{Deserialize, Serialize};

use crate::fem::{neo_hookean, Material};
use crate::prism::{normals, Layers, DEEP, MID, SKIN};
use crate::sparse::{invert_blocks, pcg, BlockMatrix};

/// The soft-tissue regions `region` knows, by name.
pub const REGIONS: [&str; 9] = ["breast_l", "breast_r", "glute_l", "glute_r", "belly", "thigh_l", "thigh_r", "upperarm_l", "upperarm_r"];

/// The largest external load on a skin node, as the share of its tissue depth the node's own stiffness would yield
/// to under it: a load cannot press the skin through the deep layer.
pub const LOAD_SHARE: f64 = 1.0;

/// A patch of the body surface that carries soft tissue: mesh vertices and a weight per vertex (1 where the tissue
/// is deepest, falling to 0 at the patch border).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub name: String,
    pub vertices: Vec<u32>,
    pub weights: Vec<f32>,
}

fn bell(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    let s = 1.0 - t;
    s * s * (3.0 - 2.0 * s)
}

fn joint_at(e: &Evaluated, j: usize) -> DVec3 {
    e.joints.get(j).map_or(DVec3::ZERO, |m| m.w_axis.truncate().as_dvec3())
}

/// One of our soft-tissue regions on a body evaluated at rest (`REGIONS` names them): a bell of weights around an
/// anatomical centre found on that body. Breasts and glutes centre on the frontmost chest point and the backmost
/// seat point of each side, the belly on the frontmost midline point below the ribs, thighs and upper arms on their
/// segment (the upper arm on its back half), each sized by the body's own shoulder or hip spacing.
pub fn region(model: &BodyModel, rest: &Evaluated, name: &str) -> Result<Region, String> {
    let one = |role: &str| model.role(role).and_then(|r| r.first().copied()).ok_or_else(|| format!("{} has no {role} joint", model.name));
    let p: Vec<DVec3> = rest.positions.iter().map(|v| Vec3::from(*v).as_dvec3()).collect();
    let strongest: Vec<usize> = (0..p.len()).map(|v| model.influences_of(v).into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |x| x.0)).collect();
    let under = |v: usize, j: usize| model.descends_from(strongest[v], j);
    let (ul, ur) = (joint_at(rest, one("upperarm_l")?), joint_at(rest, one("upperarm_r")?));
    let (tl, tr) = (joint_at(rest, one("thigh_l")?), joint_at(rest, one("thigh_r")?));
    let pelvis = joint_at(rest, one("pelvis")?);
    let spine = model.role("spine").map(|s| s.to_vec()).unwrap_or_default();
    let chest = spine.last().map_or(pelvis, |j| joint_at(rest, *j));
    let shoulder = 0.5 * (ul.x - ur.x).abs().max(1e-3);
    let hip = 0.5 * (tl.x - tr.x).abs().max(1e-3);
    let limbs: Vec<usize> = ["upperarm_l", "upperarm_r", "thigh_l", "thigh_r", "neck"].iter().filter_map(|r| one(r).ok()).collect();
    let torso = |v: usize| !limbs.iter().any(|j| under(v, *j));
    let side = |name: &str| if name.ends_with("_l") { 1.0 } else { -1.0 };
    let n = p.len();
    let mut weights = vec![0.0f64; n];
    let ball = |weights: &mut Vec<f64>, centre: DVec3, radius: f64, keep: &dyn Fn(usize) -> bool| {
        for v in 0..n {
            if keep(v) {
                weights[v] = bell(p[v].distance(centre) / radius);
            }
        }
    };
    let pick = |keep: &dyn Fn(usize) -> bool, score: &dyn Fn(DVec3) -> f64| -> Result<DVec3, String> {
        (0..n).filter(|v| keep(*v)).max_by(|a, b| score(p[*a]).total_cmp(&score(p[*b]))).map(|v| p[v]).ok_or_else(|| format!("{}: no vertices for the {name} region", model.name))
    };
    match name {
        "breast_l" | "breast_r" => {
            let s = side(name);
            let lo = chest.y - 0.9 * shoulder;
            let keep = |v: usize| torso(v) && p[v].x * s > 0.2 * shoulder && p[v].x * s < 0.85 * shoulder && p[v].y > lo && p[v].y < chest.y && p[v].z > chest.z;
            let c = pick(&keep, &|q| q.z)?;
            ball(&mut weights, c, 0.5 * shoulder, &|v| torso(v) && p[v].z > chest.z - 0.1 * shoulder && p[v].x * s > 0.0);
        }
        "glute_l" | "glute_r" => {
            let s = side(name);
            let thigh = if s > 0.0 { one("thigh_l")? } else { one("thigh_r")? };
            let keep = |v: usize| (under(v, thigh) || torso(v)) && p[v].x * s > 0.15 * hip && p[v].y < pelvis.y && p[v].y > pelvis.y - 1.6 * hip && p[v].z < pelvis.z;
            let c = pick(&keep, &|q| -q.z)?;
            ball(&mut weights, c, 1.1 * hip, &|v| (under(v, thigh) || torso(v)) && p[v].z < pelvis.z && p[v].x * s > 0.0);
        }
        "belly" => {
            let keep = |v: usize| torso(v) && p[v].x.abs() < 0.12 * shoulder && p[v].y > pelvis.y && p[v].y < pelvis.y + 0.5 * (chest.y - pelvis.y) && p[v].z > pelvis.z;
            let c = pick(&keep, &|q| q.z)?;
            ball(&mut weights, c, 1.2 * hip, &|v| torso(v) && p[v].z > pelvis.z);
        }
        "thigh_l" | "thigh_r" | "upperarm_l" | "upperarm_r" => {
            let (top, bottom, back) = match name {
                "thigh_l" => (one("thigh_l")?, one("shin_l")?, false),
                "thigh_r" => (one("thigh_r")?, one("shin_r")?, false),
                "upperarm_l" => (one("upperarm_l")?, one("lowerarm_l")?, true),
                _ => (one("upperarm_r")?, one("lowerarm_r")?, true),
            };
            let (a, b) = (joint_at(rest, top), joint_at(rest, bottom));
            let axis = (b - a).normalize_or_zero();
            let length = a.distance(b).max(1e-3);
            for v in 0..n {
                if !under(v, top) || under(v, bottom) {
                    continue;
                }
                let u = (p[v] - a).dot(axis) / length;
                let mut w = bell((u - 0.5).abs() / 0.45);
                if back {
                    let radial = (p[v] - a) - axis * (p[v] - a).dot(axis);
                    w *= bell((radial.normalize_or_zero().z + 1.0) / 1.2);
                }
                weights[v] = w;
            }
        }
        other => return Err(format!("no soft-tissue region named {other}; the regions are {}", REGIONS.join(", "))),
    }
    let vertices: Vec<u32> = (0..n as u32).filter(|v| weights[*v as usize] > 0.0).collect();
    if vertices.len() < 3 {
        return Err(format!("{}: the {name} region is empty", model.name));
    }
    let weights = vertices.iter().map(|v| weights[*v as usize] as f32).collect();
    Ok(Region { name: name.into(), vertices, weights })
}

/// How a region's tissue is built and moves: the depth under the skin where the weight is 1, where between skin
/// and depth the two layers meet, the outer (skin and superficial fat) and inner (deep fat and fascia) materials,
/// the share of the depth kept where the weight falls to 0, the weight under which skin nodes are held to the body,
/// and a velocity damping rate per second.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TissueSpec {
    pub depth_m: f64,
    pub split: f64,
    pub outer: Material,
    pub inner: Material,
    pub floor: f64,
    pub hold_below: f64,
    pub damping: f64,
}

impl TissueSpec {
    /// Our defaults per region.
    pub fn for_region(name: &str) -> TissueSpec {
        let depth_m = match name {
            n if n.starts_with("breast") => 0.045,
            n if n.starts_with("glute") => 0.04,
            "belly" => 0.035,
            n if n.starts_with("thigh") => 0.03,
            _ => 0.02,
        };
        TissueSpec {
            depth_m,
            split: 0.45,
            outer: Material { young_pa: 1500.0, poisson: 0.45, density: 1000.0 },
            inner: Material { young_pa: 4000.0, poisson: 0.45, density: 1000.0 },
            floor: 0.25,
            hold_below: 0.12,
            damping: 6.0,
        }
    }
}

/// What one step did: Newton iterations, conjugate gradient iterations in all, the incremental potential at the
/// end, and the largest offset of a skin node from the body surface, in metres.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub newton: usize,
    pub cg: usize,
    pub energy: f64,
    pub largest_offset_m: f64,
}

/// Body soft tissue on one region: two layers of prism tetrahedra under the skin, the deep layer carried by the
/// posed body, the rest moving by implicit Euler on our Neo-Hookean energy (no origin barrier), each step a few
/// Gauss-Newton iterations solved by block-preconditioned conjugate gradients with a backtracking line search.
#[derive(Debug, Clone)]
pub struct SoftTissue {
    pub layers: Layers,
    spec: TissueSpec,
    thickness: Vec<f64>,
    held: Vec<bool>,
    mass: Vec<f64>,
    lame: [(f64, f64); 2],
    k1: BlockMatrix,
    around: Vec<[u32; 3]>,
    x: Vec<DVec3>,
    v: Vec<DVec3>,
    pub newton_iterations: usize,
    pub cg_iterations: usize,
}

fn to_d(p: &[[f32; 3]]) -> Vec<DVec3> {
    p.iter().map(|v| Vec3::from(*v).as_dvec3()).collect()
}

fn mesh_triangles(indices: &[u32]) -> Vec<[u32; 3]> {
    indices.as_chunks::<3>().0.to_vec()
}

impl SoftTissue {
    /// Builds the tissue of `region` on the body evaluated at rest (`rest`, metres).
    pub fn new(rest: &Evaluated, region: &Region, spec: &TissueSpec) -> Result<SoftTissue, String> {
        let positions = to_d(&rest.positions);
        let triangles = mesh_triangles(&rest.indices);
        let mut touches = vec![false; positions.len()];
        for v in &region.vertices {
            if let Some(t) = touches.get_mut(*v as usize) {
                *t = true;
            } else {
                return Err(format!("region vertex {v} is not on the mesh"));
            }
        }
        let around: Vec<[u32; 3]> = triangles.iter().filter(|t| t.iter().any(|v| touches[*v as usize])).copied().collect();
        let normal = normals(&positions, &around);
        let thickness: Vec<f64> = region.weights.iter().map(|w| spec.depth_m * (spec.floor + (1.0 - spec.floor) * (*w as f64).clamp(0.0, 1.0))).collect();
        let deep: Vec<DVec3> = region.vertices.iter().zip(&thickness).map(|(v, t)| positions[*v as usize] - normal[*v as usize] * *t).collect();
        let min_volume = (spec.depth_m * 1e-3).powi(3);
        let layers = Layers::build(&region.vertices, &positions, &triangles, &deep, spec.split, min_volume);
        if layers.elements.is_empty() {
            return Err(format!("the {} region has no tissue elements", region.name));
        }
        let border = layers.border();
        let mut held = vec![false; layers.rest.len()];
        for c in 0..layers.columns() {
            held[Layers::node(c, DEEP)] = true;
            if border[c] || (region.weights[c] as f64) < spec.hold_below {
                held[Layers::node(c, SKIN)] = true;
                held[Layers::node(c, MID)] = true;
            }
        }
        let mats = [spec.outer, spec.inner];
        let mass = layers.masses(&|layer| mats[layer as usize].density);
        let lame = [spec.outer.lame(), spec.inner.lame()];
        let mut k1 = BlockMatrix::pattern(layers.rest.len(), &layers.elements.iter().map(|e| e.nodes).collect::<Vec<_>>());
        for e in &layers.elements {
            let mu = lame[e.layer as usize].0;
            for a in 0..4 {
                for b in 0..4 {
                    let s = mu * e.volume * e.g[a].dot(e.g[b]);
                    k1.add(e.nodes[a] as usize, e.nodes[b] as usize, DMat3::from_diagonal(DVec3::splat(s)));
                }
            }
        }
        let x = layers.rest.clone();
        let v = vec![DVec3::ZERO; x.len()];
        Ok(SoftTissue { layers, spec: *spec, thickness, held, mass, lame, k1, around, x, v, newton_iterations: 3, cg_iterations: 60 })
    }

    fn targets(&self, posed: &[DVec3]) -> Vec<DVec3> {
        let normal = normals(posed, &self.around);
        let frac = [0.0, self.spec.split, 1.0];
        let mut out = vec![DVec3::ZERO; self.x.len()];
        for (c, v) in self.layers.vertices.iter().enumerate() {
            let (s, n) = (posed[*v as usize], normal[*v as usize]);
            for (k, f) in frac.iter().enumerate() {
                out[Layers::node(c, k)] = s - n * self.thickness[c] * *f;
            }
        }
        out
    }

    /// Puts every node where the posed body (`posed`, metres, the whole mesh) carries it, at rest.
    pub fn reset(&mut self, posed: &[[f32; 3]]) {
        self.x = self.targets(&to_d(posed));
        self.v.iter_mut().for_each(|v| *v = DVec3::ZERO);
    }

    fn energy(&self, x: &[DVec3], y: &[DVec3], h2: f64) -> f64 {
        let mut e = 0.0;
        for i in 0..x.len() {
            if !self.held[i] {
                e += 0.5 * self.mass[i] / h2 * (x[i] - y[i]).length_squared();
            }
        }
        for el in &self.layers.elements {
            let (mu, la) = self.lame[el.layer as usize];
            e += el.volume * neo_hookean(el.deformation(x), mu, la);
        }
        e
    }

    /// Advances the tissue by `dt` seconds against the body posed at `posed` (metres, the whole mesh) under
    /// `gravity` (metres per second squared).
    pub fn step(&mut self, posed: &[[f32; 3]], dt: f64, gravity: [f64; 3]) -> Step {
        self.advance(posed, dt, gravity, &[])
    }

    /// `step` with external loads on the skin: each entry is a body mesh vertex of this region and a force in
    /// newtons (world), held constant over the step like gravity (it enters the inertial target, y = x + h v +
    /// h^2 (g + f / m)). The tissue never sees what makes the load: an app computes it (a garment's pressure from
    /// its own solver, a hand, a strap) and passes it in, one way. Vertices outside the region are ignored.
    pub fn step_loaded(&mut self, posed: &[[f32; 3]], dt: f64, gravity: [f64; 3], forces: &[(u32, [f64; 3])]) -> Step {
        let mut load = vec![DVec3::ZERO; self.x.len()];
        let column: std::collections::BTreeMap<u32, usize> = self.layers.vertices.iter().enumerate().map(|(c, v)| (*v, c)).collect();
        for (v, f) in forces {
            if let Some(c) = column.get(v) {
                let f = DVec3::from(*f);
                if f.is_finite() {
                    load[Layers::node(*c, SKIN)] += f;
                }
            }
        }
        for (c, t) in self.thickness.iter().enumerate() {
            let i = Layers::node(c, SKIN);
            let f = load[i];
            let Some(dir) = f.try_normalize() else { continue };
            let k = (self.k1.diagonal(i) * dir).dot(dir).max(0.0);
            let cap = LOAD_SHARE * t * k;
            if f.length() > cap {
                load[i] = dir * cap;
            }
        }
        self.advance(posed, dt, gravity, &load)
    }

    /// Forces (newtons) for `step_loaded` from pressures on the skin (pascals per body mesh vertex of this region,
    /// positive pressing in): each vertex's share of its skin triangles' area now, along its inward normal.
    pub fn pressure_forces(&self, pressures: &[(u32, f64)]) -> Vec<(u32, [f64; 3])> {
        let skin = |c: u32| self.x[Layers::node(c as usize, SKIN)];
        let mut area_normal = vec![DVec3::ZERO; self.layers.columns()];
        for t in &self.layers.triangles {
            let n = (skin(t[1]) - skin(t[0])).cross(skin(t[2]) - skin(t[0])) * 0.5;
            for c in t {
                if let Some(a) = area_normal.get_mut(*c as usize) {
                    *a += n / 3.0;
                }
            }
        }
        let column: std::collections::BTreeMap<u32, usize> = self.layers.vertices.iter().enumerate().map(|(c, v)| (*v, c)).collect();
        pressures
            .iter()
            .filter(|(_, p)| p.is_finite())
            .filter_map(|(v, p)| column.get(v).map(|c| (*v, (-area_normal[*c] * *p).to_array())))
            .collect()
    }

    fn advance(&mut self, posed: &[[f32; 3]], dt: f64, gravity: [f64; 3], load: &[DVec3]) -> Step {
        let h = dt.clamp(1e-4, 0.1);
        let h2 = h * h;
        let g = DVec3::from(gravity);
        let target = self.targets(&to_d(posed));
        let n = self.x.len();
        let start = self.x.clone();
        let free: Vec<bool> = self.held.iter().map(|h| !*h).collect();
        let y: Vec<DVec3> = (0..n)
            .map(|i| if self.held[i] { target[i] } else { start[i] + self.v[i] * h + (g + load.get(i).copied().unwrap_or(DVec3::ZERO) / self.mass[i].max(1e-12)) * h2 })
            .collect();
        let mut x: Vec<DVec3> = (0..n).map(|i| if self.held[i] { target[i] } else { start[i] + self.v[i] * h }).collect();
        let mut report = Step::default();
        let mut energy = self.energy(&x, &y, h2);
        for _ in 0..self.newton_iterations {
            let mut grad: Vec<DVec3> = (0..n).map(|i| if self.held[i] { DVec3::ZERO } else { (x[i] - y[i]) * (self.mass[i] / h2) }).collect();
            let mut cof: Vec<([DVec3; 4], f64)> = Vec::with_capacity(self.layers.elements.len());
            for el in &self.layers.elements {
                let (mu, la) = self.lame[el.layer as usize];
                let f = el.deformation(&x);
                let c = crate::fem::cofactor(f);
                let alpha = 1.0 + mu / la.max(1e-12);
                let p = f * mu + c * (la * (f.determinant() - alpha));
                let mut ca = [DVec3::ZERO; 4];
                for a in 0..4 {
                    grad[el.nodes[a] as usize] += p * el.g[a] * el.volume;
                    ca[a] = c * el.g[a];
                }
                cof.push((ca, la * el.volume));
            }
            let mut diag: Vec<DMat3> = (0..n).map(|i| self.k1.diagonal(i) + DMat3::from_diagonal(DVec3::splat(self.mass[i] / h2))).collect();
            for (el, (ca, w)) in self.layers.elements.iter().zip(&cof) {
                for a in 0..4 {
                    diag[el.nodes[a] as usize] += crate::fem::outer(ca[a], ca[a]) * *w;
                }
            }
            let inv = invert_blocks(&diag);
            let elements = &self.layers.elements;
            let (k1, mass) = (&self.k1, &self.mass);
            let apply = |v: &[DVec3], out: &mut [DVec3]| {
                k1.mul(v, out);
                for i in 0..v.len() {
                    out[i] += v[i] * (mass[i] / h2);
                }
                for (el, (ca, w)) in elements.iter().zip(&cof) {
                    let s: f64 = (0..4).map(|a| ca[a].dot(v[el.nodes[a] as usize])).sum::<f64>() * *w;
                    for a in 0..4 {
                        out[el.nodes[a] as usize] += ca[a] * s;
                    }
                }
            };
            let b: Vec<DVec3> = grad.iter().map(|g| -*g).collect();
            let mut d = vec![DVec3::ZERO; n];
            let (its, _) = pcg(&apply, &inv, &b, &free, &mut d, self.cg_iterations, 1e-4);
            report.cg += its;
            report.newton += 1;
            let mut alpha = 1.0;
            let mut accepted = false;
            for _ in 0..10 {
                let trial: Vec<DVec3> = (0..n).map(|i| x[i] + d[i] * alpha).collect();
                let e = self.energy(&trial, &y, h2);
                if e <= energy {
                    x = trial;
                    energy = e;
                    accepted = true;
                    break;
                }
                alpha *= 0.5;
            }
            if !accepted {
                break;
            }
        }
        let keep = 1.0 / (1.0 + self.spec.damping.max(0.0) * h);
        for i in 0..n {
            self.v[i] = (x[i] - start[i]) / h * if self.held[i] { 1.0 } else { keep };
        }
        self.x = x;
        report.energy = energy;
        report.largest_offset_m = (0..self.layers.columns()).map(|c| self.x[Layers::node(c, SKIN)].distance(target[Layers::node(c, SKIN)])).fold(0.0, f64::max);
        report
    }

    /// The skin of the region, for each of its mesh vertices: where the tissue has it now, in metres.
    pub fn skin(&self) -> Vec<(u32, [f32; 3])> {
        self.layers.vertices.iter().enumerate().map(|(c, v)| (*v, self.x[Layers::node(c, SKIN)].as_vec3().to_array())).collect()
    }

    /// Writes the skin of the region into a whole posed mesh's positions (metres).
    pub fn apply(&self, positions: &mut [[f32; 3]]) {
        for (v, p) in self.skin() {
            if let Some(slot) = positions.get_mut(v as usize) {
                *slot = p;
            }
        }
    }

    /// Every node's position (metres), for drawing the tissue.
    pub fn nodes(&self) -> &[DVec3] {
        &self.x
    }
}
