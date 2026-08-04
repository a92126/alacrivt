//! XKB (X Keyboard Extension) keymap and state management.
//!
//! This module wraps `libxkbcommon` to translate raw Linux keycodes from
//! libinput into characters and Keysyms, tracking modifier state (Shift,
//! Ctrl, Alt, CapsLock). It is the keyboard input pipeline without any X11
//! or Wayland dependency.
//!
//! ## Pipeline
//!
//! 1. [`keymap::XkbKeymap`] loads a keymap (e.g. `pc105/us` layout).
//! 2. [`state::XkbState`] maintains modifier state and translates keycodes:
//!    - [`state::XkbState::key_utf8`] — plain character keys → String
//!    - [`state::XkbState::key_keysym`] — control/function keys → Keysym
//!    - [`state::XkbState::update_key`] — feed key press/release events
//! 3. Keysyms are mapped to winit-compatible named keys via [`keysym::keysym_to_named`].

pub mod keymap;
pub mod keysym;
pub mod state;

pub use keymap::{XkbKeymap, XkbKeymapConfig};
pub use keysym::{NamedKey, keysym_to_named, keysym_to_text};
pub use state::{KeyDirection, XkbState};

/// Linux keycode → XKB keycode offset.
///
/// libinput reports Linux evdev keycodes; XKB keycodes are `evdev + 8`.
pub const KEYCODE_OFFSET: u32 = 8;

/// Convert a Linux evdev keycode (as reported by libinput) to an XKB keycode.
pub fn linux_to_xkb(keycode: u32) -> xkbcommon::xkb::Keycode {
    xkbcommon::xkb::Keycode::new(keycode + KEYCODE_OFFSET)
}
