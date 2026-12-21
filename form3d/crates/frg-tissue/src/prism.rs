use std::collections::BTreeMap;

use glam::DVec3;

use crate::fem::Element;

pub const SKIN: usize = 0;
pub const MID: usize = 1;
pub const DEEP: usize = 2;

/// Two layers of prisms under a patch of a surface: one column of three nodes per surface vertex (the skin, a
/// middle node at `split` of the depth, and the deep node), and every surface triangle of the patch swept into
/// two prisms, each cut into three tetrahedra. Node 3c + k is layer k of column c.
#[derive(Debug, Clone)]
pub struct Layers {
    pub vertices: Vec<u32>,
    pub rest: Vec<DVec3>,
    pub elements: Vec<Element>,
    pub triangles: Vec<[u32; 3]>,
}

impl Layers {
    pub fn node(column: usize, layer: usize) -> usize {
        3 * column + layer
    }

    pub fn columns(&self) -> usize {
        self.vertices.len()
    }

    /// Builds the layers over `vertices` (mesh vertex ids) of a mesh with `positions` and `triangles`; `deep`
    /// gives each column's deep point. Triangles with a vertex outside the patch are left out, and so are
    /// tetrahedra smaller than `min_volume`.
    pub fn build(vertices: &[u32], positions: &[DVec3], triangles: &[[u32; 3]], deep: &[DVec3], split: f64, min_volume: f64) -> Layers {
        let column: BTreeMap<u32, usize> = vertices.iter().enumerate().map(|(c, v)| (*v, c)).collect();
        let mut rest = Vec::with_capacity(3 * vertices.len());
        for (c, v) in vertices.iter().enumerate() {
            let s = positions[*v as usize];
            rest.push(s);
            rest.push(s + (deep[c] - s) * split);
            rest.push(deep[c]);
        }
        let mut elements = Vec::new();
        let mut tris = Vec::new();
        for t in triangles {
            let Some(cs) = t.iter().map(|v| column.get(v).copied()).collect::<Option<Vec<usize>>>() else { continue };
            tris.push([cs[0] as u32, cs[1] as u32, cs[2] as u32]);
            let mut o = [cs[0], cs[1], cs[2]];
            o.sort_unstable();
            let [a, b, c] = o;
            for layer in 0..2u8 {
                let top = |col: usize| Layers::node(col, layer as usize) as u32;
                let bot = |col: usize| Layers::node(col, layer as usize + 1) as u32;
                for nodes in [[top(a), top(b), top(c), bot(c)], [top(a), top(b), bot(b), bot(c)], [top(a), bot(a), bot(b), bot(c)]] {
                    if let Some(e) = Element::new(nodes, &rest, layer, min_volume) {
                        elements.push(e);
                    }
                }
            }
        }
        Layers { vertices: vertices.to_vec(), rest, elements, triangles: tris }
    }

    /// The columns on the patch border: those on an edge that only one patch triangle uses.
    pub fn border(&self) -> Vec<bool> {
        let mut edges: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for t in &self.triangles {
            for e in 0..3 {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        let mut out = vec![false; self.columns()];
        for ((a, b), n) in edges {
            if n == 1 {
                out[a as usize] = true;
                out[b as usize] = true;
            }
        }
        out
    }

    /// The lumped mass of each node for per-element densities.
    pub fn masses(&self, density: &dyn Fn(u8) -> f64) -> Vec<f64> {
        let mut m = vec![0.0f64; self.rest.len()];
        for e in &self.elements {
            let q = density(e.layer) * e.volume / 4.0;
            for n in e.nodes {
                m[n as usize] += q;
            }
        }
        m
    }
}

/// Area-weighted vertex normals of a triangle mesh.
pub fn normals(positions: &[DVec3], triangles: &[[u32; 3]]) -> Vec<DVec3> {
    let mut n = vec![DVec3::ZERO; positions.len()];
    for t in triangles {
        let (a, b, c) = (positions[t[0] as usize], positions[t[1] as usize], positions[t[2] as usize]);
        let f = (b - a).cross(c - a);
        for v in t {
            n[*v as usize] += f;
        }
    }
    n.into_iter().map(|v| v.normalize_or_zero()).collect()
}
