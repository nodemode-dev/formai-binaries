use std::collections::BTreeSet;

use frg_body::{BodyModel, Kind, Shape};
use glam::Vec3;
use serde::{Deserialize, Serialize};

const MASK_CORE: f32 = 0.5;
const MIDLINE: f32 = 0.04;
const BIN: f32 = 0.02;
const MHR_LIMIT: f32 = 3.0;
const TARGET_LIMIT: f32 = 1.0;

/// A base's head: the weight of the head joints on every mesh vertex (0 to 1), the head vertices, the skin
/// vertices markers sit on, the head joint and the head's height above it, all on the default body in model units.
#[derive(Debug, Clone)]
pub struct Head {
    pub mask: Vec<f32>,
    pub vertices: Vec<u32>,
    pub skin: Vec<u32>,
    pub joint: Vec3,
    pub height: f32,
}

/// A marker on the head: a named mesh vertex.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Landmark {
    pub name: String,
    pub vertex: u32,
}

/// The face shape basis over the head vertices: per column its name and its sparse vertex deltas (model units,
/// faded by the head mask), and the coefficient limit the marker solve clamps to.
#[derive(Debug, Clone)]
pub struct Basis {
    pub names: Vec<String>,
    pub columns: Vec<Vec<(u32, Vec3)>>,
    pub limit: f32,
    pub source: &'static str,
}

impl Basis {
    /// The column deltas at one vertex.
    pub fn row(&self, vertex: u32) -> Vec<Vec3> {
        self.columns.iter().map(|c| c.binary_search_by_key(&vertex, |e| e.0).map_or(Vec3::ZERO, |k| c[k].1)).collect()
    }

    /// The Gram matrix of the columns over every head vertex (row-major, K by K): x^T G x is the squared size of
    /// the whole head displacement of x, which the marker solve regularises.
    pub fn gram(&self) -> Vec<f64> {
        let k = self.columns.len();
        let mut g = vec![0.0f64; k * k];
        for a in 0..k {
            for b in a..k {
                let (ca, cb) = (&self.columns[a], &self.columns[b]);
                let (mut i, mut j, mut s) = (0, 0, 0.0f64);
                while i < ca.len() && j < cb.len() {
                    match ca[i].0.cmp(&cb[j].0) {
                        std::cmp::Ordering::Less => i += 1,
                        std::cmp::Ordering::Greater => j += 1,
                        std::cmp::Ordering::Equal => {
                            s += ca[i].1.dot(cb[j].1) as f64;
                            i += 1;
                            j += 1;
                        }
                    }
                }
                g[a * k + b] = s;
                g[b * k + a] = s;
            }
        }
        g
    }

    /// The displacement of every mesh vertex for `coefficients`.
    pub fn offsets(&self, coefficients: &[f32], vertices: usize) -> Vec<Vec3> {
        let mut out = vec![Vec3::ZERO; vertices];
        for (col, w) in self.columns.iter().zip(coefficients) {
            if *w == 0.0 {
                continue;
            }
            for (v, d) in col {
                if let Some(o) = out.get_mut(*v as usize) {
                    *o += *d * *w;
                }
            }
        }
        out
    }
}

fn components(n: usize, triangles: &[[u32; 3]], keep: &[bool]) -> Vec<u32> {
    let mut parent: Vec<u32> = (0..n as u32).collect();
    fn find(p: &mut [u32], mut x: u32) -> u32 {
        while p[x as usize] != x {
            p[x as usize] = p[p[x as usize] as usize];
            x = p[x as usize];
        }
        x
    }
    for t in triangles {
        if !t.iter().all(|v| keep[*v as usize]) {
            continue;
        }
        for e in 0..3 {
            let (a, b) = (find(&mut parent, t[e]), find(&mut parent, t[(e + 1) % 3]));
            if a != b {
                parent[a.max(b) as usize] = a.min(b);
            }
        }
    }
    (0..n as u32).map(|v| find(&mut parent, v)).collect()
}

impl Head {
    /// The head of `model` on its default body.
    pub fn new(model: &BodyModel) -> Result<Head, String> {
        let head = *model.role("head").and_then(|r| r.first()).ok_or_else(|| format!("{} has no head joint", model.name))?;
        let positions = model.rest_standing(&Shape::default())?;
        let n = model.vertex_count();
        let mask: Vec<f32> = (0..n).map(|v| model.influences_of(v).iter().filter(|(j, _)| model.descends_from(*j, head)).map(|(_, w)| *w).sum::<f32>().min(1.0)).collect();
        let vertices: Vec<u32> = (0..n as u32).filter(|v| mask[*v as usize] > 0.0).collect();
        let core: Vec<bool> = mask.iter().map(|m| *m >= MASK_CORE).collect();
        let joint = model.rest(&Shape::default()).joints[head];
        let top = (0..n).filter(|v| core[*v]).max_by(|a, b| positions[*a].y.total_cmp(&positions[*b].y)).ok_or("the head has no vertices")?;
        let comp = components(n, model.triangles(), &core);
        let skin: Vec<u32> = (0..n as u32).filter(|v| core[*v as usize] && comp[*v as usize] == comp[top]).collect();
        let height = (positions[top].y - joint.y).max(1e-6);
        Ok(Head { mask, vertices, skin, joint, height })
    }
}

struct Profile {
    y0: f32,
    bin: f32,
    z: Vec<Option<f32>>,
    mid: Vec<(u32, Vec3)>,
}

impl Profile {
    /// The front of the head's section by the midline plane x = 0: per height bin the frontmost point of the
    /// section's segments in front of the head joint, so the profile is continuous whatever the vertex spacing.
    fn new(p: &[Vec3], triangles: &[[u32; 3]], skin: &[bool], front_of: f32, bin: f32, mid: Vec<(u32, Vec3)>) -> Profile {
        let mut segments: Vec<(Vec3, Vec3)> = Vec::new();
        for t in triangles {
            if !t.iter().all(|v| skin[*v as usize]) {
                continue;
            }
            let mut hits = Vec::with_capacity(2);
            for e in 0..3 {
                let (a, b) = (p[t[e] as usize], p[t[(e + 1) % 3] as usize]);
                if (a.x >= 0.0) != (b.x >= 0.0) {
                    hits.push(a.lerp(b, a.x / (a.x - b.x)));
                }
            }
            if hits.len() == 2 && hits[0].z > front_of && hits[1].z > front_of {
                segments.push((hits[0], hits[1]));
            }
        }
        let y0 = segments.iter().map(|s| s.0.y.min(s.1.y)).fold(f32::INFINITY, f32::min);
        let y1 = segments.iter().map(|s| s.0.y.max(s.1.y)).fold(f32::NEG_INFINITY, f32::max);
        let count = if y1 > y0 { ((y1 - y0) / bin) as usize + 1 } else { 0 };
        let mut z: Vec<Option<f32>> = vec![None; count];
        for (i, slot) in z.iter_mut().enumerate() {
            let y = y0 + (i as f32 + 0.5) * bin;
            for (a, b) in &segments {
                let (lo, hi) = if a.y <= b.y { (a, b) } else { (b, a) };
                if y < lo.y || y > hi.y {
                    continue;
                }
                let t = if hi.y > lo.y { (y - lo.y) / (hi.y - lo.y) } else { 0.5 };
                let at = lo.z + (hi.z - lo.z) * t;
                if slot.is_none_or(|s| at > s) {
                    *slot = Some(at);
                }
            }
        }
        Profile { y0, bin, z, mid }
    }

    fn extreme(&self, lo: f32, hi: f32, max: bool) -> Option<u32> {
        let a = (((lo.min(hi) - self.y0) / self.bin).floor().max(0.0)) as usize;
        let b = ((((lo.max(hi) - self.y0) / self.bin).ceil()).max(0.0) as usize).min(self.z.len());
        let better = |z: f32, than: f32| if max { z > than } else { z < than };
        let turning = |i: usize, z: f32| {
            let n = |j: Option<usize>| j.and_then(|j| self.z.get(j).copied().flatten());
            n(i.checked_sub(1)).is_none_or(|l| !better(l, z)) && n(Some(i + 1)).is_none_or(|r| !better(r, z))
        };
        let mut out: Option<(f32, f32)> = None;
        let mut edge: Option<(f32, f32)> = None;
        for i in a..b {
            let Some(z) = self.z[i] else { continue };
            let at = (self.y0 + (i as f32 + 0.5) * self.bin, z);
            if turning(i, z) && out.is_none_or(|o| better(z, o.1)) {
                out = Some(at);
            }
            if edge.is_none_or(|o| better(z, o.1)) {
                edge = Some(at);
            }
        }
        let (y, z) = out.or(edge)?;
        let at = Vec3::new(0.0, y, z);
        self.mid.iter().min_by(|a, b| a.1.distance_squared(at).total_cmp(&b.1.distance_squared(at))).map(|m| m.0)
    }
}

/// Our markers on a base's head, found on its default body: a front profile of the midline gives the forehead,
/// nose bridge, nose tip, nose base, both lips, the mouth line and the chin; probes at fixed fractions of the head
/// width beside it give the eyes, brows, cheeks, nostrils, mouth corners, jaw angles and ears, mirrored by side.
pub fn landmarks(model: &BodyModel, head: &Head) -> Result<Vec<Landmark>, String> {
    let p = model.rest_standing(&Shape::default())?;
    let hh = head.height;
    let skin: Vec<(u32, Vec3)> = head.skin.iter().map(|v| (*v, p[*v as usize])).collect();
    let mid: Vec<(u32, Vec3)> = skin.iter().filter(|(_, q)| q.x.abs() <= MIDLINE * hh && q.z > head.joint.z).copied().collect();
    if mid.len() < 20 {
        return Err(format!("{}: the head midline has too few vertices", model.name));
    }
    let mut on_skin = vec![false; p.len()];
    for v in &head.skin {
        on_skin[*v as usize] = true;
    }
    let prof = Profile::new(&p, model.triangles(), &on_skin, head.joint.z, BIN * hh, mid.clone());
    let top = skin.iter().max_by(|a, b| a.1.y.total_cmp(&b.1.y)).map(|x| x.0).ok_or("no head top")?;
    let tip = mid.iter().filter(|(_, q)| q.y > head.joint.y - 0.5 * hh).max_by(|a, b| a.1.z.total_cmp(&b.1.z)).map(|x| x.0).ok_or("no nose tip")?;
    let y = |v: u32| p[v as usize].y;
    let need = |v: Option<u32>, what: &str| v.ok_or_else(|| format!("{}: no {what} on the head profile", model.name));
    let ny = y(tip);
    let bridge = need(prof.extreme(ny + 0.05 * hh, ny + 0.6 * hh, false), "nose bridge")?;
    let forehead = need(prof.extreme(y(bridge) + 0.03 * hh, y(bridge) + 0.35 * hh, true), "forehead")?;
    let base = need(prof.extreme(ny - 0.15 * hh, ny - 0.02 * hh, false), "nose base")?;
    let upper = need(prof.extreme(y(base) - 0.14 * hh, y(base) - 0.01 * hh, true), "upper lip")?;
    let lower = need(prof.extreme(y(upper) - 0.13 * hh, y(upper) - 0.03 * hh, true), "lower lip")?;
    let seam = Vec3::new(0.0, 0.5 * (y(upper) + y(lower)), p[upper as usize].z.max(p[lower as usize].z));
    let mouth = need(mid.iter().filter(|m| m.0 != upper && m.0 != lower).min_by(|a, b| a.1.distance_squared(seam).total_cmp(&b.1.distance_squared(seam))).map(|m| m.0), "mouth line")?;
    let fold = need(prof.extreme(y(lower) - 0.13 * hh, y(lower) - 0.01 * hh, false), "chin fold")?;
    let chin = need(prof.extreme(y(fold) - 0.16 * hh, y(fold) - 0.01 * hh, true), "chin")?;
    let width_at = |level: f32| skin.iter().filter(|(_, q)| (q.y - level).abs() < 0.03 * hh).map(|(_, q)| q.x.abs()).fold(0.0f32, f32::max).max(1e-6);
    let eye_y = y(bridge) - 0.12 * (y(bridge) - ny);
    let w = width_at(eye_y);
    let front = |cx: f32, cy: f32, rx: f32, ry: f32| -> Option<u32> {
        skin.iter().filter(|(_, q)| (q.x - cx).abs() < rx && (q.y - cy).abs() < ry).max_by(|a, b| a.1.z.total_cmp(&b.1.z)).map(|x| x.0)
    };
    let side = |cy: f32, ry: f32, zmin: f32, xmax: f32| -> Option<u32> {
        skin.iter().filter(|(_, q)| q.x > 0.0 && q.x < xmax && (q.y - cy).abs() < ry && q.z > zmin).max_by(|a, b| a.1.x.total_cmp(&b.1.x)).map(|x| x.0)
    };
    let nose_front = p[tip as usize].z - 0.12 * hh;
    let jaw_y = 0.5 * (y(mouth) + y(chin));
    let mut left: Vec<(&str, u32)> = vec![
        ("eye", need(front(0.42 * w, eye_y, 0.05 * hh, 0.03 * hh), "eye")?),
        ("brow", need(front(0.42 * w, y(forehead) - 0.25 * (y(forehead) - y(bridge)), 0.05 * hh, 0.03 * hh), "brow")?),
        ("cheek", need(front(0.58 * w, 0.5 * (eye_y + ny), 0.05 * hh, 0.04 * hh), "cheek")?),
        ("nostril", need(side(y(base) + 0.3 * (ny - y(base)), 0.025 * hh, nose_front, 0.35 * w), "nostril")?),
        ("mouth", need(front(0.3 * w, y(mouth), 0.035 * hh, 0.025 * hh), "mouth corner")?),
        ("jaw", need(side(jaw_y, 0.04 * hh, head.joint.z - 0.1 * hh, f32::INFINITY), "jaw angle")?),
        ("ear", need(side(0.5 * (eye_y + ny), 0.06 * hh, f32::NEG_INFINITY, f32::INFINITY), "ear")?),
    ];
    let mut out: Vec<Landmark> = [
        ("head_top", top),
        ("forehead", forehead),
        ("nose_bridge", bridge),
        ("nose_tip", tip),
        ("nose_base", base),
        ("lip_upper", upper),
        ("mouth", mouth),
        ("lip_lower", lower),
        ("chin", chin),
    ]
    .into_iter()
    .map(|(n, v)| Landmark { name: n.into(), vertex: v })
    .collect();
    let mut seen: BTreeSet<u32> = out.iter().map(|l| l.vertex).collect();
    for (name, v) in left.drain(..) {
        let q = p[v as usize];
        let m = Vec3::new(-q.x, q.y, q.z);
        let r = skin.iter().min_by(|a, b| a.1.distance_squared(m).total_cmp(&b.1.distance_squared(m))).map(|x| x.0).unwrap_or(v);
        for (suffix, vertex) in [("l", v), ("r", r)] {
            if seen.insert(vertex) {
                out.push(Landmark { name: format!("{name}_{suffix}"), vertex });
            }
        }
    }
    Ok(out)
}

/// The face shape basis of a base, on its head: MHR's 45 identity components (Apache-2.0) faded by the head mask,
/// or MPFB2's CC0 face targets (the components the form3d-bodies pack groups as `face`), likewise faded.
pub fn basis(model: &BodyModel, head: &Head) -> Result<Basis, String> {
    let (group, limit, source) = match model.kind {
        Kind::Mhr => ("identity", MHR_LIMIT, "MHR identity components on the head"),
        Kind::Mpfb => ("face", TARGET_LIMIT, "MPFB2 face targets"),
    };
    let all = model.rest(&Shape::default()).positions.len();
    let mut names = Vec::new();
    let mut columns = Vec::new();
    for (c, comp) in model.components.iter().enumerate() {
        if comp.group != group {
            continue;
        }
        let mut field = vec![Vec3::ZERO; all];
        model.add_component(c, &mut field, 1.0);
        let col: Vec<(u32, Vec3)> = head.vertices.iter().map(|v| (*v, field[*v as usize] * head.mask[*v as usize])).filter(|(_, d)| d.length_squared() > 0.0).collect();
        if col.is_empty() {
            continue;
        }
        names.push(comp.name.clone());
        columns.push(col);
    }
    if columns.is_empty() {
        return Err(format!("{} has no {group} shapes on its head (MPFB face targets come with form3d-bodies 0.2.0)", model.name));
    }
    Ok(Basis { names, columns, limit, source })
}
