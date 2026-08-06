//! Window implementation for the KMS backend.
//!
//! A KMS "window" is a fullscreen GBM surface covering the whole display.
//! Many winit window operations (resizing, positioning, decorations) are
//! no-ops on KMS since the surface always fills the screen.
//!
//! The window exposes the GBM surface as a `RawWindowHandle::Gbm` and the
//! GBM device as a `RawDisplayHandle::Gbm`, which is what glutin's EGL
//! backend consumes.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::dpi::{PhysicalPosition, PhysicalSize, Position, Size};
use crate::error::{ExternalError, NotSupportedError};
use crate::event_loop::AsyncRequestSerial;
use crate::platform_impl::linux::linux_kms::event_loop::ActiveEventLoop;
use crate::platform_impl::linux::linux_kms::monitor::MonitorHandle;
use crate::platform_impl::linux::linux_kms::raw_handle::{self, KmsDisplayHandle};
use crate::platform_impl::linux::linux_kms::KmsError;
use crate::window::{
    Cursor, CursorGrabMode, ImePurpose, ResizeDirection, Theme, UserAttentionType,
    WindowAttributes, WindowButtons, WindowLevel,
};

use alacritty_kms::gbm::GbmSurface;
use alacritty_kms::kms::PresentContext;

/// A fullscreen KMS window backed by a GBM surface.
#[derive(Clone)]
pub(crate) struct Window {
    /// The GBM surface this window renders into.
    surface: Arc<GbmSurface>,
    /// The GBM display handle (shared with the event loop).
    display: KmsDisplayHandle,
    /// The display size in pixels.
    size: PhysicalSize<u32>,
    /// The monitor this window covers.
    monitor: MonitorHandle,
    /// Presents rendered frames to the DRM display.
    present: Arc<PresentContext>,
    /// Set when a redraw is requested; drained by the event loop.
    redraw_requested: Arc<std::sync::atomic::AtomicBool>,
}

// SAFETY: `GbmSurface` is `Send + Sync` (verified in alacritty_kms); the
// display handle is a raw pointer valid for the window's lifetime. Window is
// shared via `Arc` between the event loop and windows.
unsafe impl Send for Window {}
unsafe impl Sync for Window {}

impl Window {
    /// Create the (single, fullscreen) window from the event loop's state.
    pub(crate) fn new(
        window_target: &ActiveEventLoop,
        _attribs: WindowAttributes,
    ) -> Result<Self, crate::error::OsError> {
        let shared = window_target.shared.borrow().as_ref().cloned().ok_or_else(|| {
            os_error!(crate::platform_impl::linux::OsError::KmsError(Arc::new(KmsError::Message(
                "event loop not initialized".into()
            ))))
        })?;
        Ok(shared.window.as_ref().clone())
    }

    /// Build a window from a GBM surface and the display handle.
    pub(crate) fn from_surface(
        surface: Arc<GbmSurface>,
        display: KmsDisplayHandle,
        monitor: MonitorHandle,
        present: Arc<PresentContext>,
        redraw_requested: Arc<std::sync::atomic::AtomicBool>,
    ) -> Self {
        let (w, h) = surface.dimensions();
        Window {
            surface,
            display,
            size: PhysicalSize::new(w, h),
            monitor,
            present,
            redraw_requested,
        }
    }

    pub(crate) fn id(&self) -> crate::platform_impl::linux::WindowId {
        crate::platform_impl::linux::WindowId(1)
    }

    pub(crate) fn set_title(&self, _title: &str) {}

    pub(crate) fn set_transparent(&self, _transparent: bool) {}

    pub(crate) fn set_blur(&self, _blur: bool) {}

    pub(crate) fn set_visible(&self, _visible: bool) {}

    pub(crate) fn is_visible(&self) -> Option<bool> {
        Some(true)
    }

    pub(crate) fn outer_position(&self) -> Result<PhysicalPosition<i32>, NotSupportedError> {
        Ok(PhysicalPosition::new(0, 0))
    }

    pub(crate) fn inner_position(&self) -> Result<PhysicalPosition<i32>, NotSupportedError> {
        Ok(PhysicalPosition::new(0, 0))
    }

    pub(crate) fn set_outer_position(&self, _position: Position) {}

    pub(crate) fn inner_size(&self) -> PhysicalSize<u32> {
        self.size
    }

    pub(crate) fn outer_size(&self) -> PhysicalSize<u32> {
        self.size
    }

    pub(crate) fn request_inner_size(&self, _size: Size) -> Option<PhysicalSize<u32>> {
        Some(self.size)
    }

    #[allow(dead_code)]
    pub(crate) fn request_activation_token(&self) -> Result<AsyncRequestSerial, NotSupportedError> {
        Err(NotSupportedError::new())
    }

    pub(crate) fn set_min_inner_size(&self, _dimensions: Option<Size>) {}

    pub(crate) fn set_max_inner_size(&self, _dimensions: Option<Size>) {}

    pub(crate) fn resize_increments(&self) -> Option<PhysicalSize<u32>> {
        None
    }

    pub(crate) fn set_resize_increments(&self, _increments: Option<Size>) {}

    pub(crate) fn set_resizable(&self, _resizable: bool) {}

    pub(crate) fn is_resizable(&self) -> bool {
        false
    }

    pub(crate) fn set_enabled_buttons(&self, _buttons: WindowButtons) {}

    pub(crate) fn enabled_buttons(&self) -> WindowButtons {
        WindowButtons::all()
    }

    pub(crate) fn set_cursor(&self, _cursor: Cursor) {}

    pub(crate) fn set_cursor_grab(&self, _mode: CursorGrabMode) -> Result<(), ExternalError> {
        Err(ExternalError::NotSupported(NotSupportedError::new()))
    }

    pub(crate) fn set_cursor_visible(&self, _visible: bool) {}

    pub(crate) fn drag_window(&self) -> Result<(), ExternalError> {
        Err(ExternalError::NotSupported(NotSupportedError::new()))
    }

    pub(crate) fn drag_resize_window(
        &self,
        _direction: ResizeDirection,
    ) -> Result<(), ExternalError> {
        Err(ExternalError::NotSupported(NotSupportedError::new()))
    }

    pub(crate) fn show_window_menu(&self, _position: Position) {}

    pub(crate) fn set_cursor_hittest(&self, _hittest: bool) -> Result<(), ExternalError> {
        Err(ExternalError::NotSupported(NotSupportedError::new()))
    }

    pub(crate) fn scale_factor(&self) -> f64 {
        1.0
    }

    pub(crate) fn set_cursor_position(&self, _position: Position) -> Result<(), ExternalError> {
        Err(ExternalError::NotSupported(NotSupportedError::new()))
    }

    pub(crate) fn set_maximized(&self, _maximized: bool) {}

    pub(crate) fn is_maximized(&self) -> bool {
        false
    }

    pub(crate) fn set_minimized(&self, _minimized: bool) {}

    pub(crate) fn is_minimized(&self) -> Option<bool> {
        Some(false)
    }

    pub(crate) fn fullscreen(&self) -> Option<crate::platform_impl::Fullscreen> {
        None
    }

    pub(crate) fn set_fullscreen(&self, _monitor: Option<crate::platform_impl::Fullscreen>) {}

    pub(crate) fn set_decorations(&self, _decorations: bool) {}

    pub(crate) fn is_decorated(&self) -> bool {
        false
    }

    pub(crate) fn set_window_level(&self, _level: WindowLevel) {}

    pub(crate) fn set_window_icon(&self, _window_icon: Option<crate::platform_impl::PlatformIcon>) {
    }

    pub(crate) fn set_ime_cursor_area(&self, _position: Position, _size: Size) {}

    pub(crate) fn set_ime_allowed(&self, _allowed: bool) {}

    pub(crate) fn set_ime_purpose(&self, _purpose: ImePurpose) {}

    pub(crate) fn focus_window(&self) {}

    pub(crate) fn request_user_attention(&self, _request_type: Option<UserAttentionType>) {}

    pub(crate) fn request_redraw(&self) {
        // Set a flag the event loop drains into a `RedrawRequested` event on
        // its next poll iteration (KMS has no vsync callback to drive this).
        self.redraw_requested.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub(crate) fn pre_present_notify(&self) {}

    /// Present the rendered frame to the display (lock front buffer + flip).
    ///
    /// Must be called exactly once after each `eglSwapBuffers` on the KMS
    /// backend. No-op safety: errors are logged, never panicked.
    pub(crate) fn present_frame(&self) {
        // SAFETY: the caller (alacritty's swap_buffers path) guarantees one
        // swap per present.
        if let Err(err) = unsafe { self.present.present(&self.surface) } {
            tracing::error!("KMS present failed: {err}");
            // On EBUSY the previous flip hadn't completed; the frame was
            // skipped. Request a redraw so its content is re-rendered once
            // the display is ready.
            let is_busy =
                matches!(err, alacritty_kms::Error::Io(e) if e.raw_os_error() == Some(libc::EBUSY));
            if is_busy {
                self.request_redraw();
            }
        }
    }

    /// Notify the presentation context that a page flip completed, so the
    /// previous scanout buffer can be released.
    pub(crate) fn complete_flip(&self) {
        self.present.complete_flip();
    }

    /// Update the autorepeat parameters at runtime (config hot-reload).
    ///
    /// Updates the process-wide autorepeat config; the event loop reads it on
    /// each poll iteration.
    pub(crate) fn set_autorepeat(&self, delay_ms: u64, interval_ms: u64) {
        super::event_loop::autorepeat_config(None).set(delay_ms, interval_ms);
    }

    pub(crate) fn current_monitor(&self) -> Option<MonitorHandle> {
        Some(self.monitor.clone())
    }

    pub(crate) fn available_monitors(&self) -> VecDeque<MonitorHandle> {
        VecDeque::from([self.monitor.clone()])
    }

    pub(crate) fn primary_monitor(&self) -> Option<MonitorHandle> {
        Some(self.monitor.clone())
    }

    pub(crate) fn set_theme(&self, _theme: Option<Theme>) {}

    pub(crate) fn theme(&self) -> Option<Theme> {
        None
    }

    pub(crate) fn set_content_protected(&self, _protected: bool) {}

    pub(crate) fn has_focus(&self) -> bool {
        true
    }

    pub(crate) fn title(&self) -> String {
        String::new()
    }

    /// The GBM surface backing this window.
    #[allow(dead_code)]
    pub(crate) fn surface(&self) -> &Arc<GbmSurface> {
        &self.surface
    }

    /// The raw window handle (GBM surface pointer).
    #[cfg(feature = "rwh_06")]
    pub(crate) fn raw_window_handle_rwh_06(
        &self,
    ) -> Result<raw_window_handle::RawWindowHandle, raw_window_handle::HandleError> {
        let ptr = self.surface.raw_surface_ptr();
        // SAFETY: `ptr` is the live GBM surface pointer owned by this window.
        unsafe { raw_handle::raw_window_handle(ptr) }
    }

    /// The raw display handle (GBM device pointer).
    #[cfg(feature = "rwh_06")]
    pub(crate) fn raw_display_handle_rwh_06(
        &self,
    ) -> Result<raw_window_handle::RawDisplayHandle, raw_window_handle::HandleError> {
        Ok(raw_handle::raw_display_handle(&self.display))
    }
}

/// A KMS device id (all input comes from the same seat).
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DeviceId(u64);

impl DeviceId {
    pub(crate) const fn dummy() -> Self {
        Self(0)
    }
}

use crate::raw_window_handle;
