use std::collections::HashMap;

use glam::Vec3;
use serde::{Deserialize, Serialize};

/// What made an outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    Silhouette,
    Crease,
    Boundary,
    Border,
}

/// Where the outlines are seen from.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    Perspective { eye: [f32; 3] },
    Orthographic { direction: [f32; 3] },
}

impl View {
    /// The direction from a point towards the viewer.
    pub fn towards(&self, p: Vec3) -> Vec3 {
        match self {
            View::Perspective { eye } => Vec3::from(*eye) - p,
            View::Orthographic { direction } => -Vec3::from(*direction),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OutlineParams {
    pub crease_deg: f32,
    pub silhouettes: bool,
    pub creases: bool,
    pub boundaries: bool,
    pub borders: bool,
    pub visible_side_only: bool,
}

impl Default for OutlineParams {
    fn default() -> Self {
        OutlineParams { crease_deg: 50.0, silhouettes: true, creases: true, boundaries: true, borders: true, visible_side_only: true }
    }
}

/// One outline as a polyline; `closed` when it returns to its start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub kind: EdgeKind,
    pub points: Vec<[f32; 3]>,
    pub closed: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct Edge {
    a: u32,
    b: u32,
    faces: Vec<u32>,
}

/// A mesh's welded edge structure, built once per topology and reused for every view and pose: vertices that share
/// a position (texture seams) are one vertex here.
#[derive(Debug, Clone, PartialEq)]
pub struct Topology {
    pub weld: Vec<u32>,
    pub representative: Vec<u32>,
    triangles: Vec<[u32; 3]>,
    edges: Vec<Edge>,
    regions: Vec<u32>,
}

impl Topology {
    /// Welds positions closer than a millionth of the mesh's size, then collects each welded edge with its faces.
    /// `regions` (one per triangle) marks material or part borders.
    pub fn new(positions: &[[f32; 3]], indices: &[u32], regions: Option<&[u32]>) -> Topology {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for p in positions {
            lo = lo.min(Vec3::from(*p));
            hi = hi.max(Vec3::from(*p));
        }
        let cell = ((hi - lo).length() * 1e-6).max(1e-9);
        let mut map: HashMap<(i64, i64, i64), u32> = HashMap::new();
        let mut weld = Vec::with_capacity(positions.len());
        let mut representative = Vec::new();
        for (i, p) in positions.iter().enumerate() {
            let key = ((p[0] / cell).round() as i64, (p[1] / cell).round() as i64, (p[2] / cell).round() as i64);
            let id = *map.entry(key).or_insert_with(|| {
                representative.push(i as u32);
                representative.len() as u32 - 1
            });
            weld.push(id);
        }
        let mut triangles = Vec::new();
        for t in indices.as_chunks::<3>().0 {
            triangles.push([weld[t[0] as usize], weld[t[1] as usize], weld[t[2] as usize]]);
        }
        let mut index: HashMap<(u32, u32), usize> = HashMap::new();
        let mut edges: Vec<Edge> = Vec::new();
        for (f, t) in triangles.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if a == b {
                    continue;
                }
                let key = (a.min(b), a.max(b));
                let e = *index.entry(key).or_insert_with(|| {
                    edges.push(Edge { a: key.0, b: key.1, faces: Vec::new() });
                    edges.len() - 1
                });
                edges[e].faces.push(f as u32);
            }
        }
        let regions = regions.map(|r| r.to_vec()).unwrap_or_else(|| vec![0; triangles.len()]);
        Topology { weld, representative, triangles, edges, regions }
    }

    fn position(&self, positions: &[[f32; 3]], w: u32) -> Vec3 {
        Vec3::from(positions[self.representative[w as usize] as usize])
    }

    fn face_normals(&self, positions: &[[f32; 3]]) -> (Vec<Vec3>, Vec<Vec3>) {
        let mut normals = Vec::with_capacity(self.triangles.len());
        let mut centres = Vec::with_capacity(self.triangles.len());
        for t in &self.triangles {
            let (a, b, c) = (self.position(positions, t[0]), self.position(positions, t[1]), self.position(positions, t[2]));
            normals.push((b - a).cross(c - a).normalize_or_zero());
            centres.push((a + b + c) / 3.0);
        }
        (normals, centres)
    }

    /// The outline edges of the mesh at `positions` (any pose of the same topology) seen from `view`, chained into
    /// polylines per kind: silhouettes where a front face meets a back face, creases where the dihedral angle passes
    /// the threshold, open boundaries, and borders between regions.
    pub fn extract(&self, positions: &[[f32; 3]], view: &View, params: &OutlineParams) -> Vec<Line> {
        let (normals, centres) = self.face_normals(positions);
        let front: Vec<bool> = normals.iter().zip(&centres).map(|(n, c)| n.dot(view.towards(*c)) > 0.0).collect();
        let cos_crease = params.crease_deg.to_radians().cos();
        let mut chosen: HashMap<EdgeKind, Vec<(u32, u32)>> = HashMap::new();
        for e in &self.edges {
            let kind = match e.faces.as_slice() {
                [f] => {
                    if params.boundaries && (!params.visible_side_only || front[*f as usize]) {
                        Some(EdgeKind::Boundary)
                    } else {
                        None
                    }
                }
                [f, g] => {
                    let (f, g) = (*f as usize, *g as usize);
                    if params.silhouettes && front[f] != front[g] {
                        Some(EdgeKind::Silhouette)
                    } else if params.borders && self.regions[f] != self.regions[g] && (!params.visible_side_only || front[f] || front[g]) {
                        Some(EdgeKind::Border)
                    } else if params.creases && normals[f].dot(normals[g]) < cos_crease && (!params.visible_side_only || front[f] || front[g]) {
                        Some(EdgeKind::Crease)
                    } else {
                        None
                    }
                }
                _ => {
                    if params.creases {
                        Some(EdgeKind::Crease)
                    } else {
                        None
                    }
                }
            };
            if let Some(k) = kind {
                chosen.entry(k).or_default().push((e.a, e.b));
            }
        }
        let mut lines = Vec::new();
        for kind in [EdgeKind::Silhouette, EdgeKind::Boundary, EdgeKind::Border, EdgeKind::Crease] {
            if let Some(segs) = chosen.get(&kind) {
                for (chain, closed) in chain(segs) {
                    lines.push(Line { kind, points: chain.iter().map(|w| self.position(positions, *w).to_array()).collect(), closed });
                }
            }
        }
        lines
    }

    /// Smooth silhouettes (Hertzmann and Zorin 2000): the zero set of n . (towards the viewer) with the vertex
    /// normals, interpolated across each triangle where it changes sign, chained over shared edges.
    pub fn smooth_silhouettes(&self, positions: &[[f32; 3]], normals: &[[f32; 3]], view: &View) -> Vec<Line> {
        let mut acc = vec![Vec3::ZERO; self.representative.len()];
        for (i, n) in normals.iter().enumerate() {
            acc[self.weld[i] as usize] += Vec3::from(*n);
        }
        let g: Vec<f32> = (0..self.representative.len())
            .map(|w| {
                let p = self.position(positions, w as u32);
                acc[w].normalize_or_zero().dot(view.towards(p).normalize_or_zero())
            })
            .collect();
        let mut crossing: HashMap<(u32, u32), u32> = HashMap::new();
        let mut points: Vec<Vec3> = Vec::new();
        let mut segs: Vec<(u32, u32)> = Vec::new();
        for t in &self.triangles {
            let mut ends = Vec::with_capacity(2);
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let (ga, gb) = (g[a as usize], g[b as usize]);
                if (ga > 0.0) != (gb > 0.0) {
                    let key = (a.min(b), a.max(b));
                    let id = *crossing.entry(key).or_insert_with(|| {
                        let s = ga / (ga - gb);
                        points.push(self.position(positions, a).lerp(self.position(positions, b), s));
                        points.len() as u32 - 1
                    });
                    ends.push(id);
                }
            }
            if ends.len() == 2 && ends[0] != ends[1] {
                segs.push((ends[0], ends[1]));
            }
        }
        chain(&segs).into_iter().map(|(c, closed)| Line { kind: EdgeKind::Silhouette, points: c.iter().map(|i| points[*i as usize].to_array()).collect(), closed }).collect()
    }
}

/// Moves every outline point `distance` (metres) towards the viewer, so lines drawn with a depth test are not hidden
/// by the surface they lie on.
pub fn lift(lines: &mut [Line], view: &View, distance: f32) {
    for l in lines {
        for p in &mut l.points {
            let q = Vec3::from(*p);
            *p = (q + view.towards(q).normalize_or_zero() * distance).to_array();
        }
    }
}

/// Joins segments that share end points into polylines: open chains start at points of degree other than two,
/// what remains are closed loops.
pub fn chain(segs: &[(u32, u32)]) -> Vec<(Vec<u32>, bool)> {
    let mut adj: HashMap<u32, Vec<(u32, usize)>> = HashMap::new();
    for (i, (a, b)) in segs.iter().enumerate() {
        adj.entry(*a).or_default().push((*b, i));
        adj.entry(*b).or_default().push((*a, i));
    }
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    let mut starts: Vec<u32> = adj.iter().filter(|(_, v)| v.len() != 2).map(|(k, _)| *k).collect();
    starts.sort_unstable();
    let walk = |start: u32, used: &mut Vec<bool>| -> Option<(Vec<u32>, bool)> {
        let mut line = vec![start];
        let mut at = start;
        loop {
            let next = adj.get(&at).and_then(|v| v.iter().find(|(_, s)| !used[*s]).copied());
            match next {
                Some((n, s)) => {
                    used[s] = true;
                    line.push(n);
                    at = n;
                    if n == start {
                        return Some((line, true));
                    }
                }
                None => break,
            }
        }
        if line.len() > 1 {
            Some((line, false))
        } else {
            None
        }
    };
    for s in starts {
        while let Some(l) = walk(s, &mut used) {
            out.push(l);
        }
    }
    let mut rest: Vec<u32> = segs.iter().enumerate().filter(|(i, _)| !used[*i]).map(|(_, s)| s.0).collect();
    rest.sort_unstable();
    for s in rest {
        while let Some(l) = walk(s, &mut used) {
            out.push(l);
        }
    }
    out
}

/// The inverted-hull outline shell: every vertex pushed out along its (welded, averaged) normal by `width`
/// (metres), triangles flipped, so a renderer that culls front faces draws a rim round the silhouette.
pub fn inverted_hull(positions: &[[f32; 3]], normals: &[[f32; 3]], indices: &[u32], width: f32) -> (Vec<[f32; 3]>, Vec<u32>) {
    let topo = Topology::new(positions, indices, None);
    let mut acc = vec![Vec3::ZERO; topo.representative.len()];
    for (i, n) in normals.iter().enumerate() {
        acc[topo.weld[i] as usize] += Vec3::from(*n);
    }
    let shell = positions.iter().enumerate().map(|(i, p)| (Vec3::from(*p) + acc[topo.weld[i] as usize].normalize_or_zero() * width).to_array()).collect();
    let mut flipped = Vec::with_capacity(indices.len());
    for t in indices.as_chunks::<3>().0 {
        flipped.extend_from_slice(&[t[0], t[2], t[1]]);
    }
    (shell, flipped)
}
