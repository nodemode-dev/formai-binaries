use wgpu::rwh::{RawDisplayHandle, RawWindowHandle};

use crate::device::Gpu;
use crate::{Error, Result};

/// A window's (or a native child view's) swap chain.
pub struct WindowSurface<'w> {
    pub(crate) surface: wgpu::Surface<'w>,
    pub(crate) config: wgpu::SurfaceConfiguration,
}

impl<'w> WindowSurface<'w> {
    /// From anything that gives a window and a display handle (an `Arc` of the window keeps it alive).
    pub fn new(gpu: &Gpu, target: impl Into<wgpu::SurfaceTarget<'w>>, width: u32, height: u32) -> Result<WindowSurface<'w>> {
        let surface = gpu.instance().create_surface(target).map_err(|e| Error::Surface(e.to_string()))?;
        WindowSurface::configure_new(gpu, surface, width, height)
    }

    /// From raw handles, for a shell that owns its windows (a Tauri window's native view).
    ///
    /// # Safety
    /// The handles must be valid and must stay valid until the surface is dropped.
    pub unsafe fn from_raw(gpu: &Gpu, display: Option<RawDisplayHandle>, window: RawWindowHandle, width: u32, height: u32) -> Result<WindowSurface<'static>> {
        let target = wgpu::SurfaceTargetUnsafe::RawHandle { raw_display_handle: display, raw_window_handle: window };
        let surface = unsafe { gpu.instance().create_surface_unsafe(target) }.map_err(|e| Error::Surface(e.to_string()))?;
        WindowSurface::configure_new(gpu, surface, width, height)
    }

    fn configure_new<'a>(gpu: &Gpu, surface: wgpu::Surface<'a>, width: u32, height: u32) -> Result<WindowSurface<'a>> {
        let caps = surface.get_capabilities(gpu.adapter());
        if caps.formats.is_empty() {
            return Err(Error::Surface(format!("{} cannot present to this window", gpu.summary().name)));
        }
        let mut config = surface
            .get_default_config(gpu.adapter(), width.max(1), height.max(1))
            .ok_or_else(|| Error::Surface("the surface offers no configuration".into()))?;
        if let Some(srgb) = caps.formats.iter().find(|f| f.is_srgb()) {
            config.format = *srgb;
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.alpha_mode = caps.alpha_modes.first().copied().unwrap_or(wgpu::CompositeAlphaMode::Auto);
        surface.configure(gpu.device(), &config);
        Ok(WindowSurface { surface, config })
    }

    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) {
        let (width, height) = (width.max(1), height.max(1));
        if (width, height) != (self.config.width, self.config.height) {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(gpu.device(), &self.config);
        }
    }

    pub(crate) fn reconfigure(&self, gpu: &Gpu) {
        self.surface.configure(gpu.device(), &self.config);
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }
}
