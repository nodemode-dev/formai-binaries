use std::collections::HashMap;

use glam::{Mat4, Vec3};

use crate::bytes::{words, Bytes};
use crate::device::Gpu;
use crate::mesh::Bounds;
use crate::ribbon::Fibres;
use crate::scene::{Scene, StrandsId};

/// Bytes of a hair vertex: position, tangent, signed radius (the sign is the side), colour as unorm8x4, and the
/// root-to-tip parameter with a per-strand random value as unorm16x2.
pub(crate) const HAIR_STRIDE: u64 = 36;
const HAIR_UNIFORM: u64 = 192;
const MOVED_AT: u64 = 64;
const VOLUME_CELLS: f32 = 84.0;
const MIN_CELL: f32 = 0.002;
const MAX_TURN_DEG: f32 = 18.0;
const MAX_POINTS: usize = 96;
const SHARE_AT: u64 = 60;
const SHADOW: f32 = 0.35;
/// The light that reaches a place is kept as `exp(-REACH * depth)`, so a byte holds depths up to 13.
const REACH: f32 = 0.4;
const MARCH: usize = 9;
const LIT: f32 = 0.99999;
const AO: f32 = 1.0;
const LONGITUDINAL: f32 = 0.2;
const TILT: f32 = 0.05;

const ATTRIBUTES: [wgpu::VertexAttribute; 5] = [
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 24, shader_location: 2 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Unorm8x4, offset: 28, shader_location: 3 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Unorm16x2, offset: 32, shader_location: 4 },
];

/// The fibres' density on a grid (world space) for self-shadowing and occlusion: per cell the extinction
/// coefficient of the drawn fibres (projected fibre area per volume, per metre), and the ambient transmittance (the
/// mean over six axis directions of the light let through to the grid's edge, the upward direction weighted double).
pub(crate) struct Volume {
    pub origin: Vec3,
    pub cell: f32,
    pub dims: [usize; 3],
    sigma: Vec<f32>,
    ambient: Vec<f32>,
}

impl Volume {
    fn index(&self, i: usize, j: usize, k: usize) -> usize {
        (k * self.dims[1] + j) * self.dims[0] + i
    }

    fn cell_of(&self, p: Vec3) -> Option<[usize; 3]> {
        let q = (p - self.origin) / self.cell;
        let c = [q.x.floor(), q.y.floor(), q.z.floor()];
        (0..3).all(|a| c[a] >= 0.0 && (c[a] as usize) < self.dims[a]).then(|| c.map(|x| x as usize))
    }

    fn ambient_at(&self, p: Vec3) -> f32 {
        self.cell_of(p).map_or(1.0, |c| self.ambient[self.index(c[0], c[1], c[2])])
    }

    fn ambient_texels(&self) -> Vec<u8> {
        self.ambient.iter().map(|a| unorm8(*a)).collect()
    }

    /// The cells of the grid that holds how much light comes in, twice as wide as the density's.
    fn coarse(&self) -> [usize; 3] {
        self.dims.map(|d| d.div_ceil(2))
    }

    /// How much of three lights reaches each coarse cell through the fibres between, as RGBA bytes: nine steps of two
    /// cells toward each light. Every cell takes its steps at the same places beside it, so a step is a sum over rows.
    fn reached(&self, toward: &[Vec3; 3]) -> Vec<u8> {
        let (fine, wide) = (self.dims.map(|d| d as isize), self.coarse());
        let mut out = vec![255u8; wide[0] * wide[1] * wide[2] * 4];
        let mut depth = vec![0.0f32; wide[0] * wide[1] * wide[2]];
        for (c, l) in toward.iter().enumerate() {
            depth.fill(0.0);
            for step in 1..=MARCH {
                let at = Vec3::splat(0.5) + *l * (2.0 * (step as f32 - 0.4));
                let (base, part) = (at.floor(), at - at.floor());
                for corner in 0..8usize {
                    let up = [corner & 1, corner >> 1 & 1, corner >> 2];
                    let share: f32 = (0..3).map(|a| if up[a] == 1 { part[a] } else { 1.0 - part[a] }).product();
                    if share < 1e-3 {
                        continue;
                    }
                    let o = [0, 1, 2].map(|a| base[a] as isize + up[a] as isize);
                    let (from, to) = (((-o[0]).max(0) as usize).div_ceil(2), ((fine[0] - o[0]).max(0) as usize).div_ceil(2).min(wide[0]));
                    for k in 0..wide[2] {
                        let z = 2 * k as isize + o[2];
                        for j in (0..wide[1]).filter(|_| (0..fine[2]).contains(&z) && from < to) {
                            let y = 2 * j as isize + o[1];
                            if !(0..fine[1]).contains(&y) {
                                continue;
                            }
                            let first = (((z * fine[1] + y) * fine[0] + o[0]) + 2 * from as isize) as usize;
                            let row = (k * wide[1] + j) * wide[0];
                            for (d, s) in depth[row + from..row + to].iter_mut().zip(self.sigma[first..].iter().step_by(2)) {
                                *d += share * s;
                            }
                        }
                    }
                }
            }
            let thick = -REACH * SHADOW * 2.0 * self.cell;
            for (t, d) in out.chunks_exact_mut(4).zip(&depth).filter(|(_, d)| **d > 0.0) {
                t[c] = unorm8((thick * d).exp());
            }
        }
        out
    }

    fn build(strands: &[(Vec<Vec3>, Vec<f32>)]) -> Volume {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for (p, _) in strands {
            for q in p {
                lo = lo.min(*q);
                hi = hi.max(*q);
            }
        }
        if !lo.is_finite() {
            lo = Vec3::ZERO;
            hi = Vec3::ONE * 0.01;
        }
        let extent = (hi - lo).max_element().max(0.01);
        let cell = (extent / VOLUME_CELLS).max(MIN_CELL);
        let origin = lo - Vec3::splat(2.0 * cell);
        let dims = [0, 1, 2].map(|a| (((hi[a] - lo[a]) / cell).ceil() as usize + 5).clamp(2, 160));
        let mut v = Volume { origin, cell, dims, sigma: vec![0.0; dims[0] * dims[1] * dims[2]], ambient: Vec::new() };
        for (p, r) in strands {
            for k in 1..p.len() {
                let mid = 0.5 * (p[k] + p[k - 1]);
                if let Some(c) = v.cell_of(mid) {
                    let at = v.index(c[0], c[1], c[2]);
                    v.sigma[at] += p[k].distance(p[k - 1]) * (r[k] + r[k - 1]);
                }
            }
        }
        let volume = cell * cell * cell;
        v.sigma.iter_mut().for_each(|s| *s *= 0.8 / volume);
        let mut blurred = v.sigma.clone();
        for axis in 0..3 {
            let src = blurred.clone();
            for k in 0..dims[2] {
                for j in 0..dims[1] {
                    for i in 0..dims[0] {
                        let c = [i, j, k];
                        let mut s = 0.5 * src[v.index(i, j, k)];
                        for d in [-1isize, 1] {
                            let mut n = c;
                            let x = c[axis] as isize + d;
                            if x >= 0 && (x as usize) < dims[axis] {
                                n[axis] = x as usize;
                                s += 0.25 * src[v.index(n[0], n[1], n[2])];
                            }
                        }
                        blurred[v.index(i, j, k)] = s;
                    }
                }
            }
        }
        v.sigma = blurred;
        let mut ambient = vec![0.0f32; v.sigma.len()];
        for axis in 0..3 {
            let (a1, a2) = ((axis + 1) % 3, (axis + 2) % 3);
            for u in 0..dims[a1] {
                for w in 0..dims[a2] {
                    let mut line = Vec::with_capacity(dims[axis]);
                    for x in 0..dims[axis] {
                        let mut c = [0usize; 3];
                        c[axis] = x;
                        c[a1] = u;
                        c[a2] = w;
                        line.push(v.index(c[0], c[1], c[2]));
                    }
                    let m = line.len();
                    let mut before = vec![0.0f32; m];
                    let mut acc = 0.0;
                    for x in 0..m {
                        before[x] = acc;
                        acc += v.sigma[line[x]] * cell;
                    }
                    let total = acc;
                    for x in 0..m {
                        let here = 0.5 * v.sigma[line[x]] * cell;
                        let down = before[x] + here;
                        let up = total - before[x] - here;
                        let (wd, wu) = if axis == 1 { (0.5, 2.0) } else { (1.0, 1.0) };
                        ambient[line[x]] += wd * (-AO * down).exp() + wu * (-AO * up).exp();
                    }
                }
            }
        }
        let norm = 1.0 / 6.5;
        ambient.iter_mut().for_each(|a| *a *= norm);
        v.ambient = ambient;
        v
    }
}

fn turn(p: &[Vec3]) -> f32 {
    let mut worst = 0.0f32;
    for k in 1..p.len().saturating_sub(1) {
        let (a, b) = ((p[k] - p[k - 1]).normalize_or_zero(), (p[k + 1] - p[k]).normalize_or_zero());
        worst = worst.max(a.dot(b).clamp(-1.0, 1.0).acos());
    }
    worst.to_degrees()
}

fn catmull(p: &[Vec3], per: usize) -> Vec<Vec3> {
    let m = p.len();
    let get = |i: isize| -> Vec3 {
        if i < 0 {
            2.0 * p[0] - p[1]
        } else if i as usize >= m {
            2.0 * p[m - 1] - p[m - 2]
        } else {
            p[i as usize]
        }
    };
    let mut out = Vec::with_capacity((m - 1) * per + 1);
    for i in 0..m - 1 {
        let (p0, p1, p2, p3) = (get(i as isize - 1), get(i as isize), get(i as isize + 1), get(i as isize + 2));
        for k in 0..per {
            let t = k as f32 / per as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push(0.5 * ((2.0 * p1) + (p2 - p0) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2 + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3));
        }
    }
    out.push(p[m - 1]);
    out
}

fn lerp_slice(v: &[f32], per: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity((v.len() - 1) * per + 1);
    for w in v.windows(2) {
        for k in 0..per {
            out.push(w[0] + (w[1] - w[0]) * k as f32 / per as f32);
        }
    }
    out.push(*v.last().unwrap_or(&0.0));
    out
}

fn lerp_colours(v: &[[f32; 3]], per: usize) -> Vec<[f32; 3]> {
    let mut out = Vec::with_capacity((v.len() - 1) * per + 1);
    for w in v.windows(2) {
        for k in 0..per {
            let t = k as f32 / per as f32;
            out.push([0, 1, 2].map(|c| w[0][c] + (w[1][c] - w[0][c]) * t));
        }
    }
    out.push(*v.last().unwrap_or(&[0.0; 3]));
    out
}

fn unorm8(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn unorm16(x: f32) -> u16 {
    (x.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// A run of indices drawn together: the pieces of strands in one layer (0 the most occluded) that lie the same way
/// from the head, and that direction.
#[derive(Clone, Copy)]
pub(crate) struct Patch {
    chunk: usize,
    first: u32,
    count: u32,
    layer: i32,
    outward: Vec3,
}

/// Fibres made ready for the hair pass: strips (two vertices per point, root first), their pieces of up to eight
/// spans gathered by layer, from the innermost to the outermost (by how open a piece lies and how high it is rooted:
/// hanging hair covers what is rooted below it), and by direction from the head, and the density volume.
pub(crate) struct HairData {
    pub chunks: Vec<(Vec<u8>, Vec<u32>)>,
    pub patches: Vec<Patch>,
    pub volume: Volume,
    pub roots: Vec3,
    pub narrow: bool,
    pub rows: Vec<Row>,
}

/// Where the vertices of one fibre lie, for moving it where it is: its number, chunk and first vertex, its points as
/// drawn, and how many of them stand for one of its own.
#[derive(Clone, Copy)]
pub(crate) struct Row {
    fibre: u32,
    chunk: u32,
    first: u32,
    points: u32,
    per: u32,
}

/// One fibre's points, radii and colours as they are drawn: placed, widened and, where it turns fast, cut finer (by
/// `per` when that is given).
fn drawn(f: &Fibres, at: usize, n: usize, transform: &Mat4, wide: f32, per: Option<usize>) -> (Vec<Vec3>, Vec<f32>, Vec<[f32; 3]>, usize) {
    let mut pts: Vec<Vec3> = f.points[at..at + n].iter().map(|p| transform.transform_point3(Vec3::from(*p))).collect();
    let mut r: Vec<f32> = f.radius[at..at + n].iter().map(|x| (x * wide).max(1e-7)).collect();
    let mut col: Vec<[f32; 3]> = f.colors[at..at + n].to_vec();
    let per = per.unwrap_or_else(|| ((turn(&pts) / MAX_TURN_DEG).ceil() as usize).clamp(1, 3).min(MAX_POINTS / n.max(1)).max(1));
    if per > 1 {
        pts = catmull(&pts, per);
        r = lerp_slice(&r, per);
        col = lerp_colours(&col, per);
    }
    (pts, r, col, per)
}

fn strip(out: &mut Bytes, pts: &[Vec3], r: &[f32], col: &[[f32; 3]], order: usize) {
    let n = pts.len();
    let rnd = ((order as u32).wrapping_mul(2_654_435_761) >> 8) as f32 / (1u32 << 24) as f32;
    for j in 0..n {
        let t = if j + 1 < n { pts[j + 1] - pts[j] } else { pts[j] - pts[j - 1] };
        let t = t.try_normalize().unwrap_or(Vec3::Y);
        let c = col[j];
        let along = j as f32 / (n - 1) as f32;
        for side in [-1.0f32, 1.0] {
            out.f32(pts[j].x).f32(pts[j].y).f32(pts[j].z).f32(t.x).f32(t.y).f32(t.z).f32(side * r[j]);
            out.0.extend_from_slice(&[unorm8(c[0].sqrt()), unorm8(c[1].sqrt()), unorm8(c[2].sqrt()), 255]);
            out.0.extend_from_slice(&unorm16(along).to_le_bytes());
            out.0.extend_from_slice(&unorm16(rnd).to_le_bytes());
        }
    }
}

fn thinned(f: &Fibres, budget: usize) -> usize {
    let tris = f.triangles();
    if budget > 0 && tris > budget { tris.div_ceil(budget) } else { 1 }
}

fn width_of(transform: &Mat4, k: usize) -> f32 {
    (k as f32).sqrt() * transform.transform_vector3(Vec3::X).length()
}

const PIECE_SPANS: usize = 8;
const LAYERS: f32 = 40.0;
const SECTORS: f32 = 20.0;
const RISES: f32 = 4.0;
const ROOT_HEIGHT: f32 = 0.7;

fn outward(p: Vec3, roots: Vec3) -> Vec3 {
    let d = p - roots;
    Vec3::new(d.x, d.y.max(0.0), d.z).try_normalize().unwrap_or(Vec3::Y)
}

const CHUNK_VERTICES: u32 = 1 << 21;

impl HairData {
    /// Over `budget` triangles (0 for none) every k-th fibre is kept and widened by the square root of k; fibres
    /// that turn more than 18 degrees between points are subdivided along a Catmull-Rom spline.
    pub fn build(f: &Fibres, transform: &Mat4, budget: usize) -> HairData {
        let k = thinned(f, budget);
        let wide = width_of(transform, k);
        let mut strands: Vec<(Vec<Vec3>, Vec<f32>)> = Vec::new();
        let mut colours: Vec<Vec<[f32; 3]>> = Vec::new();
        let mut rows: Vec<Row> = Vec::new();
        let mut at = 0usize;
        for (i, c) in f.counts.iter().enumerate() {
            let n = *c as usize;
            if i % k == 0 && n >= 2 {
                let (pts, r, col, per) = drawn(f, at, n, transform, wide, None);
                rows.push(Row { fibre: i as u32, chunk: 0, first: 0, points: pts.len() as u32, per: per as u32 });
                strands.push((pts, r));
                colours.push(col);
            }
            at += n;
        }
        let volume = Volume::build(&strands);
        let roots = strands.iter().map(|(p, _)| p[0]).sum::<Vec3>() / strands.len().max(1) as f32;
        let mut chunks: Vec<(Vec<u8>, Vec<u32>)> = Vec::new();
        let mut patches = Vec::new();
        let mut out = Bytes::default();
        let mut pieces: Vec<Piece> = Vec::new();
        let mut base = 0u32;
        let low = strands.iter().map(|(p, _)| p[0].y).fold(f32::INFINITY, f32::min);
        let high = strands.iter().map(|(p, _)| p[0].y).fold(f32::NEG_INFINITY, f32::max);
        for (i, (pts, r)) in strands.iter().enumerate() {
            let col = &colours[i];
            let n = pts.len();
            if base + 2 * n as u32 > CHUNK_VERTICES && !pieces.is_empty() {
                let index = gather(&mut pieces, chunks.len(), &mut patches);
                chunks.push((std::mem::take(&mut out.0), index));
                base = 0;
            }
            (rows[i].chunk, rows[i].first) = (chunks.len() as u32, base);
            strip(&mut out, pts, r, col, i);
            let mut s = 0;
            while s + 1 < n {
                let e = (s + PIECE_SPANS).min(n - 1);
                let count = (e - s + 1) as f32;
                let centre = pts[s..=e].iter().sum::<Vec3>() / count;
                let ambient = pts[s..=e].iter().map(|q| volume.ambient_at(*q)).sum::<f32>() / count;
                let way = outward(centre, roots);
                let turn = way.x.atan2(way.z) / std::f32::consts::TAU + 0.5;
                let ambient = ambient + ROOT_HEIGHT * (pts[0].y - low) / (high - low).max(1e-4);
                pieces.push(Piece { cell: [(ambient * LAYERS) as i32, (turn * SECTORS) as i32, (way.y * RISES) as i32], ambient, first: base + 2 * s as u32, spans: (e - s) as u32, outward: way });
                s = e;
            }
            base += 2 * n as u32;
        }
        if !pieces.is_empty() {
            let index = gather(&mut pieces, chunks.len(), &mut patches);
            chunks.push((out.0, index));
        }
        let span = |f: fn(Vec3, Vec3) -> Vec3, from: f32| strands.iter().map(|(p, _)| p[0]).fold(Vec3::splat(from), f);
        let narrow = (span(Vec3::max, f32::NEG_INFINITY) - span(Vec3::min, f32::INFINITY)).min_element() < 0.06;
        HairData { chunks, patches, volume, roots, narrow, rows }
    }
}

/// Writes the fibres `which` again where their vertices lie, neighbours in one go. Their order and shade stay.
fn nudge(gpu: &Gpu, g: &GpuHair, f: &Fibres, which: &[u32], transform: &Mat4, budget: usize) {
    let mut wanted = which.to_vec();
    wanted.sort_unstable();
    wanted.dedup();
    let wide = width_of(transform, thinned(f, budget));
    let mut starts = Vec::with_capacity(f.counts.len());
    let mut at = 0usize;
    for c in &f.counts {
        starts.push(at);
        at += *c as usize;
    }
    let mut run = Bytes::default();
    let mut from = (0u32, 0u32);
    let mut next = (u32::MAX, 0u32);
    let flush = |run: &mut Bytes, from: (u32, u32)| {
        if let Some((v, _)) = g.chunks.get(from.0 as usize).filter(|_| !run.0.is_empty()) {
            gpu.queue().write_buffer(v, u64::from(from.1) * HAIR_STRIDE, &run.0);
        }
        run.0.clear();
    };
    for w in wanted {
        let Ok(k) = g.rows.binary_search_by_key(&w, |r| r.fibre) else { continue };
        let row = g.rows[k];
        let (pts, r, col, _) = drawn(f, starts[w as usize], f.counts[w as usize] as usize, transform, wide, Some(row.per as usize));
        if pts.len() != row.points as usize {
            continue;
        }
        if (row.chunk, row.first) != next {
            flush(&mut run, from);
            from = (row.chunk, row.first);
        }
        strip(&mut run, &pts, &r, &col, k);
        next = (row.chunk, row.first + 2 * row.points);
    }
    flush(&mut run, from);
}

/// The middle of the visible surface within 12 cm of `at`: for brows and lashes, whose roots all lie on one side of
/// the head and so do not enclose it, a point inside the head, from which light behind it is told from light before
/// it (the rim light shone through the head onto the ends of the brows). `back` takes the world to where the fibres
/// were built.
fn body_behind(scene: &Scene, at: Vec3, back: &Mat4) -> Option<Vec3> {
    let (mut sum, mut count) = (Vec3::ZERO, 0u32);
    for (_, o) in scene.objects().filter(|(_, o)| o.visible) {
        let place = *back * o.transform;
        for p in o.positions() {
            let p = place.transform_point3(Vec3::from(*p));
            if p.distance_squared(at) < 0.12 * 0.12 {
                sum += p;
                count += 1;
            }
        }
    }
    (count > 0).then(|| sum / count as f32)
}

struct Piece {
    cell: [i32; 3],
    ambient: f32,
    first: u32,
    spans: u32,
    outward: Vec3,
}

/// The index buffer of one chunk's pieces, layer by layer and direction by direction, with a patch for each.
fn gather(pieces: &mut Vec<Piece>, chunk: usize, patches: &mut Vec<Patch>) -> Vec<u32> {
    pieces.sort_by(|a, b| a.cell.cmp(&b.cell).then(a.ambient.total_cmp(&b.ambient)).then(a.first.cmp(&b.first)));
    let mut index = Vec::with_capacity(pieces.iter().map(|p| p.spans as usize * 6).sum());
    for group in pieces.chunk_by(|a, b| a.cell == b.cell) {
        let first = index.len() as u32;
        for p in group {
            for s in 0..p.spans {
                let a = p.first + 2 * s;
                index.extend_from_slice(&[a, a + 2, a + 1, a + 1, a + 2, a + 3]);
            }
        }
        let outward = group.iter().map(|p| p.outward).sum::<Vec3>().try_normalize().unwrap_or(Vec3::Y);
        patches.push(Patch { chunk, first, count: index.len() as u32 - first, layer: group[0].cell[0], outward });
    }
    pieces.clear();
    index
}

struct GpuHair {
    bounds: Bounds,
    revision: u64,
    chunks: Vec<(wgpu::Buffer, wgpu::Buffer)>,
    patches: Vec<Patch>,
    roots: Vec3,
    bind: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    volume: Volume,
    reached: wgpu::Texture,
    lit: [Vec3; 3],
    narrow: bool,
    share: f32,
    moved: Mat4,
    rows: Vec<Row>,
    nudged: usize,
}

fn grid_texture(gpu: &Gpu, label: &str, dims: [usize; 3], format: wgpu::TextureFormat) -> wgpu::Texture {
    gpu.device().create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: dims[0] as u32, height: dims[1] as u32, depth_or_array_layers: dims[2] as u32 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn fill_grid(gpu: &Gpu, texture: &wgpu::Texture, texels: &[u8], bytes: u32) {
    let size = texture.size();
    gpu.queue().write_texture(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        texels,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes * size.width), rows_per_image: Some(size.height) },
        size,
    );
}

/// What a rig has done to fibres since they were built, and the way back, for the end of the hair uniform.
fn moved_bytes(moved: &Mat4) -> Vec<u8> {
    let mut b = Bytes::default();
    b.mat4(moved).mat4(&moved.inverse());
    b.0
}

/// The hair pass: fibres drawn as camera-facing strips at least a pixel wide whose alpha carries the fibre's true
/// coverage, blended over the opaque scene without writing depth, shaded at each of a fibre's points by a three-lobe
/// scattering model with absorption from the fibre colour, shadowed through the density volume. Only `share` of the
/// fibres is drawn, each as much wider.
pub(crate) struct HairPass {
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    caster: wgpu::RenderPipeline,
    module: wgpu::ShaderModule,
    sampler: wgpu::Sampler,
    pipelines: HashMap<(wgpu::TextureFormat, u32), wgpu::RenderPipeline>,
    strands: HashMap<StrandsId, GpuHair>,
    share: f32,
}

impl HairPass {
    pub fn new(gpu: &Gpu, frame_layout: &wgpu::BindGroupLayout, light_layout: &wgpu::BindGroupLayout, module: wgpu::ShaderModule) -> HairPass {
        let device = gpu.device();
        let grid = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D3, multisampled: false },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("form3d-view hair"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: wgpu::BufferSize::new(HAIR_UNIFORM) },
                    count: None,
                },
                grid(1),
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::VERTEX, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                grid(3),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("form3d-view hair"), bind_group_layouts: &[Some(frame_layout), Some(&layout), None, Some(light_layout)], immediate_size: 0 });
        let cast_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("form3d-view hair shadow"), bind_group_layouts: &[Some(frame_layout), Some(&layout)], immediate_size: 0 });
        let caster = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("form3d-view hair shadow"),
            layout: Some(&cast_layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_hair_cast"), compilation_options: Default::default(), buffers: &[Some(wgpu::VertexBufferLayout { array_stride: HAIR_STRIDE, step_mode: wgpu::VertexStepMode::Vertex, attributes: &ATTRIBUTES })] },
            primitive: Default::default(),
            depth_stencil: crate::shadow::cast_depth(),
            multisample: Default::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("form3d-view hair volume"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        HairPass { layout, pipeline_layout, caster, module, sampler, pipelines: HashMap::new(), strands: HashMap::new(), share: 1.0 }
    }

    /// Draws this share of the fibres (0.05 to 1), each as much wider, so the hair stays as thick. Brows and lashes
    /// keep all of theirs: they are few.
    pub fn set_share(&mut self, share: f32) {
        self.share = if share.is_finite() { share.clamp(0.05, 1.0) } else { 1.0 };
    }

    /// Works out how much of the lights, whose directions are in the world, comes through the visible fibres, where
    /// that changed since the last frame.
    pub fn light(&mut self, gpu: &Gpu, scene: &Scene, toward: [Vec3; 3]) {
        for (id, _) in scene.strands().filter(|(_, s)| s.visible) {
            let Some(g) = self.strands.get_mut(&id) else { continue };
            let share = if g.narrow { 1.0 } else { self.share };
            if g.share != share {
                gpu.queue().write_buffer(&g.uniform, SHARE_AT, &share.to_le_bytes());
                g.share = share;
            }
            let back = g.moved.inverse();
            let lit = toward.map(|d| back.transform_vector3(d).normalize_or_zero());
            if lit.iter().zip(&g.lit).any(|(a, b)| a.dot(*b) < LIT) {
                fill_grid(gpu, &g.reached, &g.volume.reached(&lit), 4);
                g.lit = lit;
            }
        }
    }

    pub fn ensure(&mut self, gpu: &Gpu, format: wgpu::TextureFormat, samples: u32, depth: Option<wgpu::DepthStencilState>) {
        if self.pipelines.contains_key(&(format, samples)) {
            return;
        }
        let buffers = [Some(wgpu::VertexBufferLayout { array_stride: HAIR_STRIDE, step_mode: wgpu::VertexStepMode::Vertex, attributes: &ATTRIBUTES })];
        let p = gpu.device().create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("form3d-view hair"),
            layout: Some(&self.pipeline_layout),
            vertex: wgpu::VertexState { module: &self.module, entry_point: Some("vs_hair"), compilation_options: Default::default(), buffers: &buffers },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
            depth_stencil: depth,
            multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false },
            fragment: Some(wgpu::FragmentState {
                module: &self.module,
                entry_point: Some("fs_hair"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        self.pipelines.insert((format, samples), p);
    }

    pub fn clear(&mut self) {
        self.strands.clear();
    }

    pub fn sync(&mut self, gpu: &Gpu, scene: &Scene) {
        let live: Vec<StrandsId> = scene.strands().filter(|(_, s)| s.fibres.is_some()).map(|(id, _)| id).collect();
        self.strands.retain(|id, _| live.contains(id));
        for (id, strands) in scene.strands() {
            let Some(f) = &strands.fibres else { continue };
            let moved = scene.strands_moved(strands);
            if let Some(g) = self.strands.get_mut(&id).filter(|g| g.revision == strands.revision) {
                if g.moved != moved {
                    gpu.queue().write_buffer(&g.uniform, MOVED_AT, &moved_bytes(&moved));
                    g.moved = moved;
                }
                if g.nudged < strands.nudged.len() {
                    nudge(gpu, g, f, &strands.nudged[g.nudged..], &strands.transform, strands.budget);
                    g.nudged = strands.nudged.len();
                }
                continue;
            }
            let mut data = HairData::build(f, &strands.transform, strands.budget);
            if data.narrow {
                data.roots = body_behind(scene, data.roots, &moved.inverse()).unwrap_or(data.roots);
            }
            if data.chunks.is_empty() {
                self.strands.remove(&id);
                continue;
            }
            let device = gpu.device();
            let usage = wgpu::BufferUsages::COPY_DST;
            let make = |label: &str, bytes: &[u8], u: wgpu::BufferUsages| {
                let b = device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: (bytes.len() as u64).next_multiple_of(4).max(4), usage: u | usage, mapped_at_creation: false });
                gpu.queue().write_buffer(&b, 0, bytes);
                b
            };
            let v = &data.volume;
            let mut u = Bytes::default();
            u.f32(v.origin.x).f32(v.origin.y).f32(v.origin.z).f32(v.cell);
            u.f32(v.dims[0] as f32).f32(v.dims[1] as f32).f32(v.dims[2] as f32).f32(0.0);
            u.f32(REACH).f32(AO).f32(LONGITUDINAL).f32(TILT);
            u.f32(data.roots.x).f32(data.roots.y).f32(data.roots.z).f32(1.0);
            u.0.extend_from_slice(&moved_bytes(&moved));
            let uniform = make("form3d-view hair uniform", &u.0, wgpu::BufferUsages::UNIFORM);
            let tex = grid_texture(gpu, "form3d-view hair volume", v.dims, wgpu::TextureFormat::R8Unorm);
            fill_grid(gpu, &tex, &v.ambient_texels(), 1);
            let reached = grid_texture(gpu, "form3d-view hair light", v.coarse(), wgpu::TextureFormat::Rgba8Unorm);
            let view = tex.create_view(&Default::default());
            let reached_view = reached.create_view(&Default::default());
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("form3d-view hair"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &uniform, offset: 0, size: wgpu::BufferSize::new(HAIR_UNIFORM) }) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&reached_view) },
                ],
            });
            let chunks = data.chunks.iter().map(|(v, i)| (make("form3d-view hair", v, wgpu::BufferUsages::VERTEX), make("form3d-view hair indices", &words(i), wgpu::BufferUsages::INDEX))).collect();
            let size = Vec3::new(v.dims[0] as f32, v.dims[1] as f32, v.dims[2] as f32) * v.cell;
            let bounds = Bounds { min: v.origin, max: v.origin + size };
            let g = GpuHair { bounds, revision: strands.revision, chunks, patches: data.patches, roots: data.roots, bind, uniform, volume: data.volume, reached, lit: [Vec3::ZERO; 3], narrow: data.narrow, share: 1.0, moved, rows: data.rows, nudged: strands.nudged.len() };
            self.strands.insert(id, g);
        }
    }

    fn visible<'a>(&'a self, scene: &'a Scene) -> impl Iterator<Item = &'a GpuHair> {
        scene.strands().filter(|(_, s)| s.visible).filter_map(|(id, _)| self.strands.get(&id))
    }

    pub fn any(&self, scene: &Scene) -> bool {
        self.visible(scene).next().is_some()
    }

    /// The box round the visible fibres, from their density grids.
    pub fn bounds(&self, scene: &Scene) -> Option<Bounds> {
        self.visible(scene).map(|g| g.bounds.transformed(&g.moved)).reduce(Bounds::union)
    }

    /// Draws the visible fibres into the light's depth map, whole chunks at once.
    pub fn cast(&self, pass: &mut wgpu::RenderPass, scene: &Scene) {
        pass.set_pipeline(&self.caster);
        for g in self.visible(scene) {
            pass.set_bind_group(1, &g.bind, &[]);
            for (v, i) in &g.chunks {
                pass.set_vertex_buffer(0, v.slice(..));
                pass.set_index_buffer(i.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..(i.size() / 4) as u32, 0, 0..1);
            }
        }
    }

    /// The triangles and draw calls of the visible fibres.
    pub fn tally(&self, scene: &Scene) -> (u64, u32) {
        scene.strands().filter(|(_, s)| s.visible).filter_map(|(id, _)| self.strands.get(&id)).fold((0, 0), |(t, d), g| (t + g.patches.iter().map(|p| u64::from(p.count / 3)).sum::<u64>(), d + g.patches.len() as u32))
    }

    /// Draws every visible set of fibres seen from `eye`: first the hair on the far side of the head, its outer layer
    /// first, then the hair on the near side, its inner layer first, so far hair is never blended over near hair and
    /// inner hair never over outer.
    pub fn draw<'p>(&'p self, pass: &mut wgpu::RenderPass<'p>, scene: &Scene, format: wgpu::TextureFormat, samples: u32, eye: Vec3) {
        let Some(p) = self.pipelines.get(&(format, samples)) else { return };
        pass.set_pipeline(p);
        for (id, _) in scene.strands().filter(|(_, s)| s.visible) {
            if let Some(g) = self.strands.get(&id) {
                pass.set_bind_group(1, &g.bind, &[]);
                let toward = (g.moved.inverse().transform_point3(eye) - g.roots).normalize_or_zero();
                let mut order: Vec<((bool, i32), usize)> = g.patches.iter().enumerate().map(|(k, q)| if q.outward.dot(toward) > 0.0 { ((true, q.layer), k) } else { ((false, -q.layer), k) }).collect();
                order.sort_unstable();
                let mut bound = usize::MAX;
                for (_, k) in order {
                    let q = &g.patches[k];
                    if q.chunk != bound {
                        let (v, i) = &g.chunks[q.chunk];
                        pass.set_vertex_buffer(0, v.slice(..));
                        pass.set_index_buffer(i.slice(..), wgpu::IndexFormat::Uint32);
                        bound = q.chunk;
                    }
                    pass.draw_indexed(q.first..q.first + q.count, 0, 0..1);
                }
            }
        }
    }
}
