use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::curve;
use crate::distance::Field;
use crate::groom::{Followers, Groom, Guide};
use crate::head::Head;
use crate::rng::{hash, Rng};
use crate::scalp::closest_on_triangle;
use crate::{MAX_GUIDES, SAMPLES};

/// Where a blockout's flow starts: the crown, or a parting at the centre or to one side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Parting {
    #[default]
    Crown,
    Centre,
    Left,
    Right,
}

fn d_strands() -> u32 {
    4000
}

fn d_points() -> u32 {
    24
}

fn d_precision() -> f32 {
    0.6
}

fn d_guides() -> u32 {
    240
}

fn d_root_radius() -> f32 {
    6.0e-5
}

fn d_tip_radius() -> f32 {
    1.5e-5
}

fn d_clearance() -> f32 {
    0.002
}

fn d_front() -> [f32; 3] {
    [0.0, 0.0, 1.0]
}

/// Mesh-to-groom settings: the front axis of the mesh, how a blockout parts, how many render curves and points
/// each, flow precision (0 smooths the flow most, 1 least), root and tip radius (m), volume loft (0 keeps strands
/// on the surface, 1 spreads them through a blockout's depth or up to 5 mm off a card), head clearance (m), the
/// number of guides, and the finish (followers made from the guides).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshOptions {
    #[serde(default = "d_front")]
    pub front: [f32; 3],
    #[serde(default)]
    pub parting: Parting,
    #[serde(default = "d_strands")]
    pub strands: u32,
    #[serde(default = "d_points")]
    pub points: u32,
    #[serde(default = "d_precision")]
    pub precision: f32,
    #[serde(default = "d_root_radius")]
    pub root_radius: f32,
    #[serde(default = "d_tip_radius")]
    pub tip_radius: f32,
    #[serde(default)]
    pub loft: f32,
    #[serde(default = "d_clearance")]
    pub clearance: f32,
    #[serde(default = "d_guides")]
    pub guides: u32,
    #[serde(default)]
    pub finish: Followers,
    #[serde(default)]
    pub seed: u64,
}

impl Default for MeshOptions {
    fn default() -> Self {
        MeshOptions {
            front: d_front(),
            parting: Parting::Crown,
            strands: d_strands(),
            points: d_points(),
            precision: d_precision(),
            root_radius: d_root_radius(),
            tip_radius: d_tip_radius(),
            loft: 0.0,
            clearance: d_clearance(),
            guides: d_guides(),
            finish: Followers::default(),
            seed: 0,
        }
    }
}

/// What a mesh part was read as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    Card,
    Blockout,
}

/// The result: the groom (guides bound to the scalp, followers from the finish), the render curves with their
/// root and tip radius, and each mesh part's kind and triangle count.
#[derive(Debug, Clone)]
pub struct Converted {
    pub groom: Groom,
    pub curves: Vec<Vec<[f32; 3]>>,
    pub radius: [f32; 2],
    pub parts: Vec<(PartKind, usize)>,
}

struct TriGrid {
    cell: f32,
    cells: BTreeMap<(i32, i32, i32), Vec<u32>>,
}

impl TriGrid {
    fn new(p: &[Vec3], tris: &[[u32; 3]], cell: f32) -> TriGrid {
        let mut cells: BTreeMap<(i32, i32, i32), Vec<u32>> = BTreeMap::new();
        let key = |v: f32| (v / cell).floor() as i32;
        for (i, t) in tris.iter().enumerate() {
            let q = t.map(|v| p[v as usize]);
            let lo = q[0].min(q[1]).min(q[2]);
            let hi = q[0].max(q[1]).max(q[2]);
            for x in key(lo.x)..=key(hi.x) {
                for y in key(lo.y)..=key(hi.y) {
                    for z in key(lo.z)..=key(hi.z) {
                        cells.entry((x, y, z)).or_default().push(i as u32);
                    }
                }
            }
        }
        TriGrid { cell, cells }
    }

    fn closest(&self, p: &[Vec3], tris: &[[u32; 3]], q: Vec3, reach: i32) -> Option<(u32, [f32; 3], Vec3, f32)> {
        let c = ((q.x / self.cell).floor() as i32, (q.y / self.cell).floor() as i32, (q.z / self.cell).floor() as i32);
        let mut best: Option<(u32, [f32; 3], Vec3, f32)> = None;
        for r in 0..=reach {
            for x in c.0 - r..=c.0 + r {
                for y in c.1 - r..=c.1 + r {
                    for z in c.2 - r..=c.2 + r {
                        if (x - c.0).abs() != r && (y - c.1).abs() != r && (z - c.2).abs() != r {
                            continue;
                        }
                        let Some(list) = self.cells.get(&(x, y, z)) else { continue };
                        for ti in list {
                            let t = tris[*ti as usize];
                            let (a, b, cc) = (p[t[0] as usize], p[t[1] as usize], p[t[2] as usize]);
                            let w = closest_on_triangle(q, a, b, cc);
                            let at = a * w[0] + b * w[1] + cc * w[2];
                            let d = at.distance(q);
                            if best.is_none_or(|bb| d < bb.3 || (d == bb.3 && *ti < bb.0)) {
                                best = Some((*ti, w, at, d));
                            }
                        }
                    }
                }
            }
            if let Some(b) = best {
                if b.3 <= r as f32 * self.cell {
                    break;
                }
            }
        }
        best
    }
}

#[derive(PartialEq)]
struct Item(f32, u32);

impl Eq for Item {}

impl Ord for Item {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
    }
}

impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

fn geodesic(p: &[Vec3], adj: &[Vec<u32>], sources: &[u32]) -> Vec<f32> {
    let mut d = vec![f32::INFINITY; p.len()];
    let mut heap = BinaryHeap::new();
    for s in sources {
        d[*s as usize] = 0.0;
        heap.push(Item(0.0, *s));
    }
    while let Some(Item(dist, v)) = heap.pop() {
        if dist > d[v as usize] {
            continue;
        }
        for u in &adj[v as usize] {
            let nd = dist + p[v as usize].distance(p[*u as usize]);
            if nd < d[*u as usize] {
                d[*u as usize] = nd;
                heap.push(Item(nd, *u));
            }
        }
    }
    d
}

fn flow(p: &[Vec3], tris: &[[u32; 3]], adj: &[Vec<u32>], g: &[f32], passes: usize) -> Vec<Vec3> {
    let mut acc = vec![Vec3::ZERO; p.len()];
    for t in tris {
        let (a, b, c) = (p[t[0] as usize], p[t[1] as usize], p[t[2] as usize]);
        let (ga, gb, gc) = (g[t[0] as usize], g[t[1] as usize], g[t[2] as usize]);
        if !(ga.is_finite() && gb.is_finite() && gc.is_finite()) {
            continue;
        }
        let n = (b - a).cross(c - a);
        let area2 = n.length_squared();
        if area2 < 1e-20 {
            continue;
        }
        let grad = (n.cross(c - b) * ga + n.cross(a - c) * gb + n.cross(b - a) * gc) / area2;
        let w = area2.sqrt();
        for v in t {
            acc[*v as usize] += grad * w;
        }
    }
    let mut f: Vec<Vec3> = acc.iter().map(|v| v.normalize_or_zero()).collect();
    for _ in 0..passes {
        let old = f.clone();
        for (v, list) in adj.iter().enumerate() {
            let s = list.iter().map(|u| old[*u as usize]).sum::<Vec3>() + old[v] * 2.0;
            f[v] = s.normalize_or_zero();
        }
    }
    f
}

/// Converts hair cards or a blockout mesh (head frame, metres) into a groom on `head`. Each connected part is a
/// card when it has open edges and a blockout when it is closed. Flow is the surface gradient of the geodesic
/// distance from the part's root: for a card, its vertices nearest the scalp; for a blockout, the parting line
/// or the crown. Strands start in the root band of each card, or where a blockout covers the scalp, and follow
/// the smoothed flow over the surface (a blockout's strands are carried in toward the head by the volume loft),
/// joined to the scalp at the nearest root, kept off the head by the clearance and resampled to the curve points;
/// guides are the farthest-spread strands, resampled to 24 stations.
pub fn mesh_to_groom(positions: &[[f32; 3]], triangles: &[[u32; 3]], head: &Head, opts: &MeshOptions) -> Result<Converted, String> {
    if triangles.is_empty() {
        return Err("the hair mesh has no triangles".into());
    }
    let front = Vec3::from(opts.front).try_normalize().unwrap_or(Vec3::Z);
    let turn = glam::Quat::from_rotation_arc(front, Vec3::Z);
    let mut weld: BTreeMap<[i64; 3], u32> = BTreeMap::new();
    let mut p: Vec<Vec3> = Vec::new();
    let mut remap = Vec::with_capacity(positions.len());
    for q in positions {
        let v = turn * Vec3::from(*q);
        let key = [(v.x * 1e5).round() as i64, (v.y * 1e5).round() as i64, (v.z * 1e5).round() as i64];
        let id = *weld.entry(key).or_insert_with(|| {
            p.push(v);
            (p.len() - 1) as u32
        });
        remap.push(id);
    }
    let tris: Vec<[u32; 3]> = triangles
        .iter()
        .filter_map(|t| {
            let m = t.map(|v| remap.get(v as usize).copied().unwrap_or(u32::MAX));
            (m.iter().all(|v| *v != u32::MAX) && m[0] != m[1] && m[1] != m[2] && m[0] != m[2]).then_some(m)
        })
        .collect();
    let mut adj: Vec<Vec<u32>> = vec![Vec::new(); p.len()];
    let mut edges: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for t in &tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            if !adj[a as usize].contains(&b) {
                adj[a as usize].push(b);
                adj[b as usize].push(a);
            }
        }
    }
    let mut comp: Vec<u32> = (0..p.len() as u32).collect();
    fn find(c: &mut [u32], mut x: u32) -> u32 {
        while c[x as usize] != x {
            c[x as usize] = c[c[x as usize] as usize];
            x = c[x as usize];
        }
        x
    }
    for t in &tris {
        for k in 1..3 {
            let (a, b) = (find(&mut comp, t[0]), find(&mut comp, t[k]));
            if a != b {
                comp[a.max(b) as usize] = a.min(b);
            }
        }
    }
    let mut parts: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (i, t) in tris.iter().enumerate() {
        let r = find(&mut comp, t[0]);
        parts.entry(r).or_default().push(i);
    }
    let total_area: f32 = tris.iter().map(|t| 0.5 * (p[t[1] as usize] - p[t[0] as usize]).cross(p[t[2] as usize] - p[t[0] as usize]).length()).sum();
    let passes = ((1.0 - opts.precision.clamp(0.0, 1.0)) * 12.0).round() as usize;
    let mut rng = Rng::new(hash(opts.seed, 0x3E54));
    let mut strands: Vec<Vec<Vec3>> = Vec::new();
    let mut kinds = Vec::new();
    let points = (opts.points as usize).max(4);
    for list in parts.values() {
        let part_tris: Vec<[u32; 3]> = list.iter().map(|i| tris[*i]).collect();
        let closed = part_tris.iter().all(|t| (0..3).all(|k| edges.get(&(t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3]))).copied() == Some(2)));
        let kind = if closed { PartKind::Blockout } else { PartKind::Card };
        kinds.push((kind, part_tris.len()));
        let verts: Vec<u32> = {
            let mut v: Vec<u32> = part_tris.iter().flatten().copied().collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let area: f32 = part_tris.iter().map(|t| 0.5 * (p[t[1] as usize] - p[t[0] as usize]).cross(p[t[2] as usize] - p[t[0] as usize]).length()).sum();
        let count = ((opts.strands as f32) * area / total_area.max(1e-12)).round().max(1.0) as usize;
        let head_d: Vec<f32> = verts.iter().map(|v| head.whole.distance(p[*v as usize])).collect();
        let sources: Vec<u32> = match kind {
            PartKind::Card => {
                let lo = head_d.iter().copied().fold(f32::INFINITY, f32::min);
                let span = head_d.iter().copied().fold(f32::NEG_INFINITY, f32::max) - lo;
                verts.iter().zip(&head_d).filter(|(_, d)| **d <= lo + 0.08 * span + 1e-4).map(|(v, _)| *v).collect()
            }
            PartKind::Blockout => {
                let top = verts.iter().map(|v| p[*v as usize].y).fold(f32::NEG_INFINITY, f32::max);
                let part_x = match opts.parting {
                    Parting::Crown | Parting::Centre => 0.0,
                    Parting::Left => 0.025,
                    Parting::Right => -0.025,
                };
                verts
                    .iter()
                    .copied()
                    .filter(|v| {
                        let q = p[*v as usize];
                        match opts.parting {
                            Parting::Crown => q.y >= top - 0.01,
                            _ => (q.x - part_x).abs() < 0.006 && q.y > top - 0.06 && q.z > head.scalp.centre.z - 0.06,
                        }
                    })
                    .collect()
            }
        };
        if sources.is_empty() {
            continue;
        }
        let g = geodesic(&p, &adj, &sources);
        let gmax = verts.iter().map(|v| g[*v as usize]).filter(|x| x.is_finite()).fold(0.0f32, f32::max);
        let f = flow(&p, &part_tris, &adj, &g, passes);
        let local = TriGrid::new(&p, &part_tris, 0.01);
        let shell = if kind == PartKind::Blockout { Some(Field::from_mesh(&p, &part_tris, 0.004, 0.02)?) } else { None };
        let cdf: Vec<f32> = part_tris
            .iter()
            .scan(0.0f32, |s, t| {
                *s += 0.5 * (p[t[1] as usize] - p[t[0] as usize]).cross(p[t[2] as usize] - p[t[0] as usize]).length();
                Some(*s)
            })
            .collect();
        let mut made = 0;
        let mut tries = 0;
        while made < count && tries < count * 30 {
            tries += 1;
            let r = rng.unit() * cdf.last().copied().unwrap_or(0.0);
            let k = cdf.partition_point(|c| *c < r).min(part_tris.len() - 1);
            let t = part_tris[k];
            let (u, v) = (rng.unit().sqrt(), rng.unit());
            let w = [1.0 - u, u * (1.0 - v), u * v];
            let start = p[t[0] as usize] * w[0] + p[t[1] as usize] * w[1] + p[t[2] as usize] * w[2];
            let gs = g[t[0] as usize] * w[0] + g[t[1] as usize] * w[1] + g[t[2] as usize] * w[2];
            let hd = head.whole.distance(start);
            let ok = match kind {
                PartKind::Card => gs <= 0.15 * gmax + 1e-4,
                PartKind::Blockout => hd < 0.05 && head.scalp.density_at(&head.scalp.nearest(start)) > 0.3,
            };
            if !ok {
                continue;
            }
            let layer = 1.0 - opts.loft.clamp(0.0, 1.0) * rng.unit();
            let offset = if kind == PartKind::Card { 0.005 * opts.loft * rng.signed() } else { 0.0 };
            let step = 0.004f32;
            let mut path = vec![start];
            let mut q = start;
            let mut last_g = gs;
            for _ in 0..400 {
                let Some((ti, bw, _, _)) = local.closest(&p, &part_tris, q, 3) else { break };
                let tt = part_tris[ti as usize];
                let dir = (f[tt[0] as usize] * bw[0] + f[tt[1] as usize] * bw[1] + f[tt[2] as usize] * bw[2]).normalize_or_zero();
                if dir == Vec3::ZERO {
                    break;
                }
                let next = q + dir * step;
                let Some((ti2, bw2, on, dist)) = local.closest(&p, &part_tris, next, 3) else { break };
                if dist > 3.0 * step {
                    break;
                }
                let t2 = part_tris[ti2 as usize];
                let g2 = g[t2[0] as usize] * bw2[0] + g[t2[1] as usize] * bw2[1] + g[t2[2] as usize] * bw2[2];
                if g2 <= last_g + 0.1 * step {
                    break;
                }
                last_g = g2;
                q = on;
                path.push(q);
            }
            if path.len() < 3 {
                continue;
            }
            let carried: Vec<Vec3> = path
                .iter()
                .map(|q| match &shell {
                    Some(_) => {
                        let h = head.whole.distance(*q);
                        *q - head.whole.gradient(*q) * ((h - opts.clearance).max(0.0) * (1.0 - layer))
                    }
                    None => {
                        let n = local.closest(&p, &part_tris, *q, 2).map_or(Vec3::Y, |(ti, _, _, _)| {
                            let t = part_tris[ti as usize];
                            (p[t[1] as usize] - p[t[0] as usize]).cross(p[t[2] as usize] - p[t[0] as usize]).normalize_or_zero()
                        });
                        *q + n * offset
                    }
                })
                .collect();
            let root_b = head.scalp.nearest(carried[0]);
            let root = head.scalp.point(&root_b);
            let mut full = vec![root];
            full.extend(carried);
            let mut full = curve::resample(&full, points.max(8) * 2);
            for q in full.iter_mut().skip(1) {
                let d = head.whole.distance(*q);
                if d < opts.clearance {
                    *q += head.whole.gradient(*q) * (opts.clearance - d);
                }
            }
            strands.push(curve::resample(&full, points));
            made += 1;
        }
    }
    if strands.is_empty() {
        return Err("no strand could be traced on the hair mesh".into());
    }
    let n_guides = (opts.guides as usize).clamp(1, MAX_GUIDES.min(strands.len()));
    let roots: Vec<Vec3> = strands.iter().map(|s| s[0]).collect();
    let mut chosen = vec![0usize];
    let mut best: Vec<f32> = roots.iter().map(|r| r.distance(roots[0])).collect();
    while chosen.len() < n_guides {
        let (k, d) = best.iter().enumerate().fold((0, -1.0f32), |m, (i, d)| if *d > m.1 { (i, *d) } else { m });
        if d <= 0.0 {
            break;
        }
        chosen.push(k);
        for (i, r) in roots.iter().enumerate() {
            best[i] = best[i].min(r.distance(roots[k]));
        }
    }
    let mut groom = Groom::new("mesh to groom");
    groom.centre = head.scalp.centre.to_array();
    groom.followers = opts.finish;
    groom.seed = opts.seed;
    groom.width = opts.root_radius * 2.0;
    for (i, k) in chosen.iter().enumerate() {
        let s = &strands[*k];
        let b = head.scalp.nearest(s[0]);
        groom.guides.push(Guide::new(b, &curve::resample(s, SAMPLES), i as u32, 0.08));
    }
    groom.check()?;
    Ok(Converted { groom, curves: strands.iter().map(|s| s.iter().map(|q| q.to_array()).collect()).collect(), radius: [opts.root_radius, opts.tip_radius], parts: kinds })
}
