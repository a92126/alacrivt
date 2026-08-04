//! GBM device wrapper.
//!
//! [`GbmDevice`] wraps a `gbm::Device` which is itself created from a DRM
//! file descriptor. The GBM device is used to:
//! - Allocate scanout-capable surfaces ([`crate::gbm::GbmSurface`])
//! - Provide a raw pointer for EGL display initialization
//!   (`eglGetPlatformDisplay(EGL_PLATFORM_GBM_KHR, gbm_device_ptr)`)

use crate::error::{Error, Result};
use gbm::AsRaw;
use std::os::unix::io::{AsFd, AsRawFd, OwnedFd};

/// Wrapper around a `gbm::Device` backed by an owned DRM file descriptor.
///
/// The GBM device is created from a DRM fd and must outlive any surfaces
/// created from it. This struct owns the fd to ensure proper lifetime
/// management.
pub struct GbmDevice {
    /// The underlying GBM device (wraps the DRM fd).
    device: Option<gbm::Device<OwnedFd>>,
}

impl GbmDevice {
    /// Create a GBM device from an owned DRM file descriptor.
    ///
    /// The fd must be an open DRM device (e.g. from `/dev/dri/card0`).
    /// GBM will use this fd to allocate GPU buffers via the driver.
    ///
    /// # Arguments
    /// * `fd` - An owned file descriptor to the DRM device.
    pub fn from_fd(fd: OwnedFd) -> Result<Self> {
        let device = gbm::Device::new(fd).map_err(|e| {
            log::error!("Failed to create GBM device: {e}");
            Error::GbmInitFailed(e.to_string())
        })?;

        log::info!(
            "Created GBM device (backend: {}, fd={})",
            device.backend_name(),
            device.as_fd().as_raw_fd()
        );

        Ok(GbmDevice { device: Some(device) })
    }

    /// Returns the raw pointer to the underlying `gbm_device` struct.
    ///
    /// This pointer is used by EGL's `eglGetPlatformDisplay` with
    /// `EGL_PLATFORM_GBM_KHR` to create an EGL display without X11/Wayland.
    ///
    /// Returns `null` if the device has been destroyed.
    pub fn raw_device_ptr(&self) -> *mut std::ffi::c_void {
        self.device
            .as_ref()
            .map(|d| d.as_raw() as *mut std::ffi::c_void)
            .unwrap_or(std::ptr::null_mut())
    }

    /// Returns the raw file descriptor of the underlying DRM device.
    pub fn raw_fd(&self) -> Option<i32> {
        self.device.as_ref().map(|d| d.as_fd().as_raw_fd())
    }

    /// Returns a reference to the inner `gbm::Device`, if available.
    #[allow(dead_code)]
    pub(crate) fn inner(&self) -> Option<&gbm::Device<OwnedFd>> {
        self.device.as_ref()
    }

    /// Create a GBM surface with the given dimensions.
    ///
    /// The surface is configured for scanout (display) and rendering (GPU
    /// drawing), using the XRGB8888 pixel format (32-bit color).
    ///
    /// # Arguments
    /// * `width` - Surface width in pixels.
    /// * `height` - Surface height in pixels.
    pub fn create_surface(&self, width: u32, height: u32) -> Result<super::GbmSurface> {
        self.create_surface_with_format(width, height, gbm::Format::Xrgb8888)
    }

    /// Create a GBM surface with an explicit pixel format.
    ///
    /// Some drivers (e.g. virtio-gpu) only support a limited set of formats.
    /// Callers can try several formats in order and use the first that works.
    ///
    /// # Arguments
    /// * `width` - Surface width in pixels.
    /// * `height` - Surface height in pixels.
    /// * `format` - The GBM pixel format (e.g. Xrgb8888, Argb8888).
    pub fn create_surface_with_format(
        &self,
        width: u32,
        height: u32,
        format: gbm::Format,
    ) -> Result<super::GbmSurface> {
        let device = self
            .device
            .as_ref()
            .ok_or_else(|| Error::InvalidState("GBM device not initialized".into()))?;

        let surface = device
            .create_surface::<()>(
                width,
                height,
                format,
                gbm::BufferObjectFlags::SCANOUT | gbm::BufferObjectFlags::RENDERING,
            )
            .map_err(|e| {
                log::error!(
                    "Failed to create GBM surface {}x{} ({:?}): {e}",
                    width,
                    height,
                    format
                );
                Error::GbmInitFailed(e.to_string())
            })?;

        log::debug!("Created GBM surface {}x{} ({:?})", width, height, format);

        super::GbmSurface::new(surface, width, height)
    }
}

impl Drop for GbmDevice {
    fn drop(&mut self) {
        if self.device.take().is_some() {
            log::debug!("Destroyed GBM device");
        }
    }
}

impl std::fmt::Debug for GbmDevice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GbmDevice").field("fd", &self.raw_fd()).finish()
    }
}
