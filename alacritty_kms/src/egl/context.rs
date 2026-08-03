//! EGL context management.
//!
//! [`EglContext`] wraps an OpenGL ES 2 EGL context handle. Contexts are
//! created via [`crate::egl::EglDisplay::create_context`], which has access
//! to the EGL instance needed to issue `eglCreateContext`.

use crate::error::{Error, Result};

use khronos_egl as egl;

/// An OpenGL ES 2 EGL context.
#[derive(Debug, Clone, Copy)]
pub struct EglContext {
    /// The EGL context handle.
    context: egl::Context,
}

impl EglContext {
    /// Create an OpenGL ES 2.0 context on the given display and config.
    ///
    /// # Arguments
    /// * `instance` - The EGL instance (owned by the parent display).
    /// * `display` - The EGL display handle.
    /// * `config` - The EGL config to bind the context to.
    /// * `share` - An optional context to share resources with.
    pub(crate) fn new(
        instance: &egl::DynamicInstance<egl::EGL1_5>,
        display: egl::Display,
        config: egl::Config,
        share: Option<egl::Context>,
    ) -> Result<Self> {
        // GLES2 context attributes.
        let attribs = [egl::CONTEXT_CLIENT_VERSION, 2, egl::NONE];

        let context = instance.create_context(display, config, share, &attribs).map_err(|e| {
            log::error!("eglCreateContext failed: {e}");
            Error::EglInitFailed(format!("EGL context creation failed: {e}"))
        })?;

        Ok(EglContext { context })
    }

    /// The EGL context handle.
    pub fn handle(&self) -> egl::Context {
        self.context
    }
}
