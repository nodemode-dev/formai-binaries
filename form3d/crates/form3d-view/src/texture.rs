use std::collections::HashMap;
use std::sync::Arc;

use crate::device::Gpu;
use crate::scene::Scene;
use crate::{Error, Result};

pub type TextureId = u32;

const MIPS: &str = include_str!("shaders/mips.wgsl");
const ANISOTROPY: u16 = 8;

/// A picture for `Scene::add_texture`: RGBA8, rows top to bottom. `srgb` is true for colour (base colour, emission)
/// and false for data (normals, metalness and roughness, occlusion).
#[derive(Clone, Debug, PartialEq)]
pub struct TextureData {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
    pub srgb: bool,
}

impl TextureData {
    pub(crate) fn check(&self) -> Result<()> {
        let bytes = self.width as usize * self.height as usize * 4;
        if bytes == 0 || self.rgba.len() != bytes {
            return Err(Error::Scene(format!("{} bytes for a picture of {} by {}", self.rgba.len(), self.width, self.height)));
        }
        Ok(())
    }
}

/// The pictures an object wears through its mesh's own texture coordinates, and how they are read, as glTF 2.0
/// means them: each multiplies the object's `Material` (base colour; roughness in green and metalness in blue;
/// emission, so the material must emit for the picture to show), the normal map has green toward the top row, the
/// occlusion is in red. Coordinates outside 0 to 1 repeat.
///
/// With `alpha_cutoff` or `blend` the picture's alpha times the vertex colour's alpha is the opacity; otherwise alpha
/// is ignored. Without `double_sided` the back faces are not drawn. `clearcoat` (0 to 1) is a thin smooth layer of
/// fluid or lacquer over everything else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextureSet {
    pub base: Option<TextureId>,
    pub normal: Option<TextureId>,
    pub metal_rough: Option<TextureId>,
    pub occlusion: Option<TextureId>,
    pub emissive: Option<TextureId>,
    /// The strength of the normal map: 1 as drawn, 0 flat.
    pub normal_scale: f32,
    pub alpha_cutoff: Option<f32>,
    pub blend: bool,
    pub double_sided: bool,
    pub clearcoat: f32,
}

impl Default for TextureSet {
    fn default() -> Self {
        TextureSet { base: None, normal: None, metal_rough: None, occlusion: None, emissive: None, normal_scale: 1.0, alpha_cutoff: None, blend: false, double_sided: false, clearcoat: 0.0 }
    }
}

pub(crate) const MAPS: usize = 5;
pub(crate) const CUTOFF: u32 = 1 << 5;
pub(crate) const BLEND: u32 = 1 << 6;

impl TextureSet {
    pub(crate) fn ids(&self) -> [Option<TextureId>; MAPS] {
        [self.base, self.normal, self.metal_rough, self.occlusion, self.emissive]
    }

    pub(crate) fn forget(&mut self, id: TextureId) {
        for slot in [&mut self.base, &mut self.normal, &mut self.metal_rough, &mut self.occlusion, &mut self.emissive] {
            if *slot == Some(id) {
                *slot = None;
            }
        }
    }

    /// The bits the shader reads: one per picture in the order of `ids`, then cutoff, then blend.
    pub(crate) fn bits(&self, maps: bool) -> u32 {
        let pictures = self.ids().iter().enumerate().filter(|(_, t)| maps && t.is_some()).fold(0, |b, (k, _)| b | 1 << k);
        pictures | if self.blend { BLEND } else if self.alpha_cutoff.is_some() { CUTOFF } else { 0 }
    }
}

/// The GPU copies of a scene's pictures, each uploaded once, its smaller copies made on the GPU.
pub(crate) struct Textures {
    pub sampler: wgpu::Sampler,
    layout: wgpu::BindGroupLayout,
    color: wgpu::RenderPipeline,
    data: wgpu::RenderPipeline,
    views: HashMap<TextureId, wgpu::TextureView>,
}

fn format(srgb: bool) -> wgpu::TextureFormat {
    if srgb { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm }
}

impl Textures {
    pub fn new(gpu: &Gpu) -> Textures {
        let device = gpu.device();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("form3d-view mips"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            }],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("form3d-view mips"), source: wgpu::ShaderSource::Wgsl(MIPS.into()) });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("form3d-view mips"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let make = |srgb: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("form3d-view mips"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_mip"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs_mip"), compilation_options: Default::default(), targets: &[Some(format(srgb).into())] }),
                multiview_mask: None,
                cache: None,
            })
        };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("form3d-view textures"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            anisotropy_clamp: ANISOTROPY,
            ..Default::default()
        });
        Textures { sampler, color: make(true), data: make(false), layout, views: HashMap::new() }
    }

    pub fn clear(&mut self) {
        self.views.clear();
    }

    pub fn view(&self, id: TextureId) -> Option<&wgpu::TextureView> {
        self.views.get(&id)
    }

    pub fn sync(&mut self, gpu: &Gpu, scene: &Scene) {
        self.views.retain(|id, _| scene.texture(*id).is_some());
        for (id, data) in scene.textures() {
            if !self.views.contains_key(&id) && !data.rgba.is_empty() {
                self.views.insert(id, self.upload(gpu, data));
            }
        }
    }

    fn upload(&self, gpu: &Gpu, data: &TextureData) -> wgpu::TextureView {
        let device = gpu.device();
        let most = device.limits().max_texture_dimension_2d;
        let mut size = (data.width, data.height);
        let mut smaller = None;
        while size.0 > most || size.1 > most {
            let (bytes, to) = crate::render::halved(smaller.as_deref().unwrap_or(&data.rgba), size, data.srgb);
            smaller = Some(bytes);
            size = to;
        }
        let levels = size.0.max(size.1).ilog2() + 1;
        let t = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("form3d-view texture"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: format(data.srgb),
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        gpu.queue().write_texture(
            wgpu::TexelCopyTextureInfo { texture: &t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            smaller.as_deref().unwrap_or(&data.rgba),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.0 * 4), rows_per_image: Some(size.1) },
            wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        );
        let level = |k: u32| t.create_view(&wgpu::TextureViewDescriptor { base_mip_level: k, mip_level_count: Some(1), ..Default::default() });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("form3d-view mips") });
        for k in 1..levels {
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("form3d-view mips"),
                layout: &self.layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&level(k - 1)) }],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("form3d-view mips"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &level(k), depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
            pass.set_pipeline(if data.srgb { &self.color } else { &self.data });
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue().submit([encoder.finish()]);
        t.create_view(&Default::default())
    }
}
