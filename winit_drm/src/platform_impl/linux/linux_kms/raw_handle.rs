//! Raw display/window handle plumbing for the KMS backend.
//!
//! The KMS backend exposes the GBM device as a `RawDisplayHandle::Gbm` and
//! the GBM surface as a `RawWindowHandle::Gbm`, exactly as glutin's EGL
//! backend expects:
//!
//! - `GbmDisplayHandle { gbm_device }` → `eglGetPlatformDisplay(EGL_PLATFORM_GBM_KHR, ...)`
//! - `GbmWindowHandle { gbm_surface }` → `eglCreatePlatformWindowSurface(display, config, ...)`

use std::ptr::NonNull;

use crate::raw_window_handle;

/// Owned display handle for the KMS backend.
#[derive(Clone)]
pub(crate) struct KmsDisplayHandle {
    /// The GBM device pointer.
    pub(crate) gbm_device: NonNull<std::ffi::c_void>,
}

impl KmsDisplayHandle {
    /// Create from a raw GBM device pointer.
    ///
    /// # Safety
    /// `ptr` must be a valid, live `gbm_device` pointer.
    pub(crate) unsafe fn new(ptr: *mut std::ffi::c_void) -> Option<Self> {
        NonNull::new(ptr).map(|gbm_device| KmsDisplayHandle { gbm_device })
    }
}

/// Construct the rwh `RawDisplayHandle` for the KMS backend.
pub(crate) fn raw_display_handle(
    display: &KmsDisplayHandle,
) -> raw_window_handle::RawDisplayHandle {
    raw_window_handle::GbmDisplayHandle::new(display.gbm_device).into()
}

/// Construct the rwh `RawWindowHandle` for a GBM surface pointer.
///
/// # Safety
/// `surface` must be a valid, live `gbm_surface` pointer.
pub(crate) unsafe fn raw_window_handle(
    surface: *mut std::ffi::c_void,
) -> raw_window_handle::RawWindowHandle {
    let gbm_surface = NonNull::new(surface).expect("GBM surface pointer must not be null");
    raw_window_handle::GbmWindowHandle::new(gbm_surface).into()
}
