use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{mpsc, Arc};

use glam::{Mat4, Vec3, Vec4};

use crate::bytes::{floats, words, Bytes};
use crate::camera::Camera;
use crate::device::Gpu;
use crate::environment;
use crate::hair::HairPass;
use crate::light::{send, LightRows, LightSet, LightViews, Mark, Quality};
use crate::look::{Image, Shading};
use crate::mesh::{Bounds, MeshData};
use crate::occlusion::{Occlusion, OcclusionParts};
use crate::ribbon::{RibbonBuffers, RIBBON_STRIDE};
use crate::pick::{self, Pick};
use crate::rig::{self, RigPass};
use crate::scene::{Material, Object, ObjectId, Scene, Strands, StrandsId};
use crate::shadow::{self, Cast, CastParts, Fit, ShadowPass};
use crate::studio::StudioLights;
use crate::style::Style;
use crate::surface::WindowSurface;
use crate::texture::{TextureId, TextureSet, Textures, MAPS};
use crate::timing::{FrameTimer, FrameTimings};
use crate::{Error, Result};

const COMMON: &str = include_str!("shaders/common.wgsl");
const MESH: &str = include_str!("shaders/mesh.wgsl");
const GRID: &str = include_str!("shaders/grid.wgsl");
const LINES: &str = include_str!("shaders/lines.wgsl");
const RIBBONS: &str = include_str!("shaders/ribbons.wgsl");
const HAIR: &str = include_str!("shaders/hair.wgsl");
const LIGHT: &str = include_str!("shaders/light.wgsl");
const OCCLUSION: &str = include_str!("shaders/occlusion.wgsl");
const GROUND: &str = include_str!("shaders/ground.wgsl");

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const OFFSCREEN: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const PICK: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Uint;
const FRAME_BYTES: u64 = 64 + 46 * 16;
const OBJECT_BYTES: u64 = 128 + 8 * 16;
const LINE_STRIDE: u64 = 28;
const OUTLINE_CORNER_COS: f32 = 0.87;
const ROW_ALIGN: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
const DEPTH_STEPS: f32 = 256.0;
const CREASE_SHARE: f32 = 0.085;

/// Viewport settings fixed at creation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewportOptions {
    /// Multisample count asked for (1 or 4); the viewport falls back to 1 where the adapter cannot.
    pub msaa: u32,
}

impl Default for ViewportOptions {
    fn default() -> Self {
        ViewportOptions { msaa: 4 }
    }
}

/// An offscreen frame: premultiplied RGBA8, sRGB-encoded, rows top to bottom with no padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

struct GpuMesh {
    revision: u64,
    vertices: usize,
    indices: usize,
    positions: wgpu::Buffer,
    normals: wgpu::Buffer,
    uvs: wgpu::Buffer,
    colors: wgpu::Buffer,
    params: wgpu::Buffer,
    index: wgpu::Buffer,
}

struct GpuLines {
    revision: u64,
    moved: Mat4,
    buffer: Option<wgpu::Buffer>,
    count: u32,
}

struct Pipelines {
    mesh: wgpu::RenderPipeline,
    outline: wgpu::RenderPipeline,
    grid: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    ribbons: wgpu::RenderPipeline,
}

struct GpuRibbons {
    vertices: wgpu::Buffer,
    index: wgpu::Buffer,
    count: u32,
}

fn ribbon_upload(gpu: &Gpu, r: &RibbonBuffers) -> Option<GpuRibbons> {
    if r.indices.is_empty() {
        return None;
    }
    Some(GpuRibbons {
        vertices: data_buffer(gpu, "form3d-view ribbons", &r.vertices, wgpu::BufferUsages::VERTEX),
        index: data_buffer(gpu, "form3d-view ribbon indices", &words(&r.indices), wgpu::BufferUsages::INDEX),
        count: r.indices.len() as u32,
    })
}

const RIBBON: [wgpu::VertexAttribute; 4] = [
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 2 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 3 },
];

struct Targets {
    key: (u32, u32, wgpu::TextureFormat, u32),
    color: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
}

struct Offscreen {
    size: (u32, u32),
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    readback: wgpu::Buffer,
}

struct PickTarget {
    view: wgpu::TextureView,
    texture: wgpu::Texture,
    depth: wgpu::TextureView,
    readback: wgpu::Buffer,
}

/// How an object's surface meets what is behind it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Surface {
    Solid,
    Cut,
    Clear,
}

/// The pipeline an object's material asks for: its surface and the side that is not drawn.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Wear {
    surface: Surface,
    hidden: Option<wgpu::Face>,
}

const PLAIN: Wear = Wear { surface: Surface::Solid, hidden: None };

#[derive(Clone, Copy)]
struct Draw {
    id: ObjectId,
    patch: u32,
    from: u32,
    to: u32,
    offset: u32,
    outline: bool,
    wear: Wear,
    far: f32,
}

/// The pictures a look's bind group was made from.
#[derive(Clone, Default)]
struct Shown {
    lut: Option<Arc<Image>>,
    tex: Option<Arc<Image>>,
    maps: [Option<TextureId>; MAPS],
}

fn same(a: &Option<Arc<Image>>, b: &Option<Arc<Image>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    }
}

impl Shown {
    fn of(object: &Object, textures: Option<&TextureSet>) -> Shown {
        let (lut, tex) = match &object.shading {
            Shading::Skin(s) => (Some(s.lut.clone()), None),
            Shading::Eye(e) => (None, Some(e.texture.clone())),
            Shading::Maps(m) => (Some(m.surface.clone()), Some(m.color.clone())),
            _ => (None, None),
        };
        let worn = textures.filter(|_| !matches!(object.shading, Shading::Maps(_)));
        Shown { lut, tex, maps: worn.map_or([None; MAPS], |t| t.ids()) }
    }

    fn same(&self, other: &Shown) -> bool {
        same(&self.lut, &other.lut) && same(&self.tex, &other.tex) && self.maps == other.maps
    }

    fn blank(&self) -> bool {
        self.lut.is_none() && self.tex.is_none() && self.maps == [None; MAPS]
    }
}

/// The renderer: pipelines, GPU copies of the scene's meshes and strands, and the frame targets. One per view.
pub struct Viewport {
    pub style: Style,
    /// Studio lights previewed in world space (softboxes, key disks, flags); None draws the style's rig alone.
    pub studio: Option<StudioLights>,
    samples_wanted: u32,
    object_layout: wgpu::BindGroupLayout,
    look_layout: wgpu::BindGroupLayout,
    look_sampler: wgpu::Sampler,
    tiled_sampler: wgpu::Sampler,
    look_default: wgpu::BindGroup,
    look_white: wgpu::TextureView,
    looks: HashMap<(ObjectId, u32), (Shown, wgpu::BindGroup)>,
    textures: Textures,
    quality: Quality,
    light: LightSet,
    shadows: Option<ShadowPass>,
    occlusion: Option<Occlusion>,
    grounds: HashMap<(wgpu::TextureFormat, u32), wgpu::RenderPipeline>,
    worn: HashMap<(wgpu::TextureFormat, u32, Wear), wgpu::RenderPipeline>,
    bounds: HashMap<ObjectId, (u64, u64, Option<Bounds>)>,
    frame_layout: wgpu::BindGroupLayout,
    cast_layout: wgpu::PipelineLayout,
    mesh_layout: wgpu::PipelineLayout,
    flat_layout: wgpu::PipelineLayout,
    mesh_module: wgpu::ShaderModule,
    grid_module: wgpu::ShaderModule,
    lines_module: wgpu::ShaderModule,
    ribbons_module: wgpu::ShaderModule,
    hair: HairPass,
    rigs: RigPass,
    timer: FrameTimer,
    topologies: HashMap<ObjectId, (usize, usize, frg_toon::Topology)>,
    outline_ribbons: Vec<GpuRibbons>,
    pipelines: HashMap<(wgpu::TextureFormat, u32), Pipelines>,
    pick_pipeline: wgpu::RenderPipeline,
    frame_buffer: wgpu::Buffer,
    frame_bind: wgpu::BindGroup,
    frame_sent: Vec<u8>,
    frame_scratch: Bytes,
    objects_sent: Vec<u8>,
    objects_scratch: Bytes,
    draws: Vec<Draw>,
    pick_frame_buffer: wgpu::Buffer,
    pick_frame_bind: wgpu::BindGroup,
    object_stride: u64,
    object_capacity: usize,
    object_buffer: wgpu::Buffer,
    object_bind: wgpu::BindGroup,
    meshes: HashMap<ObjectId, GpuMesh>,
    lines: HashMap<StrandsId, GpuLines>,
    scene: u64,
    targets: Option<Targets>,
    offscreen: Option<Offscreen>,
    pick_target: PickTarget,
}

fn uniform_entry(dynamic: bool, size: u64) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: dynamic, min_binding_size: wgpu::BufferSize::new(size) },
        count: None,
    }
}

fn buffer(gpu: &Gpu, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    gpu.device().create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size.max(4), usage, mapped_at_creation: false })
}

fn data_buffer(gpu: &Gpu, label: &str, bytes: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
    let b = buffer(gpu, label, (bytes.len() as u64).next_multiple_of(4), usage | wgpu::BufferUsages::COPY_DST);
    if !bytes.is_empty() {
        gpu.queue().write_buffer(&b, 0, bytes);
    }
    b
}

fn bind(gpu: &Gpu, layout: &wgpu::BindGroupLayout, buffer: &wgpu::Buffer, size: u64) -> wgpu::BindGroup {
    gpu.device().create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer, offset: 0, size: wgpu::BufferSize::new(size) }) }],
    })
}

fn texture(gpu: &Gpu, label: &str, size: (u32, u32), format: wgpu::TextureFormat, samples: u32, usage: wgpu::TextureUsages) -> wgpu::Texture {
    gpu.device().create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

const POSITION: [wgpu::VertexAttribute; 1] = [wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 }];
const NORMAL: [wgpu::VertexAttribute; 1] = [wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 1 }];
const UV: [wgpu::VertexAttribute; 1] = [wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 2 }];
const COLOR: [wgpu::VertexAttribute; 1] = [wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 3 }];
const PARAMS: [wgpu::VertexAttribute; 1] = [wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 4 }];
const LINE: [wgpu::VertexAttribute; 2] = [
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 12, shader_location: 1 },
];

fn layouts(with_uv: bool) -> Vec<Option<wgpu::VertexBufferLayout<'static>>> {
    let one = |stride: u64, attributes: &'static [wgpu::VertexAttribute]| Some(wgpu::VertexBufferLayout { array_stride: stride, step_mode: wgpu::VertexStepMode::Vertex, attributes });
    let mut out = vec![one(12, &POSITION), one(12, &NORMAL)];
    if with_uv {
        out.push(one(8, &UV));
        out.push(one(16, &COLOR));
        out.push(one(16, &PARAMS));
    }
    out
}

/// What a cut-out caster reads: positions, texture coordinates and colours, from the slots every mesh binds.
fn cut_layouts() -> Vec<Option<wgpu::VertexBufferLayout<'static>>> {
    let mut out = layouts(true);
    out.truncate(4);
    out[1] = None;
    out
}

/// An object's looks: its one material, or each of its patches, with the indices it covers.
fn worn(object: &Object) -> impl Iterator<Item = (u32, std::ops::Range<u32>, &Material, Option<&TextureSet>)> {
    let whole = object.patches.is_empty().then(|| (0, 0..object.mesh.indices.len() as u32, &object.material, object.textures.as_ref()));
    whole.into_iter().chain(object.patches.iter().enumerate().map(|(k, p)| (k as u32, p.first * 3..(p.first + p.count) * 3, &p.material, Some(&p.textures))))
}

fn wear(object: &Object, textures: Option<&TextureSet>) -> Wear {
    let Some(t) = textures else { return PLAIN };
    let surface = if t.blend { Surface::Clear } else if t.alpha_cutoff.is_some() { Surface::Cut } else { Surface::Solid };
    let hidden = (!t.double_sided).then(|| if object.transform.determinant() < 0.0 { wgpu::Face::Front } else { wgpu::Face::Back });
    Wear { surface, hidden }
}

fn seen_from_above(camera: &Camera) -> bool {
    if camera.orthographic { camera.forward().y < 0.0 } else { camera.eye().y > 0.0 }
}

fn depth_state(write: bool, compare: wgpu::CompareFunction) -> Option<wgpu::DepthStencilState> {
    Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: Some(write), depth_compare: Some(compare), stencil: Default::default(), bias: Default::default() })
}

fn premultiplied() -> Option<wgpu::BlendState> {
    Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)
}

struct PipelineSpec<'a> {
    label: &'a str,
    layout: &'a wgpu::PipelineLayout,
    module: &'a wgpu::ShaderModule,
    vs: &'a str,
    fs: &'a str,
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    topology: wgpu::PrimitiveTopology,
    cull: Option<wgpu::Face>,
    depth: Option<wgpu::DepthStencilState>,
    target: wgpu::ColorTargetState,
    samples: u32,
}

fn pipeline(gpu: &Gpu, s: PipelineSpec) -> wgpu::RenderPipeline {
    gpu.device().create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(s.label),
        layout: Some(s.layout),
        vertex: wgpu::VertexState { module: s.module, entry_point: Some(s.vs), compilation_options: Default::default(), buffers: s.buffers },
        primitive: wgpu::PrimitiveState { topology: s.topology, front_face: wgpu::FrontFace::Ccw, cull_mode: s.cull, ..Default::default() },
        depth_stencil: s.depth,
        multisample: wgpu::MultisampleState { count: s.samples, mask: !0, alpha_to_coverage_enabled: false },
        fragment: Some(wgpu::FragmentState { module: s.module, entry_point: Some(s.fs), compilation_options: Default::default(), targets: &[Some(s.target)] }),
        multiview_mask: None,
        cache: None,
    })
}

fn module(gpu: &Gpu, label: &str, parts: &[&str]) -> wgpu::ShaderModule {
    let source = [COMMON, &parts.concat()].concat();
    gpu.device().create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(source.into()) })
}

fn color_target(format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL }
}

fn image_view(gpu: &Gpu, image: &Image) -> wgpu::TextureView {
    let (w, h) = (image.width.max(1), image.height.max(1));
    let format = if image.srgb { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm };
    let t = texture(gpu, "form3d-view look image", (w, h), format, 1, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
    let mut bytes = image.rgba.clone();
    bytes.resize((w * h * 4) as usize, 255);
    gpu.queue().write_texture(
        wgpu::TexelCopyTextureInfo { texture: &t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &bytes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    t.create_view(&Default::default())
}

pub(crate) fn halved(from: &[u8], (w, h): (u32, u32), srgb: bool) -> (Vec<u8>, (u32, u32)) {
    let to = ((w / 2).max(1), (h / 2).max(1));
    let linear = |v: u8| { let c = f32::from(v) / 255.0; c * c };
    let mut out = Vec::with_capacity((to.0 * to.1 * 4) as usize);
    for y in 0..to.1 {
        for x in 0..to.0 {
            let at = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| (((y * 2 + j).min(h - 1) * w + (x * 2 + i).min(w - 1)) * 4) as usize);
            for c in 0..4 {
                let v = if srgb && c < 3 {
                    (at.iter().map(|k| linear(from[k + c])).sum::<f32>() / 4.0).sqrt() * 255.0
                } else {
                    at.iter().map(|k| f32::from(from[k + c])).sum::<f32>() / 4.0
                };
                out.push((v + 0.5) as u8);
            }
        }
    }
    (out, to)
}

/// A picture that repeats, with its smaller copies, so a fine pattern does not shimmer at a distance.
fn tiled_view(gpu: &Gpu, image: &Image) -> wgpu::TextureView {
    let most = gpu.device().limits().max_texture_dimension_2d;
    let mut size = (image.width.max(1), image.height.max(1));
    let mut bytes = image.rgba.clone();
    bytes.resize((size.0 * size.1 * 4) as usize, 255);
    while size.0 > most || size.1 > most {
        (bytes, size) = halved(&bytes, size, image.srgb);
    }
    let levels = size.0.max(size.1).ilog2() + 1;
    let format = if image.srgb { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm };
    let t = gpu.device().create_texture(&wgpu::TextureDescriptor {
        label: Some("form3d-view tiled image"),
        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for level in 0..levels {
        gpu.queue().write_texture(
            wgpu::TexelCopyTextureInfo { texture: &t, mip_level: level, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.0 * 4), rows_per_image: Some(size.1) },
            wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        );
        if level + 1 < levels {
            (bytes, size) = halved(&bytes, size, image.srgb);
        }
    }
    t.create_view(&Default::default())
}

/// A look's pictures: the shading's two, then the object's own in the order of `TextureSet::ids`.
fn views_bind(gpu: &Gpu, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, maps: &wgpu::Sampler, v: [&wgpu::TextureView; 2 + MAPS]) -> wgpu::BindGroup {
    let view = |binding: u32, v| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) };
    let reader = |binding: u32, s| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::Sampler(s) };
    gpu.device().create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("form3d-view look"),
        layout,
        entries: &[view(0, v[0]), view(1, v[1]), reader(2, sampler), view(3, v[2]), view(4, v[3]), view(5, v[4]), view(6, v[5]), view(7, v[6]), reader(8, maps)],
    })
}

/// The shading mode and its three parameter rows for the object uniform.
fn look_rows(shading: &Shading) -> (u32, [Vec4; 3]) {
    match shading {
        Shading::Standard => (0, [Vec4::ZERO; 3]),
        Shading::Skin(s) => (1, [Vec4::new(s.ior, s.broad_roughness, s.oil_roughness, s.oil_weight), Vec4::new(s.curvature_max, s.lut_range, 0.0, 0.0), Vec4::ZERO]),
        Shading::Eye(e) => (2, [Vec4::new(e.radius, e.limbus, e.cornea_ior, e.iris_depth), Vec4::new(e.cornea_bulge, 0.0, 0.0, 0.0), Vec4::ZERO]),
        Shading::Toon(t) => {
            let s = t.shadow.linear();
            (3, [Vec4::new(t.bands.max(1) as f32, t.rim, 0.0, 0.0), Vec4::new(s[0], s[1], s[2], 1.0), Vec4::ZERO])
        }
        Shading::Maps(m) => (4, [Vec4::new(1.0 / m.size[0].max(1e-4), 1.0 / m.size[1].max(1e-4), m.relief, m.reflectance), Vec4::ZERO, Vec4::ZERO]),
    }
}

fn pick_matrix(x: f32, y: f32, width: f32, height: f32) -> Mat4 {
    let cx = (x + 0.5) / width * 2.0 - 1.0;
    let cy = 1.0 - (y + 0.5) / height * 2.0;
    Mat4::from_cols(Vec4::new(width, 0.0, 0.0, 0.0), Vec4::new(0.0, height, 0.0, 0.0), Vec4::Z, Vec4::new(-cx * width, -cy * height, 0.0, 1.0))
}

fn line_bytes(strands: &Strands, moved: &Mat4) -> (Vec<u8>, u32) {
    let place = *moved * strands.transform;
    let (root, tip) = (Vec3::from(strands.root.linear()), Vec3::from(strands.tip.linear()));
    let alpha = strands.opacity.clamp(0.0, 1.0);
    let mut out = Bytes::default();
    let mut count = 0;
    for strip in strands.strips.iter().filter(|s| s.len() >= 2) {
        let last = (strip.len() - 1) as f32;
        let point = |i: usize| place.transform_point3(Vec3::from(strip[i]));
        for i in 0..strip.len() - 1 {
            for k in [i, i + 1] {
                let p = point(k);
                let c = root.lerp(tip, k as f32 / last);
                out.f32(p.x).f32(p.y).f32(p.z).vec4(c.extend(alpha));
                count += 1;
            }
        }
    }
    (out.0, count)
}

impl Viewport {
    pub fn new(gpu: &Gpu, style: Style, options: ViewportOptions) -> Viewport {
        let device = gpu.device();
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("form3d-view frame"), entries: &[uniform_entry(false, FRAME_BYTES)] });
        let object_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("form3d-view object"), entries: &[uniform_entry(true, OBJECT_BYTES)] });
        let tex_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let sampler_entry = |binding: u32| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None };
        let look_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("form3d-view look"),
            entries: &[tex_entry(0), tex_entry(1), sampler_entry(2), tex_entry(3), tex_entry(4), tex_entry(5), tex_entry(6), tex_entry(7), sampler_entry(8)],
        });
        let look_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("form3d-view look"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let tiled_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("form3d-view tiled"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let white = Image { width: 1, height: 1, rgba: vec![255, 255, 255, 255], srgb: false };
        let look_white = image_view(gpu, &white);
        let textures = Textures::new(gpu);
        let look_default = views_bind(gpu, &look_layout, &look_sampler, &textures.sampler, [&look_white; 2 + MAPS]);
        let light = LightSet::new(gpu);
        let cast_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("form3d-view cast"), bind_group_layouts: &[Some(&frame_layout), Some(&object_layout), Some(&look_layout)], immediate_size: 0 });
        let mesh_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("form3d-view mesh"), bind_group_layouts: &[Some(&frame_layout), Some(&object_layout), Some(&look_layout), Some(&light.layout)], immediate_size: 0 });
        let flat_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("form3d-view flat"), bind_group_layouts: &[Some(&frame_layout)], immediate_size: 0 });
        let mesh_module = module(gpu, "form3d-view mesh", &[LIGHT, MESH]);
        let grid_module = module(gpu, "form3d-view grid", &[GRID]);
        let lines_module = module(gpu, "form3d-view lines", &[LINES]);
        let ribbons_module = module(gpu, "form3d-view ribbons", &[RIBBONS]);
        let pick_pipeline = pipeline(gpu, PipelineSpec {
            label: "form3d-view pick",
            layout: &cast_layout,
            module: &mesh_module,
            vs: "vs_mesh",
            fs: "fs_pick",
            buffers: &layouts(true),
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull: None,
            depth: depth_state(true, wgpu::CompareFunction::Less),
            target: color_target(PICK, None),
            samples: 1,
        });
        let uniform = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        let frame_buffer = buffer(gpu, "form3d-view frame", FRAME_BYTES, uniform);
        let frame_bind = bind(gpu, &frame_layout, &frame_buffer, FRAME_BYTES);
        let pick_frame_buffer = buffer(gpu, "form3d-view pick frame", FRAME_BYTES, uniform);
        let pick_frame_bind = bind(gpu, &frame_layout, &pick_frame_buffer, FRAME_BYTES);
        let object_stride = OBJECT_BYTES.next_multiple_of(device.limits().min_uniform_buffer_offset_alignment as u64);
        let object_capacity = 16;
        let object_buffer = buffer(gpu, "form3d-view objects", object_stride * object_capacity as u64, uniform);
        let object_bind = bind(gpu, &object_layout, &object_buffer, OBJECT_BYTES);
        let pick_tex = texture(gpu, "form3d-view pick", (1, 1), PICK, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        let pick_depth = texture(gpu, "form3d-view pick depth", (1, 1), DEPTH, 1, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let pick_target = PickTarget {
            view: pick_tex.create_view(&Default::default()),
            texture: pick_tex,
            depth: pick_depth.create_view(&Default::default()),
            readback: buffer(gpu, "form3d-view pick readback", ROW_ALIGN as u64, wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
        };
        Viewport {
            style,
            studio: None,
            samples_wanted: if options.msaa >= 4 { 4 } else { 1 },
            object_layout,
            look_layout,
            look_sampler,
            tiled_sampler,
            look_default,
            look_white,
            looks: HashMap::new(),
            textures,
            quality: Quality::default(),
            shadows: None,
            occlusion: None,
            grounds: HashMap::new(),
            worn: HashMap::new(),
            bounds: HashMap::new(),
            cast_layout,
            mesh_layout,
            flat_layout,
            mesh_module,
            grid_module,
            lines_module,
            ribbons_module,
            hair: HairPass::new(gpu, &frame_layout, &light.layout, module(gpu, "form3d-view hair", &[LIGHT, HAIR])),
            light,
            frame_layout,
            rigs: RigPass::new(gpu),
            timer: FrameTimer::new(gpu),
            topologies: HashMap::new(),
            outline_ribbons: Vec::new(),
            pipelines: HashMap::new(),
            pick_pipeline,
            frame_buffer,
            frame_bind,
            frame_sent: Vec::new(),
            frame_scratch: Bytes::default(),
            objects_sent: Vec::new(),
            objects_scratch: Bytes::default(),
            draws: Vec::new(),
            pick_frame_buffer,
            pick_frame_bind,
            object_stride,
            object_capacity,
            object_buffer,
            object_bind,
            meshes: HashMap::new(),
            lines: HashMap::new(),
            scene: 0,
            targets: None,
            offscreen: None,
            pick_target,
        }
    }

    fn samples_for(&self, gpu: &Gpu, format: wgpu::TextureFormat) -> u32 {
        let ok = |f: wgpu::TextureFormat| gpu.adapter().get_texture_format_features(f).flags.sample_count_supported(self.samples_wanted);
        if self.samples_wanted > 1 && ok(format) && ok(DEPTH) {
            self.samples_wanted
        } else {
            1
        }
    }

    fn ensure_pipelines(&mut self, gpu: &Gpu, format: wgpu::TextureFormat, samples: u32) {
        if self.pipelines.contains_key(&(format, samples)) {
            return;
        }
        let tri = wgpu::PrimitiveTopology::TriangleList;
        let mesh = pipeline(gpu, PipelineSpec {
            label: "form3d-view surface",
            layout: &self.mesh_layout,
            module: &self.mesh_module,
            vs: "vs_mesh",
            fs: "fs_mesh",
            buffers: &layouts(true),
            topology: tri,
            cull: None,
            depth: depth_state(true, wgpu::CompareFunction::Less),
            target: color_target(format, None),
            samples,
        });
        let outline = pipeline(gpu, PipelineSpec {
            label: "form3d-view outline",
            layout: &self.mesh_layout,
            module: &self.mesh_module,
            vs: "vs_outline",
            fs: "fs_outline",
            buffers: &layouts(false),
            topology: tri,
            cull: Some(wgpu::Face::Front),
            depth: depth_state(false, wgpu::CompareFunction::LessEqual),
            target: color_target(format, None),
            samples,
        });
        let grid = pipeline(gpu, PipelineSpec {
            label: "form3d-view grid",
            layout: &self.flat_layout,
            module: &self.grid_module,
            vs: "vs_grid",
            fs: "fs_grid",
            buffers: &[],
            topology: tri,
            cull: None,
            depth: depth_state(false, wgpu::CompareFunction::LessEqual),
            target: color_target(format, premultiplied()),
            samples,
        });
        let line_layout = [Some(wgpu::VertexBufferLayout { array_stride: LINE_STRIDE, step_mode: wgpu::VertexStepMode::Vertex, attributes: &LINE })];
        let lines = pipeline(gpu, PipelineSpec {
            label: "form3d-view lines",
            layout: &self.flat_layout,
            module: &self.lines_module,
            vs: "vs_line",
            fs: "fs_line",
            buffers: &line_layout,
            topology: wgpu::PrimitiveTopology::LineList,
            cull: None,
            depth: depth_state(true, wgpu::CompareFunction::LessEqual),
            target: color_target(format, premultiplied()),
            samples,
        });
        let ribbon_layout = [Some(wgpu::VertexBufferLayout { array_stride: RIBBON_STRIDE, step_mode: wgpu::VertexStepMode::Vertex, attributes: &RIBBON })];
        let ribbons = gpu.device().create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("form3d-view ribbons"),
            layout: Some(&self.flat_layout),
            vertex: wgpu::VertexState { module: &self.ribbons_module, entry_point: Some("vs_ribbon"), compilation_options: Default::default(), buffers: &ribbon_layout },
            primitive: wgpu::PrimitiveState { topology: tri, cull_mode: None, ..Default::default() },
            depth_stencil: depth_state(true, wgpu::CompareFunction::LessEqual),
            multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: samples > 1 },
            fragment: Some(wgpu::FragmentState { module: &self.ribbons_module, entry_point: Some("fs_ribbon"), compilation_options: Default::default(), targets: &[Some(color_target(format, None))] }),
            multiview_mask: None,
            cache: None,
        });
        self.pipelines.insert((format, samples), Pipelines { mesh, outline, grid, lines, ribbons });
        self.hair.ensure(gpu, format, samples, depth_state(false, wgpu::CompareFunction::LessEqual));
    }

    fn ensure_targets(&mut self, gpu: &Gpu, width: u32, height: u32, format: wgpu::TextureFormat, samples: u32) {
        let key = (width, height, format, samples);
        if self.targets.as_ref().is_some_and(|t| t.key == key) {
            return;
        }
        let attach = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let color = (samples > 1).then(|| texture(gpu, "form3d-view colour", (width, height), format, samples, attach).create_view(&Default::default()));
        let depth = texture(gpu, "form3d-view depth", (width, height), DEPTH, samples, attach).create_view(&Default::default());
        self.targets = Some(Targets { key, color, depth });
    }

    fn upload_mesh(gpu: &Gpu, mesh: &MeshData, colors: Option<&[[f32; 4]]>, params: Option<&[[f32; 4]]>, shares: Option<&[[f32; 2]]>, revision: u64, old: Option<GpuMesh>) -> GpuMesh {
        let n = mesh.positions.len();
        let uvs: Cow<[[f32; 2]]> = shares.filter(|s| s.len() == n).or(Some(mesh.uvs.as_slice()).filter(|u| u.len() == n)).map_or_else(|| vec![[0.0; 2]; n].into(), Cow::from);
        let colors: Cow<[[f32; 4]]> = colors.filter(|c| c.len() == n).map_or_else(|| vec![[1.0; 4]; n].into(), Cow::from);
        let params: Cow<[[f32; 4]]> = params.filter(|c| c.len() == n).map_or_else(|| vec![[0.0; 4]; n].into(), Cow::from);
        let vertex = wgpu::BufferUsages::VERTEX;
        let shaped = rig::vertex_usage(gpu);
        if let Some(g) = old.filter(|g| g.vertices == mesh.positions.len() && g.indices == mesh.indices.len()) {
            let q = gpu.queue();
            if !mesh.positions.is_empty() {
                q.write_buffer(&g.positions, 0, &floats(&mesh.positions));
                q.write_buffer(&g.normals, 0, &floats(&mesh.normals));
                q.write_buffer(&g.uvs, 0, &floats(&uvs));
                q.write_buffer(&g.colors, 0, &floats(&colors));
                q.write_buffer(&g.params, 0, &floats(&params));
            }
            if !mesh.indices.is_empty() {
                q.write_buffer(&g.index, 0, &words(&mesh.indices));
            }
            return GpuMesh { revision, ..g };
        }
        GpuMesh {
            revision,
            vertices: mesh.positions.len(),
            indices: mesh.indices.len(),
            positions: data_buffer(gpu, "form3d-view positions", &floats(&mesh.positions), shaped),
            normals: data_buffer(gpu, "form3d-view normals", &floats(&mesh.normals), shaped),
            uvs: data_buffer(gpu, "form3d-view uvs", &floats(&uvs), vertex),
            colors: data_buffer(gpu, "form3d-view colours", &floats(&colors), vertex),
            params: data_buffer(gpu, "form3d-view params", &floats(&params), vertex),
            index: data_buffer(gpu, "form3d-view indices", &words(&mesh.indices), wgpu::BufferUsages::INDEX),
        }
    }

    fn sync(&mut self, gpu: &Gpu, scene: &Scene) {
        if self.scene != scene.uid() {
            self.scene = scene.uid();
            self.meshes.clear();
            self.lines.clear();
            self.looks.clear();
            self.hair.clear();
            self.rigs.clear();
            self.topologies.clear();
            self.textures.clear();
            self.bounds.clear();
            self.forget_passes();
        }
        self.meshes.retain(|id, _| scene.object(*id).is_some());
        self.looks.retain(|(id, k), _| scene.object(*id).is_some_and(|o| *k == 0 || (*k as usize) < o.patches.len()));
        self.bounds.retain(|id, _| scene.object(*id).is_some());
        for (id, object) in scene.objects() {
            if self.meshes.get(&id).is_some_and(|g| g.revision == object.revision) {
                continue;
            }
            let old = self.meshes.remove(&id);
            let (params, shares) = match &object.shading {
                Shading::Skin(s) => (s.params.as_ref().map(|p| p.as_slice()), None),
                Shading::Maps(m) => (Some(m.rest.as_slice()), Some(m.shares.as_slice())),
                _ => (None, None),
            };
            self.meshes.insert(id, Viewport::upload_mesh(gpu, &object.mesh, object.colors.as_ref().map(|c| c.as_slice()), params, shares, object.revision, old));
        }
        self.textures.sync(gpu, scene);
        for (id, object, set) in scene.objects().flat_map(|(id, o)| worn(o).map(move |(k, _, _, t)| ((id, k), o, t))) {
            let shown = Shown::of(object, set);
            if shown.blank() {
                self.looks.remove(&id);
                continue;
            }
            if self.looks.get(&id).is_some_and(|(k, _)| k.same(&shown)) {
                continue;
            }
            let tiled = matches!(object.shading, Shading::Maps(_));
            let picture = |image: &Option<Arc<Image>>| image.as_ref().map(|i| if tiled { tiled_view(gpu, i) } else { image_view(gpu, i) });
            let (lut, tex) = (picture(&shown.lut), picture(&shown.tex));
            let white = &self.look_white;
            let map = |k: usize| shown.maps[k].and_then(|t| self.textures.view(t)).unwrap_or(white);
            let views = [lut.as_ref().unwrap_or(white), tex.as_ref().unwrap_or(white), map(0), map(1), map(2), map(3), map(4)];
            let sampler = if tiled { &self.tiled_sampler } else { &self.look_sampler };
            let bound = views_bind(gpu, &self.look_layout, sampler, &self.textures.sampler, views);
            self.looks.insert(id, (shown, bound));
        }
        let live: Vec<StrandsId> = scene.strands().map(|(id, _)| id).collect();
        self.lines.retain(|id, _| live.contains(id));
        for (id, strands) in scene.strands() {
            let moved = scene.strands_moved(strands);
            if self.lines.get(&id).is_some_and(|g| g.revision == strands.revision && (g.moved == moved || g.count == 0)) {
                continue;
            }
            let (bytes, count) = line_bytes(strands, &moved);
            let reuse = self.lines.remove(&id).and_then(|g| g.buffer).filter(|b| b.size() >= bytes.len() as u64);
            let buffer = match reuse {
                Some(b) if !bytes.is_empty() => {
                    gpu.queue().write_buffer(&b, 0, &bytes);
                    Some(b)
                }
                _ if !bytes.is_empty() => Some(data_buffer(gpu, "form3d-view strands", &bytes, wgpu::BufferUsages::VERTEX)),
                _ => None,
            };
            self.lines.insert(id, GpuLines { revision: strands.revision, moved, buffer, count });
        }
        self.hair.sync(gpu, scene);
        let meshes = &self.meshes;
        self.rigs.sync(gpu, scene, |id| meshes.get(&id).map(|g| (g.positions.clone(), g.normals.clone())));
    }

    /// The frg-toon outlines of every visible toon object for this view, as pixel-wide unlit strips: the welded
    /// topology is built once per mesh layout, the lines extracted from the object's current shape every frame
    /// (silhouettes depend on the eye) and lifted toward the viewer so the depth test keeps them.
    fn outlines(&mut self, gpu: &Gpu, scene: &Scene, camera: &Camera) {
        self.outline_ribbons.clear();
        self.topologies.retain(|id, _| scene.object(*id).is_some_and(|o| matches!(o.shading, Shading::Toon(_))));
        let view = if camera.orthographic { frg_toon::View::Orthographic { direction: camera.forward().to_array() } } else { frg_toon::View::Perspective { eye: camera.eye().to_array() } };
        for (id, object) in scene.objects().filter(|(_, o)| o.visible) {
            let Shading::Toon(toon) = &object.shading else { continue };
            if toon.outline_px <= 0.0 {
                continue;
            }
            let mesh = &object.mesh;
            let key = (mesh.positions.len(), mesh.indices.len());
            if self.topologies.get(&id).is_none_or(|t| (t.0, t.1) != key) {
                self.topologies.insert(id, (key.0, key.1, frg_toon::Topology::new(&mesh.positions, &mesh.indices, None)));
            }
            let Some((_, _, topo)) = self.topologies.get(&id) else { continue };
            let world: Vec<[f32; 3]> = object.positions().iter().map(|p| object.transform.transform_point3(Vec3::from(*p)).to_array()).collect();
            let params = frg_toon::OutlineParams { crease_deg: toon.crease_deg, boundaries: false, borders: false, ..Default::default() };
            let mut lines = topo.extract(&world, &view, &params);
            frg_toon::lift(&mut lines, &view, 0.0015 * camera.distance.max(0.01));
            let c = toon.outline.linear();
            let mut buffers = RibbonBuffers::default();
            for l in &lines {
                let mut pts: Vec<Vec3> = l.points.iter().map(|p| Vec3::from(*p)).collect();
                pts.dedup_by(|a, b| a.distance_squared(*b) < 1e-14);
                if l.closed && pts.len() > 2 && pts.first() != pts.last() {
                    pts.push(pts[0]);
                }
                let mut start = 0;
                for k in 1..pts.len() {
                    let sharp = k + 1 < pts.len() && (pts[k] - pts[k - 1]).normalize_or_zero().dot((pts[k + 1] - pts[k]).normalize_or_zero()) < OUTLINE_CORNER_COS;
                    if sharp || k + 1 == pts.len() {
                        buffers.strip(&pts[start..=k], &|_| -toon.outline_px, &|_| [c[0], c[1], c[2], 1.0]);
                        start = k;
                    }
                }
            }
            if let Some(g) = ribbon_upload(gpu, &buffers) {
                self.outline_ribbons.push(g);
            }
        }
    }

    /// The directions toward the rig's key, fill and rim lights, in the world.
    fn rig(&self, camera: &Camera) -> [Vec3; 3] {
        let st = &self.style.studio;
        [st.key.direction, st.fill.direction, st.rim.direction].map(|d| {
            let d = Vec3::from(d).normalize_or_zero();
            if st.follow_camera { camera.right() * d.x + camera.up() * d.y + camera.back() * d.z } else { d }
        })
    }

    fn frame_bytes(&self, b: &mut Bytes, camera: &Camera, view_proj: Mat4, width: u32, height: u32, encode: bool) {
        b.0.clear();
        let s = &self.style;
        let st = &s.studio;
        let [key, fill, rim] = self.rig(camera).map(|d| d.extend(0.0));
        let eye = camera.eye();
        let rig = if self.studio.as_ref().is_some_and(|l| !l.keep_rig && !l.lights.is_empty()) { 0.0 } else { 1.0 };
        b.mat4(&view_proj)
            .vec4(eye.extend(1.0))
            .vec4(camera.forward().extend(0.0))
            .vec4(Vec4::new(width as f32, height as f32, if camera.orthographic { 1.0 } else { 0.0 }, if encode { 1.0 } else { 0.0 }))
            .vec4(key)
            .rgb(st.key.color.scaled(st.key.intensity * rig), 0.0)
            .vec4(fill)
            .rgb(st.fill.color.scaled(st.fill.intensity * rig), 0.0)
            .vec4(rim)
            .rgb(st.rim.color.scaled(st.rim.intensity * rig), 0.0)
            .rgb(st.sky.linear(), st.environment)
            .rgb(st.horizon.linear(), st.exposure)
            .rgb(st.ground.linear(), 0.0)
            .rgb(s.grid_minor.linear(), s.grid_spacing)
            .rgb(s.grid_major.linear(), s.grid_extent)
            .rgb(s.axis_x.linear(), 0.0)
            .rgb(s.axis_z.linear(), 0.0);
        let snap = (s.grid_spacing * s.grid_major_every).max(1e-4);
        let center = (camera.target / snap).round() * snap;
        b.vec4(Vec4::new(center.x, center.z, s.grid_opacity, s.grid_major_every));
        let (lights, flags) = self.studio.as_ref().map(|l| l.rows()).unwrap_or_default();
        b.vec4(Vec4::new((lights.len() / 4) as f32, (flags.len() / 3) as f32, if self.quality.reflections { 1.0 } else { 0.0 }, camera.distance / DEPTH_STEPS));
        for k in 0..16 {
            b.vec4(lights.get(k).copied().unwrap_or(Vec4::ZERO));
        }
        for k in 0..12 {
            b.vec4(flags.get(k).copied().unwrap_or(Vec4::ZERO));
        }
        b.pad_to(FRAME_BYTES as usize);
    }

    /// The visible objects' values, sent when they changed, and a draw for each: give the list back to `self.draws`
    /// when the frame is recorded, so it is not made anew.
    fn objects(&mut self, gpu: &Gpu, scene: &Scene, eye: Vec3) -> Vec<Draw> {
        let s = &self.style;
        let mut b = std::mem::take(&mut self.objects_scratch);
        b.0.clear();
        let mut draws = std::mem::take(&mut self.draws);
        draws.clear();
        for (id, object, (patch, run, m, textures)) in scene.objects().filter(|(_, o)| o.visible).flat_map(|(id, o)| worn(o).map(move |w| (id, o, w))) {
            let (highlight, amount, width) = if scene.is_selected(id) {
                (s.selection, 1.0, s.outline_px)
            } else if scene.hover() == Some(id) {
                (s.hover, 0.6, s.hover_outline_px)
            } else {
                (s.selection, 0.0, 0.0)
            };
            let (mode, rows) = look_rows(&object.shading);
            let offset = b.0.len();
            let set = textures.copied().unwrap_or_default();
            let bits = textures.map_or(0, |t| t.bits(mode != 4));
            let wear = wear(object, textures);
            let near = || object.mesh.indices.get(run.start as usize).and_then(|v| object.mesh.positions.get(*v as usize)).map_or(Vec3::ZERO, |p| Vec3::from(*p));
            let far = if wear.surface == Surface::Clear { object.transform.transform_point3(near()).distance(eye) } else { 0.0 };
            b.mat4(&object.transform)
                .mat4(&object.transform.inverse().transpose())
                .rgb(m.base_color.linear(), m.metallic)
                .vec4(Vec4::new(m.roughness, m.reflectance, width, m.uv_checker))
                .rgb(m.emissive.scaled(m.emissive_strength), 0.0)
                .rgb(highlight.linear(), amount)
                .u32(if object.pickable { id } else { 0 })
                .u32(mode)
                .u32(bits)
                .u32(0)
                .vec4(rows[0])
                .vec4(rows[1])
                .vec4(Vec4::new(set.normal_scale, set.alpha_cutoff.unwrap_or(0.0), set.clearcoat, 0.0))
                .pad_to(offset + self.object_stride as usize);
            draws.push(Draw { id, patch, from: run.start, to: run.end, offset: offset as u32, outline: amount > 0.0 && width > 0.0, wear, far });
        }
        if draws.len() > self.object_capacity {
            self.object_capacity = draws.len().next_power_of_two();
            self.object_buffer = buffer(gpu, "form3d-view objects", self.object_stride * self.object_capacity as u64, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);
            self.object_bind = bind(gpu, &self.object_layout, &self.object_buffer, OBJECT_BYTES);
            self.objects_sent.clear();
        }
        send(gpu, &self.object_buffer, &b.0, &mut self.objects_sent);
        self.objects_scratch = b;
        draws
    }

    /// Turns the shadows, the occlusion and the reflections on or off; all are off in a new viewport.
    pub fn set_quality(&mut self, q: Quality) {
        self.quality = q;
    }

    pub fn quality(&self) -> Quality {
        self.quality
    }

    /// Draws this share of every hair's fibres (0.05 to 1, 1 in a new viewport), each as much wider: for a view that
    /// moves on a slow machine. Nothing is sent again but the number.
    pub fn set_hair_share(&mut self, share: f32) {
        self.hair.set_share(share);
    }

    fn forget_passes(&mut self) {
        if let Some(s) = &mut self.shadows {
            s.forget();
        }
        if let Some(o) = &mut self.occlusion {
            o.forget();
        }
    }

    /// The direction toward the light that casts shadows, and whether it is the first studio light and not the rig.
    fn caster(&self, camera: &Camera) -> Option<(Vec3, bool)> {
        let st = &self.style.studio;
        if let Some(l) = self.studio.as_ref().filter(|l| !l.keep_rig).and_then(|l| l.lights.first()) {
            return (Vec3::from(l.position) - Vec3::from(l.target)).try_normalize().map(|d| (d, true));
        }
        let d = Vec3::from(st.key.direction);
        let d = if st.follow_camera { camera.right() * d.x + camera.up() * d.y + camera.back() * d.z } else { d };
        d.try_normalize().filter(|_| st.key.intensity > 0.0).map(|d| (d, false))
    }

    /// The box round everything that casts, each mesh's own box worked out once per shape.
    fn cast_bounds(&mut self, scene: &Scene) -> Option<Bounds> {
        let mut all: Option<Bounds> = None;
        for (id, o) in scene.objects().filter(|(_, o)| o.visible) {
            let own = if o.rig.is_some() {
                o.world_bounds()
            } else {
                match self.bounds.get(&id) {
                    Some((a, b, own)) if (*a, *b) == (o.revision, o.reshaped) => *own,
                    _ => {
                        let own = o.mesh.bounds();
                        self.bounds.insert(id, (o.revision, o.reshaped, own));
                        own
                    }
                }
                .map(|b| b.transformed(&o.transform))
            };
            all = match (all, own) {
                (Some(a), Some(b)) => Some(a.union(b)),
                (a, b) => a.or(b),
            };
        }
        match (all, self.hair.bounds(scene)) {
            (Some(a), Some(b)) => Some(a.union(b)),
            (a, b) => a.or(b),
        }
    }

    fn things(&self, scene: &Scene) -> Mark {
        let mut mark = Mark::new();
        for (id, o) in scene.objects().filter(|(_, o)| o.visible) {
            mark = mark.add(u64::from(id)).add(o.revision).add(o.reshaped).add(o.dressed).mat(&o.transform);
        }
        for (id, s) in scene.strands().filter(|(_, s)| s.visible && s.fibres.is_some()) {
            mark = mark.add(u64::from(id)).add(s.revision).mat(&scene.strands_moved(s));
        }
        mark
    }

    /// Makes ready what this frame's shadows, occlusion and reflections need, and says which of the first two must
    /// be drawn again.
    fn lighting(&mut self, gpu: &Gpu, scene: &Scene, camera: &Camera, view_proj: &Mat4, full: (u32, u32)) -> (bool, bool) {
        let q = self.quality;
        let aspect = full.0 as f32 / full.1 as f32;
        let mut fit: Option<(Fit, bool)> = None;
        if q.shadows {
            if let (Some((key, area)), Some(bounds)) = (self.caster(camera), self.cast_bounds(scene)) {
                fit = Some((shadow::fit(&bounds, camera, aspect, key, ShadowPass::size(q.shadow_size, gpu)), area));
            }
        }
        let mut changed = false;
        let size = ShadowPass::size(q.shadow_size, gpu);
        if q.shadows != self.shadows.is_some() || self.shadows.as_ref().is_some_and(|s| !s.fits(size)) {
            self.shadows = q.shadows.then(|| {
                ShadowPass::new(gpu, size, &CastParts { frame_layout: &self.frame_layout, frame_bytes: FRAME_BYTES, layout: &self.cast_layout, module: &self.mesh_module, whole: &layouts(false)[..1], cut: &cut_layouts() })
            });
            changed = true;
        }
        let occlusion = q.occlusion && (self.occlusion.is_some() || Occlusion::supported(gpu));
        if occlusion != self.occlusion.is_some() {
            self.occlusion = occlusion.then(|| {
                Occlusion::new(gpu, &OcclusionParts {
                    frame_layout: &self.frame_layout,
                    light_layout: &self.light.layout,
                    mesh_layout: &self.cast_layout,
                    mesh_module: &self.mesh_module,
                    mesh_buffers: &layouts(true),
                    module: module(gpu, "form3d-view occlusion", &[LIGHT, OCCLUSION]),
                })
            });
            changed = true;
        }
        if let Some(o) = &mut self.occlusion {
            changed |= o.resize(gpu, full);
        }
        if changed {
            let (s, o) = (self.shadows.as_ref(), self.occlusion.as_ref());
            self.light.rebind(gpu, LightViews { shadow: s.map(|s| &s.map), hair: s.map(|s| &s.hair), contact: s.map(|s| &s.touch), occlusion: o.and_then(|o| o.view()) });
        }
        let things = if q.shadows || q.occlusion { self.things(scene) } else { Mark::new() };
        let mut rows = LightRows { right: camera.right(), up: camera.up(), reflections: q.reflections, hair: self.hair.any(scene), dome: environment::dome(&self.style.studio), ..Default::default() };
        let tan = (camera.fov_y * 0.5).tan();
        let half = if camera.orthographic { tan * camera.distance } else { tan };
        rows.half = [half * aspect, half];
        rows.reach = 2.0 * camera.distance * tan * CREASE_SHARE;
        let mut redraw = (false, false);
        if let (Some((fit, area)), Some(pass)) = (&fit, &mut self.shadows) {
            (rows.shadow, rows.key, rows.range, rows.texel, rows.contact, rows.floor, rows.low) = (fit.view_proj, fit.key, fit.range, fit.texel, fit.contact, fit.floor, fit.low);
            (rows.on_rig, rows.on_area) = (!area, *area);
            redraw.0 = pass.prepare(gpu, fit, things);
        }
        if let Some(pass) = &mut self.occlusion {
            let size = pass.size();
            rows.occlusion = true;
            rows.occlusion_size = [size.0 as f32, size.1 as f32];
            rows.occlusion_scale = [size.0 as f32 / full.0 as f32, size.1 as f32 / full.1 as f32];
            redraw.1 = pass.prepare(things.mat(view_proj));
        }
        self.light.write(gpu, &rows);
        redraw
    }

    /// Makes the pipelines this frame's materials and floor need beyond the plain ones.
    fn ensure_worn(&mut self, gpu: &Gpu, format: wgpu::TextureFormat, samples: u32, draws: &[Draw]) {
        for d in draws.iter().filter(|d| d.wear != PLAIN) {
            let sides: &[Option<wgpu::Face>] = match d.wear {
                Wear { surface: Surface::Clear, hidden: None } => &[Some(wgpu::Face::Front), Some(wgpu::Face::Back)],
                Wear { hidden: None, .. } => &[None],
                Wear { hidden: Some(wgpu::Face::Front), .. } => &[Some(wgpu::Face::Front)],
                _ => &[Some(wgpu::Face::Back)],
            };
            for hidden in sides {
                let wear = Wear { surface: d.wear.surface, hidden: *hidden };
                if self.worn.contains_key(&(format, samples, wear)) {
                    continue;
                }
                let clear = wear.surface == Surface::Clear;
                let cut = wear.surface == Surface::Cut;
                let p = gpu.device().create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("form3d-view worn surface"),
                    layout: Some(&self.mesh_layout),
                    vertex: wgpu::VertexState { module: &self.mesh_module, entry_point: Some("vs_mesh"), compilation_options: Default::default(), buffers: &layouts(true) },
                    primitive: wgpu::PrimitiveState { cull_mode: *hidden, ..Default::default() },
                    depth_stencil: if clear { depth_state(false, wgpu::CompareFunction::LessEqual) } else { depth_state(true, wgpu::CompareFunction::Less) },
                    multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: cut && samples > 1 },
                    fragment: Some(wgpu::FragmentState {
                        module: &self.mesh_module,
                        entry_point: Some(if cut && samples > 1 { "fs_cutout" } else if cut { "fs_cutout_hard" } else { "fs_mesh" }),
                        compilation_options: Default::default(),
                        targets: &[Some(color_target(format, if clear { premultiplied() } else { None }))],
                    }),
                    multiview_mask: None,
                    cache: None,
                });
                self.worn.insert((format, samples, wear), p);
            }
        }
        if self.shadows.is_some() && !self.grounds.contains_key(&(format, samples)) {
            let layout = gpu.device().create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("form3d-view floor"), bind_group_layouts: &[Some(&self.frame_layout), None, None, Some(&self.light.layout)], immediate_size: 0 });
            let floor = module(gpu, "form3d-view floor", &[LIGHT, GROUND]);
            let p = pipeline(gpu, PipelineSpec {
                label: "form3d-view floor",
                layout: &layout,
                module: &floor,
                vs: "vs_ground",
                fs: "fs_ground",
                buffers: &[],
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                cull: None,
                depth: depth_state(false, wgpu::CompareFunction::LessEqual),
                target: color_target(format, premultiplied()),
                samples,
            });
            self.grounds.insert((format, samples), p);
        }
    }

    /// Draws the meshes of one kind of surface, changing pipeline only between materials that need another.
    fn draw_worn<'d>(&self, pass: &mut wgpu::RenderPass<'_>, draws: impl Iterator<Item = &'d Draw>, format: wgpu::TextureFormat, samples: u32, hidden: Option<Option<wgpu::Face>>) {
        let mut set = None;
        for d in draws {
            let wear = Wear { hidden: hidden.unwrap_or(d.wear.hidden), ..d.wear };
            if set != Some(wear) {
                let Some(p) = self.worn.get(&(format, samples, wear)) else { continue };
                pass.set_pipeline(p);
                set = Some(wear);
            }
            self.draw_mesh(pass, d, true);
        }
    }

    fn draw_mesh(&self, pass: &mut wgpu::RenderPass<'_>, draw: &Draw, with_uv: bool) -> bool {
        let Some(g) = self.meshes.get(&draw.id).filter(|g| draw.from < draw.to && draw.to as usize <= g.indices) else { return false };
        pass.set_bind_group(1, &self.object_bind, &[draw.offset]);
        pass.set_bind_group(2, self.looks.get(&(draw.id, draw.patch)).map_or(&self.look_default, |l| &l.1), &[]);
        pass.set_vertex_buffer(0, g.positions.slice(..));
        pass.set_vertex_buffer(1, g.normals.slice(..));
        if with_uv {
            pass.set_vertex_buffer(2, g.uvs.slice(..));
            pass.set_vertex_buffer(3, g.colors.slice(..));
            pass.set_vertex_buffer(4, g.params.slice(..));
        }
        pass.set_index_buffer(g.index.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(draw.from..draw.to, 0, 0..1);
        true
    }

    /// Records the frame into `encoder`, drawing into `target` (a `format` texture of `width` by `height`).
    #[allow(clippy::too_many_arguments)]
    pub fn encode(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, format: wgpu::TextureFormat, width: u32, height: u32, scene: &Scene, camera: &Camera) {
        self.timer.start();
        let (width, height) = (width.max(1), height.max(1));
        let samples = self.samples_for(gpu, format);
        self.ensure_pipelines(gpu, format, samples);
        self.ensure_targets(gpu, width, height, format, samples);
        self.sync(gpu, scene);
        self.hair.light(gpu, scene, self.rig(camera));
        self.outlines(gpu, scene, camera);
        let view_proj = camera.view_projection(width as f32 / height as f32);
        let mut frame = std::mem::take(&mut self.frame_scratch);
        self.frame_bytes(&mut frame, camera, view_proj, width, height, !format.is_srgb());
        send(gpu, &self.frame_buffer, &frame.0, &mut self.frame_sent);
        self.frame_scratch = frame;
        let mut draws = self.objects(gpu, scene, camera.eye());
        let (shadows, occlusion) = self.lighting(gpu, scene, camera, &view_proj, (width, height));
        self.ensure_worn(gpu, format, samples, &draws);
        self.rigs.encode(encoder, self.timer.first());
        if let Some(s) = self.shadows.as_ref().filter(|_| shadows) {
            s.encode(
                encoder,
                |pass, cast| {
                    for d in draws.iter().filter(|d| (d.wear.surface != Surface::Solid) == (cast == Cast::Cut)) {
                        self.draw_mesh(pass, d, true);
                    }
                },
                |pass| self.hair.cast(pass, scene),
            );
        }
        if let Some(o) = self.occlusion.as_ref().filter(|_| occlusion) {
            o.encode(encoder, &self.frame_bind, &self.light.bind, |pass, hidden| {
                for d in draws.iter().filter(|d| d.wear.surface != Surface::Clear && (d.wear.hidden == Some(wgpu::Face::Back)) == hidden) {
                    self.draw_mesh(pass, d, true);
                }
            });
        }
        draws.sort_by(|a, b| b.far.total_cmp(&a.far));
        let (Some(pipes), Some(targets)) = (self.pipelines.get(&(format, samples)), self.targets.as_ref()) else { return };
        let bg = if format.is_srgb() { self.style.background.linear() } else { self.style.background.0 };
        let a = self.style.background_alpha.clamp(0.0, 1.0) as f64;
        let clear = wgpu::Color { r: bg[0] as f64 * a, g: bg[1] as f64 * a, b: bg[2] as f64 * a, a };
        let (view, resolve) = match &targets.color {
            Some(msaa) => (msaa, Some(target)),
            None => (target, None),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("form3d-view frame"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: resolve,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: if resolve.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store } },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            timestamp_writes: self.timer.last(),
            ..Default::default()
        });
        pass.set_bind_group(0, &self.frame_bind, &[]);
        pass.set_bind_group(3, &self.light.bind, &[]);
        pass.set_pipeline(&pipes.mesh);
        for d in draws.iter().filter(|d| d.wear == PLAIN) {
            self.draw_mesh(&mut pass, d, true);
        }
        self.draw_worn(&mut pass, draws.iter().filter(|d| d.wear != PLAIN && d.wear.surface != Surface::Clear), format, samples, None);
        pass.set_pipeline(&pipes.outline);
        for d in draws.iter().filter(|d| d.outline) {
            self.draw_mesh(&mut pass, d, false);
        }
        pass.set_pipeline(&pipes.lines);
        for (id, _) in scene.strands().filter(|(_, s)| s.visible) {
            if let Some(GpuLines { buffer: Some(b), count, .. }) = self.lines.get(&id) {
                pass.set_vertex_buffer(0, b.slice(..));
                pass.draw(0..*count, 0..1);
            }
        }
        pass.set_pipeline(&pipes.ribbons);
        for g in &self.outline_ribbons {
            pass.set_vertex_buffer(0, g.vertices.slice(..));
            pass.set_index_buffer(g.index.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..g.count, 0, 0..1);
        }
        if self.style.show_grid {
            pass.set_pipeline(&pipes.grid);
            pass.draw(0..6, 0..1);
        }
        if let Some(floor) = self.grounds.get(&(format, samples)).filter(|_| self.shadows.is_some() && seen_from_above(camera)) {
            pass.set_pipeline(floor);
            pass.draw(0..4, 0..1);
        }
        for d in draws.iter().filter(|d| d.wear.surface == Surface::Clear) {
            let sides: &[Option<wgpu::Face>] = if d.wear.hidden.is_none() { &[Some(wgpu::Face::Front), Some(wgpu::Face::Back)] } else { &[d.wear.hidden] };
            for hidden in sides {
                self.draw_worn(&mut pass, std::iter::once(d), format, samples, Some(*hidden));
            }
        }
        pass.set_bind_group(3, &self.light.bind, &[]);
        self.hair.draw(&mut pass, scene, format, samples, camera.eye());
        drop(pass);
        let (triangles, count) = self.tally(scene, &draws);
        self.timer.finish(encoder, triangles, count);
        self.draws = draws;
    }

    fn tally(&self, scene: &Scene, draws: &[Draw]) -> (u64, u32) {
        let meshes = draws.iter().map(|d| (u64::from(d.to - d.from) / 3, 1 + u64::from(d.outline)));
        let (mut triangles, mut count) = self.hair.tally(scene);
        for (t, times) in meshes.chain(self.outline_ribbons.iter().map(|g| (u64::from(g.count / 3), 1))) {
            triangles += t * times;
            count += times as u32;
        }
        (triangles, count)
    }

    /// What the last frame cost to send and to draw, and how much was in it.
    pub fn timings(&self) -> FrameTimings {
        self.timer.timings()
    }

    /// Poses rigged meshes on the CPU even where the GPU can, as on an adapter without compute: for a driver that
    /// gets it wrong, and for checks.
    pub fn set_rig_on_cpu(&mut self, on: bool) {
        self.rigs.keep_on_cpu(on);
    }

    /// Whether rigged meshes are posed by the GPU here.
    pub fn rigs_on_gpu(&self) -> bool {
        self.rigs.on_gpu()
    }

    /// An object's positions as the GPU draws them, read back. It waits for the GPU: for checks, not for frames.
    pub fn drawn_positions(&mut self, gpu: &Gpu, scene: &Scene, id: ObjectId) -> Result<Vec<[f32; 3]>> {
        self.sync(gpu, scene);
        let Some(g) = self.meshes.get(&id).filter(|g| g.vertices > 0) else { return Err(Error::Scene(format!("object {id} is not drawn"))) };
        let out = buffer(gpu, "form3d-view positions readback", g.positions.size(), wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
        let mut encoder = gpu.device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("form3d-view positions") });
        self.rigs.encode(&mut encoder, None);
        encoder.copy_buffer_to_buffer(&g.positions, 0, &out, 0, g.positions.size());
        gpu.queue().submit([encoder.finish()]);
        let bytes = read_back(gpu, &out)?;
        Ok(bytes.as_chunks::<12>().0.iter().map(|v| [0, 4, 8].map(|k| f32::from_le_bytes([v[k], v[k + 1], v[k + 2], v[k + 3]]))).collect())
    }

    /// Draws into any texture view the app owns and submits.
    #[allow(clippy::too_many_arguments)]
    pub fn render_view(&mut self, gpu: &Gpu, target: &wgpu::TextureView, format: wgpu::TextureFormat, width: u32, height: u32, scene: &Scene, camera: &Camera) {
        let mut encoder = gpu.device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("form3d-view") });
        self.encode(gpu, &mut encoder, target, format, width, height, scene, camera);
        gpu.queue().submit([encoder.finish()]);
        self.timer.stop();
    }

    /// Draws a frame into the window surface and presents it. False when no frame was shown (the window is hidden,
    /// or the surface was out of date and has been configured again for the next frame).
    pub fn render_surface(&mut self, gpu: &Gpu, surface: &WindowSurface, scene: &Scene, camera: &Camera) -> Result<bool> {
        let frame = match surface.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => return Ok(false),
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                surface.reconfigure(gpu);
                return Ok(false);
            }
            other => return Err(Error::Surface(format!("{other:?}"))),
        };
        let view = frame.texture.create_view(&Default::default());
        let (w, h) = surface.size();
        self.render_view(gpu, &view, surface.format(), w, h, scene, camera);
        gpu.queue().present(frame);
        Ok(true)
    }

    /// Draws a frame offscreen and reads it back as RGBA, for a shell that hands frames to its web view.
    pub fn render_rgba(&mut self, gpu: &Gpu, scene: &Scene, camera: &Camera, width: u32, height: u32) -> Result<Frame> {
        let (width, height) = (width.max(1), height.max(1));
        let row = (width * 4).next_multiple_of(ROW_ALIGN);
        if self.offscreen.as_ref().is_none_or(|o| o.size != (width, height)) {
            let t = texture(gpu, "form3d-view offscreen", (width, height), OFFSCREEN, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
            self.offscreen = Some(Offscreen {
                size: (width, height),
                view: t.create_view(&Default::default()),
                texture: t,
                readback: buffer(gpu, "form3d-view readback", row as u64 * height as u64, wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
            });
        }
        let Some(off) = self.offscreen.take() else { return Err(Error::Readback("no offscreen target".into())) };
        let mut encoder = gpu.device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("form3d-view offscreen") });
        self.encode(gpu, &mut encoder, &off.view, OFFSCREEN, width, height, scene, camera);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &off.texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &off.readback, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(height) } },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        gpu.queue().submit([encoder.finish()]);
        self.timer.stop();
        let read = read_back(gpu, &off.readback);
        let out = read.map(|bytes| {
            let mut rgba = Vec::with_capacity((width * height * 4) as usize);
            for y in 0..height as usize {
                let start = y * row as usize;
                rgba.extend_from_slice(&bytes[start..start + width as usize * 4]);
            }
            Frame { width, height, rgba }
        });
        self.offscreen = Some(off);
        out
    }

    /// The object and triangle under pixel `(x, y)` of a `width` by `height` view, origin top left, from a
    /// one-pixel depth pass; None over empty space or an object that is not pickable.
    #[allow(clippy::too_many_arguments)]
    pub fn pick(&mut self, gpu: &Gpu, scene: &Scene, camera: &Camera, x: f32, y: f32, width: u32, height: u32) -> Result<Option<Pick>> {
        let (w, h) = (width.max(1) as f32, height.max(1) as f32);
        if !(0.0..w).contains(&x) || !(0.0..h).contains(&y) {
            return Ok(None);
        }
        self.sync(gpu, scene);
        let view_proj = pick_matrix(x, y, w, h) * camera.view_projection(w / h);
        let mut frame = std::mem::take(&mut self.frame_scratch);
        self.frame_bytes(&mut frame, camera, view_proj, width, height, false);
        gpu.queue().write_buffer(&self.pick_frame_buffer, 0, &frame.0);
        self.frame_scratch = frame;
        let draws = self.objects(gpu, scene, camera.eye());
        let mut encoder = gpu.device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("form3d-view pick") });
        self.rigs.encode(&mut encoder, None);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("form3d-view pick"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.pick_target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.pick_target.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.pick_frame_bind, &[]);
            pass.set_pipeline(&self.pick_pipeline);
            for d in &draws {
                self.draw_mesh(&mut pass, d, true);
            }
        }
        self.draws = draws;
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &self.pick_target.texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &self.pick_target.readback, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ROW_ALIGN), rows_per_image: Some(1) } },
            wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );
        gpu.queue().submit([encoder.finish()]);
        let bytes = read_back(gpu, &self.pick_target.readback)?;
        let id = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let distance = f32::from_bits(u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]));
        let Some(object) = scene.object(id).filter(|_| id != 0 && distance.is_finite()) else { return Ok(None) };
        let ray = camera.ray(x + 0.5, y + 0.5, w, h);
        let Some(triangle) = pick::triangle(object.positions(), &object.mesh.indices, &object.transform, &ray, distance) else { return Ok(None) };
        let position = (ray.origin + ray.direction * distance).to_array();
        Ok(Some(Pick { object: id, triangle, position, distance }))
    }

    /// Drops the GPU copies and targets; the next frame rebuilds what it needs.
    pub fn release(&mut self) {
        self.meshes.clear();
        self.lines.clear();
        self.hair.clear();
        self.rigs.clear();
        self.looks.clear();
        self.textures.clear();
        self.shadows = None;
        self.occlusion = None;
        self.targets = None;
        self.offscreen = None;
    }
}

fn read_back(gpu: &Gpu, buffer: &wgpu::Buffer) -> Result<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    buffer.map_async(wgpu::MapMode::Read, .., move |r| {
        let _ = tx.send(r);
    });
    gpu.wait()?;
    match rx.recv() {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(Error::Readback(e.to_string())),
        Err(e) => return Err(Error::Readback(e.to_string())),
    }
    let bytes = buffer.get_mapped_range(..).map_err(|e| Error::Readback(format!("{e:?}")))?.to_vec();
    buffer.unmap();
    Ok(bytes)
}
