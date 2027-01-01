use crate::device::Gpu;
use crate::light::{sampled, Mark};

pub(crate) const NEAR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const CLOSED: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

struct Sizes {
    full: (u32, u32),
    size: (u32, u32),
    near: wgpu::TextureView,
    depth: wgpu::TextureView,
    rough: wgpu::TextureView,
    smooth: wgpu::TextureView,
    near_bind: wgpu::BindGroup,
    rough_bind: wgpu::BindGroup,
}

/// Screen-space occlusion at half size: the normals and depth of the opaque meshes, how closed in each pixel is by
/// its neighbours within a small radius, and one pass that smooths the sampling pattern away without crossing edges.
pub(crate) struct Occlusion {
    layout: wgpu::BindGroupLayout,
    near: [wgpu::RenderPipeline; 2],
    closed: wgpu::RenderPipeline,
    smooth: wgpu::RenderPipeline,
    sizes: Option<Sizes>,
    drawn: Option<Mark>,
}

fn target(gpu: &Gpu, label: &str, size: (u32, u32), format: wgpu::TextureFormat) -> wgpu::TextureView {
    let t = gpu.device().create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    t.create_view(&Default::default())
}

pub(crate) struct OcclusionParts<'a> {
    pub frame_layout: &'a wgpu::BindGroupLayout,
    pub light_layout: &'a wgpu::BindGroupLayout,
    pub mesh_layout: &'a wgpu::PipelineLayout,
    pub mesh_module: &'a wgpu::ShaderModule,
    pub mesh_buffers: &'a [Option<wgpu::VertexBufferLayout<'static>>],
    pub module: wgpu::ShaderModule,
}

impl Occlusion {
    /// Whether the adapter can draw into the half-float pictures this needs.
    pub fn supported(gpu: &Gpu) -> bool {
        [NEAR, CLOSED].iter().all(|f| gpu.adapter().get_texture_format_features(*f).allowed_usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING))
    }

    pub fn new(gpu: &Gpu, parts: &OcclusionParts) -> Occlusion {
        let device = gpu.device();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("form3d-view occlusion"), entries: &[sampled(0, wgpu::TextureSampleType::Float { filterable: false })] });
        let screen = |label: &str, fs: &str, groups: &[Option<&wgpu::BindGroupLayout>]| {
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: groups, immediate_size: 0 });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &parts.module, entry_point: Some("vs_screen"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &parts.module, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(CLOSED.into())] }),
                multiview_mask: None,
                cache: None,
            })
        };
        let near = |cull: Option<wgpu::Face>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("form3d-view near"),
                layout: Some(parts.mesh_layout),
                vertex: wgpu::VertexState { module: parts.mesh_module, entry_point: Some("vs_mesh"), compilation_options: Default::default(), buffers: parts.mesh_buffers },
                primitive: wgpu::PrimitiveState { cull_mode: cull, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Less), stencil: Default::default(), bias: Default::default() }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: parts.mesh_module, entry_point: Some("fs_near"), compilation_options: Default::default(), targets: &[Some(NEAR.into())] }),
                multiview_mask: None,
                cache: None,
            })
        };
        Occlusion {
            closed: screen("form3d-view occlusion", "fs_occlusion", &[Some(parts.frame_layout), Some(&layout), None, Some(parts.light_layout)]),
            smooth: screen("form3d-view occlusion smooth", "fs_smooth", &[Some(parts.frame_layout), Some(&layout)]),
            near: [near(None), near(Some(wgpu::Face::Back))],
            layout,
            sizes: None,
            drawn: None,
        }
    }

    pub fn forget(&mut self) {
        self.drawn = None;
    }

    /// Makes the pictures for a frame of `full` pixels; true when they are new and must be bound again.
    pub fn resize(&mut self, gpu: &Gpu, full: (u32, u32)) -> bool {
        if self.sizes.as_ref().is_some_and(|s| s.full == full) {
            return false;
        }
        let size = (full.0.div_ceil(2), full.1.div_ceil(2));
        let bind = |view: &wgpu::TextureView| {
            gpu.device().create_bind_group(&wgpu::BindGroupDescriptor { label: Some("form3d-view occlusion"), layout: &self.layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }] })
        };
        let near = target(gpu, "form3d-view near", size, NEAR);
        let rough = target(gpu, "form3d-view occlusion rough", size, CLOSED);
        self.sizes = Some(Sizes { full, size, near_bind: bind(&near), rough_bind: bind(&rough), depth: target(gpu, "form3d-view near depth", size, DEPTH), smooth: target(gpu, "form3d-view occlusion", size, CLOSED), near, rough });
        self.drawn = None;
        true
    }

    pub fn view(&self) -> Option<&wgpu::TextureView> {
        self.sizes.as_ref().map(|s| &s.smooth)
    }

    pub fn size(&self) -> (u32, u32) {
        self.sizes.as_ref().map_or((1, 1), |s| s.size)
    }

    /// Takes the frame's meshes and camera; true when the pictures must be drawn again.
    pub fn prepare(&mut self, mark: Mark) -> bool {
        std::mem::replace(&mut self.drawn, Some(mark)) != Some(mark)
    }

    /// `draw` draws the opaque meshes: first those seen from both sides, then those whose backs are hidden.
    pub fn encode(&self, encoder: &mut wgpu::CommandEncoder, frame: &wgpu::BindGroup, light: &wgpu::BindGroup, draw: impl Fn(&mut wgpu::RenderPass, bool)) {
        let Some(s) = &self.sizes else { return };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("form3d-view near"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &s.near, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &s.depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }), stencil_ops: None }),
                ..Default::default()
            });
            pass.set_bind_group(0, frame, &[]);
            for (k, hidden) in [false, true].into_iter().enumerate() {
                pass.set_pipeline(&self.near[k]);
                draw(&mut pass, hidden);
            }
        }
        for (pipeline, source, view) in [(&self.closed, &s.near_bind, &s.rough), (&self.smooth, &s.rough_bind, &s.smooth)] {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("form3d-view occlusion"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, frame, &[]);
            pass.set_bind_group(1, source, &[]);
            if std::ptr::eq(pipeline, &self.closed) {
                pass.set_bind_group(3, light, &[]);
            }
            pass.draw(0..3, 0..1);
        }
    }
}
