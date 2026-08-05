//! KMS (DRM/KMS) backend for winit.
//!
//! This backend runs winit directly on a Linux DRM/KMS device (no X11 or
//! Wayland). It is a thin adapter over the [`alacritty_kms`] crate, which
//! provides the DRM device, GBM surfaces, EGL context and libinput input
//! handling.
//!
//! ## Architecture
//!
//! - [`EventLoop`] owns the DRM device, GBM device and libinput context, and polls the DRM +
//!   libinput fds.
//! - [`Window`] wraps a fullscreen GBM surface and exposes it via `RawWindowHandle::Gbm` /
//!   `RawDisplayHandle::Gbm` for glutin's EGL path.
//! - Keyboard/pointer events from libinput are translated to winit's `WindowEvent` types via
//!   [`crate::platform_impl::linux::linux_kms::input`].
//!
//! ## Testing
//!
//! The event translation logic is tested headlessly with mocks (see the
//! `input` submodule); the DRM/GBM/EGL plumbing is verified on the KVM
//! virtual machine (see `PLAN.md` M4).

use std::sync::Arc;

pub(crate) mod event_loop;
pub(crate) mod input;
pub(crate) mod monitor;
pub(crate) mod raw_handle;
pub(crate) mod window;

pub(crate) use event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
pub(crate) use monitor::{MonitorHandle, VideoModeHandle};
pub(crate) use raw_handle::KmsDisplayHandle;
pub(crate) use window::{DeviceId, Window};
/// Errors from the KMS backend.
#[derive(Debug, Clone)]
pub enum KmsError {
    /// A string error description.
    Message(String),
}

impl std::fmt::Display for KmsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KmsError::Message(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for KmsError {}

impl From<alacritty_kms::Error> for KmsError {
    fn from(e: alacritty_kms::Error) -> Self {
        KmsError::Message(e.to_string())
    }
}

/// Build a winit `EventLoopError::Os` from a KMS error message.
pub(crate) fn event_loop_error(msg: impl Into<String>) -> crate::error::EventLoopError {
    let os_error =
        crate::platform_impl::linux::OsError::KmsError(Arc::new(KmsError::Message(msg.into())));
    crate::error::EventLoopError::Os(os_error!(os_error))
}

/// Shared state between the event loop and windows.
///
/// Wrapped in an `Arc` so windows can reference the DRM/GBM device and
/// provide raw handles after the event loop owns them.
#[derive(Clone)]
pub(crate) struct SharedState {
    /// The KMS display handle for rwh (GBM device pointer).
    pub(crate) display: KmsDisplayHandle,
    /// The active window, if any.
    pub(crate) window: Arc<Window>,
    /// Set when a window requests a redraw; the event loop drains it into a
    /// `RedrawRequested` event. Shared so the single KMS window can signal the
    /// loop without direct coupling.
    pub(crate) redraw_requested: Arc<std::sync::atomic::AtomicBool>,
}
