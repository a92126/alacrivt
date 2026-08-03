//! GBM surface wrapper.
//!
//! [`GbmSurface`] wraps a `gbm::Surface` which manages a queue of GPU buffers
//! for double-buffered rendering. The surface is used both as the EGL
//! rendering target (via `eglCreatePlatformWindowSurface`) and as the source
//! of DRM framebuffers for page flip.
//!
//! ## Buffer lifecycle
//!
//! 1. EGL renders into the back buffer (via OpenGL commands).
//! 2. `eglSwapBuffers` is called — EGL swaps front/back internally.
//! 3. `lock_front_buffer()` is called — returns the new front buffer.
//! 4. A DRM framebuffer is created from the buffer object.
//! 5. `page_flip()` is called on the DRM device to display the new buffer.
//! 6. After the page flip completes, `release_buffer()` is called.

use crate::error::{Error, Result};
use crate::kms::framebuffer::FramebufferInfo;
use crate::traits::GbmSurfaceOps;
use drm::buffer::Buffer as DrmBuffer;
use gbm::AsRaw;

/// Wrapper around a `gbm::Surface` for double-buffered rendering.
///
/// The surface owns its buffers and manages the swap chain. It must outlive
/// any framebuffers created from its buffers.
pub struct GbmSurface {
    /// The underlying GBM surface.
    surface: Option<gbm::Surface<()>>,
    /// Surface width in pixels.
    width: u32,
    /// Surface height in pixels.
    height: u32,
}

// SAFETY: gbm::Surface is Send + Sync (verified by gbm-rs test suite).
unsafe impl Send for GbmSurface {}
unsafe impl Sync for GbmSurface {}

impl GbmSurface {
    /// Create a new GBM surface wrapper.
    pub(crate) fn new(surface: gbm::Surface<()>, width: u32, height: u32) -> Result<Self> {
        Ok(GbmSurface { surface: Some(surface), width, height })
    }

    /// Returns the raw pointer to the underlying `gbm_surface`.
    ///
    /// This pointer is used by EGL's `eglCreatePlatformWindowSurface` to
    /// create an EGL window surface that renders into the GBM buffer.
    pub fn raw_surface_ptr(&self) -> *mut std::ffi::c_void {
        self.surface
            .as_ref()
            .map(|s| s.as_raw() as *mut std::ffi::c_void)
            .unwrap_or(std::ptr::null_mut())
    }

    /// Returns the surface dimensions.
    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Returns a reference to the inner `gbm::Surface`, if available.
    #[allow(dead_code)]
    pub(crate) fn inner(&self) -> Option<&gbm::Surface<()>> {
        self.surface.as_ref()
    }

    /// Lock the front buffer after `eglSwapBuffers`.
    ///
    /// Returns a `gbm::BufferObject` that can be used to create a DRM
    /// framebuffer for page flip.
    ///
    /// # Safety
    /// Must be called exactly once per swap.
    pub unsafe fn lock_front_buffer_raw(&self) -> Result<gbm::BufferObject<()>> {
        let surface = self
            .surface
            .as_ref()
            .ok_or_else(|| Error::InvalidState("GBM surface not initialized".into()))?;

        // SAFETY: caller guarantees this is called once per swap.
        unsafe {
            surface
                .lock_front_buffer()
                .map_err(|_| Error::InvalidState("Failed to lock front buffer".into()))
        }
    }
}

impl GbmSurfaceOps for GbmSurface {
    fn create_surface(&mut self, width: u32, height: u32) -> Result<()> {
        // No-op for concrete impl; surface is created in GbmDevice::create_surface.
        self.width = width;
        self.height = height;
        Ok(())
    }

    fn has_free_buffers(&self) -> bool {
        self.surface.as_ref().map(|s| s.has_free_buffers()).unwrap_or(false)
    }

    unsafe fn lock_front_buffer(&self) -> Result<FramebufferInfo> {
        let surface = self
            .surface
            .as_ref()
            .ok_or_else(|| Error::InvalidState("GBM surface not initialized".into()))?;

        // SAFETY: caller guarantees this is called once per swap.
        let buffer = unsafe {
            surface
                .lock_front_buffer()
                .map_err(|_| Error::InvalidState("Failed to lock front buffer".into()))?
        };

        // Use the `drm::buffer::Buffer` trait to access the buffer handle,
        // since the inherent gbm `handle()` returns an opaque union.
        let handle: u32 = DrmBuffer::handle(&buffer).into();
        let (w, h) = DrmBuffer::size(&buffer);

        Ok(FramebufferInfo { handle, width: w, height: h })
    }

    fn release_buffer(&self, _framebuffer: FramebufferInfo) {
        // Buffer release is handled by dropping the BufferObject.
    }

    fn raw_surface_ptr(&self) -> *mut std::ffi::c_void {
        GbmSurface::raw_surface_ptr(self)
    }

    fn raw_device_ptr(&self) -> *mut std::ffi::c_void {
        std::ptr::null_mut()
    }
}

impl Drop for GbmSurface {
    fn drop(&mut self) {
        if self.surface.take().is_some() {
            log::debug!("Destroyed GBM surface {}x{}", self.width, self.height);
        }
    }
}

impl std::fmt::Debug for GbmSurface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GbmSurface")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("has_surface", &self.surface.is_some())
            .finish()
    }
}
