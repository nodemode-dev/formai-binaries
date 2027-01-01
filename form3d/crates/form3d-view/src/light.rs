use glam::{Mat4, Vec3, Vec4};

use crate::bytes::Bytes;
use crate::device::Gpu;

const LIGHT_BYTES: u64 = 64 + 10 * 16;

/// What a viewport draws beyond the plain studio look. Everything is off by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quality {
    /// Shadows from the key light, soft at their edges, cast by meshes and hair; on the floor too, with a darker
    /// patch where something touches it. Without the rig, the first studio light casts them.
    pub shadows: bool,
    /// The width of the shadow map in pixels (256 to 4096).
    pub shadow_size: u32,
    /// Darker creases and contacts, worked out from the picture's depth at half its size.
    pub occlusion: bool,
    /// Reflections of a studio built from the rig (its lights as panels, the sky, the floor).
    pub reflections: bool,
}

impl Default for Quality {
    fn default() -> Self {
        Quality { shadows: false, shadow_size: 2048, occlusion: false, reflections: false }
    }
}

impl Quality {
    /// Everything on.
    pub fn full() -> Quality {
        Quality { shadows: true, occlusion: true, reflections: true, ..Default::default() }
    }
}

/// The values the lighting shader reads beside the frame's.
#[derive(Clone, Copy, Default)]
pub(crate) struct LightRows {
    pub shadow: Mat4,
    pub key: Vec3,
    pub range: f32,
    pub on_rig: bool,
    pub on_area: bool,
    pub texel: f32,
    pub hair: bool,
    pub occlusion: bool,
    pub reflections: bool,
    pub occlusion_scale: [f32; 2],
    pub occlusion_size: [f32; 2],
    pub reach: f32,
    pub right: Vec3,
    pub up: Vec3,
    pub half: [f32; 2],
    pub contact: Vec4,
    pub floor: f32,
    pub low: f32,
    pub dome: [[f32; 3]; 3],
}

impl LightRows {
    fn bytes(&self, b: &mut Bytes) {
        let on = |x: bool| if x { 1.0 } else { 0.0 };
        b.mat4(&self.shadow)
            .vec4(self.key.extend(self.range))
            .vec4(Vec4::new(on(self.on_rig), on(self.on_area), self.texel, on(self.hair)))
            .vec4(Vec4::new(on(self.occlusion), on(self.reflections), self.occlusion_scale[0], self.occlusion_scale[1]))
            .vec4(self.right.extend(self.half[0]))
            .vec4(self.up.extend(self.half[1]))
            .vec4(Vec4::new(self.reach, self.low, self.occlusion_size[0], self.occlusion_size[1]))
            .vec4(self.contact)
            .rgb(self.dome[0], self.floor)
            .rgb(self.dome[1], 0.0)
            .rgb(self.dome[2], 0.0);
    }
}

/// The pictures the lighting shader reads; the blank ones stand in for what is switched off.
pub(crate) struct LightViews<'a> {
    pub shadow: Option<&'a wgpu::TextureView>,
    pub hair: Option<&'a wgpu::TextureView>,
    pub occlusion: Option<&'a wgpu::TextureView>,
    pub contact: Option<&'a wgpu::TextureView>,
}

pub(crate) struct LightSet {
    pub layout: wgpu::BindGroupLayout,
    pub bind: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    sent: Vec<u8>,
    scratch: Bytes,
    compare: wgpu::Sampler,
    smooth: wgpu::Sampler,
    blank_depth: wgpu::TextureView,
    blank: wgpu::TextureView,
}

pub(crate) fn sampled(binding: u32, sample_type: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None }
}

fn blank(gpu: &Gpu, format: wgpu::TextureFormat) -> wgpu::TextureView {
    let t = gpu.device().create_texture(&wgpu::TextureDescriptor {
        label: Some("form3d-view blank"),
        size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    t.create_view(&Default::default())
}

fn make(gpu: &Gpu, layout: &wgpu::BindGroupLayout, uniform: &wgpu::Buffer, samplers: [&wgpu::Sampler; 2], views: [&wgpu::TextureView; 4]) -> wgpu::BindGroup {
    let view = |binding: u32, v| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) };
    gpu.device().create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("form3d-view light"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
            view(1, views[0]),
            view(2, views[1]),
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(samplers[0]) },
            view(4, views[2]),
            view(5, views[3]),
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(samplers[1]) },
        ],
    })
}

impl LightSet {
    pub fn new(gpu: &Gpu) -> LightSet {
        let device = gpu.device();
        let sampler = |binding: u32, kind| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(kind), count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("form3d-view light"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: wgpu::BufferSize::new(LIGHT_BYTES) },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ..sampled(1, wgpu::TextureSampleType::Depth) },
                wgpu::BindGroupLayoutEntry { visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ..sampled(2, wgpu::TextureSampleType::Depth) },
                wgpu::BindGroupLayoutEntry { visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ..sampler(3, wgpu::SamplerBindingType::Comparison) },
                sampled(4, wgpu::TextureSampleType::Float { filterable: false }),
                sampled(5, wgpu::TextureSampleType::Float { filterable: true }),
                sampler(6, wgpu::SamplerBindingType::Filtering),
            ],
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor { label: Some("form3d-view light"), size: LIGHT_BYTES, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let linear = |compare| device.create_sampler(&wgpu::SamplerDescriptor { label: Some("form3d-view light"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, compare, ..Default::default() });
        let (compare, smooth) = (linear(Some(wgpu::CompareFunction::LessEqual)), linear(None));
        let (blank_depth, blank) = (blank(gpu, wgpu::TextureFormat::Depth32Float), blank(gpu, wgpu::TextureFormat::Rgba8Unorm));
        let bind = make(gpu, &layout, &uniform, [&compare, &smooth], [&blank_depth, &blank_depth, &blank, &blank]);
        LightSet { layout, bind, uniform, sent: Vec::new(), scratch: Bytes::default(), compare, smooth, blank_depth, blank }
    }

    pub fn rebind(&mut self, gpu: &Gpu, v: LightViews) {
        let views = [v.shadow.unwrap_or(&self.blank_depth), v.hair.unwrap_or(&self.blank_depth), v.occlusion.unwrap_or(&self.blank), v.contact.unwrap_or(&self.blank)];
        self.bind = make(gpu, &self.layout, &self.uniform, [&self.compare, &self.smooth], views);
    }

    pub fn write(&mut self, gpu: &Gpu, rows: &LightRows) {
        self.scratch.0.clear();
        rows.bytes(&mut self.scratch);
        send(gpu, &self.uniform, &self.scratch.0, &mut self.sent);
    }
}

/// Writes a buffer only when its bytes are not those last sent.
pub(crate) fn send(gpu: &Gpu, buffer: &wgpu::Buffer, bytes: &[u8], sent: &mut Vec<u8>) {
    if sent.as_slice() != bytes {
        gpu.queue().write_buffer(buffer, 0, bytes);
        sent.clear();
        sent.extend_from_slice(bytes);
    }
}

/// A running fingerprint of what a pass draws, to draw it again only when something in it changed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Mark(u64);

impl Mark {
    pub fn new() -> Mark {
        Mark(0xcbf2_9ce4_8422_2325)
    }

    pub fn add(mut self, x: u64) -> Mark {
        self.0 = (self.0 ^ x).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(23);
        self
    }

    pub fn mat(self, m: &Mat4) -> Mark {
        m.to_cols_array().iter().fold(self, |k, x| k.add(u64::from(x.to_bits())))
    }
}
