use std::collections::HashMap;

use frg_core::Document;
use glam::Mat4;

use crate::infl::{distance, read, swapped};
use crate::topo::diagonal;

pub fn mirror_name(name: &str) -> Option<String> {
    for (a, b) in [("left", "right"), ("right", "left"), ("Left", "Right"), ("Right", "Left"), ("LEFT", "RIGHT"), ("RIGHT", "LEFT")] {
        if name.contains(a) {
            return Some(name.replacen(a, b, 1));
        }
    }
    for (a, b) in [("_l", "_r"), ("_r", "_l"), ("_L", "_R"), ("_R", "_L"), (".L", ".R"), (".R", ".L")] {
        if let Some(stem) = name.strip_suffix(a) {
            return Some(format!("{stem}{b}"));
        }
    }
    None
}

pub fn is_left(name: &str) -> Option<bool> {
    if ["left", "Left", "LEFT"].iter().any(|k| name.contains(k)) {
        return Some(true);
    }
    if ["right", "Right", "RIGHT"].iter().any(|k| name.contains(k)) {
        return Some(false);
    }
    if ["_l", "_L", ".L"].iter().any(|k| name.ends_with(k)) {
        return Some(true);
    }
    if ["_r", "_R", ".R"].iter().any(|k| name.ends_with(k)) {
        return Some(false);
    }
    None
}

pub fn swap_table(doc: &Document) -> Vec<u16> {
    let Some(sk) = doc.skeleton.as_ref() else { return Vec::new() };
    let index: HashMap<&str, usize> = sk.joints.iter().enumerate().map(|(i, j)| (j.name.as_str(), i)).collect();
    sk.joints
        .iter()
        .enumerate()
        .map(|(i, j)| mirror_name(&j.name).and_then(|m| index.get(m.as_str()).copied()).unwrap_or(i) as u16)
        .collect()
}

pub struct Sym {
    pub x0: f32,
    pub left_sign: f32,
    pub eps: f32,
    pub swap: Vec<u16>,
    pub partner: Vec<Vec<Option<(u32, u32)>>>,
}

fn cell_of(p: [f32; 3], cell: f32) -> (i32, i32, i32) {
    ((p[0] / cell).floor() as i32, (p[1] / cell).floor() as i32, (p[2] / cell).floor() as i32)
}

impl Sym {
    pub fn build(doc: &Document) -> Result<Sym, String> {
        let sk = doc.skeleton.as_ref().ok_or("there is no skeleton")?;
        let swap = swap_table(doc);
        let rest_x: Vec<f32> = sk.joints.iter().map(|j| Mat4::from_cols_array(&j.inverse_bind).inverse().w_axis.x).collect();
        let (mut mid, mut gap, mut n) = (0.0f64, 0.0f64, 0.0f64);
        for (i, j) in sk.joints.iter().enumerate() {
            let o = swap[i] as usize;
            if o != i && is_left(&j.name) == Some(true) {
                mid += (rest_x[i] + rest_x[o]) as f64 * 0.5;
                gap += (rest_x[i] - rest_x[o]) as f64;
                n += 1.0;
            }
        }
        if n == 0.0 {
            return Err("the skeleton has no left and right joint pairs".into());
        }
        let x0 = (mid / n) as f32;
        let left_sign = if gap >= 0.0 { 1.0 } else { -1.0 };
        let all: Vec<[f32; 3]> = doc.meshes.iter().filter(|m| m.skinned()).flat_map(|m| m.positions.iter().copied()).collect();
        let diag = diagonal(&all);
        let cell = (diag / 120.0).max(1e-6);
        let tol = cell * 1.75;
        let mut grid: HashMap<(i32, i32, i32), Vec<(u32, u32)>> = HashMap::new();
        for (mi, m) in doc.meshes.iter().enumerate().filter(|(_, m)| m.skinned()) {
            for (v, p) in m.positions.iter().enumerate() {
                grid.entry(cell_of(*p, cell)).or_default().push((mi as u32, v as u32));
            }
        }
        let mut partner = Vec::with_capacity(doc.meshes.len());
        for m in &doc.meshes {
            let mut row = vec![None; m.positions.len()];
            if m.skinned() {
                for (v, p) in m.positions.iter().enumerate() {
                    let r = [2.0 * x0 - p[0], p[1], p[2]];
                    let (cx, cy, cz) = cell_of(r, cell);
                    let mut best = (tol, None);
                    for dx in -1..=1 {
                        for dy in -1..=1 {
                            for dz in -1..=1 {
                                let Some(list) = grid.get(&(cx + dx, cy + dy, cz + dz)) else { continue };
                                for (m2, v2) in list {
                                    let q = doc.meshes[*m2 as usize].positions[*v2 as usize];
                                    let d = ((q[0] - r[0]).powi(2) + (q[1] - r[1]).powi(2) + (q[2] - r[2]).powi(2)).sqrt();
                                    if d < best.0 {
                                        best = (d, Some((*m2, *v2)));
                                    }
                                }
                            }
                        }
                    }
                    row[v] = best.1;
                }
            }
            partner.push(row);
        }
        Ok(Sym { x0, left_sign, eps: diag * 0.004, swap, partner })
    }

    pub fn side(&self, p: [f32; 3]) -> f32 {
        (p[0] - self.x0) * self.left_sign
    }

    pub fn error(&self, doc: &Document) -> (f32, usize) {
        let (mut total, mut n) = (0.0f64, 0usize);
        for (mi, m) in doc.meshes.iter().enumerate().filter(|(_, m)| m.skinned()) {
            for v in 0..m.positions.len() {
                let Some((m2, v2)) = self.partner[mi][v] else { continue };
                let a = read(m, v);
                let b = swapped(&read(&doc.meshes[m2 as usize], v2 as usize), &self.swap);
                total += distance(&a, &b) as f64;
                n += 1;
            }
        }
        (if n == 0 { 0.0 } else { (total / n as f64) as f32 }, n)
    }
}
