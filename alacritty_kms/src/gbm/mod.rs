//! GBM (Generic Buffer Management) device and surface management.
//!
//! GBM is the bridge between DRM and EGL: it allocates GPU buffers that can
//! be used both for OpenGL rendering (via EGL) and for DRM scanout. Without
//! X11 or Wayland, the application must use GBM directly to create these
//! buffers.
//!
//! ## Typical flow
//!
//! 1. Create a [`GbmDevice`] from a DRM device fd.
//! 2. Create a [`GbmSurface`] with the display's resolution.
//! 3. Pass the GBM device pointer to EGL (`eglGetPlatformDisplay`).
//! 4. Pass the GBM surface pointer to EGL (`eglCreatePlatformWindowSurface`).
//! 5. After rendering and `eglSwapBuffers`, lock the front buffer and create
//!    a DRM framebuffer from it for page flip.

pub mod device;
pub mod surface;

pub use device::GbmDevice;
pub use surface::GbmSurface;
