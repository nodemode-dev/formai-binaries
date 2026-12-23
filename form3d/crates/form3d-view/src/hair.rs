use std::collections::HashMap;

use glam::{Mat4, Vec3};

use crate::bytes::{words, Bytes};
use crate::device::Gpu;
use crate::ribbon::Fibres;
use crate::scene::{Scene, StrandsId};

/// Bytes of a hair vertex: position, tangent, signed radius (the sign is the side), colour as unorm8x4, and the
/// root-to-tip parameter with a per-strand random value as unorm16x2.
pub(crate) const HAIR_STRIDE: u64 = 36;
const HAIR_UNIFORM: u64 = 64;
const VOLUME_CELLS: f32 = 84.0;
const MIN_CELL: f32 = 0.002;
const MAX_TURN_DEG: f32 = 18.0;
const MAX_POINTS: usize = 96;
const SHADOW: f32 = 0.35;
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
/// coefficient of the drawn fibres (projected fibre area per volume, per metre) normalised to `sigma_max` in R,
/// and the ambient transmittance (the mean over six axis directions of the light let through to the grid's edge,
/// the upward direction weighted double) in G.
pub(crate) struct Volume {
    pub origin: Vec3,
    pub cell: f32,
    pub dims: [usize; 3],
    pub sigma_max: f32,
    pub texels: Vec<u8>,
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
        let mut v = Volume { origin, cell, dims, sigma_max: 0.0, texels: Vec::new(), sigma: vec![0.0; dims[0] * dims[1] * dims[2]], ambient: Vec::new() };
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
        v.sigma_max = v.sigma.iter().copied().fold(0.0f32, f32::max).max(1e-6);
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
        let mut texels = Vec::with_capacity(v.sigma.len() * 2);
        for (s, a) in v.sigma.iter().zip(&v.ambient) {
            texels.push(((s / v.sigma_max).clamp(0.0, 1.0) * 255.0).round() as u8);
            texels.push((a.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        v.texels = texels;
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
        let tris = f.triangles();
        let k = if budget > 0 && tris > budget { tris.div_ceil(budget) } else { 1 };
        let widen = (k as f32).sqrt();
        let scale = transform.transform_vector3(Vec3::X).length();
        let mut strands: Vec<(Vec<Vec3>, Vec<f32>)> = Vec::new();
        let mut colours: Vec<Vec<[f32; 3]>> = Vec::new();
        let mut at = 0usize;
        for (i, c) in f.counts.iter().enumerate() {
            let n = *c as usize;
            if i % k == 0 && n >= 2 {
                let mut pts: Vec<Vec3> = f.points[at..at + n].iter().map(|p| transform.transform_point3(Vec3::from(*p))).collect();
                let mut r: Vec<f32> = f.radius[at..at + n].iter().map(|x| (x * widen * scale).max(1e-7)).collect();
                let mut col: Vec<[f32; 3]> = f.colors[at..at + n].to_vec();
                let per = ((turn(&pts) / MAX_TURN_DEG).ceil() as usize).clamp(1, 3).min(MAX_POINTS / n.max(1)).max(1);
                if per > 1 {
                    pts = catmull(&pts, per);
                    r = lerp_slice(&r, per);
                    col = lerp_colours(&col, per);
                }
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
            let rnd = ((i as u32).wrapping_mul(2_654_435_761) >> 8) as f32 / (1u32 << 24) as f32;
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
        HairData { chunks, patches, volume, roots, narrow }
    }
}

/// The middle of the visible surface within 12 cm of `at`: for brows and lashes, whose roots all lie on one side of
/// the head and so do not enclose it, a point inside the head, from which light behind it is told from light before
/// it (the rim light shone through the head onto the ends of the brows).
fn body_behind(scene: &Scene, at: Vec3) -> Option<Vec3> {
    let (mut sum, mut count) = (Vec3::ZERO, 0u32);
    for (_, o) in scene.objects().filter(|(_, o)| o.visible) {
        for p in &o.mesh.positions {
            let p = o.transform.transform_point3(Vec3::from(*p));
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
    revision: u64,
    chunks: Vec<(wgpu::Buffer, wgpu::Buffer)>,
    patches: Vec<Patch>,
    roots: Vec3,
    bind: wgpu::BindGroup,
}

/// The hair pass: fibres drawn as camera-facing strips at least a pixel wide whose alpha carries the fibre's true
/// coverage, blended over the opaque scene without writing depth, shaded per pixel by a three-lobe fibre
/// scattering model with absorption from the fibre colour, shadowed through the density volume.
pub(crate) struct HairPass {
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    module: wgpu::ShaderModule,
    sampler: wgpu::Sampler,
    pipelines: HashMap<(wgpu::TextureFormat, u32), wgpu::RenderPipeline>,
    strands: HashMap<StrandsId, GpuHair>,
}

impl HairPass {
    pub fn new(gpu: &Gpu, frame_layout: &wgpu::BindGroupLayout, module: wgpu::ShaderModule) -> HairPass {
        let device = gpu.device();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("form3d-view hair"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: wgpu::BufferSize::new(HAIR_UNIFORM) },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D3, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("form3d-view hair"), bind_group_layouts: &[Some(frame_layout), Some(&layout)], immediate_size: 0 });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("form3d-view hair volume"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        HairPass { layout, pipeline_layout, module, sampler, pipelines: HashMap::new(), strands: HashMap::new() }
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
            if self.strands.get(&id).is_some_and(|g| g.revision == strands.revision) {
                continue;
            }
            let mut data = HairData::build(f, &strands.transform, strands.budget);
            if data.narrow {
                data.roots = body_behind(scene, data.roots).unwrap_or(data.roots);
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
            u.f32(v.dims[0] as f32).f32(v.dims[1] as f32).f32(v.dims[2] as f32).f32(v.sigma_max);
            u.f32(SHADOW).f32(AO).f32(LONGITUDINAL).f32(TILT);
            u.f32(data.roots.x).f32(data.roots.y).f32(data.roots.z).f32(1.0);
            let uniform = make("form3d-view hair uniform", &u.0, wgpu::BufferUsages::UNIFORM);
            let size = wgpu::Extent3d { width: v.dims[0] as u32, height: v.dims[1] as u32, depth_or_array_layers: v.dims[2] as u32 };
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("form3d-view hair volume"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rg8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            gpu.queue().write_texture(
                wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &v.texels,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(2 * size.width), rows_per_image: Some(size.height) },
                size,
            );
            let view = tex.create_view(&Default::default());
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("form3d-view hair"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &uniform, offset: 0, size: wgpu::BufferSize::new(HAIR_UNIFORM) }) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            });
            let chunks = data.chunks.iter().map(|(v, i)| (make("form3d-view hair", v, wgpu::BufferUsages::VERTEX), make("form3d-view hair indices", &words(i), wgpu::BufferUsages::INDEX))).collect();
            let g = GpuHair { revision: strands.revision, chunks, patches: data.patches, roots: data.roots, bind };
            self.strands.insert(id, g);
        }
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
                let toward = (eye - g.roots).normalize_or_zero();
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
