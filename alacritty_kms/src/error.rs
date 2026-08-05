//! Unified error types for the KMS backend.

use std::{fmt, io};

/// Result type used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Errors that can occur during DRM/KMS/GBM operations.
#[derive(Debug)]
pub enum Error {
    /// I/O error from DRM/GBM device operations.
    Io(io::Error),

    /// No connected display was found on the DRM device.
    NoConnectedConnector,

    /// No CRTC is available for the chosen connector.
    NoAvailableCrtc,

    /// No display mode was available for the connector.
    NoModeAvailable,

    /// The DRM device could not be opened at the given path.
    DeviceOpen(String),

    /// DRM Master privileges could not be acquired.
    /// Requires CAP_SYS_ADMIN (root) or a session manager (libseat/logind).
    MasterAcquireFailed,

    /// GBM device or surface creation failed.
    GbmInitFailed(String),

    /// EGL display/surface/context creation failed.
    EglInitFailed(String),

    /// XKB keymap compilation or state creation failed.
    XkbInitFailed(String),

    /// libinput context initialization or seat assignment failed.
    LibinputInitFailed(String),

    /// An operation was attempted on an uninitialized or already-destroyed resource.
    InvalidState(String),

    /// A page flip request was submitted while another flip is still pending.
    FlipPending,

    /// libseat could not open a seat session.
    SeatOpenFailed(i32),

    /// libseat could not open a device.
    SeatDeviceOpenFailed(i32),

    /// libseat could not close a device.
    SeatCloseFailed(i32),

    /// libseat event dispatch failed.
    SeatDispatchFailed(i32),

    /// libseat session switch (VT switch) failed.
    SeatSwitchFailed(i32),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(err) => write!(f, "I/O error: {err}"),
            Error::NoConnectedConnector => {
                write!(f, "No connected display connector found")
            },
            Error::NoAvailableCrtc => write!(f, "No available CRTC for the selected connector"),
            Error::NoModeAvailable => write!(f, "No display mode available for the connector"),
            Error::DeviceOpen(path) => write!(f, "Failed to open DRM device at {path}"),
            Error::MasterAcquireFailed => write!(f, "Failed to acquire DRM master privileges"),
            Error::GbmInitFailed(msg) => write!(f, "GBM initialization failed: {msg}"),
            Error::EglInitFailed(msg) => write!(f, "EGL initialization failed: {msg}"),
            Error::XkbInitFailed(msg) => write!(f, "XKB initialization failed: {msg}"),
            Error::LibinputInitFailed(msg) => write!(f, "libinput initialization failed: {msg}"),
            Error::InvalidState(msg) => write!(f, "Invalid device state: {msg}"),
            Error::FlipPending => {
                write!(f, "A page flip is already pending for this CRTC")
            },
            Error::SeatOpenFailed(code) => write!(f, "libseat_open_seat failed (code {code})"),
            Error::SeatDeviceOpenFailed(code) => {
                write!(f, "libseat_open_device failed (code {code})")
            },
            Error::SeatCloseFailed(code) => write!(f, "libseat_close_device failed (code {code})"),
            Error::SeatDispatchFailed(code) => write!(f, "libseat_dispatch failed (code {code})"),
            Error::SeatSwitchFailed(code) => {
                write!(f, "libseat_switch_session failed (code {code})")
            },
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(err: io::Error) -> Self {
        Error::Io(err)
    }
}
