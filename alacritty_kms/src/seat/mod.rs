//! libseat session integration for rootless DRM access and VT switching.
//!
//! libseat provides seat management (via logind or seatd): it grants a
//! non-root application access to DRM devices and notifies it of VT
//! switches through `enable_seat`/`disable_seat` callbacks.
//!
//! - [`SeatSession::open`] opens the seat and registers the callbacks.
//! - [`SeatSession::open_device`] returns a DRM fd with proper permissions.
//! - [`SeatSession::dispatch`] must be called regularly (from the event loop) so libseat can
//!   deliver enable/disable events.
//!
//! On `disable_seat` the application must drop DRM master (and restore the
//! previous CRTC state) so another VT can take over; on `enable_seat` it
//! re-acquires master and resumes rendering.

use std::os::fd::{FromRawFd, OwnedFd};
use std::os::raw::{c_int, c_void};
use std::path::Path;
use std::sync::Arc;

use crate::error::{Error, Result};

/// Callbacks for seat enable/disable events.
#[derive(Clone)]
pub struct SeatHooks {
    /// Called when the seat is enabled: re-acquire DRM master.
    pub enable: Arc<dyn Fn() + Send + Sync>,
    /// Called when the seat is disabled: release DRM master.
    pub disable: Arc<dyn Fn() + Send + Sync>,
}

/// A libseat session.
pub struct SeatSession {
    /// The raw libseat handle.
    seat: *mut libseat_sys::libseat,
    /// Leaked listener box; freed on drop.
    listener_ptr: *mut libseat_sys::libseat_seat_listener,
    /// Leaked `SeatHooks` box; freed on drop.
    hooks_ptr: *mut SeatHooks,
    /// Keep the hooks alive (Arc refs).
    _hooks: SeatHooks,
}

// SAFETY: `libseat` handle is used from a single thread (the event loop);
// the pointer itself is opaque. The hooks are `Send + Sync`.
unsafe impl Send for SeatSession {}
unsafe impl Sync for SeatSession {}

// C callback trampolines: `userdata` is the leaked `*mut SeatHooks`.
extern "C" fn seat_enable_cb(_seat: *mut libseat_sys::libseat, userdata: *mut c_void) {
    // SAFETY: userdata is the leaked `SeatHooks` from `SeatSession::open`.
    let hooks = unsafe { &*(userdata as *const SeatHooks) };
    (hooks.enable)();
}

extern "C" fn seat_disable_cb(seat: *mut libseat_sys::libseat, userdata: *mut c_void) {
    // SAFETY: userdata is the leaked `SeatHooks` from `SeatSession::open`.
    let hooks = unsafe { &*(userdata as *const SeatHooks) };
    (hooks.disable)();
    // Acknowledge the disable so the seat manager doesn't force-revoke our
    // devices. This must happen shortly after the callback.
    // SAFETY: `seat` is the live seat handle passed by libseat.
    unsafe {
        libseat_sys::libseat_disable_seat(seat);
    }
}

impl SeatSession {
    /// Open a libseat session with the given enable/disable hooks.
    pub fn open(hooks: SeatHooks) -> Result<Self> {
        // Silence libseat's internal logging. libseat's default log handler
        // can crash when invoked from a thread it wasn't initialized on; we
        // route our own diagnostics instead.
        unsafe {
            libseat_sys::libseat_set_log_level(
                libseat_sys::libseat_log_level_LIBSEAT_LOG_LEVEL_SILENT,
            );
        }

        // libseat stores the listener pointer and may call back into it from
        // `libseat_dispatch` long after `open` returns. A stack-local listener
        // would be dangling by then, so we leak it (freed in `Drop`).
        let listener = Box::new(libseat_sys::libseat_seat_listener {
            enable_seat: Some(seat_enable_cb),
            disable_seat: Some(seat_disable_cb),
        });
        let listener_ptr = Box::into_raw(listener);

        // Leak the hooks; freed in `Drop` via `hooks_ptr`.
        let hooks_ptr = Box::into_raw(Box::new(hooks.clone()));

        // SAFETY: `listener` and `hooks_ptr` stay valid for the seat's
        // lifetime; the callbacks only run during `dispatch`.
        let seat =
            unsafe { libseat_sys::libseat_open_seat(listener_ptr, hooks_ptr.cast::<c_void>()) };

        if seat.is_null() {
            // SAFETY: reclaim the leaked boxes on failure.
            drop(unsafe { Box::from_raw(listener_ptr) });
            drop(unsafe { Box::from_raw(hooks_ptr) });
            let err = std::io::Error::last_os_error();
            log::error!("libseat_open_seat failed: {err}");
            return Err(Error::SeatOpenFailed(err.raw_os_error().unwrap_or(-1)));
        }

        Ok(SeatSession { seat, listener_ptr, hooks_ptr, _hooks: hooks })
    }

    /// Open a device through the seat, returning its owned fd and device id.
    ///
    /// The fd has the permissions granted by the seat manager (rootless DRM
    /// and evdev access). The device id is needed to close the device via
    /// [`SeatSession::close_device`].
    pub fn open_device(&self, path: &Path) -> Result<(OwnedFd, i32)> {
        let c_path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())
            .map_err(|_| Error::InvalidState("device path contains NUL byte".into()))?;
        let mut fd: c_int = -1;
        // SAFETY: `c_path` is a valid NUL-terminated path; `fd` is written by
        // libseat on success. The return value is the device id.
        let ret = unsafe { libseat_sys::libseat_open_device(self.seat, c_path.as_ptr(), &mut fd) };
        if ret < 0 || fd < 0 {
            let err = std::io::Error::last_os_error();
            log::error!("libseat_open_device({path:?}) failed: {err}");
            return Err(Error::SeatDeviceOpenFailed(err.raw_os_error().unwrap_or(-1)));
        }
        // SAFETY: `fd` is a valid, owned fd returned by libseat.
        Ok((unsafe { OwnedFd::from_raw_fd(fd) }, ret))
    }

    /// Close a device previously opened with [`SeatSession::open_device`].
    ///
    /// Takes the `device_id` returned by `open_device`.
    pub fn close_device(&self, device_id: i32) -> Result<()> {
        // SAFETY: `device_id` was returned by libseat for this seat.
        let ret = unsafe { libseat_sys::libseat_close_device(self.seat, device_id) };
        if ret < 0 {
            return Err(Error::SeatCloseFailed(
                std::io::Error::last_os_error().raw_os_error().unwrap_or(-1),
            ));
        }
        Ok(())
    }

    /// Dispatch pending libseat events (enable/disable).
    ///
    /// Must be called regularly from the event loop. A timeout of 0 returns
    /// immediately if nothing is pending.
    pub fn dispatch(&self, timeout_ms: i32) -> Result<()> {
        // SAFETY: `self.seat` is valid; dispatch is safe to call repeatedly.
        let ret = unsafe { libseat_sys::libseat_dispatch(self.seat, timeout_ms) };
        if ret < 0 {
            return Err(Error::SeatDispatchFailed(
                std::io::Error::last_os_error().raw_os_error().unwrap_or(-1),
            ));
        }
        Ok(())
    }

    /// Request a VT switch to the given virtual terminal number.
    ///
    /// Used to implement Ctrl+Alt+F1..F12. Delegates to the seat manager
    /// (logind/seatd) which performs the actual VT switch.
    pub fn switch_session(&self, vt: i32) -> Result<()> {
        // SAFETY: `self.seat` is valid.
        let ret = unsafe { libseat_sys::libseat_switch_session(self.seat, vt) };
        if ret < 0 {
            return Err(Error::SeatSwitchFailed(
                std::io::Error::last_os_error().raw_os_error().unwrap_or(-1),
            ));
        }
        Ok(())
    }

    /// The seat name (e.g. "seat0").
    pub fn seat_name(&self) -> String {
        // SAFETY: the returned pointer is valid for the seat's lifetime.
        let ptr = unsafe { libseat_sys::libseat_seat_name(self.seat) };
        if ptr.is_null() {
            return String::new();
        }
        // SAFETY: libseat returns a valid NUL-terminated string.
        unsafe { std::ffi::CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
    }
}

impl Drop for SeatSession {
    fn drop(&mut self) {
        // SAFETY: the seat handle is valid until closed.
        unsafe { libseat_sys::libseat_close_seat(self.seat) };
        // Reclaim the leaked boxes.
        // SAFETY: pointers from Box::into_raw in `open`, freed exactly once.
        drop(unsafe { Box::from_raw(self.listener_ptr) });
        drop(unsafe { Box::from_raw(self.hooks_ptr) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seat_hooks_clone_keeps_callbacks() {
        let called = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let hooks = SeatHooks {
            enable: Arc::new({
                let called = called.clone();
                move || {
                    called.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            }),
            disable: Arc::new(|| {}),
        };

        let hooks2 = hooks.clone();
        (hooks2.enable)();
        assert!(called.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn empty_seat_name_is_safe() {
        // Opening a seat requires a running seat manager (logind/seatd); in
        // a headless test this is expected to fail. The important part is
        // that the error path doesn't leak or panic.
        let hooks = SeatHooks { enable: Arc::new(|| {}), disable: Arc::new(|| {}) };
        let _ = SeatSession::open(hooks);
    }
}
