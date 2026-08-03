//! Abstract traits for DRM/GBM device operations.
//!
//! These traits allow the KMS display logic to be tested without real
//! hardware. In production, concrete wrappers around `drm-rs` and `gbm-rs`
//! implement these traits. In tests, mock implementations return predefined
//! connector/CRTC data so that the selection and mode-setting logic can be
//! validated headlessly.

use crate::error::Result;
use crate::kms::{ConnectorInfo, CrtcInfo, DrmEvent, FramebufferInfo, ModeInfo};

/// Iterator yielding connector information.
pub trait ConnectorIter: Iterator<Item = ConnectorInfo> {}

/// Blanket implementation so any iterator of `ConnectorInfo` satisfies the
/// trait.
impl<I: Iterator<Item = ConnectorInfo>> ConnectorIter for I {}

/// Iterator yielding CRTC information.
pub trait CrtcIter: Iterator<Item = CrtcInfo> {}

impl<I: Iterator<Item = CrtcInfo>> CrtcIter for I {}

/// Iterator yielding DRM events.
pub trait DrmEventIter: Iterator<Item = DrmEvent> {}

impl<I: Iterator<Item = DrmEvent>> DrmEventIter for I {}

/// Abstract DRM device operations.
///
/// In production this is implemented by [`crate::kms::DrmDevice`], a wrapper
/// around `drm-rs`. In tests a mock implementation returns predetermined
/// connector and CRTC lists.
pub trait DrmDeviceOps {
    /// Open a DRM device at the given path and acquire master privileges.
    ///
    /// Returns an error if the file cannot be opened or master privileges
    /// cannot be acquired (requires root or a session manager).
    fn open(&mut self, path: &str) -> Result<()>;

    /// Acquire DRM master privileges on the already-open device.
    fn acquire_master(&self) -> Result<()>;

    /// Release DRM master privileges, allowing another process to take over.
    fn release_master(&self) -> Result<()>;

    /// Collect information about all connectors on the device.
    fn connectors(&self) -> Vec<ConnectorInfo>;

    /// Collect information about all CRTCs on the device.
    fn crtcs(&self) -> Vec<CrtcInfo>;

    /// Set the CRTC mode: bind a connector to a CRTC with the given mode
    /// and framebuffer.
    ///
    /// # Arguments
    /// * `crtc` - The CRTC to configure.
    /// * `connector` - The connector to bind.
    /// * `mode` - The display mode (resolution + refresh rate).
    /// * `framebuffer` - The framebuffer to scan out.
    fn set_mode(
        &mut self,
        crtc: CrtcInfo,
        connector: ConnectorInfo,
        mode: ModeInfo,
        framebuffer: FramebufferInfo,
    ) -> Result<()>;

    /// Submit a page flip request on the given CRTC.
    ///
    /// The flip is asynchronous: when the hardware finishes the flip at the
    /// next vertical blank, the kernel writes an event to the device fd. The
    /// application reads it via [`receive_events`](Self::receive_events).
    ///
    /// # Arguments
    /// * `crtc` - The CRTC to flip.
    /// * `framebuffer` - The new framebuffer to display.
    /// * `non_blocking` - If true, request a non-blocking (async) flip.
    fn page_flip(
        &mut self,
        crtc: CrtcInfo,
        framebuffer: FramebufferInfo,
        non_blocking: bool,
    ) -> Result<()>;

    /// Read and return DRM events (page flip completions, vblanks) from the
    /// device fd.
    ///
    /// Returns an empty vec if no events are pending.
    fn receive_events(&mut self) -> Vec<DrmEvent>;

    /// Return the raw file descriptor of the open device, or `None` if the
    /// device has not been opened.
    ///
    /// This is used by GBM and event loop integrations that need to poll the
    /// fd for readiness.
    fn raw_fd(&self) -> Option<i32>;
}

/// Abstract GBM surface operations.
///
/// Wraps `gbm-rs` surface operations so the buffer lifecycle can be tested
/// without real GPU memory allocation.
pub trait GbmSurfaceOps {
    /// Allocate a new GBM surface with the given dimensions and format.
    ///
    /// # Arguments
    /// * `width` - Surface width in pixels.
    /// * `height` - Surface height in pixels.
    fn create_surface(&mut self, width: u32, height: u32) -> Result<()>;

    /// Whether the surface has a free buffer available for rendering.
    fn has_free_buffers(&self) -> bool;

    /// Lock the front buffer after `eglSwapBuffers`.
    ///
    /// Returns the framebuffer handle that can be passed to DRM for scanout.
    ///
    /// # Safety
    /// Must be called exactly once per swap.
    unsafe fn lock_front_buffer(&self) -> Result<FramebufferInfo>;

    /// Release a previously locked buffer.
    fn release_buffer(&self, framebuffer: FramebufferInfo);

    /// Returns the raw pointer to the underlying `gbm_surface` for EGL
    /// integration.
    fn raw_surface_ptr(&self) -> *mut std::ffi::c_void;

    /// Returns the raw pointer to the underlying `gbm_device` for EGL
    /// integration.
    fn raw_device_ptr(&self) -> *mut std::ffi::c_void;
}
