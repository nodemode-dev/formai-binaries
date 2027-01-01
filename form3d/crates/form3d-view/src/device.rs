use std::future::Future;
use std::task::{Context, Poll, Waker};

use crate::{Error, Result};

/// Runs a future to completion on this thread. wgpu's native adapter, device and readback futures are ready as
/// soon as the device is polled, so no executor is needed.
pub fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return out;
        }
        std::thread::yield_now();
    }
}

/// How to choose the adapter.
#[derive(Clone, Debug)]
pub struct GpuOptions {
    /// Backends to search; None reads `WGPU_BACKEND` and otherwise searches every native backend.
    pub backends: Option<wgpu::Backends>,
    pub power: wgpu::PowerPreference,
    /// Accept a software adapter (llvmpipe, WARP, SwiftShader) when nothing else is there.
    pub allow_software: bool,
}

impl Default for GpuOptions {
    fn default() -> Self {
        GpuOptions { backends: None, power: wgpu::PowerPreference::HighPerformance, allow_software: true }
    }
}

/// The adapter that was opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterSummary {
    pub name: String,
    pub backend: String,
    pub device_type: String,
    pub driver: String,
    pub software: bool,
}

const RIG_BUFFERS: u32 = 4;

/// The small limits every adapter has, with compute's added where the adapter can run the rig pass.
fn limits(adapter: &wgpu::Adapter) -> wgpu::Limits {
    let (has, small) = (adapter.limits(), wgpu::Limits::downlevel_defaults());
    let base = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(has.clone());
    let can = adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS);
    if !can || has.max_storage_buffers_per_shader_stage < RIG_BUFFERS || has.max_compute_workgroups_per_dimension == 0 || has.max_compute_invocations_per_workgroup.min(has.max_compute_workgroup_size_x) < 64 {
        return base;
    }
    wgpu::Limits {
        max_storage_buffers_per_shader_stage: RIG_BUFFERS,
        max_storage_buffer_binding_size: has.max_storage_buffer_binding_size,
        max_buffer_size: base.max_buffer_size.max(has.max_buffer_size.min(1 << 30)),
        max_compute_workgroup_storage_size: small.max_compute_workgroup_storage_size.min(has.max_compute_workgroup_storage_size),
        max_compute_invocations_per_workgroup: small.max_compute_invocations_per_workgroup.min(has.max_compute_invocations_per_workgroup),
        max_compute_workgroup_size_x: small.max_compute_workgroup_size_x.min(has.max_compute_workgroup_size_x),
        max_compute_workgroup_size_y: small.max_compute_workgroup_size_y.min(has.max_compute_workgroup_size_y),
        max_compute_workgroup_size_z: small.max_compute_workgroup_size_z.min(has.max_compute_workgroup_size_z),
        max_compute_workgroups_per_dimension: small.max_compute_workgroups_per_dimension.min(has.max_compute_workgroups_per_dimension),
        ..base
    }
}

/// An open graphics device: the instance, the adapter, the device and its queue.
pub struct Gpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    summary: AdapterSummary,
}

impl Gpu {
    /// Opens the best adapter. Pass the window's display handle when the viewport presents to a window on
    /// OpenGL (Wayland needs it); offscreen rendering needs none.
    pub async fn request(options: &GpuOptions, display: Option<Box<dyn wgpu::wgt::WgpuHasDisplayHandle>>) -> Result<Gpu> {
        let mut desc = match display {
            Some(d) => wgpu::InstanceDescriptor::new_with_display_handle_from_env(d),
            None => wgpu::InstanceDescriptor::new_without_display_handle_from_env(),
        };
        if let Some(b) = options.backends {
            desc.backends = b;
        }
        let instance = wgpu::Instance::new(desc);
        let mut tried = Vec::new();
        let mut found = None;
        for fallback in [false, true] {
            let ask = wgpu::RequestAdapterOptions { power_preference: options.power, force_fallback_adapter: fallback, compatible_surface: None, apply_limit_buckets: false };
            match instance.request_adapter(&ask).await {
                Ok(a) => {
                    found = Some(a);
                    break;
                }
                Err(e) => tried.push(e.to_string()),
            }
        }
        let adapter = found.ok_or_else(|| Error::NoAdapter(tried.join("; ")))?;
        let info = adapter.get_info();
        let software = info.device_type == wgpu::DeviceType::Cpu;
        if software && !options.allow_software {
            return Err(Error::NoAdapter(format!("{} is a software adapter", info.name)));
        }
        let summary = AdapterSummary {
            name: info.name.clone(),
            backend: format!("{:?}", info.backend),
            device_type: format!("{:?}", info.device_type),
            driver: [info.driver.as_str(), info.driver_info.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" "),
            software,
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("form3d-view"),
                required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
                required_limits: limits(&adapter),
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                memory_hints: wgpu::MemoryHints::Performance,
                trace: wgpu::Trace::Off,
            })
            .await
            .map_err(|e| Error::Device(e.to_string()))?;
        Ok(Gpu { instance, adapter, device, queue, summary })
    }

    /// `request`, blocking. Native only.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(options: &GpuOptions) -> Result<Gpu> {
        block_on(Gpu::request(options, None))
    }

    pub fn instance(&self) -> &wgpu::Instance {
        &self.instance
    }

    pub fn adapter(&self) -> &wgpu::Adapter {
        &self.adapter
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub fn summary(&self) -> &AdapterSummary {
        &self.summary
    }

    /// Whether compute passes can run here with the storage buffers the rig pass binds.
    pub fn compute(&self) -> bool {
        self.device.limits().max_storage_buffers_per_shader_stage >= RIG_BUFFERS
    }

    pub(crate) fn wait(&self) -> Result<()> {
        self.device.poll(wgpu::PollType::wait_indefinitely()).map(|_| ()).map_err(|e| Error::Readback(e.to_string()))
    }
}
