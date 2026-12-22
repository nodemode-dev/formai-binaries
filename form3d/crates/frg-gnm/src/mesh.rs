use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::eval::Evaluated;
use crate::pack::GnmModel;

// The group expressions and the UDIM tile table in this file are a Rust port of GNM's gnm_common.py and gnm_udim.py,
// Copyright 2026 Google LLC, Apache-2.0, changed (rewritten in Rust); see NOTICE.md.

/// GNM's threshold for a vertex to count as inside a vertex group.
pub const GROUP_THRESHOLD: f32 = 1e-4;

/// The UDIM tiles GNM assigns, with the vertex group expression of each region (GNM's `UDIM_TILE_REGIONS`).
pub const UDIM_TILES: [(u32, &[&str]); 7] = [
    (1001, &["skin"]),
    (1002, &["left_eye", "&eye_interiors"]),
    (1003, &["left_eye", "&eye_exteriors"]),
    (1004, &["right_eye", "&eye_interiors"]),
    (1005, &["right_eye", "&eye_exteriors"]),
    (1006, &["upper_teeth_and_gums", "lower_teeth_and_gums"]),
    (1007, &["tongue"]),
];

/// A GNM mesh split at texture seams for a renderer: one vertex per (vertex, texture coordinate) pair, UDIM
/// coordinates, triangles, and the GNM vertex each render vertex comes from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RenderMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub source: Vec<u32>,
}

impl GnmModel {
    /// The triangles, exactly GNM's: every quad split into (0, 1, 2), then every quad's (2, 3, 0).
    pub fn triangles(&self) -> Vec<[u32; 3]> {
        self.quads.iter().map(|q| [q[0], q[1], q[2]]).chain(self.quads.iter().map(|q| [q[2], q[3], q[0]])).collect()
    }

    /// The quads.
    pub fn quads(&self) -> &[[u32; 4]] {
        &self.quads
    }

    /// Per-quad-corner texture coordinates in GNM's per-region layout (every region in the unit square).
    pub fn quad_uvs(&self) -> &[[[f32; 2]; 4]] {
        &self.quad_uvs
    }

    /// Per-triangle-corner texture coordinates in the per-region layout, in the order of `triangles`.
    pub fn triangle_uvs(&self) -> Vec<[[f32; 2]; 3]> {
        self.quad_uvs.iter().map(|u| [u[0], u[1], u[2]]).chain(self.quad_uvs.iter().map(|u| [u[2], u[3], u[0]])).collect()
    }

    /// One vertex group's value at every vertex (0 where the group does not reach).
    pub fn group(&self, name: &str) -> Option<Vec<f32>> {
        let g = *self.group_index.get(name)?;
        let mut out = vec![0.0; self.vertex_count()];
        for (v, w) in self.group_rows.row(g) {
            out[v as usize] = w;
        }
        Some(out)
    }

    /// GNM's vertex group expression: each name optionally prefixed by an operator (`|` union, the default, `&`
    /// intersect, `-` subtract) and then `~` (negate), applied in order; a vertex is in a group above 1e-4.
    pub fn group_mask(&self, names: &[&str]) -> Result<Vec<bool>, String> {
        let mut out = vec![false; self.vertex_count()];
        for raw in names {
            let (op, rest) = match raw.chars().next() {
                Some(c @ ('|' | '&' | '-')) => (c, &raw[1..]),
                _ => ('|', *raw),
            };
            let (negate, name) = rest.strip_prefix('~').map_or((false, rest), |n| (true, n));
            let g = self.group(name).ok_or_else(|| format!("{} has no vertex group {name}", self.name))?;
            for (o, w) in out.iter_mut().zip(&g) {
                let m = (*w > GROUP_THRESHOLD) != negate;
                *o = match op {
                    '&' => *o && m,
                    '-' => *o && !m,
                    _ => *o || m,
                };
            }
        }
        Ok(out)
    }

    /// The vertices of a group expression, in order.
    pub fn group_vertices(&self, names: &[&str]) -> Result<Vec<u32>, String> {
        Ok(self.group_mask(names)?.iter().enumerate().filter(|(_, m)| **m).map(|(v, _)| v as u32).collect())
    }

    /// The triangles whose three vertices all lie in a group expression.
    pub fn group_triangles(&self, names: &[&str]) -> Result<Vec<[u32; 3]>, String> {
        let mask = self.group_mask(names)?;
        Ok(self.triangles().into_iter().filter(|t| t.iter().all(|v| mask[*v as usize])).collect())
    }

    /// The vertices of each mesh component (skin, left_eye, right_eye, upper_teeth_and_gums, lower_teeth_and_gums,
    /// tongue), by name.
    pub fn component_vertices(&self) -> BTreeMap<String, Vec<u32>> {
        self.components.iter().filter_map(|c| Some((c.clone(), self.group_vertices(&[c.as_str()]).ok()?))).collect()
    }

    /// The component of every vertex, as an index into `components` (vertices in none get `None`).
    pub fn vertex_components(&self) -> Vec<Option<usize>> {
        let mut out = vec![None; self.vertex_count()];
        for (k, c) in self.components.iter().enumerate() {
            if let Ok(mask) = self.group_mask(&[c.as_str()]) {
                for (o, m) in out.iter_mut().zip(mask) {
                    if m && o.is_none() {
                        *o = Some(k);
                    }
                }
            }
        }
        out
    }

    /// The UDIM tile of every quad (GNM's assignment: the region every corner of the quad lies in).
    pub fn quad_tiles(&self) -> Result<Vec<u32>, String> {
        self.tiles(&self.quads.iter().map(|q| q.to_vec()).collect::<Vec<_>>())
    }

    /// The UDIM tile of every triangle, in the order of `triangles`.
    pub fn triangle_tiles(&self) -> Result<Vec<u32>, String> {
        self.tiles(&self.triangles().iter().map(|t| t.to_vec()).collect::<Vec<_>>())
    }

    fn tiles(&self, faces: &[Vec<u32>]) -> Result<Vec<u32>, String> {
        let mut out = vec![0u32; faces.len()];
        for (tile, groups) in UDIM_TILES {
            if !groups.iter().all(|g| self.group_index.contains_key(g.trim_start_matches(['|', '&', '-', '~']))) {
                continue;
            }
            let mask = self.group_mask(groups)?;
            for (o, f) in out.iter_mut().zip(faces) {
                if f.iter().all(|v| mask[*v as usize]) {
                    if *o != 0 {
                        return Err(format!("UDIM tile {tile} claims a face tile {o} already claims"));
                    }
                    *o = tile;
                }
            }
        }
        if out.contains(&0) {
            return Err("a face lies in no UDIM region".into());
        }
        Ok(out)
    }

    /// Per-quad-corner texture coordinates in the UDIM layout: each region moved into its own tile.
    pub fn quad_uvs_udim(&self) -> Result<Vec<[[f32; 2]; 4]>, String> {
        Ok(self.quad_uvs.iter().zip(self.quad_tiles()?).map(|(u, t)| u.map(|c| offset(c, t))).collect())
    }

    /// Per-triangle-corner texture coordinates in the UDIM layout, in the order of `triangles`.
    pub fn triangle_uvs_udim(&self) -> Result<Vec<[[f32; 2]; 3]>, String> {
        Ok(self.triangle_uvs().into_iter().zip(self.triangle_tiles()?).map(|(u, t)| u.map(|c| offset(c, t))).collect())
    }

    /// An evaluated head's mesh split at texture seams (UDIM coordinates), to draw or export. An evaluation whose
    /// vertices were moved since is refused: sculpted changes go through `evaluate_with`, which holds the adult range.
    pub fn render_mesh(&self, head: &Evaluated) -> Result<RenderMesh, String> {
        self.check_evaluated(head)?;
        self.covers(head.normals.len())?;
        let (positions, normals) = (&head.positions, &head.normals);
        let tris = self.triangles();
        let uvs = self.triangle_uvs_udim()?;
        let mut key: BTreeMap<(u32, u32, u32), u32> = BTreeMap::new();
        let mut out = RenderMesh::default();
        for (t, u) in tris.iter().zip(&uvs) {
            for c in 0..3 {
                let v = t[c];
                let k = (v, (u[c][0] + 0.0).to_bits(), (u[c][1] + 0.0).to_bits());
                let at = *key.entry(k).or_insert_with(|| {
                    out.positions.push(positions[v as usize]);
                    out.normals.push(normals[v as usize]);
                    out.uvs.push(u[c]);
                    out.source.push(v);
                    (out.source.len() - 1) as u32
                });
                out.indices.push(at);
            }
        }
        Ok(out)
    }
}

fn offset(c: [f32; 2], tile: u32) -> [f32; 2] {
    let k = tile - 1001;
    [c[0] + (k % 10) as f32, c[1] + (k / 10) as f32]
}
