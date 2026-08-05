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
) -> Result<raw_window_handle::RawWindowHandle, raw_window_handle::HandleError> {
    let gbm_surface = NonNull::new(surface).ok_or(raw_window_handle::HandleError::Unavailable)?;
    Ok(raw_window_handle::GbmWindowHandle::new(gbm_surface).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sentinel object whose address stands in for a GBM device/surface.
    #[derive(Debug)]
    struct FakeGbm {
        marker: u64,
    }

    #[test]
    fn raw_display_handle_is_gbm_type() {
        let fake = FakeGbm { marker: 0xDEAD_BEEF };
        let ptr = NonNull::from(&fake).cast::<std::ffi::c_void>();
        let display = KmsDisplayHandle { gbm_device: ptr };

        let raw = raw_display_handle(&display);
        match raw {
            raw_window_handle::RawDisplayHandle::Gbm(handle) => {
                assert_eq!(handle.gbm_device, ptr);
            },
            other => panic!("expected Gbm display handle, got {other:?}"),
        }
    }

    #[test]
    fn raw_window_handle_is_gbm_type() {
        let fake = FakeGbm { marker: 0xC0FFEE };
        let ptr = NonNull::from(&fake).cast::<std::ffi::c_void>();

        // SAFETY: fake lives for the duration of this test.
        let raw = unsafe { raw_window_handle(ptr.as_ptr()) }.unwrap();
        match raw {
            raw_window_handle::RawWindowHandle::Gbm(handle) => {
                assert_eq!(handle.gbm_surface, ptr);
            },
            other => panic!("expected Gbm window handle, got {other:?}"),
        }
    }

    #[test]
    fn raw_window_handle_rejects_null() {
        // SAFETY: a null pointer is rejected, no dereference happens.
        let result = unsafe { raw_window_handle(std::ptr::null_mut()) };
        assert!(result.is_err());
    }

    #[test]
    fn display_handle_new_rejects_null() {
        // SAFETY: a null pointer is rejected, no dereference happens.
        assert!(unsafe { KmsDisplayHandle::new(std::ptr::null_mut()) }.is_none());
    }

    #[test]
    fn raw_handles_are_copy() {
        // winit/glutin pass handles around by value; they must be Copy.
        let fake = FakeGbm { marker: 0xABAD_1DEA };
        let ptr = NonNull::from(&fake).cast::<std::ffi::c_void>();
        let display = KmsDisplayHandle { gbm_device: ptr };

        let a = raw_display_handle(&display);
        let b = a;
        assert!(matches!(a, raw_window_handle::RawDisplayHandle::Gbm(_)));
        assert!(matches!(b, raw_window_handle::RawDisplayHandle::Gbm(_)));
    }
}
