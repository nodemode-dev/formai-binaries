use glam::Vec3;
use serde::Serialize;

use crate::region::Frame;
use crate::topo::{self, Groups, QuickMap};
use crate::{FigMesh, Figure, JointMap};

#[derive(Debug, Clone)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: std::sync::Arc<Vec<u8>>,
}

impl Picture {
    fn texel(&self, x: i64, y: i64) -> [f32; 4] {
        let (w, h) = (self.width.max(1) as i64, self.height.max(1) as i64);
        let at = (y.rem_euclid(h) * w + x.rem_euclid(w)) as usize * 4;
        self.rgba.get(at..at + 4).map_or([0.0; 4], |c| [c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32])
    }

    pub fn at(&self, uv: [f32; 2]) -> [u8; 4] {
        let c = self.smooth(uv);
        c.map(|v| v.round().clamp(0.0, 255.0) as u8)
    }

    fn smooth(&self, uv: [f32; 2]) -> [f32; 4] {
        let uv = uv.map(|v| if v.is_finite() { v.clamp(-1e4, 1e4) } else { 0.0 });
        let (x, y) = (uv[0] * self.width as f32 - 0.5, uv[1] * self.height as f32 - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let [a, b, c, d] = [self.texel(x0, y0), self.texel(x0 + 1, y0), self.texel(x0, y0 + 1), self.texel(x0 + 1, y0 + 1)];
        std::array::from_fn(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ColourSeams {
    pub points: usize,
    pub changed: usize,
    pub worst: u8,
    pub at: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Gap {
    pub pixels: usize,
    pub uv: [f32; 2],
    pub at: [f32; 3],
    pub place: String,
}

pub fn colour_seams(figure: &Figure, mesh: usize, picture: &Picture, limit: u8) -> ColourSeams {
    let mut out = ColourSeams::default();
    let Some(m) = figure.meshes.get(mesh) else { return out };
    let Some(t) = m.material.and_then(|i| figure.materials[i].base_texture) else { return out };
    let uvs = if t.set == 1 { &m.uvs1 } else { &m.uvs };
    if uvs.len() != m.positions.len() {
        return out;
    }
    let weld = topo::weld(&m.positions);
    let mut first: Vec<u32> = vec![u32::MAX; weld.count];
    let mut more: QuickMap<u32, Vec<u32>> = QuickMap::default();
    for (v, g) in weld.of.iter().enumerate() {
        let f = first[*g as usize];
        if f == u32::MAX {
            first[*g as usize] = v as u32;
        } else if uvs[f as usize] != uvs[v] {
            more.entry(*g).or_insert_with(|| vec![f]).push(v as u32);
        }
    }
    out.points = more.len();
    let mut bad: Vec<(u8, u32)> = Vec::new();
    for list in more.values() {
        let colours: Vec<[f32; 4]> = list.iter().map(|v| picture.smooth(t.place(uvs[*v as usize]))).collect();
        let step = (0..3).map(|k| colours.iter().map(|c| c[k]).fold(0.0, f32::max) - colours.iter().map(|c| c[k]).fold(255.0, f32::min)).fold(0.0, f32::max);
        out.worst = out.worst.max(step as u8);
        if step > limit as f32 {
            bad.push((step as u8, list[0]));
        }
    }
    bad.sort_unstable_by(|a, b| b.cmp(a));
    out.changed = bad.len();
    out.at = bad.iter().map(|b| m.positions[b.1 as usize]).collect();
    out
}

pub fn uv_gaps(figure: &Figure, mesh: usize, joints: &JointMap, size: usize) -> Vec<Gap> {
    let size = size.clamp(64, 4096);
    let Some(m) = figure.meshes.get(mesh).filter(|m| m.uvs.len() == m.positions.len()) else { return Vec::new() };
    let mut full = vec![u32::MAX; size * size];
    for (i, t) in m.triangles.iter().enumerate() {
        fill(m, t, i as u32, size, &mut full);
    }
    let mut groups = Groups::new(size * size);
    for y in 0..size {
        for x in 0..size {
            let k = y * size + x;
            if full[k] != u32::MAX {
                continue;
            }
            if x == 0 || y == 0 || x + 1 == size || y + 1 == size {
                groups.join(0, k as u32);
            }
            if x > 0 && full[k - 1] == u32::MAX {
                groups.join(k as u32 - 1, k as u32);
            }
            if y > 0 && full[k - size] == u32::MAX {
                groups.join((k - size) as u32, k as u32);
            }
        }
    }
    let outside = groups.find(0);
    let mut found: QuickMap<u32, (usize, usize, usize, u32)> = QuickMap::default();
    for k in 0..full.len() {
        if full[k] == u32::MAX {
            let g = groups.find(k as u32);
            if g != outside {
                let e = found.entry(g).or_insert((0, 0, 0, u32::MAX));
                (e.0, e.1, e.2) = (e.0 + 1, e.1 + k % size, e.2 + k / size);
                if e.3 == u32::MAX && k > 0 {
                    e.3 = full[k - 1];
                }
            }
        }
    }
    let frame = Frame::of(figure, joints);
    let mut out: Vec<Gap> = found
        .into_values()
        .map(|(n, x, y, tri)| {
            let at = m.triangles.get(tri as usize).map_or(Vec3::ZERO, |t| t.iter().map(|v| Vec3::from(m.positions[*v as usize])).sum::<Vec3>() / 3.0);
            Gap { pixels: n, uv: [(x as f32 / n as f32 + 0.5) / size as f32, (y as f32 / n as f32 + 0.5) / size as f32], at: at.to_array(), place: frame.near(at) }
        })
        .collect();
    out.sort_by(|a, b| b.pixels.cmp(&a.pixels).then(a.uv[0].total_cmp(&b.uv[0])));
    out
}

fn fill(m: &FigMesh, t: &[u32; 3], id: u32, size: usize, full: &mut [u32]) {
    let p = t.map(|v| m.uvs[v as usize].map(|x| x as f64 * size as f64 - 0.5));
    if p.iter().flatten().any(|v| !v.is_finite() || v.abs() > 4.0 * size as f64) {
        return;
    }
    let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
    if area == 0.0 {
        return;
    }
    let span = |k: usize| {
        let (a, b) = (p[0][k].min(p[1][k]).min(p[2][k]), p[0][k].max(p[1][k]).max(p[2][k]));
        (a.ceil().max(0.0) as usize, (b.floor().min(size as f64 - 1.0)).max(-1.0))
    };
    let ((x0, x1), (y0, y1)) = (span(0), span(1));
    for y in y0..(y1 + 1.0) as usize {
        for x in x0..(x1 + 1.0) as usize {
            let (px, py) = (x as f64, y as f64);
            let inside = (0..3).all(|k| {
                let (a, b) = (p[k], p[(k + 1) % 3]);
                ((b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])) * area.signum() >= -1e-9
            });
            if inside {
                full[y * size + x] = id;
            }
        }
    }
}

pub(crate) fn flat_below(figure: &Figure, mesh: usize, frame: &Frame, picture: &Picture) -> Option<f32> {
    let m = figure.meshes.get(mesh)?;
    let t = m.material.and_then(|i| figure.materials[i].base_texture)?;
    let line = frame.head.y - 0.04 * frame.tall;
    let list: Vec<[f32; 4]> = m.positions.iter().zip(&m.uvs).filter(|(p, _)| p[1] < line).step_by(7).map(|(_, uv)| picture.smooth(t.place(*uv))).collect();
    if list.len() < 200 {
        return None;
    }
    let n = list.len() as f32;
    let spread = (0..3)
        .map(|k| {
            let mean = list.iter().map(|c| c[k]).sum::<f32>() / n;
            (list.iter().map(|c| (c[k] - mean).powi(2)).sum::<f32>() / n).sqrt()
        })
        .fold(0.0, f32::max);
    Some(spread)
}
