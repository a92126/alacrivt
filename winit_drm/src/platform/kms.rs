//! KMS-specific extensions for [`WindowAttributes`], [`Window`],
//! [`EventLoopBuilder`] and [`ActiveEventLoop`].
//!
//! The KMS backend runs directly on a Linux DRM/KMS device with no X11 or
//! Wayland compositor, so windowing concepts like app-id/WM_CLASS are no-ops
//! in practice. We still expose `with_name` (mirroring the X11/Wayland
//! extensions) so shared code can set a window identity uniformly; the KMS
//! window ignores it.

use crate::event_loop::{ActiveEventLoop, EventLoopBuilder};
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

    /// Update the keyboard autorepeat parameters at runtime.
    ///
    /// Useful for hot-reloading `alacritty.toml`'s `keyboard` section. Takes
    /// effect on the next key repeat. On non-KMS backends this is a no-op.
    ///
    /// # Arguments
    /// * `delay_ms` - Delay before the first repeat after a key is held.
    /// * `interval_ms` - Interval between subsequent repeats.
    fn set_autorepeat(&self, delay_ms: u64, interval_ms: u64);
}

impl WindowExtKms for Window {
    #[inline]
    fn present(&self) {
        #[cfg(all(free_unix, kms_platform))]
        self.window.present();
    }

    #[inline]
    fn set_autorepeat(&self, delay_ms: u64, interval_ms: u64) {
        #[cfg(all(free_unix, kms_platform))]
        self.window.set_autorepeat_kms(delay_ms, interval_ms);
    }
}

/// Additional methods on [`EventLoopBuilder`] that are specific to KMS.
pub trait EventLoopBuilderExtKms {
    /// Configure keyboard autorepeat parameters for the KMS backend.
    ///
    /// KMS has no window system to generate key repeats, so the winit backend
    /// synthesizes them with a fixed delay/interval. These parameters override
    /// the defaults (500ms delay, 33ms interval ≈ 30Hz) and are configurable
    /// from alacritty.toml's `keyboard` section.
    ///
    /// Ignored on non-KMS backends.
    ///
    /// # Arguments
    /// * `delay_ms` - Delay before the first repeat after a key is held.
    /// * `interval_ms` - Interval between subsequent repeats.
    fn with_autorepeat(&mut self, delay_ms: u64, interval_ms: u64) -> &mut Self;
}

impl<T> EventLoopBuilderExtKms for EventLoopBuilder<T> {
    #[inline]
    fn with_autorepeat(&mut self, delay_ms: u64, interval_ms: u64) -> &mut Self {
        self.platform_specific.autorepeat = Some((delay_ms, interval_ms));
        self
    }
}

/// Additional methods on [`ActiveEventLoop`] that are specific to KMS.
pub trait ActiveEventLoopExtKms {
    /// Update the keyboard autorepeat parameters at runtime.
    ///
    /// Useful for hot-reloading `alacritty.toml`'s `keyboard` section. Takes
    /// effect on the next key repeat. No-op on non-KMS backends.
    ///
    /// # Arguments
    /// * `delay_ms` - Delay before the first repeat after a key is held.
    /// * `interval_ms` - Interval between subsequent repeats.
    fn set_autorepeat(&self, delay_ms: u64, interval_ms: u64);
}

impl ActiveEventLoopExtKms for ActiveEventLoop {
    #[inline]
    fn set_autorepeat(&self, delay_ms: u64, interval_ms: u64) {
        #[cfg(all(free_unix, kms_platform))]
        self.set_autorepeat_kms(delay_ms, interval_ms);
    }
}
