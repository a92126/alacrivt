//! Input subsystem: libinput event capture and dispatch.
//!
//! libinput provides the raw input events (keyboard, pointer, touch) from the
//! kernel's evdev devices. This module:
//!
//! - Creates a libinput context via udev and assigns it to a seat.
//! - Dispatches pending events and converts them into a unified [`InputEvent`] that combines the
//!   raw keycode with the key state.
//! - Exposes the libinput fd for use in an event loop (mio/epoll).
//!
//! The dispatch logic is tested headlessly via the [`EventSource`] trait,
//! which decouples event iteration from the real libinput context.

pub mod libinput;
pub mod seat;

pub use libinput::{EventSource, LibinputContext, LibinputSeat, SeatBackend};
pub use seat::{Seat, SeatEvent};

/// A key press/release event from a keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputEvent {
    /// The Linux evdev keycode.
    pub keycode: u32,
    /// Whether the key was pressed or released.
    pub state: KeyState,
}

/// State of a key in an [`InputEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyState {
    /// The key was pressed.
    Pressed,
    /// The key was released.
    Released,
}
