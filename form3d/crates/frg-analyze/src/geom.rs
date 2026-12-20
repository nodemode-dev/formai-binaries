use std::collections::HashMap;

use frg_core::{Document, Mesh};
use glam::{Mat4, Vec3};

pub(crate) const WELD: f32 = 1e-5;

pub(crate) fn world_points(doc: &Document) -> Vec<Vec<Vec3>> {
    let world = doc.world_matrices();
    let mut out: Vec<Option<Vec<Vec3>>> = vec![None; doc.meshes.len()];
    for (ni, node) in doc.nodes.iter().enumerate() {
        for &mi in &node.meshes {
            let Some(mesh) = doc.meshes.get(mi) else { continue };
            if out[mi].is_some() {
                continue;
            }
            let m = if mesh.skinned() { Mat4::IDENTITY } else { world[ni] };
            out[mi] = Some(mesh.positions.iter().map(|p| m.transform_point3(Vec3::from(*p))).collect());
        }
    }
    doc.meshes.iter().zip(out).map(|(mesh, placed)| placed.unwrap_or_else(|| local_points(mesh))).collect()
}

pub(crate) fn local_points(mesh: &Mesh) -> Vec<Vec3> {
    mesh.positions.iter().map(|p| Vec3::from(*p)).collect()
}

pub(crate) fn extent<'a>(points: impl Iterator<Item = &'a Vec3>) -> Option<(Vec3, Vec3)> {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for p in points {
        min = min.min(*p);
        max = max.max(*p);
    }
    (min.x <= max.x).then_some((min, max))
}

pub(crate) fn diagonal(points: &[Vec3]) -> f32 {
    extent(points.iter()).map_or(0.0, |(lo, hi)| (hi - lo).length())
}

pub(crate) fn weld(points: &[Vec3], eps: f32) -> Vec<u32> {
    let eps = eps.max(1e-9);
    let mut seen: HashMap<[i64; 3], u32> = HashMap::with_capacity(points.len());
    points
        .iter()
        .map(|p| {
            let key = [(p.x / eps).round() as i64, (p.y / eps).round() as i64, (p.z / eps).round() as i64];
            let next = seen.len() as u32;
            *seen.entry(key).or_insert(next)
        })
        .collect()
}

pub(crate) fn area_floor(diag: f32) -> f32 {
    let eps = WELD * diag;
    0.5 * eps * eps
}

pub(crate) fn triangle_area(points: &[Vec3], tri: &[u32]) -> f32 {
    let at = |i: u32| points.get(i as usize).copied().unwrap_or(Vec3::ZERO);
    0.5 * (at(tri[1]) - at(tri[0])).cross(at(tri[2]) - at(tri[0])).length()
}

pub(crate) fn is_degenerate(points: &[Vec3], ids: &[u32], tri: &[u32], floor: f32) -> bool {
    let id = |i: u32| ids.get(i as usize).copied().unwrap_or(u32::MAX - i);
    let (a, b, c) = (id(tri[0]), id(tri[1]), id(tri[2]));
    a == b || b == c || a == c || triangle_area(points, tri) <= floor
}

pub(crate) struct Piece {
    pub vertices: usize,
    pub triangles: usize,
    pub min: Vec3,
    pub max: Vec3,
    pub open: usize,
}

#[derive(Default)]
pub(crate) struct MeshTopology {
    pub open: usize,
    pub non_manifold: usize,
    pub degenerate: usize,
    pub pieces: Vec<Piece>,
}

fn find(parent: &mut [u32], mut x: u32) -> u32 {
    while parent[x as usize] != x {
        parent[x as usize] = parent[parent[x as usize] as usize];
        x = parent[x as usize];
    }
    x
}

fn edge(a: u32, b: u32) -> (u32, u32) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

pub(crate) fn topology(mesh: &Mesh, points: &[Vec3], ids: &[u32], floor: f32) -> MeshTopology {
    let count = ids.iter().copied().max().map_or(0, |m| m as usize + 1);
    let mut parent: Vec<u32> = (0..count as u32).collect();
    let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
    let mut good: Vec<[u32; 3]> = Vec::new();
    let mut degenerate = 0;
    for tri in mesh.indices.as_chunks::<3>().0 {
        if tri.iter().any(|i| *i as usize >= points.len()) {
            continue;
        }
        if is_degenerate(points, ids, tri, floor) {
            degenerate += 1;
            continue;
        }
        good.push([tri[0], tri[1], tri[2]]);
        let (a, b, c) = (ids[tri[0] as usize], ids[tri[1] as usize], ids[tri[2] as usize]);
        for (x, y) in [(a, b), (b, c), (c, a)] {
            *edges.entry(edge(x, y)).or_insert(0) += 1;
        }
        let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
        parent[rb as usize] = ra;
        let (ra, rc) = (find(&mut parent, a), find(&mut parent, c));
        parent[rc as usize] = ra;
    }
    let mut pieces: HashMap<u32, Piece> = HashMap::new();
    let mut seen = vec![false; points.len()];
    for tri in &good {
        let root = find(&mut parent, ids[tri[0] as usize]);
        let piece = pieces.entry(root).or_insert(Piece { vertices: 0, triangles: 0, min: Vec3::splat(f32::INFINITY), max: Vec3::splat(f32::NEG_INFINITY), open: 0 });
        piece.triangles += 1;
        for v in tri {
            if !seen[*v as usize] {
                seen[*v as usize] = true;
                piece.vertices += 1;
                piece.min = piece.min.min(points[*v as usize]);
                piece.max = piece.max.max(points[*v as usize]);
            }
        }
    }
    let (mut open, mut non_manifold) = (0, 0);
    for ((a, _), n) in &edges {
        if *n == 1 {
            open += 1;
            let root = find(&mut parent, *a);
            if let Some(piece) = pieces.get_mut(&root) {
                piece.open += 1;
            }
        } else if *n > 2 {
            non_manifold += 1;
        }
    }
    let mut ordered: Vec<(u32, Piece)> = pieces.into_iter().collect();
    ordered.sort_by_key(|(root, _)| *root);
    MeshTopology { open, non_manifold, degenerate, pieces: ordered.into_iter().map(|(_, p)| p).collect() }
}

pub(crate) fn open_edges(indices: &[u32], ids: &[u32]) -> usize {
    let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
    for tri in indices.as_chunks::<3>().0 {
        let Some(ids) = tri.iter().map(|i| ids.get(*i as usize).copied()).collect::<Option<Vec<u32>>>() else { continue };
        if ids[0] == ids[1] || ids[1] == ids[2] || ids[0] == ids[2] {
            continue;
        }
        for (x, y) in [(ids[0], ids[1]), (ids[1], ids[2]), (ids[2], ids[0])] {
            *edges.entry(edge(x, y)).or_insert(0) += 1;
        }
    }
    edges.values().filter(|n| **n == 1).count()
}
