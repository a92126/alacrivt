//! Glutin rwh (raw-window-handle) path verification.
//!
//! This test verifies that the GBM handles produced by the KMS backend can be
//! wrapped in `raw-window-handle` 0.6 types exactly as glutin 0.32 expects:
//!
//! - `RawDisplayHandle::Gbm(GbmDisplayHandle { gbm_device })` → glutin calls
//!   `eglGetPlatformDisplay(EGL_PLATFORM_GBM_KHR, gbm_device, ...)`.
//! - `RawWindowHandle::Gbm(GbmWindowHandle { gbm_surface })` → glutin calls
//!   `eglCreatePlatformWindowSurface(display, config, gbm_surface, ...)`.
//!
//! glutin 0.32.3's EGL backend already routes these (see
//! `glutin/src/api/egl/display.rs`). This test confirms the handles we emit
//! are type-compatible with that path. A real GBM device is only available on
//! hardware, so pointer identity is validated via round-trips instead.

use std::ptr::NonNull;

use alacritty_kms::gbm::GbmDevice;
use raw_window_handle::{GbmDisplayHandle, GbmWindowHandle, RawDisplayHandle, RawWindowHandle};

/// A sentinel GBM device pointer used to check handle plumbing without
/// touching real GPU memory.
#[derive(Debug)]
struct FakeGbm {
    #[allow(dead_code)]
    marker: u64,
}

#[test]
fn gbm_display_handle_roundtrips() {
    let fake = FakeGbm { marker: 0xDEAD_BEEF };
    let ptr = NonNull::from(&fake).cast::<std::ffi::c_void>();

    let handle = GbmDisplayHandle::new(ptr);
    let raw: RawDisplayHandle = handle.into();

    assert!(matches!(raw, RawDisplayHandle::Gbm(_)));

    // The pointer must survive the conversion unchanged so glutin can use it.
    if let RawDisplayHandle::Gbm(gbm) = raw {
        assert_eq!(gbm.gbm_device, ptr);
    } else {
        panic!("expected Gbm display handle");
    }
}

#[test]
fn gbm_window_handle_roundtrips() {
    let fake = FakeGbm { marker: 0xC0FFEE };
    let ptr = NonNull::from(&fake).cast::<std::ffi::c_void>();

    let handle = GbmWindowHandle::new(ptr);
    let raw: RawWindowHandle = handle.into();

    assert!(matches!(raw, RawWindowHandle::Gbm(_)));

    if let RawWindowHandle::Gbm(gbm) = raw {
        assert_eq!(gbm.gbm_surface, ptr);
    } else {
        panic!("expected Gbm window handle");
    }
}

#[test]
fn raw_handles_are_copyable() {
    // winit/glutin pass these handles around by value; they must be Copy.
    let fake = FakeGbm { marker: 0xABAD_1DEA };
    let ptr = NonNull::from(&fake).cast::<std::ffi::c_void>();

    let display: RawDisplayHandle = GbmDisplayHandle::new(ptr).into();
    let window: RawWindowHandle = GbmWindowHandle::new(ptr).into();

    let display_copy = display;
    let window_copy = window;

    assert!(matches!(display_copy, RawDisplayHandle::Gbm(_)));
    assert!(matches!(window_copy, RawWindowHandle::Gbm(_)));
}

#[test]
fn raw_handles_are_debug_formatted() {
    // Debug formatting must not panic (used in error paths).
    let fake = FakeGbm { marker: 0x1BAD_B002 };
    let ptr = NonNull::from(&fake).cast::<std::ffi::c_void>();

    let display: RawDisplayHandle = GbmDisplayHandle::new(ptr).into();
    let window: RawWindowHandle = GbmWindowHandle::new(ptr).into();

    let _ = format!("{display:?}");
    let _ = format!("{window:?}");
}

#[test]
fn gbm_device_raw_ptr_compatible_with_rwh() {
    // Even though we cannot open a real GBM device without DRM hardware,
    // verify the pointer type we hand to `GbmDisplayHandle` is the same
    // `*mut c_void` produced by `GbmDevice::raw_device_ptr`.
    let fake = FakeGbm { marker: 0xFEE1_DEAD };
    let nonnull = NonNull::from(&fake).cast::<std::ffi::c_void>();
    let _ = GbmDisplayHandle::new(nonnull);

    // Method exists and returns the right type (compile-time check).
    let _raw_ptr: fn(&GbmDevice) -> *mut std::ffi::c_void = GbmDevice::raw_device_ptr;
}
