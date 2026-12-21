use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

/// A triangle mesh in millimetres in the mouth frame (x to the body's left, y up, z forward, origin at the
/// incisal point between the upper central incisors), with smooth normals.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn triangle(&self, t: usize) -> [Vec3; 3] {
        let i = &self.indices[t * 3..t * 3 + 3];
        [Vec3::from(self.positions[i[0] as usize]), Vec3::from(self.positions[i[1] as usize]), Vec3::from(self.positions[i[2] as usize])]
    }

    /// Area-weighted vertex normals.
    pub fn compute_normals(&mut self) {
        let mut acc = vec![Vec3::ZERO; self.positions.len()];
        for t in self.indices.as_chunks::<3>().0 {
            let (a, b, c) = (Vec3::from(self.positions[t[0] as usize]), Vec3::from(self.positions[t[1] as usize]), Vec3::from(self.positions[t[2] as usize]));
            let n = (b - a).cross(c - a);
            for i in t {
                acc[*i as usize] += n;
            }
        }
        self.normals = acc.into_iter().map(|n| n.try_normalize().unwrap_or(Vec3::Y).to_array()).collect();
    }

    /// Six times the enclosed volume; positive when the triangles wind outward.
    pub fn signed_volume(&self) -> f32 {
        self.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| Vec3::from(self.positions[t[0] as usize]).dot(Vec3::from(self.positions[t[1] as usize]).cross(Vec3::from(self.positions[t[2] as usize]))))
            .sum()
    }

    pub(crate) fn flip(&mut self) {
        for t in self.indices.as_chunks_mut::<3>().0 {
            t.swap(1, 2);
        }
    }

    /// Winds every triangle outward, judged by the enclosed volume of the closed mesh.
    pub(crate) fn orient_outward(&mut self) {
        if self.signed_volume() < 0.0 {
            self.flip();
        }
    }

    /// The mesh moved by `m` (a rigid or uniformly scaled transform).
    pub fn transformed(&self, m: &Mat4) -> Mesh {
        let mut out = self.clone();
        for p in out.positions.iter_mut() {
            *p = m.transform_point3(Vec3::from(*p)).to_array();
        }
        for n in out.normals.iter_mut() {
            *n = m.transform_vector3(Vec3::from(*n)).try_normalize().unwrap_or(Vec3::Y).to_array();
        }
        if m.determinant() < 0.0 {
            out.flip();
        }
        out
    }

    pub(crate) fn translate(&mut self, d: Vec3) {
        for p in self.positions.iter_mut() {
            *p = (Vec3::from(*p) + d).to_array();
        }
    }

    /// Appends `other`, returning the index of its first vertex.
    pub fn append(&mut self, other: &Mesh) -> u32 {
        let base = self.positions.len() as u32;
        self.positions.extend_from_slice(&other.positions);
        self.normals.extend_from_slice(&other.normals);
        self.indices.extend(other.indices.iter().map(|i| i + base));
        base
    }

    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let mut it = self.positions.iter().map(|p| Vec3::from(*p));
        let first = it.next()?;
        Some(it.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
    }

    /// Joins rings of `n` vertices each (ring k starts at `starts[k]`), closing the ends with fans to `caps`.
    pub(crate) fn loft(&mut self, starts: &[u32], n: u32, caps: [Option<u32>; 2]) {
        for w in starts.windows(2) {
            let (a, b) = (w[0], w[1]);
            for j in 0..n {
                let k = (j + 1) % n;
                self.indices.extend_from_slice(&[a + j, b + j, b + k, a + j, b + k, a + k]);
            }
        }
        if let (Some(c), Some(first)) = (caps[0], starts.first()) {
            for j in 0..n {
                self.indices.extend_from_slice(&[c, first + j, first + (j + 1) % n]);
            }
        }
        if let (Some(c), Some(last)) = (caps[1], starts.last()) {
            for j in 0..n {
                self.indices.extend_from_slice(&[c, last + (j + 1) % n, last + j]);
            }
        }
    }
}
