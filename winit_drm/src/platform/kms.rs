//! KMS-specific extensions for [`WindowAttributes`] and [`Window`].
//!
//! The KMS backend runs directly on a Linux DRM/KMS device with no X11 or
//! Wayland compositor, so windowing concepts like app-id/WM_CLASS are no-ops
//! in practice. We still expose `with_name` (mirroring the X11/Wayland
//! extensions) so shared code can set a window identity uniformly; the KMS
//! window ignores it.

use crate::window::{Window, WindowAttributes};

/// Additional methods on [`WindowAttributes`] that are specific to KMS.
pub trait WindowAttributesExtKms {
    /// Build window with the given name.
    ///
    /// The `general` name sets an application ID and the `instance` is
    /// currently unused by the KMS backend (there is no compositor to consume
    /// it). Kept for API parity with the X11/Wayland backends.
    fn with_name(self, general: impl Into<String>, instance: impl Into<String>) -> Self;
}

impl WindowAttributesExtKms for WindowAttributes {
    #[inline]
    fn with_name(mut self, general: impl Into<String>, instance: impl Into<String>) -> Self {
        self.platform_specific.name =
            Some(crate::platform_impl::ApplicationName::new(general.into(), instance.into()));
        self
    }
}

/// Additional methods on [`Window`] that are specific to KMS.
pub trait WindowExtKms {
    /// Present the rendered frame to the display.
    ///
    /// On the KMS backend this locks the GBM front buffer (which holds the
    /// result of the last `eglSwapBuffers`) and submits a DRM page flip. It
    /// must be called exactly once after each swap to keep the display
    /// advancing. On non-KMS backends this is a no-op.
    fn present(&self);
}

impl WindowExtKms for Window {
    #[inline]
    fn present(&self) {
        #[cfg(all(free_unix, kms_platform))]
        self.window.present();
    }
}

