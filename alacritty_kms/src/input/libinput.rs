//! libinput context and event dispatch.
//!
//! [`LibinputContext`] owns a `libinput::Libinput` context created via udev.
//! The raw libinput events are translated into the crate's [`InputEvent`]
//! type. Dispatch is abstracted behind the [`EventSource`] trait so the
//! keyboard event distribution logic can be tested headlessly.
//!
//! The libinput lifecycle (seat assignment, suspend/resume, event iteration)
//! is abstracted behind the [`SeatBackend`] trait. The production backend
//! wraps `libinput`; a mock backend allows headless tests of the seat
//! assignment error paths and event dispatch.

use crate::error::{Error, Result};

use super::{InputEvent, KeyState};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use input::event::Event;
use input::event::keyboard::KeyboardEventTrait;
use input::{Libinput, LibinputInterface};

/// A source of input events.
///
/// Implemented by [`LibinputContext`] for production use and by a mock in
/// headless tests. Yields translated [`InputEvent`]s.
pub trait EventSource {
    /// Dispatch pending events and yield all keyboard events.
    ///
    /// Returns an empty iterator if no events are pending. Errors from the
    /// underlying context are reported so the caller can handle them.
    fn keyboard_events(&mut self) -> Result<Vec<InputEvent>>;

    /// The file descriptor to poll for readiness (libinput fd).
    fn poll_fd(&self) -> Option<i32>;

    /// Suspend input processing (e.g. on VT switch away).
    fn suspend(&mut self);

    /// Resume input processing (e.g. on VT switch back).
    fn resume(&mut self);
}

/// Low-level libinput lifecycle + event iteration.
///
/// Abstracted so seat assignment, suspend/resume and event dispatch can be
/// mocked in headless tests. The production implementation wraps the real
/// `Libinput`.
///
/// `Result<(), ()>` mirrors the libinput API's seat-assignment return type.
#[allow(clippy::result_unit_err)]
pub trait SeatBackend {
    /// Assign the context to the given seat.
    fn assign_seat(&mut self, seat: &str) -> std::result::Result<(), ()>;

    /// Suspend the context (e.g. session deactivated).
    fn suspend(&mut self);

    /// Resume the context (e.g. session re-activated).
    fn resume(&mut self) -> std::result::Result<(), ()>;

    /// Dispatch pending events from the kernel.
    fn dispatch(&mut self) -> std::io::Result<()>;

    /// The file descriptor to poll for readiness.
    fn poll_fd(&self) -> i32;

    /// Iterate the currently pending keyboard events.
    ///
    /// The backend translates its raw events into [`InputEvent`]s. Called
    /// after [`dispatch`](Self::dispatch).
    fn keyboard_events(&mut self) -> Vec<InputEvent>;
}

/// The libinput `LibinputInterface` implementation using the crate's udev.
///
/// When a libseat session is available, devices are opened through it so a
/// non-root user can access input devices without being in the `input` group
/// (rootless input). Otherwise devices are opened directly (requires the
/// appropriate group membership).
pub struct UdevInterface {
    /// The libseat session, if available (rootless device access).
    seat: Option<std::sync::Arc<crate::seat::SeatSession>>,
    /// Map of open fd → libseat device id, so devices opened through the seat
    /// can be closed via `libseat_close_device`.
    open_devices: std::sync::Mutex<std::collections::HashMap<std::os::fd::RawFd, i32>>,
}

impl UdevInterface {
    /// Build the interface with optional libseat-backed device access.
    pub fn new(seat: Option<std::sync::Arc<crate::seat::SeatSession>>) -> Self {
        UdevInterface {
            seat,
            open_devices: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }
}

impl LibinputInterface for UdevInterface {
    fn open_restricted(
        &mut self,
        path: &Path,
        flags: i32,
    ) -> std::result::Result<std::os::fd::OwnedFd, i32> {
        use std::os::fd::FromRawFd;

        // Prefer libseat: it grants access to seat devices for non-root users.
        if let Some(seat) = &self.seat {
            match seat.open_device(path) {
                Ok((fd, device_id)) => {
                    let raw = fd.as_raw_fd();
                    log::debug!(
                        "libinput opened {} via libseat (device {device_id})",
                        path.display()
                    );
                    if let Ok(mut map) = self.open_devices.lock() {
                        map.insert(raw, device_id);
                    }
                    return Ok(fd);
                },
                Err(e) => log::warn!(
                    "libseat open_device({}) failed ({e}); falling back to direct open",
                    path.display()
                ),
            }
        }

        let ret = unsafe { libc::open(path.as_os_str().as_bytes().as_ptr() as *const _, flags) };
        if ret < 0 {
            let errno = std::io::Error::last_os_error();
            log::error!(
                "libinput failed to open device {}: {errno} (errno={}) — check the user has read \
                 access to /dev/input/event* (input group)",
                path.display(),
                errno.raw_os_error().unwrap_or(-1)
            );
            Err(-ret)
        } else {
            // SAFETY: `ret` is a valid, newly opened file descriptor.
            Ok(unsafe { std::os::fd::OwnedFd::from_raw_fd(ret) })
        }
    }

    fn close_restricted(&mut self, fd: std::os::fd::OwnedFd) {
        // If the fd came from libseat, release it there too.
        if let Some(seat) = &self.seat {
            if let Ok(mut map) = self.open_devices.lock() {
                if let Some(device_id) = map.remove(&fd.as_raw_fd()) {
                    let _ = seat.close_device(device_id);
                }
            }
        }
        drop(fd);
    }
}

/// Production libinput backend wrapping the real `Libinput`.
pub struct LibinputSeat {
    /// The underlying libinput context.
    libinput: Libinput,
}

impl LibinputSeat {
    fn new(seat: Option<std::sync::Arc<crate::seat::SeatSession>>) -> Self {
        LibinputSeat { libinput: Libinput::new_with_udev(UdevInterface::new(seat)) }
    }
}

impl SeatBackend for LibinputSeat {
    fn assign_seat(&mut self, seat: &str) -> std::result::Result<(), ()> {
        self.libinput.udev_assign_seat(seat)
    }

    fn suspend(&mut self) {
        self.libinput.suspend();
    }

    fn resume(&mut self) -> std::result::Result<(), ()> {
        self.libinput.resume()
    }

    fn dispatch(&mut self) -> std::io::Result<()> {
        self.libinput.dispatch()
    }

    fn poll_fd(&self) -> i32 {
        self.libinput.as_raw_fd()
    }

    fn keyboard_events(&mut self) -> Vec<InputEvent> {
        let mut events = Vec::new();
        for event in &mut self.libinput {
            if let Event::Keyboard(kbd) = event {
                events.push(InputEvent {
                    keycode: kbd.key(),
                    state: match kbd.key_state() {
                        input::event::keyboard::KeyState::Pressed => KeyState::Pressed,
                        input::event::keyboard::KeyState::Released => KeyState::Released,
                    },
                });
            }
        }
        events
    }
}

/// An owned libinput context bound to a seat.
pub struct LibinputContext<B: SeatBackend = LibinputSeat> {
    /// The libinput backend (real or mock).
    backend: B,
    /// The seat this context is bound to.
    seat: String,
    /// Whether the context is currently suspended.
    suspended: bool,
}

impl LibinputContext {
    /// Create a libinput context via udev and assign it to `seat`.
    ///
    /// `libseat`, when provided, is used to open input devices with seat
    /// manager authorization (rootless input; no `input` group needed).
    pub fn new(
        seat: &str,
        libseat: Option<std::sync::Arc<crate::seat::SeatSession>>,
    ) -> Result<Self> {
        let mut backend = LibinputSeat::new(libseat);

        backend.assign_seat(seat).map_err(|_| {
            log::error!("Failed to assign libinput to seat {seat}");
            Error::LibinputInitFailed(format!("udev_assign_seat({seat}) failed"))
        })?;

        log::info!("Created libinput context on seat {seat}");

        Ok(LibinputContext { backend, seat: seat.into(), suspended: false })
    }
}

impl<B: SeatBackend> LibinputContext<B> {
    /// Create a context bound to an injected backend (used by tests).
    pub fn with_backend(seat: &str, backend: B) -> Result<Self> {
        let mut context = LibinputContext { backend, seat: seat.into(), suspended: false };
        context.backend.assign_seat(&context.seat).map_err(|_| {
            log::error!("Failed to assign libinput to seat {}", context.seat);
            Error::LibinputInitFailed(format!("udev_assign_seat({}) failed", context.seat))
        })?;
        Ok(context)
    }

    /// Dispatch pending events from the kernel.
    ///
    /// This is called automatically by [`EventSource::keyboard_events`] via
    /// the `Seat` polling path; callers should not invoke it separately, or
    /// events could be double-dispatched. It is `pub(crate)` to keep the
    /// single dispatch convention enforced.
    pub(crate) fn dispatch(&mut self) -> Result<()> {
        self.backend.dispatch().map_err(|e| {
            log::error!("libinput dispatch failed: {e}");
            Error::LibinputInitFailed(format!("libinput dispatch: {e}"))
        })
    }

    /// Suspend the context (e.g. when the session is deactivated).
    pub fn suspend(&mut self) {
        self.backend.suspend();
        self.suspended = true;
        log::debug!("Suspended libinput context");
    }

    /// Resume the context (e.g. when the session is re-activated).
    pub fn resume(&mut self) -> Result<()> {
        self.backend
            .resume()
            .map_err(|_| Error::LibinputInitFailed("libinput resume failed".into()))?;
        self.suspended = false;
        log::debug!("Resumed libinput context");
        Ok(())
    }

    /// Whether the context is currently suspended.
    pub fn is_suspended(&self) -> bool {
        self.suspended
    }

    /// The seat this context is bound to.
    pub fn seat(&self) -> &str {
        &self.seat
    }

    /// Access the underlying backend.
    pub fn backend(&self) -> &B {
        &self.backend
    }

    /// Mutable access to the underlying backend.
    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }
}

impl<B: SeatBackend> EventSource for LibinputContext<B> {
    fn keyboard_events(&mut self) -> Result<Vec<InputEvent>> {
        self.dispatch()?;
        Ok(self.backend.keyboard_events())
    }

    fn poll_fd(&self) -> Option<i32> {
        Some(self.backend.poll_fd())
    }

    fn suspend(&mut self) {
        self.suspend();
    }

    fn resume(&mut self) {
        let _ = LibinputContext::resume(self);
    }
}

impl<B: SeatBackend> std::fmt::Debug for LibinputContext<B> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LibinputContext")
            .field("seat", &self.seat)
            .field("suspended", &self.suspended)
            .finish()
    }
}
