//! EGL (Embedded-System Graphics Library) context management.
//!
//! EGL is the bridge between the GBM buffers allocated by the GPU and the
//! OpenGL ES context that Alacritty's renderer draws into. Without X11 or
//! Wayland, the application must drive EGL directly on top of a GBM device
//! and GBM surface:
//!
//! 1. Create an EGL display from the GBM device pointer
//!    (`eglGetPlatformDisplay(EGL_PLATFORM_GBM_KHR, gbm_device_ptr)`).
//! 2. Create an EGL window surface from the GBM surface pointer
//!    (`eglCreatePlatformWindowSurface(display, config, gbm_surface_ptr)`).
//! 3. Create an OpenGL ES 2 context and make it current.
//!
//! The [`EglContext`] type bundles display + surface + context together so
//! they can be created and destroyed as a unit.

pub mod context;
pub mod display;
pub mod surface;

pub use context::EglContext;
pub use display::{EglDisplay, EglPlatform};
pub use surface::{EglSurface, EglSurfaceConfig};

/// EGL platform constant for GBM (EGL_KHR_platform_gbm).
pub const EGL_PLATFORM_GBM_KHR: i32 = 0x31D7;

/// EGL platform constant for the Mesa "surfaceless" platform.
///
/// This is used only in headless tests: it allows creating an EGL display
/// without any GPU device, backed by Mesa's llvmpipe software renderer.
pub const EGL_PLATFORM_SURFACELESS_MESA: i32 = 0x31DD;
