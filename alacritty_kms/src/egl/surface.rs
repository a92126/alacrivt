//! EGL surface management.
//!
//! [`EglSurface`] wraps an `egl::Surface` created via
//! `eglCreatePlatformWindowSurface`. In production the native window is the
//! GBM surface pointer; in headless tests it can create a pixel-buffer
//! (pbuffer) surface that renders off-screen with llvmpipe.

use crate::error::{Error, Result};

use khronos_egl as egl;

use super::EglDisplay;

/// Attributes used to create an EGL window surface.
#[derive(Debug, Clone, Copy)]
pub struct EglSurfaceConfig {
    /// Surface width in pixels.
    pub width: u32,
    /// Surface height in pixels.
    pub height: u32,
}

impl Default for EglSurfaceConfig {
    fn default() -> Self {
        EglSurfaceConfig { width: 1920, height: 1080 }
    }
}

/// An EGL rendering surface.
pub struct EglSurface {
    /// The owning EGL display.
    display: EglDisplay,
    /// The EGL config the surface was created with.
    #[allow(dead_code)]
    config: egl::Config,
    /// The EGL surface handle.
    surface: egl::Surface,
}

impl EglSurface {
    /// Create an EGL window surface from a GBM surface pointer.
    ///
    /// This is the production path used when running on DRM/KMS: the native
    /// window is the `gbm::Surface` pointer obtained from
    /// `gbm::Surface::as_raw()`. EGL renders into the GBM buffer queue.
    ///
    /// # Safety
    /// `gbm_surface_ptr` must be a valid `gbm_surface` pointer owned by a
    /// live GBM surface.
    pub unsafe fn from_gbm_surface(
        display: EglDisplay,
        config: egl::Config,
        gbm_surface_ptr: *mut std::ffi::c_void,
        surface_config: &EglSurfaceConfig,
    ) -> Result<Self> {
        if gbm_surface_ptr.is_null() {
            return Err(Error::InvalidState("null GBM surface pointer".into()));
        }

        let _ = surface_config;
        // SAFETY: caller guarantees the pointer is a valid gbm_surface.
        let surface = unsafe {
            display.instance().create_platform_window_surface(
                display.handle(),
                config,
                gbm_surface_ptr,
                &[egl::ATTRIB_NONE],
            )
        }
        .map_err(|e| {
            log::error!("eglCreatePlatformWindowSurface failed: {e}");
            Error::EglInitFailed(format!("EGL surface creation failed: {e}"))
        })?;

        Ok(EglSurface { display, config, surface })
    }

    /// Create an off-screen pixel-buffer surface (headless testing).
    ///
    /// Renders into a CPU-backed buffer using llvmpipe, no GPU required.
    pub fn pbuffer(
        display: EglDisplay,
        config: egl::Config,
        surface_config: &EglSurfaceConfig,
    ) -> Result<Self> {
        let attribs = [
            egl::WIDTH,
            surface_config.width as i32,
            egl::HEIGHT,
            surface_config.height as i32,
            egl::NONE,
        ];

        let surface = display
            .instance()
            .create_pbuffer_surface(display.handle(), config, &attribs)
            .map_err(|e| {
                log::error!("eglCreatePbufferSurface failed: {e}");
                Error::EglInitFailed(format!("EGL pbuffer surface creation failed: {e}"))
            })?;

        Ok(EglSurface { display, config, surface })
    }

    /// The EGL surface handle.
    pub fn handle(&self) -> egl::Surface {
        self.surface
    }

    /// The EGL display backing this surface.
    pub fn display(&self) -> &EglDisplay {
        &self.display
    }

    /// Make this surface + the given context current on the calling thread.
    pub fn make_current(&self, context: &egl::Context) -> Result<()> {
        self.display
            .instance()
            .make_current(
                self.display.handle(),
                Some(self.surface),
                Some(self.surface),
                Some(*context),
            )
            .map_err(|e| {
                log::error!("eglMakeCurrent failed: {e}");
                Error::EglInitFailed(format!("EGL make current failed: {e}"))
            })
    }

    /// Swap the front and back buffers (present the rendered frame).
    pub fn swap_buffers(&self) -> Result<()> {
        self.display.instance().swap_buffers(self.display.handle(), self.surface).map_err(|e| {
            log::error!("eglSwapBuffers failed: {e}");
            Error::EglInitFailed(format!("EGL swap buffers failed: {e}"))
        })
    }

    /// Read a single pixel from the color buffer at `(x, y)`.
    ///
    /// Returns `(r, g, b, a)` where each channel is 0..=255. Used by headless
    /// tests to verify that the renderer actually drew the expected color.
    pub fn read_pixel(&self, x: u32, y: u32) -> Result<[u8; 4]> {
        self.read_pixels(x, y, 1, 1).map(|mut px| px.remove(0))
    }

    /// Clear the color buffer to the given RGBA color.
    ///
    /// Channels are 0.0..=1.0. The GL context must be current on this thread.
    pub fn clear(&self, r: f32, g: f32, b: f32, a: f32) -> Result<()> {
        let gl = GlFunctions::load(self.display.instance())?;
        (gl.clear_color)(r, g, b, a);
        (gl.clear)(0x4000); // GL_COLOR_BUFFER_BIT
        Ok(())
    }

    /// Read a block of RGBA pixels from the color buffer.
    ///
    /// Returns `width * height` pixels in row-major order, each `(r,g,b,a)`
    /// as 0..=255. The GL context must be current on this thread.
    pub fn read_pixels(&self, x: u32, y: u32, width: u32, height: u32) -> Result<Vec<[u8; 4]>> {
        let gl = GlFunctions::load(self.display.instance())?;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        // SAFETY: pixels is sized exactly for the requested region.
        (gl.read_pixels)(
            x as i32,
            y as i32,
            width as i32,
            height as i32,
            0x1908, // GL_RGBA
            0x1401, // GL_UNSIGNED_BYTE
            pixels.as_mut_ptr() as *mut std::ffi::c_void,
        );

        let mut result = Vec::with_capacity((width * height) as usize);
        for chunk in pixels.chunks_exact(4) {
            result.push([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        Ok(result)
    }
}

/// Loaded OpenGL ES function pointers (subset used by rendering tests).
struct GlFunctions {
    clear_color: extern "system" fn(f32, f32, f32, f32),
    clear: extern "system" fn(u32),
    read_pixels: extern "system" fn(i32, i32, i32, i32, u32, u32, *mut std::ffi::c_void),
}

impl GlFunctions {
    /// Load GL function pointers from the EGL instance.
    fn load(instance: &egl::DynamicInstance<egl::EGL1_5>) -> Result<Self> {
        let clear_color = load_fn::<GlClearColor>(instance, "glClearColor")?;
        let clear = load_fn::<GlClear>(instance, "glClear")?;
        let read_pixels = load_fn::<GlReadPixels>(instance, "glReadPixels")?;
        Ok(GlFunctions { clear_color, clear, read_pixels })
    }
}

/// Type of `glClearColor`.
type GlClearColor = extern "system" fn(f32, f32, f32, f32);

/// Type of `glClear`.
type GlClear = extern "system" fn(u32);

/// Type of `glReadPixels`.
type GlReadPixels = extern "system" fn(i32, i32, i32, i32, u32, u32, *mut std::ffi::c_void);

/// Load an EGL/GL function pointer, returning a friendly error if missing.
fn load_fn<T: Copy>(instance: &egl::DynamicInstance<egl::EGL1_5>, name: &str) -> Result<T> {
    let f: extern "system" fn() = instance.get_proc_address(name).ok_or_else(|| {
        log::error!("Failed to load GL function `{name}`");
        Error::EglInitFailed(format!("GL function `{name}` unavailable"))
    })?;
    // SAFETY: the EGL implementation guarantees the returned pointer has the
    // requested signature; the caller passes the correct function type.
    Ok(unsafe { std::mem::transmute_copy::<extern "system" fn(), T>(&f) })
}

impl std::fmt::Debug for EglSurface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EglSurface").finish_non_exhaustive()
    }
}

impl Drop for EglSurface {
    fn drop(&mut self) {
        let _ = self.display.instance().destroy_surface(self.display.handle(), self.surface);
        log::debug!("Destroyed EGL surface");
    }
}
