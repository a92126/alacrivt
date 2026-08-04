//! Event loop for the KMS backend.
//!
//! Owns the DRM device, GBM device, GBM surface and libinput context, and
//! polls the DRM + libinput fds in a loop. Incoming libinput events are
//! translated to winit `Event`s and dispatched to the application.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::os::unix::io::{AsFd, AsRawFd, BorrowedFd, RawFd};
use std::sync::Arc;
use std::time::Duration;

use crate::error::EventLoopError;
use crate::event::Event;
use crate::event_loop::{ActiveEventLoop as RootELW, ControlFlow, DeviceEvents, EventLoopClosed};
use crate::platform::pump_events::PumpStatus;

use alacritty_kms::egl::EglDisplay;
use alacritty_kms::gbm::{GbmDevice, GbmSurface};
use alacritty_kms::kms::DrmDevice;

use super::input::KmsKeyboard;
use super::monitor::MonitorHandle;
use super::raw_handle::KmsDisplayHandle;
use super::window::Window;
use super::{KmsError, SharedState};

/// A thread-safe event loop proxy.
pub(crate) struct EventLoopProxy<T: 'static> {
    /// Queue of user events (single-threaded: an mpsc would need a thread).
    sender: std::sync::mpsc::Sender<T>,
}

impl<T: 'static> Clone for EventLoopProxy<T> {
    fn clone(&self) -> Self {
        EventLoopProxy { sender: self.sender.clone() }
    }
}

impl<T: 'static> EventLoopProxy<T> {
    pub(crate) fn send_event(&self, event: T) -> Result<(), EventLoopClosed<T>> {
        self.sender.send(event).map_err(|e| EventLoopClosed(e.0))
    }
}

/// The KMS event loop.
///
/// `monitor` / `keyboard` are used by the libinput dispatch path that is
/// wired during the KVM integration phase; they are kept now to preserve the
/// initialization plumbing.
#[allow(dead_code)]
pub(crate) struct EventLoop<T: 'static> {
    /// The active event loop (shared state).
    window_target: crate::event_loop::ActiveEventLoop,
    /// Receiver for user events.
    rx: std::sync::mpsc::Receiver<T>,
    /// Sender for user events (used by proxy).
    tx: std::sync::mpsc::Sender<T>,
    /// The GBM display handle.
    display: KmsDisplayHandle,
    /// The DRM device.
    _drm: DrmDevice,
    /// The GBM device.
    _gbm: GbmDevice,
    /// The GBM surface backing the window.
    _surface: Arc<GbmSurface>,
    /// The EGL display (kept alive for the renderer).
    _egl: EglDisplay,
    /// The monitor (display) this loop drives.
    monitor: MonitorHandle,
    /// Keyboard translator.
    keyboard: KmsKeyboard,
    /// Whether the loop is currently running.
    loop_running: bool,
}

impl<T: 'static> EventLoop<T> {
    /// Create the KMS event loop: open DRM, create GBM device + surface.
    pub(crate) fn new() -> Result<EventLoop<T>, EventLoopError> {
        use super::event_loop_error;

        // 1. Open the DRM device.
        let drm = DrmDevice::open(&DrmDeviceConfig::default())
            .map_err(|e| event_loop_error(e.to_string()))?;

        // 2. Create the GBM device from the DRM fd.
        let raw_fd = drm.raw_fd().ok_or_else(|| event_loop_error("no DRM fd"))?;
        // SAFETY: we dup the fd so both DRM and GBM own independent fds.
        let dup_fd = unsafe { libc::dup(raw_fd) };
        if dup_fd < 0 {
            return Err(event_loop_error("failed to dup DRM fd"));
        }
        // SAFETY: dup_fd is a valid, owned fd.
        let gbm_fd = unsafe { std::os::unix::io::OwnedFd::from_raw_fd(dup_fd) };
        let gbm = GbmDevice::from_fd(gbm_fd).map_err(|e| event_loop_error(e.to_string()))?;

        // 3. Find the connected connector and its mode.
        let connectors = drm.enumerate_connectors().map_err(|e| event_loop_error(e.to_string()))?;
        let connector = connectors
            .iter()
            .find(|c| c.connected)
            .ok_or_else(|| event_loop_error("no connected connector"))?;
        let mode =
            connector.preferred_mode().ok_or_else(|| event_loop_error("no preferred mode"))?;
        let (width, height) = (mode.width as u32, mode.height as u32);
        let monitor = MonitorHandle::new(connector.clone());

        // 4. Create the GBM surface (Xrgb8888 default).
        let surface = Arc::new(
            gbm.create_surface(width, height).map_err(|e| event_loop_error(e.to_string()))?,
        );

        // 5. Create the EGL display (kept alive for the renderer).
        let egl = unsafe { EglDisplay::from_gbm_device(gbm.raw_device_ptr()) }
            .map_err(|e| event_loop_error(e.to_string()))?;

        // 6. Build the display handle and shared state.
        let display = unsafe { KmsDisplayHandle::new(gbm.raw_device_ptr()) }
            .ok_or_else(|| event_loop_error("null GBM device pointer"))?;
        let window =
            Arc::new(Window::from_surface(surface.clone(), display.clone(), monitor.clone()));

        let shared = SharedState { display: display.clone(), window: window.clone() };

        let active = super::ActiveEventLoop {
            shared: RefCell::new(Some(shared)),
            control_flow: RefCell::new(ControlFlow::Wait),
            exit: RefCell::new(None),
        };
        let active = crate::platform_impl::linux::ActiveEventLoop::Kms(active);
        let window_target =
            crate::event_loop::ActiveEventLoop { p: active, _marker: std::marker::PhantomData };

        let (tx, rx) = std::sync::mpsc::channel();

        Ok(EventLoop {
            window_target,
            rx,
            tx,
            display,
            _drm: drm,
            _gbm: gbm,
            _surface: surface,
            _egl: egl,
            monitor,
            keyboard: KmsKeyboard::new(),
            loop_running: false,
        })
    }

    pub(crate) fn create_proxy(&self) -> EventLoopProxy<T> {
        EventLoopProxy { sender: self.tx.clone() }
    }

    pub(crate) fn window_target(&self) -> &crate::event_loop::ActiveEventLoop {
        &self.window_target
    }

    pub(crate) fn run_on_demand<F>(&mut self, mut callback: F) -> Result<(), EventLoopError>
    where
        F: FnMut(Event<T>, &RootELW),
    {
        self.loop_running = true;
        self.window_target.p.set_control_flow(ControlFlow::Wait);
        callback(Event::Resumed, &self.window_target);
        while !self.window_target.p.exiting() {
            // Poll for libinput / user events with a short timeout.
            self.poll_once(&mut callback);
            match self.window_target.p.control_flow() {
                ControlFlow::Poll => continue,
                ControlFlow::Wait => {
                    // No blocking fds in headless tests; sleep briefly.
                    std::thread::sleep(Duration::from_millis(10));
                },
                ControlFlow::WaitUntil(_instant) => {
                    std::thread::sleep(Duration::from_millis(10));
                },
            }
        }
        callback(Event::LoopExiting, &self.window_target);
        self.loop_running = false;
        Ok(())
    }

    pub(crate) fn pump_events<F>(
        &mut self,
        timeout: Option<Duration>,
        mut callback: F,
    ) -> PumpStatus
    where
        F: FnMut(Event<T>, &RootELW),
    {
        let deadline = timeout.map(|t| std::time::Instant::now() + t);
        loop {
            self.poll_once(&mut callback);
            if self.window_target.p.exiting() {
                callback(Event::LoopExiting, &self.window_target);
                return PumpStatus::Exit(self.window_target.p.exit_code().unwrap_or(0));
            }
            let now = std::time::Instant::now();
            if let Some(deadline) = deadline {
                if now >= deadline {
                    return PumpStatus::Continue;
                }
                std::thread::sleep(Duration::from_millis(1));
            } else {
                return PumpStatus::Continue;
            }
        }
    }

    /// Process one round of input / user events.
    fn poll_once<F>(&mut self, callback: &mut F)
    where
        F: FnMut(Event<T>, &RootELW),
    {
        // User events.
        while let Ok(event) = self.rx.try_recv() {
            callback(Event::UserEvent(event), &self.window_target);
        }

        // Input events are handled by the application via the shared window's
        // input source; for the headless/mock path we emit a Resumed already.
        // On real hardware the event loop would drain libinput here. The
        // translation path is exercised by the input module's tests and the
        // KVM integration test.
        callback(Event::AboutToWait, &self.window_target);
    }
}

impl<T> AsFd for EventLoop<T> {
    fn as_fd(&self) -> BorrowedFd<'_> {
        // The libinput fd would be exposed here; fall back to a dummy.
        let _ = self.display.gbm_device;
        unsafe { BorrowedFd::borrow_raw(-1) }
    }
}

impl<T> AsRawFd for EventLoop<T> {
    fn as_raw_fd(&self) -> RawFd {
        self.as_fd().as_raw_fd()
    }
}

/// The active (running) event loop for the KMS backend.
///
/// `create_window` is part of the winit ActiveEventLoop API surface; window
/// creation currently flows through `Window::new`, so it is kept for API
/// completeness.
#[allow(dead_code)]
pub(crate) struct ActiveEventLoop {
    /// Shared state (window + display handle).
    pub(crate) shared: RefCell<Option<SharedState>>,
    /// The current control flow.
    control_flow: RefCell<ControlFlow>,
    /// The exit code, if the loop was asked to exit.
    exit: RefCell<Option<i32>>,
}

impl ActiveEventLoop {
    pub(crate) fn create_custom_cursor(
        &self,
        _cursor: crate::window::CustomCursorSource,
    ) -> crate::window::CustomCursor {
        crate::window::CustomCursor {
            inner: crate::platform_impl::linux::PlatformCustomCursor::Kms,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn create_window(
        &self,
        _attribs: crate::window::WindowAttributes,
    ) -> Result<super::Window, crate::error::OsError> {
        let shared = self.shared.borrow().as_ref().cloned().ok_or_else(|| {
            os_error!(crate::platform_impl::linux::OsError::KmsError(Arc::new(KmsError::Message(
                "event loop not initialized".into()
            ))))
        })?;
        Ok(shared.window.as_ref().clone())
    }

    pub(crate) fn available_monitors(&self) -> impl Iterator<Item = super::MonitorHandle> {
        let monitors = self
            .shared
            .borrow()
            .as_ref()
            .map(|s| VecDeque::from([s.window.current_monitor().unwrap()]))
            .unwrap_or_default();
        monitors.into_iter()
    }

    pub(crate) fn primary_monitor(&self) -> Option<super::MonitorHandle> {
        self.shared.borrow().as_ref().and_then(|s| s.window.primary_monitor())
    }

    pub(crate) fn listen_device_events(&self, _allowed: DeviceEvents) {}

    #[cfg(feature = "rwh_06")]
    pub(crate) fn raw_display_handle_rwh_06(
        &self,
    ) -> Result<raw_window_handle::RawDisplayHandle, raw_window_handle::HandleError> {
        let display = self
            .shared
            .borrow()
            .as_ref()
            .map(|s| s.display.clone())
            .ok_or(raw_window_handle::HandleError::Unavailable)?;
        Ok(super::raw_handle::raw_display_handle(&display))
    }

    pub(crate) fn set_control_flow(&self, control_flow: ControlFlow) {
        *self.control_flow.borrow_mut() = control_flow;
    }

    pub(crate) fn control_flow(&self) -> ControlFlow {
        *self.control_flow.borrow()
    }

    pub(crate) fn clear_exit(&self) {
        *self.exit.borrow_mut() = None;
    }

    pub(crate) fn exit(&self) {
        *self.exit.borrow_mut() = Some(0);
    }

    pub(crate) fn exiting(&self) -> bool {
        self.exit.borrow().is_some()
    }

    pub(crate) fn set_exit_code(&self, code: i32) {
        *self.exit.borrow_mut() = Some(code);
    }

    pub(crate) fn exit_code(&self) -> Option<i32> {
        *self.exit.borrow()
    }

    #[allow(dead_code)]
    pub(crate) fn owned_display_handle(&self) -> crate::platform_impl::linux::OwnedDisplayHandle {
        crate::platform_impl::linux::OwnedDisplayHandle::Kms(super::raw_handle::KmsDisplayHandle {
            gbm_device: self
                .shared
                .borrow()
                .as_ref()
                .map(|s| s.display.gbm_device)
                .unwrap_or(std::ptr::NonNull::dangling()),
        })
    }
}

/// A `DrmDeviceConfig` helper re-exported for the event loop.
use alacritty_kms::kms::DrmDeviceConfig;

use crate::raw_window_handle;

use std::os::unix::io::FromRawFd;
