use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::bytes::Bytes;
use crate::camera::Camera;
use crate::device::Gpu;
use crate::light::Mark;
use crate::mesh::Bounds;

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const TOUCH: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
const TOUCH_SIZE: u32 = 256;
const AROUND_VIEW: f32 = 1.8;
const LOWEST: f32 = 0.1;
const FRAME_AREA: usize = 64 + 17 * 16;

/// Where the shadow map looks from and what it covers: the visible things, narrowed to what the camera is turned to,
/// so a close view of a face gets the whole map.
#[derive(Clone, Copy)]
pub(crate) struct Fit {
    pub view_proj: Mat4,
    pub key: Vec3,
    pub range: f32,
    pub texel: f32,
    pub below: Mat4,
    pub contact: Vec4,
    pub floor: f32,
    /// The height of the floor: under what stands below zero, such as a podium whose top is at zero.
    pub low: f32,
}

fn along(key: Vec3, centre: Vec2, half: f32, near: f32, far: f32) -> Mat4 {
    let (r, u) = axes(key);
    let depth = near - far;
    Mat4::from_cols(
        Vec4::new(r.x / half, u.x / half, -key.x / depth, 0.0),
        Vec4::new(r.y / half, u.y / half, -key.y / depth, 0.0),
        Vec4::new(r.z / half, u.z / half, -key.z / depth, 0.0),
        Vec4::new(-centre.x / half, -centre.y / half, near / depth, 1.0),
    )
}

fn axes(key: Vec3) -> (Vec3, Vec3) {
    let r = Vec3::Y.cross(key).try_normalize().unwrap_or(Vec3::X);
    (r, key.cross(r))
}

fn overlap(lo: f32, hi: f32, at: f32, reach: f32) -> (f32, f32) {
    let (a, b) = (lo.max(at - reach), hi.min(at + reach));
    if a < b { (a, b) } else { (lo, hi) }
}

/// The spans of `a` and `b` narrowed to `reach` round `at`, as a square's centre and half width.
fn square(a: (f32, f32), b: (f32, f32), at: Vec2, reach: f32) -> (Vec2, f32) {
    let (a, b) = (overlap(a.0, a.1, at.x, reach), overlap(b.0, b.1, at.y, reach));
    (Vec2::new(a.0 + a.1, b.0 + b.1) * 0.5, ((a.1 - a.0).max(b.1 - b.0) * 0.5).max(1e-3))
}

pub(crate) fn fit(bounds: &Bounds, camera: &Camera, aspect: f32, key: Vec3, size: u32) -> Fit {
    let (r, u) = axes(key);
    let half = (bounds.max - bounds.min) * 0.5;
    let centre = bounds.center();
    let span = |d: Vec3| {
        let (m, h) = (centre.dot(d), half.dot(d.abs()));
        (m - h, m + h)
    };
    let tall = camera.distance * (camera.fov_y * 0.5).tan();
    let floor = 1.0 - ((camera.target.y - tall) / (0.5 * tall)).clamp(0.0, 1.0);
    let seen = (tall * aspect.max(1.0) * AROUND_VIEW).max(bounds.max.y * 1.1 * floor);
    let (at, reach) = square(span(r), span(u), Vec2::new(camera.target.dot(r), camera.target.dot(u)), seen);
    let reach = reach * 1.04;
    let texel = 2.0 * reach / size as f32;
    let at = (at / texel).round() * texel;
    let (far, near) = span(key);
    let pad = (near - far) * 0.01 + 1e-3;
    let tall = (bounds.max.y.max(0.0) * 0.1).clamp(1e-3, 0.5);
    let (spot, wide) = square((bounds.min.x, bounds.max.x), (bounds.min.z, bounds.max.z), Vec2::new(camera.target.x, camera.target.z), seen);
    let wide = wide + tall;
    let deep = 0.5 * tall;
    let low = bounds.min.y.clamp(-LOWEST, 0.0);
    let below = Mat4::from_cols(
        Vec4::new(1.0 / wide, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 1.0 / (tall + deep), 0.0),
        Vec4::new(0.0, 1.0 / wide, 0.0, 0.0),
        Vec4::new(-spot.x / wide, -spot.y / wide, (deep - low) / (tall + deep), 1.0),
    );
    Fit {
        view_proj: along(key, at, reach, near + pad, far - pad),
        key,
        range: near - far + 2.0 * pad,
        texel,
        below,
        contact: Vec4::new(spot.x, spot.y, wide, tall),
        floor: wide + 2.5 * (bounds.max.y.max(0.0)).min(4.0),
        low,
    }
}

/// Which of a pass's two ways an object is drawn: whole, or with its picture's alpha cut out.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cast {
    Whole,
    Cut,
}

/// The key light's depth map of the meshes, a second one of the hair at half its width, and a small picture from
/// under the floor of how near things are to it.
pub(crate) struct ShadowPass {
    size: u32,
    pub map: wgpu::TextureView,
    pub hair: wgpu::TextureView,
    pub touch: wgpu::TextureView,
    frames: [(wgpu::Buffer, wgpu::BindGroup); 3],
    whole: wgpu::RenderPipeline,
    cut: wgpu::RenderPipeline,
    below: wgpu::RenderPipeline,
    drawn: Option<Mark>,
}

pub(crate) struct CastParts<'a> {
    pub frame_layout: &'a wgpu::BindGroupLayout,
    pub frame_bytes: u64,
    pub layout: &'a wgpu::PipelineLayout,
    pub module: &'a wgpu::ShaderModule,
    pub whole: &'a [Option<wgpu::VertexBufferLayout<'static>>],
    pub cut: &'a [Option<wgpu::VertexBufferLayout<'static>>],
}

fn map(gpu: &Gpu, label: &str, size: u32, format: wgpu::TextureFormat) -> wgpu::TextureView {
    let t = gpu.device().create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    t.create_view(&Default::default())
}

pub(crate) fn cast_depth() -> Option<wgpu::DepthStencilState> {
    Some(wgpu::DepthStencilState {
        format: DEPTH,
        depth_write_enabled: Some(true),
        depth_compare: Some(wgpu::CompareFunction::Less),
        stencil: Default::default(),
        bias: wgpu::DepthBiasState { constant: 2, slope_scale: 1.5, clamp: 0.0 },
    })
}

impl ShadowPass {
    pub fn size(asked: u32, gpu: &Gpu) -> u32 {
        asked.clamp(256, 4096).min(gpu.device().limits().max_texture_dimension_2d)
    }

    pub fn new(gpu: &Gpu, size: u32, parts: &CastParts) -> ShadowPass {
        let device = gpu.device();
        let frame = || {
            let b = device.create_buffer(&wgpu::BufferDescriptor { label: Some("form3d-view cast frame"), size: parts.frame_bytes, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("form3d-view cast frame"), layout: parts.frame_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: b.as_entire_binding() }] });
            (b, bind)
        };
        let darkest = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Max };
        let touch = [Some(wgpu::ColorTargetState { format: TOUCH, blend: Some(wgpu::BlendState { color: darkest, alpha: darkest }), write_mask: wgpu::ColorWrites::ALL })];
        let make = |vs: &str, fs: Option<&str>, buffers: &[Option<wgpu::VertexBufferLayout>], targets: &[Option<wgpu::ColorTargetState>], depth: Option<wgpu::DepthStencilState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("form3d-view cast"),
                layout: Some(parts.layout),
                vertex: wgpu::VertexState { module: parts.module, entry_point: Some(vs), compilation_options: Default::default(), buffers },
                primitive: Default::default(),
                depth_stencil: depth,
                multisample: Default::default(),
                fragment: fs.map(|f| wgpu::FragmentState { module: parts.module, entry_point: Some(f), compilation_options: Default::default(), targets }),
                multiview_mask: None,
                cache: None,
            })
        };
        ShadowPass {
            size,
            map: map(gpu, "form3d-view shadow", size, DEPTH),
            hair: map(gpu, "form3d-view hair shadow", size / 2, DEPTH),
            touch: map(gpu, "form3d-view touch", TOUCH_SIZE, TOUCH),
            frames: [frame(), frame(), frame()],
            whole: make("vs_cast", None, parts.whole, &[], cast_depth()),
            cut: make("vs_cast_cut", Some("fs_cast_cut"), parts.cut, &[], cast_depth()),
            below: make("vs_cast_cut", Some("fs_touch"), parts.cut, &touch, None),
            drawn: None,
        }
    }

    pub fn fits(&self, size: u32) -> bool {
        self.size == size
    }

    pub fn forget(&mut self) {
        self.drawn = None;
    }

    /// Takes the frame's casters and light; true when the maps must be drawn again.
    pub fn prepare(&mut self, gpu: &Gpu, fit: &Fit, things: Mark) -> bool {
        let mark = things.mat(&fit.view_proj).mat(&fit.below);
        if self.drawn == Some(mark) {
            return false;
        }
        self.drawn = Some(mark);
        let mut b = Bytes::default();
        for (k, (view_proj, size, toward)) in [(fit.view_proj, self.size, fit.key), (fit.view_proj, self.size / 2, fit.key), (fit.below, TOUCH_SIZE, Vec3::NEG_Y)].into_iter().enumerate() {
            b.0.clear();
            b.mat4(&view_proj).vec4(toward.extend(0.0)).vec4((-toward).extend(0.0)).vec4(Vec4::new(size as f32, size as f32, 1.0, 0.0)).pad_to(FRAME_AREA).vec4(Vec4::new(0.0, 0.0, fit.low, fit.contact.w));
            gpu.queue().write_buffer(&self.frames[k].0, 0, &b.0);
        }
        true
    }

    pub fn encode(&self, encoder: &mut wgpu::CommandEncoder, draw: impl Fn(&mut wgpu::RenderPass, Cast), hair: impl Fn(&mut wgpu::RenderPass)) {
        for (view, frame) in [(&self.map, 0), (&self.hair, 1)] {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("form3d-view shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.frames[frame].1, &[]);
            if frame == 1 {
                hair(&mut pass);
                continue;
            }
            pass.set_pipeline(&self.whole);
            draw(&mut pass, Cast::Whole);
            pass.set_pipeline(&self.cut);
            draw(&mut pass, Cast::Cut);
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("form3d-view touch"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &self.touch, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
            ..Default::default()
        });
        pass.set_bind_group(0, &self.frames[2].1, &[]);
        pass.set_pipeline(&self.below);
        draw(&mut pass, Cast::Whole);
        draw(&mut pass, Cast::Cut);
    }
}
