//! A GPU device without a window, for screenshots and tests.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum GpuError {
    #[error("no graphics adapter found: {0}")]
    Adapter(String),
    #[error("cannot open the graphics device: {0}")]
    Device(String),
    #[error("graphics readback failed: {0}")]
    Readback(String),
}

/// The same instance with the shader compiler that belongs to Windows, whatever the environment says.
/// Every instance of the program is made from this.
#[must_use]
pub fn with_windows_compiler(mut instance: wgpu::InstanceDescriptor) -> wgpu::InstanceDescriptor {
    instance.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::Fxc;
    instance
}

fn instance() -> wgpu::Instance {
    let from_env = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    wgpu::Instance::new(with_windows_compiler(from_env))
}

/// Device and queue opened without a surface.
pub struct GpuContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_name: String,
}

impl GpuContext {
    /// Opens the best adapter; falls back to a software adapter when there is none.
    /// `WGPU_BACKEND` can say which interface, as for the window.
    pub fn headless() -> Result<Self, GpuError> {
        let instance = instance();
        let adapter = adapter(&instance, false).or_else(|_| adapter(&instance, true))?;
        Self::open(&adapter)
    }

    /// Draws without a graphics card, as Windows does where there is none.
    pub fn software() -> Result<Self, GpuError> {
        Self::open(&adapter(&instance(), true)?)
    }

    fn open(adapter: &wgpu::Adapter) -> Result<Self, GpuError> {
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("frato headless"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| GpuError::Device(e.to_string()))?;
        Ok(Self {
            device,
            queue,
            adapter_name: adapter.get_info().name,
        })
    }
}

fn adapter(instance: &wgpu::Instance, software: bool) -> Result<wgpu::Adapter, GpuError> {
    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: software,
        ..Default::default()
    }))
    .map_err(|e| GpuError::Adapter(e.to_string()))
}
