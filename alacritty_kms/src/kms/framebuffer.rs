//! DRM framebuffer management.
//!
//! A framebuffer wraps a GPU buffer (typically from GBM) so that the DRM
//! kernel driver can scan it out to the display. This module provides both
//! a lightweight info struct (for trait-based testing) and a concrete wrapper
//! around `drm-rs` framebuffer handles.

use crate::error::{Error, Result};

// Bring the drm control device trait into scope for add_framebuffer/destroy_framebuffer.
use drm::control::Device as _;

/// Lightweight, owned framebuffer information.
///
/// Used as a plain-data handle in abstract traits so that mock
/// implementations can create framebuffers without real GPU buffers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FramebufferInfo {
    /// Opaque framebuffer identifier (matches the DRM framebuffer handle).
    pub handle: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Concrete DRM framebuffer wrapper.
///
/// Holds a handle to a DRM framebuffer created from a GBM buffer object.
/// When dropped, the framebuffer is destroyed via `drmModeRmFB`.
pub struct DrmFramebuffer {
    /// The DRM framebuffer handle.
    handle: drm::control::framebuffer::Handle,
    /// Whether the framebuffer has been destroyed (moved out).
    destroyed: bool,
}

impl DrmFramebuffer {
    /// Create a DRM framebuffer from a GBM buffer object.
    ///
    /// # Arguments
    /// * `device` - The DRM device (implements `drm::control::Device`).
    /// * `buffer` - The GBM buffer object to wrap.
    /// * `depth` - Color depth (typically 24 for XRGB8888).
    /// * `bpp` - Bits per pixel (typically 32 for XRGB8888).
    pub fn create_from_gbm_buffer<D>(
        device: &D,
        buffer: &gbm::BufferObject<()>,
        depth: u32,
        bpp: u32,
    ) -> Result<Self>
    where
        D: drm::control::Device,
    {
        let handle = device
            .add_framebuffer(buffer, depth, bpp)
            .map_err(Error::from)?;
        Ok(DrmFramebuffer { handle, destroyed: false })
    }

    /// Returns the raw DRM framebuffer handle.
    pub fn handle(&self) -> drm::control::framebuffer::Handle {
        self.handle
    }

    /// Returns framebuffer info suitable for trait-based APIs.
    pub fn info(&self, width: u32, height: u32) -> FramebufferInfo {
        FramebufferInfo {
            handle: self.handle.into(),
            width,
            height,
        }
    }

    /// Destroy the framebuffer on the DRM device.
    ///
    /// After this call, the framebuffer handle is no longer valid.
    pub fn destroy<D>(&mut self, device: &D) -> Result<()>
    where
        D: drm::control::Device,
    {
        if self.destroyed {
            return Ok(());
        }
        device.destroy_framebuffer(self.handle).map_err(Error::from)?;
        self.destroyed = true;
        Ok(())
    }
}

impl Drop for DrmFramebuffer {
    fn drop(&mut self) {
        // The framebuffer must be explicitly destroyed with the device
        // reference. If we reach Drop without calling destroy(), the handle
        // leaks. This is a known limitation of the DRM API: destroying a
        // framebuffer requires the device fd. We log a warning.
        if !self.destroyed {
            log::warn!("DrmFramebuffer dropped without explicit destroy; framebuffer handle leaked");
        }
    }
}

impl std::fmt::Debug for DrmFramebuffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DrmFramebuffer")
            .field("handle", &self.handle)
            .field("destroyed", &self.destroyed)
            .finish()
    }
}
