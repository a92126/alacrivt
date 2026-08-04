//! libinput context and event dispatch.
//!
//! [`LibinputContext`] owns a `libinput::Libinput` context created via udev.
//! The raw libinput events are translated into the crate's [`InputEvent`]
//! type. Dispatch is abstracted behind the [`EventSource`] trait so the
//! keyboard event distribution logic can be tested headlessly.

use crate::error::{Error, Result};

use super::{InputEvent, KeyState};
use std::os::fd::AsRawFd;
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
}

/// The libinput `LibinputInterface` implementation using the crate's udev.
struct UdevInterface;

impl LibinputInterface for UdevInterface {
    fn open_restricted(
        &mut self,
        path: &Path,
        flags: i32,
    ) -> std::result::Result<std::os::fd::OwnedFd, i32> {
        use std::os::fd::FromRawFd;
        use std::os::unix::ffi::OsStrExt;
        let ret = unsafe { libc::open(path.as_os_str().as_bytes().as_ptr() as *const _, flags) };
        if ret < 0 {
            Err(-ret)
        } else {
            // SAFETY: `ret` is a valid, newly opened file descriptor.
            Ok(unsafe { std::os::fd::OwnedFd::from_raw_fd(ret) })
        }
    }

    fn close_restricted(&mut self, fd: std::os::fd::OwnedFd) {
        drop(fd);
    }
}

/// An owned libinput context bound to a seat.
pub struct LibinputContext {
    /// The underlying libinput context.
    context: Libinput,
}

impl LibinputContext {
    /// Create a libinput context via udev and assign it to `seat`.
    pub fn new(seat: &str) -> Result<Self> {
        let mut context = Libinput::new_with_udev(UdevInterface);

        context.udev_assign_seat(seat).map_err(|_| {
            log::error!("Failed to assign libinput to seat {seat}");
            Error::LibinputInitFailed(format!("udev_assign_seat({seat}) failed"))
        })?;

        log::info!("Created libinput context on seat {seat}");

        Ok(LibinputContext { context })
    }

    /// Dispatch pending events from the kernel.
    ///
    /// This must be called whenever the libinput fd becomes readable.
    pub fn dispatch(&mut self) -> Result<()> {
        self.context.dispatch().map_err(|e| {
            log::error!("libinput dispatch failed: {e}");
            Error::LibinputInitFailed(format!("libinput dispatch: {e}"))
        })
    }

    /// Suspend the context (e.g. when the session is deactivated).
    pub fn suspend(&mut self) {
        self.context.suspend();
        log::debug!("Suspended libinput context");
    }

    /// Resume the context (e.g. when the session is re-activated).
    pub fn resume(&mut self) -> Result<()> {
        self.context
            .resume()
            .map_err(|_| Error::LibinputInitFailed("libinput resume failed".into()))?;
        log::debug!("Resumed libinput context");
        Ok(())
    }
}

impl EventSource for LibinputContext {
    fn keyboard_events(&mut self) -> Result<Vec<InputEvent>> {
        self.dispatch()?;

        let mut events = Vec::new();
        // The context is an iterator of raw events.
        for event in &mut self.context {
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

        Ok(events)
    }

    fn poll_fd(&self) -> Option<i32> {
        Some(self.context.as_raw_fd())
    }
}

impl std::fmt::Debug for LibinputContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LibinputContext").finish_non_exhaustive()
    }
}
