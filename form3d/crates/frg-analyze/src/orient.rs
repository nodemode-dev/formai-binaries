use std::collections::HashMap;

use glam::Vec3;

use crate::geom::extent;

struct Grid {
    cell: f32,
    origin: Vec3,
    cells: HashMap<[i32; 3], Vec<Vec3>>,
    reach: f32,
}

impl Grid {
    fn new(points: &[Vec3], diag: f32) -> Grid {
        let cell = (diag / 90.0).max(1e-9);
        let origin = extent(points.iter()).map_or(Vec3::ZERO, |(lo, _)| lo);
        let mut grid = Grid { cell, origin, cells: HashMap::new(), reach: diag };
        for p in points {
            grid.cells.entry(grid.key(*p)).or_default().push(*p);
        }
        grid
    }

    fn key(&self, p: Vec3) -> [i32; 3] {
        let q = (p - self.origin) / self.cell;
        [q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32]
    }

    fn nearest(&self, q: Vec3) -> f32 {
        let c = self.key(q);
        let mut best = f32::INFINITY;
        let limit: i32 = 24;
        for r in 0..=limit {
            for dx in -r..=r {
                for dy in -r..=r {
                    let edge = dx.abs() == r || dy.abs() == r;
                    let step = if edge || r == 0 { 1 } else { 2 * r };
                    for dz in (-r..=r).step_by(step as usize) {
                        if let Some(list) = self.cells.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                            for p in list {
                                best = best.min(p.distance_squared(q));
                            }
                        }
                    }
                }
            }
            let covered = r as f32 * self.cell;
            if best.is_finite() && best.sqrt() <= covered {
                break;
            }
        }
        if best.is_finite() {
            best.sqrt()
        } else {
            self.reach
        }
    }
}

fn stride<T: Copy>(v: &[T], most: usize) -> Vec<T> {
    let step = (v.len() / most).max(1);
    v.iter().step_by(step).copied().collect()
}

fn mirror_error(grid: &Grid, queries: &[Vec3], axis: usize, plane: f32) -> f32 {
    if queries.is_empty() {
        return 0.0;
    }
    let total: f32 = queries
        .iter()
        .map(|q| {
            let mut m = *q;
            m[axis] = 2.0 * plane - m[axis];
            grid.nearest(m)
        })
        .sum();
    total / queries.len() as f32
}

fn best_plane(grid: &Grid, queries: &[Vec3], axis: usize, centre: f32, span: f32, steps: usize) -> (f32, f32) {
    let mut best = (f32::INFINITY, centre);
    for i in 0..steps {
        let t = if steps > 1 { i as f32 / (steps - 1) as f32 * 2.0 - 1.0 } else { 0.0 };
        let plane = centre + t * span;
        let err = mirror_error(grid, queries, axis, plane);
        if err < best.0 {
            best = (err, plane);
        }
    }
    best
}

pub(crate) struct Frame {
    pub up: usize,
    pub lat: usize,
    pub face: usize,
    pub plane: f32,
    pub sym_error: f32,
    pub floor: f32,
    pub top: f32,
    pub facing: Option<f32>,
    pub foot_face: f32,
}

fn mean_of(points: &[Vec3], axis: usize, keep: impl Fn(&Vec3) -> bool) -> Option<f32> {
    let (mut sum, mut n) = (0.0f64, 0usize);
    for p in points.iter().filter(|p| keep(p)) {
        sum += p[axis] as f64;
        n += 1;
    }
    (n > 0).then(|| (sum / n as f64) as f32)
}

pub(crate) fn frame(points: &[Vec3]) -> Option<Frame> {
    let (lo, hi) = extent(points.iter())?;
    let ext = hi - lo;
    let diag = ext.length();
    if diag <= 0.0 {
        return None;
    }
    let sample = stride(points, 40000);
    let queries = stride(points, 400);
    let grid = Grid::new(&sample, diag);
    let mut errors = [0.0f32; 3];
    let mut planes = [0.0f32; 3];
    for axis in 0..3 {
        let mean = mean_of(points, axis, |_| true).unwrap_or(0.0);
        let middle = 0.5 * (lo[axis] + hi[axis]);
        let (e1, p1) = best_plane(&grid, &queries, axis, middle, 0.0, 1);
        let (e2, p2) = best_plane(&grid, &queries, axis, mean, 0.0, 1);
        (errors[axis], planes[axis]) = if e1 <= e2 { (e1, p1) } else { (e2, p2) };
    }
    let lat = (0..3).min_by(|a, b| errors[*a].total_cmp(&errors[*b])).unwrap_or(0);
    let up = match lat {
        1 => 2,
        2 => 1,
        _ => {
            if ext[2] > ext[1] * 1.15 {
                2
            } else {
                1
            }
        }
    };
    let face = 3 - lat - up;
    let span = ext[lat] * 0.12;
    let (mut err, mut plane) = best_plane(&grid, &queries, lat, planes[lat], span, 25);
    for width in [span / 12.0, span / 144.0] {
        let (e, p) = best_plane(&grid, &queries, lat, plane, width, 11);
        if e <= err {
            (err, plane) = (e, p);
        }
    }
    let height = ext[up];
    let (floor, top) = (lo[up], hi[up]);
    let rel = |p: &Vec3| (p[up] - floor) / height;
    let centre_band = |p: &Vec3| (p[lat] - plane).abs() < 0.07 * height;
    let feet = mean_of(points, face, |p| rel(p) < 0.04);
    let shin = mean_of(points, face, |p| (0.10..0.25).contains(&rel(p)));
    let head = mean_of(points, face, |p| rel(p) > 0.88);
    let neck = mean_of(points, face, |p| (0.78..0.86).contains(&rel(p)) && centre_band(p));
    let foot_face = mean_of(points, face, |p| rel(p) < 0.03).unwrap_or(0.5 * (lo[face] + hi[face]));
    let foot_score = match (feet, shin) {
        (Some(a), Some(b)) => (a - b) / height,
        _ => 0.0,
    };
    let head_score = match (head, neck) {
        (Some(a), Some(b)) => (a - b) / height,
        _ => 0.0,
    };
    let combined = 2.0 * foot_score + head_score;
    let facing = (combined.abs() > 0.004).then(|| combined.signum());
    Some(Frame { up, lat, face, plane, sym_error: if height > 0.0 { err / height } else { 0.0 }, floor, top, facing, foot_face })
}

pub(crate) fn arm_angle(points: &[Vec3], f: &Frame) -> Option<f32> {
    let height = f.top - f.floor;
    if height <= 0.0 {
        return None;
    }
    let mut angles = Vec::new();
    for side in [1.0f32, -1.0] {
        let region: Vec<(f64, f64)> = points
            .iter()
            .filter_map(|p| {
                let l = side * (p[f.lat] - f.plane);
                let u = (p[f.up] - f.floor) / height;
                (l > 0.16 * height && (0.45..0.95).contains(&u)).then_some((l as f64, p[f.up] as f64))
            })
            .collect();
        if region.len() < 40 {
            continue;
        }
        let n = region.len() as f64;
        let (mx, my) = (region.iter().map(|p| p.0).sum::<f64>() / n, region.iter().map(|p| p.1).sum::<f64>() / n);
        let (mut cxx, mut cyy, mut cxy) = (0.0, 0.0, 0.0);
        for (x, y) in &region {
            cxx += (x - mx) * (x - mx);
            cyy += (y - my) * (y - my);
            cxy += (x - mx) * (y - my);
        }
        let theta = 0.5 * (2.0 * cxy).atan2(cxx - cyy);
        let (mut dx, mut dy) = (theta.cos(), theta.sin());
        if dx < 0.0 {
            dx = -dx;
            dy = -dy;
        }
        angles.push((-dy.atan2(dx)).to_degrees() as f32);
    }
    (!angles.is_empty()).then(|| angles.iter().sum::<f32>() / angles.len() as f32)
}
