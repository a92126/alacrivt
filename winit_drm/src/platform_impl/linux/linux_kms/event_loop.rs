//! Event loop for the KMS backend.
//!
//! Owns the DRM device, GBM device, GBM surface and libinput context, and
//! polls the DRM + libinput fds in a loop. Incoming libinput events are
//! translated to winit `Event`s and dispatched to the application.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::os::unix::io::{AsFd, AsRawFd, BorrowedFd, RawFd};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::error::EventLoopError;
use crate::event::Event;
use crate::event_loop::{ActiveEventLoop as RootELW, ControlFlow, DeviceEvents, EventLoopClosed};
use crate::platform::pump_events::PumpStatus;

use alacritty_kms::egl::EglDisplay;
use alacritty_kms::gbm::{GbmDevice, GbmSurface};
use alacritty_kms::input::{LibinputContext, Seat};
use alacritty_kms::kms::{DrmDevice, PresentContext};

use super::input::{event_is_modifier, KmsKeyboard};
use super::monitor::MonitorHandle;
use super::raw_handle::KmsDisplayHandle;
use super::window::{DeviceId, Window};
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
pub(crate) struct EventLoop<T: 'static> {
    /// The active event loop (shared state).
    window_target: crate::event_loop::ActiveEventLoop,
    /// Receiver for user events.
    rx: std::sync::mpsc::Receiver<T>,
    /// Sender for user events (used by proxy).
    tx: std::sync::mpsc::Sender<T>,
    /// The DRM device (shared with the presentation path).
    drm: Arc<Mutex<DrmDevice>>,
    /// The GBM device.
    _gbm: GbmDevice,
    /// The GBM surface backing the window.
    _surface: Arc<GbmSurface>,
    /// The EGL display (kept alive for the renderer).
    _egl: EglDisplay,
    /// Keyboard translator.
    keyboard: KmsKeyboard,
    /// The libinput seat (input events; shared with the VT-switch hooks).
    seat: Arc<Mutex<Seat<LibinputContext>>>,
    /// Whether the libinput seat is currently suspended (VT switch away).
    input_suspended: bool,
    /// Key autorepeat state (KMS has no window system to generate repeats).
    key_repeat: Option<KeyRepeatState>,
    /// Shared autorepeat configuration (runtime-updatable on config reload).
    autorepeat: &'static AutorepeatConfig,
    /// The libseat session (rootless DRM access + VT switching), if available.
    _seat_session: Option<Arc<alacritty_kms::seat::SeatSession>>,
    /// The libseat session state (VT-switch hooks), if available.
    _session_state: Option<SessionState>,
    /// Eventfd used by the SIGUSR1/SIGUSR2 handlers to notify the event loop
    /// of a VT switch (drained in `poll_once`).
    vt_signal_fd: Option<std::os::fd::OwnedFd>,
    /// Whether the loop is currently running.
    loop_running: bool,
    /// Whether `WindowEvent::Focused(true)` has been dispatched.
    ///
    /// KMS owns the whole display (single window, always focused); the
    /// window is reported as focused exactly once at startup so alacritty
    /// draws the normal (solid/blinking) cursor instead of the unfocused
    /// hollow box. Mirrors Wayland's keyboard-Enter focus event, but for the
    /// single-window KMS case a one-shot dispatch suffices.
    focused_sent: bool,
}

/// Default autorepeat delay before the first repeat (milliseconds).
///
/// Matches X11's `xset r rate` default (500ms) for consistency with desktop
/// behavior; configurable via `keyboard.repeat_delay` in alacritty.toml.
const KEY_REPEAT_DELAY_MS: u64 = 500;
/// Default interval between subsequent repeats (milliseconds).
///
/// Matches X11's `xset r rate` default (~30Hz).
const KEY_REPEAT_INTERVAL_MS: u64 = 33;

/// Process-wide autorepeat configuration.
///
/// Stored globally so it can be updated at runtime (e.g. on `alacritty.toml`
/// reload) without rebuilding the event loop. The KMS event loop reads the
/// current values on each poll iteration.
#[derive(Debug)]
pub(crate) struct AutorepeatConfig {
    /// Delay before the first repeat (milliseconds).
    pub delay_ms: std::sync::atomic::AtomicU64,
    /// Interval between subsequent repeats (milliseconds).
    pub interval_ms: std::sync::atomic::AtomicU64,
}

impl AutorepeatConfig {
    /// Update the autorepeat parameters.
    pub fn set(&self, delay_ms: u64, interval_ms: u64) {
        self.delay_ms.store(delay_ms, std::sync::atomic::Ordering::Relaxed);
        self.interval_ms.store(interval_ms, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Access the process-wide autorepeat configuration (initialized with the
/// given values on first call).
pub(crate) fn autorepeat_config(initial: Option<(u64, u64)>) -> &'static AutorepeatConfig {
    use std::sync::OnceLock;
    static CONFIG: OnceLock<AutorepeatConfig> = OnceLock::new();
    CONFIG.get_or_init(|| {
        let (delay, interval) = initial.unwrap_or((KEY_REPEAT_DELAY_MS, KEY_REPEAT_INTERVAL_MS));
        AutorepeatConfig {
            delay_ms: std::sync::atomic::AtomicU64::new(delay),
            interval_ms: std::sync::atomic::AtomicU64::new(interval),
        }
    })
}

/// State for synthesizing key repeats for a held key.
struct KeyRepeatState {
    /// The evdev keycode of the held key.
    keycode: u32,
    /// The key event template to resend with `repeat: true`.
    key_event: crate::event::KeyEvent,
    /// When the next repeat should fire.
    next_repeat: std::time::Instant,
    /// Whether the initial delay has elapsed (repeat interval applies after).
    repeating: bool,
}

/// Shared session state used by libseat enable/disable callbacks and the
/// SIGUSR1/SIGUSR2 VT-switch signal handlers.
///
/// The callbacks suspend/resume the presentation path on VT switches:
/// `disable_seat` releases DRM master and restores the CRTC; `enable_seat`
/// re-acquires master and resumes rendering.
#[derive(Clone)]
struct SessionState {
    /// Whether the DRM session is currently active (holds master).
    active: Arc<std::sync::atomic::AtomicBool>,
    /// The presentation context (filled after window creation).
    present: Arc<Mutex<Option<Arc<PresentContext>>>>,
    /// Set to request a redraw (used to repaint the first frame after a VT
    /// switch back, when the display is otherwise idle).
    redraw_requested: Arc<std::sync::atomic::AtomicBool>,
    /// Whether libinput has been suspended for a VT switch away. The event
    /// loop reconciles the real libinput context against this flag.
    input_suspended: Arc<std::sync::atomic::AtomicBool>,
}

impl SessionState {
    /// Resume rendering: re-acquire DRM master and re-run first-frame set_crtc.
    pub(crate) fn resume(&self) {
        self.active.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Ok(present) = self.present.lock() {
            if let Some(present) = present.as_ref() {
                let _ = present.resume();
            }
        }
        // Ask the event loop to resume libinput processing (re-open devices).
        self.input_suspended.store(false, std::sync::atomic::Ordering::SeqCst);
        // The display is otherwise idle (no damage-driven redraw), so force a
        // repaint to re-run the first-frame set_crtc path.
        self.redraw_requested.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// Suspend rendering: restore CRTC, drop framebuffers and release master.
    pub(crate) fn suspend(&self) {
        self.active.store(false, std::sync::atomic::Ordering::SeqCst);
        // Ask the event loop to suspend libinput processing (VT switch away).
        self.input_suspended.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Ok(present) = self.present.lock() {
            if let Some(present) = present.as_ref() {
                let _ = present.suspend();
            }
        }
    }

    /// Build the libseat enable/disable hooks that drive this state.
    fn hooks(&self) -> alacritty_kms::seat::SeatHooks {
        let enable_state = self.clone();
        let disable_state = self.clone();
        alacritty_kms::seat::SeatHooks {
            enable: Arc::new(move || {
                tracing::info!("libseat enable_seat: resuming rendering");
                enable_state.resume();
            }),
            disable: Arc::new(move || {
                tracing::info!("libseat disable_seat: suspending rendering");
                disable_state.suspend();
                // The SeatSession C trampoline acknowledges the disable
                // (libseat_disable_seat) automatically.
            }),
        }
    }
}

/// Global holder for the session state, so the SIGUSR1/SIGUSR2 signal
/// handlers (which have no closure context) can suspend/resume rendering.
fn global_session_state() -> &'static std::sync::Mutex<Option<SessionState>> {
    use std::sync::OnceLock;
    static STATE: OnceLock<std::sync::Mutex<Option<SessionState>>> = OnceLock::new();
    STATE.get_or_init(|| std::sync::Mutex::new(None))
}

/// Global signal → pipe bridge.
///
/// Signal handlers must be async-signal-safe, so they only `write()` a byte
/// to a pipe (1 = SIGUSR1/resume, 2 = SIGUSR2/suspend); the event loop reads
/// the pipe and runs the real suspend/resume logic (which takes mutexes and
/// issues DRM ioctls, neither safe in signal context).
fn vt_signal_fd() -> &'static std::sync::OnceLock<std::os::fd::OwnedFd> {
    use std::sync::OnceLock;
    static FD: OnceLock<std::os::fd::OwnedFd> = OnceLock::new();
    &FD
}

/// VT-switch signal handler: SIGUSR1 = VT acquired (resume), SIGUSR2 = VT
/// released (suspend).
///
/// Only performs an async-signal-safe `write()` to the pipe; the event loop
/// drains it and performs the actual session switch.
extern "C" fn vt_signal_handler(sig: i32) {
    // SAFETY: pipe write is async-signal-safe.
    let fd = match vt_signal_fd().get() {
        Some(fd) => fd,
        None => return,
    };
    let byte = match sig {
        libc::SIGUSR1 => 1u8,
        libc::SIGUSR2 => 2u8,
        _ => return,
    };
    // SAFETY: write to a valid pipe fd; ignore errors (e.g. full).
    unsafe {
        let _ = libc::write(fd.as_raw_fd(), &byte as *const u8 as *const _, 1);
    }
}

/// Install the SIGUSR1/SIGUSR2 VT-switch signal handlers.
///
/// Creates a self-pipe whose read end is returned for the event loop to
/// poll/drain.
fn install_vt_signal_handlers() -> std::os::fd::OwnedFd {
    use std::os::fd::{FromRawFd, OwnedFd};

    // Create a non-blocking self-pipe used to deliver signals.
    let mut fds = [0 as libc::c_int; 2];
    let ret = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) };
    if ret < 0 {
        panic!("pipe2() failed: {}", std::io::Error::last_os_error());
    }
    // SAFETY: `fds[0]`/`fds[1]` are valid, owned fds (write end, read end).
    let read_fd = unsafe { OwnedFd::from_raw_fd(fds[0]) };
    let write_fd = unsafe { OwnedFd::from_raw_fd(fds[1]) };
    let _ = vt_signal_fd().set(write_fd);

    // SAFETY: the handlers are C-compatible and only write to the pipe.
    unsafe {
        libc::signal(libc::SIGUSR1, vt_signal_handler as libc::sighandler_t);
        libc::signal(libc::SIGUSR2, vt_signal_handler as libc::sighandler_t);
    }

    read_fd
}

/// Request a VT switch via the kernel's VT_ACTIVATE ioctl.
///
/// Used when libseat is unavailable (no seat manager). Opens `/dev/tty0` and
/// issues VT_ACTIVATE + VT_WAITACTIVE to switch to `vt`.
fn kernel_vt_switch(vt: i32) -> Result<(), String> {
    // VT_ACTIVATE / VT_WAITACTIVE ioctl codes (linux/vt.h).
    const VT_ACTIVATE: libc::c_ulong = 0x5606;
    const VT_WAITACTIVE: libc::c_ulong = 0x5607;

    let tty0_path = std::ffi::CString::new("/dev/tty0").expect("no NUL in path");
    let fd = unsafe { libc::open(tty0_path.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(format!("open /dev/tty0: {}", std::io::Error::last_os_error()));
    }

    // SAFETY: `fd` is a valid tty fd.
    let ret = unsafe { libc::ioctl(fd, VT_ACTIVATE, vt) };
    if ret < 0 {
        let err = std::io::Error::last_os_error();
        unsafe { libc::close(fd) };
        return Err(format!("VT_ACTIVATE({vt}): {err}"));
    }

    // Wait for the switch to complete.
    let ret = unsafe { libc::ioctl(fd, VT_WAITACTIVE, vt) };
    unsafe { libc::close(fd) };
    if ret < 0 {
        return Err(format!("VT_WAITACTIVE({vt}): {}", std::io::Error::last_os_error()));
    }

    Ok(())
}

/// Map a function key (F1..F12) to its VT number (1..12).
fn physical_function_key_vt(key: crate::keyboard::PhysicalKey) -> i32 {
    use crate::keyboard::{KeyCode, PhysicalKey};
    match key {
        PhysicalKey::Code(KeyCode::F1) => 1,
        PhysicalKey::Code(KeyCode::F2) => 2,
        PhysicalKey::Code(KeyCode::F3) => 3,
        PhysicalKey::Code(KeyCode::F4) => 4,
        PhysicalKey::Code(KeyCode::F5) => 5,
        PhysicalKey::Code(KeyCode::F6) => 6,
        PhysicalKey::Code(KeyCode::F7) => 7,
        PhysicalKey::Code(KeyCode::F8) => 8,
        PhysicalKey::Code(KeyCode::F9) => 9,
        PhysicalKey::Code(KeyCode::F10) => 10,
        PhysicalKey::Code(KeyCode::F11) => 11,
        PhysicalKey::Code(KeyCode::F12) => 12,
        _ => 0,
    }
}

impl<T: 'static> EventLoop<T> {
    /// Create the KMS event loop: open DRM, create GBM device + surface.
    ///
    /// `autorepeat` optionally overrides the key repeat parameters
    /// `(delay_ms, interval_ms)`; defaults are used when `None`.
    pub(crate) fn new(autorepeat: Option<(u64, u64)>) -> Result<EventLoop<T>, EventLoopError> {
        use super::event_loop_error;

        // Initialize the process-wide autorepeat config (first caller wins;
        // later reloads update it via `set_autorepeat`).
        let autorepeat = autorepeat_config(autorepeat);

        // Shared redraw flag: the VT-switch resume path sets it to force a
        // repaint after switching back; poll_once drains it into a
        // `RedrawRequested` event.
        let redraw_requested = Arc::new(std::sync::atomic::AtomicBool::new(false));

        // 1. Open the DRM device (shared with the presentation path).
        //
        // Try libseat first for rootless access (a seat manager like
        // logind/seatd grants DRM fds to unprivileged users); fall back to a
        // direct open (requires root).
        let mut seat_session = None;
        let mut session_state = None;
        let mut drm_raw = None;
        {
            use std::path::Path;

            // Probe for a seat session and rootless DRM fd. A session with
            // VT-switch hooks is opened; if successful we get a DRM fd and
            // keep the session for dispatch.
            let probe = (|| -> std::result::Result<
                (
                    Arc<alacritty_kms::seat::SeatSession>,
                    SessionState,
                    std::os::fd::OwnedFd,
                ),
                alacritty_kms::Error,
            > {
                let state = SessionState {
                    active: Arc::new(std::sync::atomic::AtomicBool::new(true)),
                    present: Arc::new(Mutex::new(None)),
                    redraw_requested: redraw_requested.clone(),
                    input_suspended: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                };
                let hooks = state.hooks();
                let session = alacritty_kms::seat::SeatSession::open(hooks)?;
                let (fd, _device_id) =
                    session.open_device(Path::new(&DrmDeviceConfig::default().path))?;
                Ok((Arc::new(session), state, fd))
            })();

            if let Ok((session, state, fd)) = probe {
                match DrmDevice::open_with_fd(fd) {
                    Ok(device) => {
                        use alacritty_kms::traits::DrmDeviceOps as _;
                        let _ = device.acquire_master();
                        tracing::info!(
                            "KMS DRM opened via libseat (seat '{}')",
                            session.seat_name()
                        );
                        drm_raw = Some(device);
                        seat_session = Some(session);
                        session_state = Some(state);
                    },
                    Err(e) => tracing::warn!("libseat DRM open_with_fd failed: {e}"),
                }
            } else {
                tracing::info!("libseat not available; using direct DRM open");
            }
        }
        if drm_raw.is_none() {
            drm_raw = Some(
                DrmDevice::open(&DrmDeviceConfig::default())
                    .map_err(|e| event_loop_error(e.to_string()))?,
            );
        }
        let drm_raw = drm_raw.expect("DRM device must be opened");
        let drm = Arc::new(Mutex::new(drm_raw));

        // Always install SIGUSR1/SIGUSR2 VT-switch handling as a general
        // fallback: it covers the direct-open case and also catches VT
        // switches that a seat manager might not deliver (e.g. the builtin
        // backend). The global state is filled once the presentation context
        // exists.
        if let Some(state) = &session_state {
            if let Ok(mut global) = global_session_state().lock() {
                *global = Some(state.clone());
            }
        } else {
            tracing::info!("libseat unavailable; installing SIGUSR1/SIGUSR2 VT handlers");
            let state = SessionState {
                active: Arc::new(std::sync::atomic::AtomicBool::new(true)),
                present: Arc::new(Mutex::new(None)),
                redraw_requested: redraw_requested.clone(),
                input_suspended: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            };
            if let Ok(mut global) = global_session_state().lock() {
                *global = Some(state.clone());
            }
            session_state = Some(state);
        }
        let vt_signal_fd = Some(install_vt_signal_handlers());

        // 2. Create the GBM device from the DRM fd.
        let drm_guard = drm.lock().map_err(|_| event_loop_error("DRM device lock poisoned"))?;
        let raw_fd = drm_guard.raw_fd().ok_or_else(|| event_loop_error("no DRM fd"))?;
        // SAFETY: we dup the fd so both DRM and GBM own independent fds.
        let dup_fd = unsafe { libc::dup(raw_fd) };
        if dup_fd < 0 {
            return Err(event_loop_error("failed to dup DRM fd"));
        }
        // SAFETY: dup_fd is a valid, owned fd.
        let gbm_fd = unsafe { std::os::unix::io::OwnedFd::from_raw_fd(dup_fd) };
        let gbm = GbmDevice::from_fd(gbm_fd).map_err(|e| event_loop_error(e.to_string()))?;

        // 3. Find the connected connector and its mode.
        let connectors =
            drm_guard.enumerate_connectors().map_err(|e| event_loop_error(e.to_string()))?;
        let connector = connectors
            .iter()
            .find(|c| c.connected)
            .ok_or_else(|| event_loop_error("no connected connector"))?;
        let mode =
            connector.preferred_mode().ok_or_else(|| event_loop_error("no preferred mode"))?;
        let (width, height) = (mode.width as u32, mode.height as u32);
        let monitor = MonitorHandle::new(connector.clone());

        // 3b. Pick the CRTC for presentation.
        let crtcs = drm_guard.enumerate_crtcs().map_err(|e| event_loop_error(e.to_string()))?;
        let crtc = *crtcs.first().ok_or_else(|| event_loop_error("no CRTC available"))?;
        let connector = connector.clone();
        let mode = mode.clone();
        drop(drm_guard);

        // 4. Create the GBM surface (Xrgb8888 default).
        let surface = Arc::new(
            gbm.create_surface(width, height).map_err(|e| event_loop_error(e.to_string()))?,
        );

        // 5. Create the EGL display (kept alive for the renderer).
        let egl = unsafe { EglDisplay::from_gbm_device(gbm.raw_device_ptr()) }
            .map_err(|e| event_loop_error(e.to_string()))?;

        // 5b. Create the presentation context (first-frame set_crtc + flips).
        let present = Arc::new(
            PresentContext::new(drm.clone(), crtc, connector, mode)
                .map_err(|e| event_loop_error(e.to_string()))?,
        );

        // Wire the presentation context into the VT-switch hooks (shared by
        // both the libseat callbacks and the SIGUSR signal handlers).
        if let Some(state) = &session_state {
            if let Ok(mut present_slot) = state.present.lock() {
                *present_slot = Some(present.clone());
            }
            if let Ok(mut global) = global_session_state().lock() {
                *global = Some(state.clone());
            }
        }

        // 6. Build the display handle and shared state.
        let display = unsafe { KmsDisplayHandle::new(gbm.raw_device_ptr()) }
            .ok_or_else(|| event_loop_error("null GBM device pointer"))?;
        let window = Arc::new(Window::from_surface(
            surface.clone(),
            display.clone(),
            monitor.clone(),
            present.clone(),
            redraw_requested.clone(),
        ));

        let shared =
            SharedState { display: display.clone(), window: window.clone(), redraw_requested };

        let active = super::ActiveEventLoop {
            shared: RefCell::new(Some(shared)),
            control_flow: RefCell::new(ControlFlow::Wait),
            exit: RefCell::new(None),
        };
        let active = crate::platform_impl::linux::ActiveEventLoop::Kms(active);
        let window_target =
            crate::event_loop::ActiveEventLoop { p: active, _marker: std::marker::PhantomData };

        // 7. Create the libinput seat on seat0 (rootless device access via
        // the libseat session when available).
        let context = LibinputContext::new("seat0", seat_session.clone())
            .map_err(|e| event_loop_error(e.to_string()))?;
        let seat =
            Seat::with_default_keymap(context).map_err(|e| event_loop_error(e.to_string()))?;
        let seat = Arc::new(Mutex::new(seat));

        let (tx, rx) = std::sync::mpsc::channel();

        Ok(EventLoop {
            window_target,
            rx,
            tx,
            drm,
            _gbm: gbm,
            _surface: surface,
            _egl: egl,
            keyboard: KmsKeyboard::new(),
            seat,
            input_suspended: false,
            key_repeat: None,
            autorepeat,
            _seat_session: seat_session,
            _session_state: session_state,
            vt_signal_fd,
            loop_running: false,
            focused_sent: false,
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
        use crate::event::StartCause;

        self.loop_running = true;
        self.window_target.p.set_control_flow(ControlFlow::Wait);

        // Initial iteration: emit `NewEvents(Init)` + `Resumed` so the
        // application can create its initial window (alacritty creates the
        // window in `StartCause::Init`).
        callback(Event::NewEvents(StartCause::Init), &self.window_target);
        callback(Event::Resumed, &self.window_target);

        while !self.window_target.p.exiting() {
            // Emit `NewEvents` with the appropriate cause for this iteration.
            let cause = match self.window_target.p.control_flow() {
                ControlFlow::Poll => StartCause::Poll,
                ControlFlow::Wait => StartCause::WaitCancelled {
                    start: std::time::Instant::now(),
                    requested_resume: None,
                },
                ControlFlow::WaitUntil(deadline) => {
                    let now = std::time::Instant::now();
                    if now < deadline {
                        StartCause::WaitCancelled { start: now, requested_resume: Some(deadline) }
                    } else {
                        StartCause::ResumeTimeReached { start: now, requested_resume: deadline }
                    }
                },
            };
            callback(Event::NewEvents(cause), &self.window_target);

            // Process one round of input / user events.
            self.poll_once(&mut callback);
            callback(Event::AboutToWait, &self.window_target);

            match self.window_target.p.control_flow() {
                ControlFlow::Poll => continue,
                ControlFlow::Wait => {
                    // Block until the libinput fd is readable or a short
                    // timeout elapses.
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
            let had_events = self.poll_once(&mut callback);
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
            } else if had_events {
                // A `None` timeout blocks until at least one event arrives.
                return PumpStatus::Continue;
            } else {
                // No event yet: keep polling (blocking semantics).
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    /// Process one round of input / user events.
    ///
    /// Returns `true` if any event was delivered (used by `pump_events` to
    /// implement blocking semantics for `timeout = None`).
    fn poll_once<F>(&mut self, callback: &mut F) -> bool
    where
        F: FnMut(Event<T>, &RootELW),
    {
        let mut had_events = false;

        // Dispatch libseat events (VT switch enable/disable callbacks).
        if let Some(session) = &self._seat_session {
            let _ = session.dispatch(0);
        }

        // Drain SIGUSR1/SIGUSR2 VT-switch notifications (delivered via the
        // eventfd by the async-signal-safe handler).
        self.drain_vt_signal();

        // KMS owns the whole display: the (single) window is always focused.
        // Report it as focused exactly once so alacritty draws the normal
        // solid/blinking cursor instead of the unfocused hollow box.
        if !self.focused_sent {
            self.focused_sent = true;
            callback(
                Event::WindowEvent {
                    window_id: crate::window::WindowId(self.window_id()),
                    event: crate::event::WindowEvent::Focused(true),
                },
                &self.window_target,
            );
            had_events = true;
        }

        // Reconcile the libinput suspend/resume state with the VT-switch
        // hooks (SIGUSR/libseat callbacks set the desired state).
        self.reconcile_input_state();

        // User events.
        while let Ok(event) = self.rx.try_recv() {
            callback(Event::UserEvent(event), &self.window_target);
            had_events = true;
        }

        // Drain completed DRM page-flip events so the fd doesn't stay
        // readable. Redraws are damage-driven (via `request_redraw` below),
        // so we don't synthesize `RedrawRequested` here — otherwise every
        // flip would trigger an immediate re-render in a busy loop.
        self.drain_drm_events();

        // A window's `request_redraw` sets this flag; drain it into a
        // `RedrawRequested` event (KMS has no vsync callback to drive this).
        if self.take_redraw_requested() {
            callback(
                Event::WindowEvent {
                    window_id: crate::window::WindowId(self.window_id()),
                    event: crate::event::WindowEvent::RedrawRequested,
                },
                &self.window_target,
            );
            had_events = true;
        }

        // Drain libinput events and translate them to winit window events.
        let seat_events = match self.seat.lock() {
            Ok(mut seat) => seat.poll().unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        if !seat_events.is_empty() {
            had_events = true;
            let window_id = self.window_id();
            let winit_window_id = crate::window::WindowId(window_id);
            let device_id = DeviceId::dummy();
            let mut last_sent_mods = self.keyboard.modifiers();

            // Track the held key for autorepeat as events are translated.
            let mut key_repeat = self.key_repeat.take();
            for seat_event in &seat_events {
                // Ctrl+Alt+Fn -> XF86Switch_VT_n: perform the VT switch here
                // (it is not a window/terminal key event).
                if let alacritty_kms::input::SeatEvent::SwitchVT { vt } = seat_event {
                    tracing::info!("Ctrl+Alt+F{vt}: switching VT");
                    if let Some(session) = &self._seat_session {
                        let _ = session.switch_session(*vt as i32);
                    } else if let Err(e) = kernel_vt_switch(*vt as i32) {
                        tracing::warn!("kernel VT_ACTIVATE({vt}) failed: {e}");
                    }
                    had_events = true;
                    continue;
                }

                if let Some(window_event) = super::input::seat_event_to_window_event(
                    &mut self.keyboard,
                    window_id,
                    device_id,
                    seat_event,
                ) {
                    // Emit `ModifiersChanged` before the key event whenever the
                    // modifier state changed since the last one was delivered
                    // (e.g. Ctrl held for a shortcut). This mirrors X11, where
                    // the modifier state is updated before each key press, so
                    // alacritty's bindings see the current mods.
                    let new_mods = self.keyboard.modifiers();
                    if new_mods != last_sent_mods {
                        last_sent_mods = new_mods;
                        callback(
                            Event::WindowEvent {
                                window_id: winit_window_id,
                                event: crate::event::WindowEvent::ModifiersChanged(
                                    crate::event::Modifiers::from(new_mods),
                                ),
                            },
                            &self.window_target,
                        );
                    }

                    if let crate::event::WindowEvent::KeyboardInput { event, .. } = &window_event {
                        let keycode = seat_event.keycode();
                        self.update_key_repeat(&mut key_repeat, keycode, event, seat_event);
                        self.handle_vt_switch(event);
                    }
                    callback(
                        Event::WindowEvent { window_id: winit_window_id, event: window_event },
                        &self.window_target,
                    );
                }
            }
            self.key_repeat = key_repeat;
        }

        // Synthesize key repeats for a held key.
        let repeat_window_id = crate::window::WindowId(self.window_id());
        if let Some(repeat) = self.key_repeat.as_mut() {
            let now = std::time::Instant::now();
            if now >= repeat.next_repeat {
                // Re-emit the key with `repeat: true`.
                let mut repeat_event = repeat.key_event.clone();
                repeat_event.repeat = true;
                callback(
                    Event::WindowEvent {
                        window_id: repeat_window_id,
                        event: crate::event::WindowEvent::KeyboardInput {
                            device_id: crate::event::DeviceId(
                                crate::platform_impl::linux::DeviceId::Kms(DeviceId::dummy()),
                            ),
                            event: repeat_event,
                            // Autorepeat is a real key press, not IME/SendEvent
                            // synthesis: `repeat: true` already flags it.
                            is_synthetic: false,
                        },
                    },
                    &self.window_target,
                );
                // Schedule the next repeat.
                let interval =
                    self.autorepeat.interval_ms.load(std::sync::atomic::Ordering::Relaxed);
                repeat.next_repeat = now
                    + std::time::Duration::from_millis(if repeat.repeating {
                        interval
                    } else {
                        repeat.repeating = true;
                        interval
                    });
                had_events = true;
            }
        }

        callback(Event::AboutToWait, &self.window_target);

        had_events
    }

    /// Handle Ctrl+Alt+F1..F12: switch to the corresponding virtual terminal.
    ///
    /// Uses libseat (`libseat_switch_session`) when a seat manager is
    /// available, otherwise falls back to the kernel `VT_ACTIVATE` ioctl.
    fn handle_vt_switch(&self, event: &crate::event::KeyEvent) {
        use crate::event::ElementState;
        use crate::keyboard::ModifiersState;

        // Only on a fresh key press.
        if event.state != ElementState::Pressed || event.repeat {
            return;
        }

        // Require Ctrl+Alt held (matching the conventional VT switch chord).
        let mods = self.keyboard.modifiers();
        if !mods.contains(ModifiersState::CONTROL) || !mods.contains(ModifiersState::ALT) {
            return;
        }

        // Detect the function key by physical code: logical_key can become
        // `Unidentified` under the Ctrl+Alt chord.
        let vt = physical_function_key_vt(event.physical_key);
        if vt == 0 {
            return;
        }

        if let Some(session) = &self._seat_session {
            match session.switch_session(vt) {
                Ok(()) => tracing::info!("VT switch to tty{vt} via libseat"),
                Err(e) => tracing::warn!("libseat_switch_session({vt}) failed: {e}"),
            }
        } else if let Err(e) = kernel_vt_switch(vt) {
            tracing::warn!("kernel VT_ACTIVATE({vt}) failed: {e}");
        }
    }

    /// Update the held-key state used for autorepeat.
    fn update_key_repeat(
        &self,
        key_repeat: &mut Option<KeyRepeatState>,
        keycode: Option<u32>,
        event: &crate::event::KeyEvent,
        seat_event: &alacritty_kms::input::SeatEvent,
    ) {
        let Some(keycode) = keycode else { return };

        match seat_event {
            alacritty_kms::input::SeatEvent::Character { .. }
            | alacritty_kms::input::SeatEvent::Named { .. } => {
                // A key was pressed: start (or restart) autorepeat unless it's
                // a modifier, which never repeats.
                if !event_is_modifier(event) {
                    *key_repeat = Some(KeyRepeatState {
                        keycode,
                        key_event: event.clone(),
                        next_repeat: std::time::Instant::now()
                            + std::time::Duration::from_millis(
                                self.autorepeat.delay_ms.load(std::sync::atomic::Ordering::Relaxed),
                            ),
                        repeating: false,
                    });
                }
            },
            alacritty_kms::input::SeatEvent::Release { .. } => {
                if key_repeat.as_ref().map(|r| r.keycode) == Some(keycode) {
                    *key_repeat = None;
                }
            },
            alacritty_kms::input::SeatEvent::Unknown { .. } => {},
            alacritty_kms::input::SeatEvent::SwitchVT { .. } => {},
        }
    }

    /// The id of the single KMS window.
    fn window_id(&self) -> crate::platform_impl::linux::WindowId {
        crate::platform_impl::linux::WindowId(1)
    }

    /// Read and clear the redraw-request flag set by a window.
    fn take_redraw_requested(&self) -> bool {
        match &self.window_target.p {
            crate::platform_impl::linux::ActiveEventLoop::Kms(active) => active
                .shared
                .borrow()
                .as_ref()
                .map(|s| s.redraw_requested.swap(false, std::sync::atomic::Ordering::SeqCst))
                .unwrap_or(false),
            #[allow(unreachable_patterns)]
            _ => false,
        }
    }

    /// Drain VT-switch notifications from the SIGUSR self-pipe and run the
    /// session suspend/resume logic on the event loop thread (where mutexes
    /// and DRM ioctls are safe).
    fn drain_vt_signal(&mut self) {
        let Some(fd) = self.vt_signal_fd.as_ref() else { return };
        let raw = fd.as_raw_fd();

        // Check readability without blocking.
        let mut pollfd = libc::pollfd { fd: raw, events: libc::POLLIN, revents: 0 };
        let ret = unsafe { libc::poll(&mut pollfd, 1, 0) };
        if ret <= 0 || pollfd.revents & libc::POLLIN == 0 {
            return;
        }

        // Drain each byte; 1 = SIGUSR1 (resume), 2 = SIGUSR2 (suspend).
        let state = self._session_state.clone();
        let Some(state) = state else { return };
        let mut byte: u8 = 0;
        loop {
            // SAFETY: reading a byte from the self-pipe.
            let n = unsafe { libc::read(raw, &mut byte as *mut u8 as *mut _, 1) };
            if n <= 0 {
                break;
            }
            match byte {
                1 => state.resume(),
                2 => state.suspend(),
                _ => {},
            }
        }
    }

    /// Suspend or resume libinput to match the VT-switch hooks' request.
    ///
    /// The SIGUSR/libseat callbacks set [`SessionState::input_suspended`];
    /// this reconciles the real libinput context with that desired state
    /// (only acting on changes).
    fn reconcile_input_state(&mut self) {
        let desired = self
            ._session_state
            .as_ref()
            .map(|s| s.input_suspended.load(std::sync::atomic::Ordering::SeqCst))
            .unwrap_or(false);

        if desired == self.input_suspended {
            return;
        }

        if let Ok(mut seat) = self.seat.lock() {
            if desired {
                seat.suspend();
            } else {
                seat.resume();
            }
        }
        self.input_suspended = desired;
    }

    /// Whether a DRM page-flip event is pending on the device fd.
    ///
    /// Polls the DRM fd with a zero timeout (non-blocking). Consumes any
    /// pending DRM events so repeated calls don't re-fire `RedrawRequested`.
    fn drain_drm_events(&self) {
        // NB: the drm lock is scoped so it is dropped before complete_flip,
        // which locks the same device mutex internally — otherwise we deadlock.
        let had_flip = self.read_drm_flip();
        if had_flip {
            if let Some(window) = self.window() {
                window.complete_flip();
            }
        }
    }

    /// Poll the DRM fd and return whether a page flip completed.
    ///
    /// Drains pending DRM events so the fd doesn't stay readable.
    fn read_drm_flip(&self) -> bool {
        let Ok(drm) = self.drm.lock() else { return false };
        let Some(fd) = drm.raw_fd() else { return false };

        let mut pollfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
        let ret = unsafe { libc::poll(&mut pollfd, 1, 0) };
        if ret <= 0 || pollfd.revents & libc::POLLIN == 0 {
            return false;
        }

        // Drain pending DRM events so the fd doesn't stay readable.
        let events = alacritty_kms::kms::page_flip::receive_events(&drm);
        tracing::trace!("DRM events drained: {events:?}");

        // A completed page flip means the previous scanout buffer can be
        // released (avoids releasing a buffer that's still being scanned
        // out, which causes tearing).
        events.iter().any(|e| matches!(e, alacritty_kms::kms::DrmEvent::PageFlip { .. }))
    }

    /// The single KMS window, if created.
    fn window(&self) -> Option<super::Window> {
        match &self.window_target.p {
            crate::platform_impl::linux::ActiveEventLoop::Kms(active) => {
                active.shared.borrow().as_ref().map(|s| s.window.as_ref().clone())
            },
            #[allow(unreachable_patterns)]
            _ => None,
        }
    }
}

/// Translate a batch of seat events into winit `WindowEvent`s.
///
/// This is a pure translation step (no I/O) so it can be tested headlessly
/// with a mock list of [`SeatEvent`]s. Events that don't map to a window
/// event (e.g. `Unknown`) are dropped.
#[cfg(test)]
pub(crate) fn translate_seat_events(
    keyboard: &mut KmsKeyboard,
    window_id: crate::platform_impl::linux::WindowId,
    device_id: DeviceId,
    seat_events: &[alacritty_kms::input::SeatEvent],
) -> Vec<crate::event::WindowEvent> {
    let mut out = Vec::new();
    for event in seat_events {
        if let Some(window_event) =
            super::input::seat_event_to_window_event(keyboard, window_id, device_id, event)
        {
            out.push(window_event);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::WindowEvent;
    use crate::keyboard::{Key, NamedKey};
    use alacritty_kms::input::SeatEvent;
    use alacritty_kms::xkb::NamedKey as KmsNamedKey;

    #[test]
    fn translate_mixed_seat_events() {
        let mut keyboard = KmsKeyboard::new();
        let events = vec![
            SeatEvent::Character { keycode: 30, text: "a".into(), logical: "a".into() },
            SeatEvent::Named { keycode: 28, named: KmsNamedKey::Enter },
            SeatEvent::Unknown { keycode: 192 },
            SeatEvent::Release { keycode: 30, named: None, text: "a".into(), logical: "a".into() },
        ];

        let window_events = translate_seat_events(
            &mut keyboard,
            crate::platform_impl::linux::WindowId(1),
            DeviceId::dummy(),
            &events,
        );

        // 3 window events: 'a' pressed, Enter pressed, 'a' released. Unknown dropped.
        assert_eq!(window_events.len(), 3);
        assert!(matches!(window_events[0], WindowEvent::KeyboardInput { .. }));
        assert!(matches!(window_events[1], WindowEvent::KeyboardInput { .. }));
        assert!(matches!(window_events[2], WindowEvent::KeyboardInput { .. }));

        // The released 'a' must carry the same logical/physical key as pressed.
        if let WindowEvent::KeyboardInput { event, .. } = &window_events[2] {
            assert_eq!(event.logical_key, Key::Character("a".into()));
            assert_eq!(event.state, crate::event::ElementState::Released);
        } else {
            panic!("expected KeyboardInput for release");
        }
    }

    #[test]
    fn translate_preserves_character_semantics() {
        let mut keyboard = KmsKeyboard::new();
        let events =
            vec![SeatEvent::Character { keycode: 30, text: "a".into(), logical: "a".into() }];

        let window_events = translate_seat_events(
            &mut keyboard,
            crate::platform_impl::linux::WindowId(1),
            DeviceId::dummy(),
            &events,
        );

        if let WindowEvent::KeyboardInput { event, .. } = &window_events[0] {
            assert_eq!(event.logical_key, Key::Character("a".into()));
            assert_eq!(event.text.as_deref(), Some("a"));
        } else {
            panic!("expected KeyboardInput");
        }
    }

    #[test]
    fn translate_empty_input() {
        let mut keyboard = KmsKeyboard::new();
        let window_events = translate_seat_events(
            &mut keyboard,
            crate::platform_impl::linux::WindowId(1),
            DeviceId::dummy(),
            &[],
        );
        assert!(window_events.is_empty());
    }

    #[test]
    fn translate_named_enter() {
        let mut keyboard = KmsKeyboard::new();
        let events = vec![SeatEvent::Named { keycode: 28, named: KmsNamedKey::Enter }];
        let window_events = translate_seat_events(
            &mut keyboard,
            crate::platform_impl::linux::WindowId(1),
            DeviceId::dummy(),
            &events,
        );
        if let WindowEvent::KeyboardInput { event, .. } = &window_events[0] {
            assert_eq!(event.logical_key, Key::Named(NamedKey::Enter));
        } else {
            panic!("expected KeyboardInput");
        }
    }

    #[test]
    fn session_state_active_flag_toggles() {
        let state = SessionState {
            active: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            present: Arc::new(Mutex::new(None)),
            redraw_requested: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            input_suspended: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        assert!(state.active.load(std::sync::atomic::Ordering::SeqCst));

        // Simulate the disable hook: deactivates the session.
        state.active.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(!state.active.load(std::sync::atomic::Ordering::SeqCst));

        // Simulate the enable hook: reactivates.
        state.active.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(state.active.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn session_resume_requests_redraw() {
        let state = SessionState {
            active: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            present: Arc::new(Mutex::new(None)),
            redraw_requested: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            input_suspended: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        // Resuming after a VT switch back must request a redraw so the first
        // frame gets re-presented (the display is otherwise idle).
        state.resume();
        assert!(state.redraw_requested.load(std::sync::atomic::Ordering::SeqCst));
    }
}

impl<T> AsFd for EventLoop<T> {
    fn as_fd(&self) -> BorrowedFd<'_> {
        // Expose the DRM fd, which becomes readable on page-flip/vblank
        // events. External event loops can poll it for frame completion.
        // If no device is open (shouldn't happen in practice), return an
        // invalid fd rather than silently blocking on -1 in a poll loop.
        match self.drm.lock().ok().and_then(|d| d.raw_fd()) {
            Some(fd) => unsafe { BorrowedFd::borrow_raw(fd) },
            None => unsafe { BorrowedFd::borrow_raw(-1) },
        }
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

    /// Update the autorepeat parameters at runtime (config hot-reload).
    pub(crate) fn set_autorepeat(&self, delay_ms: u64, interval_ms: u64) {
        autorepeat_config(None).set(delay_ms, interval_ms);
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
        let borrowed = self.shared.borrow();
        let gbm_device = borrowed
            .as_ref()
            .expect("owned_display_handle called before event loop initialization")
            .display
            .gbm_device;
        crate::platform_impl::linux::OwnedDisplayHandle::Kms(super::raw_handle::KmsDisplayHandle {
            gbm_device,
        })
    }
}

/// A `DrmDeviceConfig` helper re-exported for the event loop.
use alacritty_kms::kms::DrmDeviceConfig;

use crate::raw_window_handle;

use std::os::unix::io::FromRawFd;
