//! EGL display management.
//!
//! [`EglDisplay`] wraps an `egl::Display` created via
//! `eglGetPlatformDisplay`. In production this is the GBM platform backed by
//! a GBM device pointer; in headless tests it uses the Mesa "surfaceless"
//! platform with the software renderer.

use crate::error::{Error, Result};

use khronos_egl as egl;

use super::{EGL_PLATFORM_GBM_KHR, EGL_PLATFORM_SURFACELESS_MESA, EglContext};

/// The EGL platform used to create the display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EglPlatform {
    /// GBM platform backed by a `gbm::Device` pointer (production).
    Gbm,
    /// Mesa surfaceless platform (headless testing with llvmpipe).
    Surfaceless,
}

impl EglPlatform {
    /// The numeric EGL platform constant for this platform.
    fn as_egl(self) -> egl::Enum {
        match self {
            EglPlatform::Gbm => EGL_PLATFORM_GBM_KHR as egl::Enum,
            EglPlatform::Surfaceless => EGL_PLATFORM_SURFACELESS_MESA as egl::Enum,
        }
    }
}

/// An initialized EGL display connection.
pub struct EglDisplay {
    /// The EGL instance all API calls are dispatched through.
    instance: egl::DynamicInstance<egl::EGL1_5>,
    /// The initialized EGL display handle.
    display: egl::Display,
    /// The platform this display was created from.
    platform: EglPlatform,
}

impl EglDisplay {
    /// Create and initialize an EGL display on the given platform.
    ///
    /// # Safety
    /// `native_display` must be a valid native display pointer for the
    /// requested platform (a live `gbm_device` pointer for the GBM platform,
    /// or null for the surfaceless platform).
    ///
    /// # Arguments
    /// * `platform` - The EGL platform to use.
    /// * `native_display` - The native display pointer (GBM device pointer for the GBM platform, or
    ///   null for surfaceless).
    pub unsafe fn new(
        platform: EglPlatform,
        native_display: *mut std::ffi::c_void,
    ) -> Result<Self> {
        // Load libEGL.so.1 dynamically at runtime.
        let instance = unsafe {
            egl::DynamicInstance::<egl::EGL1_5>::load_required_from_filename("libEGL.so.1")
                .map_err(|e| {
                    log::error!("Failed to load libEGL.so.1: {e}");
                    Error::EglInitFailed(format!("failed to load libEGL: {e}"))
                })?
        };

        // Query the supported client extensions so we can fall back gracefully.
        let client_exts = instance
            .query_string(None, egl::EXTENSIONS)
            .map(|exts| exts.to_string_lossy().into_owned())
            .unwrap_or_default();
        log::debug!("EGL client extensions: {client_exts}");

        // Create the display for the requested platform. The attribute list
        // must be terminated with ATTRIB_NONE.
        let display = unsafe {
            instance
                .get_platform_display(platform.as_egl(), native_display, &[egl::ATTRIB_NONE])
                .map_err(|e| {
                    log::error!("eglGetPlatformDisplay({:?}) failed: {e}", platform);
                    Error::EglInitFailed(format!("EGL platform display failed: {e}"))
                })?
        };

        // Initialize the display.
        let (major, minor) = instance.initialize(display).map_err(|e| {
            log::error!("eglInitialize failed: {e}");
            Error::EglInitFailed(format!("EGL initialize failed: {e}"))
        })?;

        let vendor = instance
            .query_string(Some(display), egl::VENDOR)
            .map(|v| v.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "unknown".into());
        let version = instance
            .query_string(Some(display), egl::VERSION)
            .map(|v| v.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "unknown".into());
        log::info!(
            "Initialized EGL display ({:?}): version {major}.{minor} vendor={vendor} ({version})",
            platform
        );

        Ok(EglDisplay { instance, display, platform })
    }

    /// Create an EGL display from a GBM device pointer.
    ///
    /// This is the production path: the pointer is obtained from
    /// `gbm::Device::as_raw()`.
    ///
    /// # Safety
    /// `gbm_device_ptr` must be a valid, live `gbm_device` pointer for the
    /// lifetime of the returned display. Passing a null or dangling pointer
    /// is undefined behaviour.
    pub unsafe fn from_gbm_device(gbm_device_ptr: *mut std::ffi::c_void) -> Result<Self> {
        if gbm_device_ptr.is_null() {
            return Err(Error::InvalidState("null GBM device pointer".into()));
        }
        // SAFETY: caller guarantees the pointer is a live GBM device.
        unsafe { Self::new(EglPlatform::Gbm, gbm_device_ptr) }
    }

    /// Create a headless EGL display using the Mesa surfaceless platform.
    ///
    /// Requires Mesa's llvmpipe software renderer (set `LIBGL_ALWAYS_SOFTWARE=1`).
    pub fn surfaceless() -> Result<Self> {
        // SAFETY: the surfaceless platform accepts a null native display.
        unsafe { Self::new(EglPlatform::Surfaceless, std::ptr::null_mut()) }
    }

    /// The EGL display handle.
    pub fn handle(&self) -> egl::Display {
        self.display
    }

    /// The EGL instance used to dispatch API calls.
    pub fn instance(&self) -> &egl::DynamicInstance<egl::EGL1_5> {
        &self.instance
    }

    /// The platform this display was created from.
    pub fn platform(&self) -> EglPlatform {
        self.platform
    }

    /// Choose the first EGL config matching the given attributes.
    ///
    /// Returns `None` if no config matches.
    pub fn choose_config(&self, attribs: &[i32]) -> Result<Option<egl::Config>> {
        self.instance.choose_first_config(self.display, attribs).map_err(|e| {
            log::error!("eglChooseConfig failed: {e}");
            Error::EglInitFailed(format!("EGL choose config failed: {e}"))
        })
    }

    /// Choose an EGL config whose native visual ID matches the given GBM
    /// format.
    ///
    /// This mirrors the approach used by the reference C demo: iterate the
    /// configs matching `attribs` and pick the one whose `EGL_NATIVE_VISUAL_ID`
    /// equals `format`. Drivers like virtio-gpu only accept specific formats,
    /// so matching the native visual ID is required for correct scanout.
    pub fn choose_config_matching(
        &self,
        attribs: &[i32],
        format: u32,
    ) -> Result<Option<egl::Config>> {
        // Ask EGL how many configs match, then collect them.
        let count = self.instance.matching_config_count(self.display, attribs).map_err(|e| {
            log::error!("eglChooseConfig (count) failed: {e}");
            Error::EglInitFailed(format!("EGL choose config failed: {e}"))
        })?;

        let mut configs = Vec::with_capacity(count);
        self.instance.choose_config(self.display, attribs, &mut configs).map_err(|e| {
            log::error!("eglChooseConfig failed: {e}");
            Error::EglInitFailed(format!("EGL choose config failed: {e}"))
        })?;

        for config in configs {
            let native_id = self
                .instance
                .get_config_attrib(self.display, config, egl::NATIVE_VISUAL_ID)
                .unwrap_or(-1);
            if native_id as u32 == format {
                return Ok(Some(config));
            }
        }

        Ok(None)
    }

    /// Create an OpenGL ES 2 context on this display.
    pub fn create_context(&self, config: egl::Config) -> Result<EglContext> {
        EglContext::new(&self.instance, self.display, config, None)
    }
}

impl std::fmt::Debug for EglDisplay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EglDisplay").field("platform", &self.platform).finish()
    }
}

impl Drop for EglDisplay {
    fn drop(&mut self) {
        let _ = self.instance.terminate(self.display);
        log::debug!("Terminated EGL display ({:?})", self.platform);
    }
}
