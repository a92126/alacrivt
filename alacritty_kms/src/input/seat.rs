//! Seat abstraction.
//!
//! [`Seat`] ties together the libinput event source and the XKB state machine,
//! translating raw keycodes into either UTF-8 characters or named keys
//! ([`crate::xkb::NamedKey`]). This is the complete keyboard input pipeline
//! used by the KMS backend.

use crate::error::Result;
use crate::input::{EventSource, InputEvent, KeyState};
use crate::xkb::{XkbKeymap, XkbState, keysym_to_named};

/// A translated keyboard event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeatEvent {
    /// A printable character was pressed (e.g. "a", "A", "1").
    ///
    /// Carries the Linux evdev `keycode` so downstream consumers (e.g. the
    /// winit KMS bridge) can re-query the keysym and modifier state via
    /// `XkbState` for accurate `logical_key` + modifiers reconstruction.
    /// `logical` holds the base character without Ctrl/Alt effects (e.g.
    /// Ctrl+P -> "p"), while `text` carries the full modifier-translated
    /// output (Ctrl+P -> "\x10").
    Character { keycode: u32, text: String, logical: String },
    /// A non-character key was pressed (arrows, Enter, Backspace, ...).
    ///
    /// Carries the evdev `keycode` so downstream consumers (autorepeat, key
    /// tracking) can identify the physical key.
    Named { keycode: u32, named: crate::xkb::NamedKey },
    /// An unmapped key was pressed (F25+, media keys, ...).
    Unknown { keycode: u32 },
    /// A Ctrl+Alt+F1..F12 combo (XF86Switch_VT_N keysym): request a VT switch.
    ///
    /// XKB maps Ctrl+Alt+Fn to `XF86Switch_VT_n`; the terminal should switch
    /// to the corresponding virtual terminal.
    SwitchVT { vt: u32 },
    /// A key was released (keycode + whether it's a named key).
    ///
    /// `text` carries the character the key would produce under the current
    /// modifier state (empty for named/non-character keys), so downstream
    /// consumers can reconstruct the released logical key. `logical` holds
    /// the base character without Ctrl/Alt effects (mirroring the pressed
    /// `Character` event).
    Release { keycode: u32, named: Option<crate::xkb::NamedKey>, text: String, logical: String },
}

impl SeatEvent {
    /// The evdev keycode this event refers to, if any.
    pub fn keycode(&self) -> Option<u32> {
        match self {
            SeatEvent::Character { keycode, .. }
            | SeatEvent::Unknown { keycode }
            | SeatEvent::Release { keycode, .. }
            | SeatEvent::Named { keycode, .. } => Some(*keycode),
            SeatEvent::SwitchVT { .. } => None,
        }
    }

    /// The key direction (press or release), if the event has one.
    pub fn direction(&self) -> Option<crate::xkb::KeyDirection> {
        use crate::xkb::KeyDirection;
        match self {
            SeatEvent::Character { .. } | SeatEvent::Named { .. } | SeatEvent::SwitchVT { .. } => {
                Some(KeyDirection::Pressed)
            },
            SeatEvent::Release { .. } => Some(KeyDirection::Released),
            SeatEvent::Unknown { .. } => None,
        }
    }
}

/// A seat: an input device collection bound to a keyboard.
///
/// Owns the libinput context (via the [`EventSource`] abstraction) and the
/// XKB state used to decode keycodes.
pub struct Seat<E: EventSource> {
    /// The libinput event source (real or mock).
    source: E,
    /// The XKB state machine for keycode translation.
    xkb: XkbState,
}

// SAFETY: the seat is only used from the KMS event loop thread, and access is
// serialized through the enclosing `Arc<Mutex<Seat>>`. libinput/xkb handles
// are not `Send`/`Sync` by default, but single-threaded use behind a mutex
// makes this safe.
unsafe impl<E: EventSource> Send for Seat<E> {}
unsafe impl<E: EventSource> Sync for Seat<E> {}

impl<E: EventSource> Seat<E> {
    /// Create a seat bound to the given event source and keymap.
    pub fn new(source: E, keymap: &XkbKeymap) -> Result<Self> {
        let xkb = XkbState::new(keymap)?;
        Ok(Seat { source, xkb })
    }

    /// Create a seat with the default keymap (evdev/pc105/us).
    pub fn with_default_keymap(source: E) -> Result<Self> {
        let keymap = XkbKeymap::default_keymap()?;
        Self::new(source, &keymap)
    }

    /// Dispatch pending events and return all translated key events.
    pub fn poll(&mut self) -> Result<Vec<SeatEvent>> {
        let events = self.source.keyboard_events()?;

        let mut out = Vec::with_capacity(events.len());
        for event in events {
            out.push(self.translate(event));
        }

        Ok(out)
    }

    /// Suspend input processing (VT switch away).
    pub fn suspend(&mut self) {
        self.source.suspend();
    }

    /// Resume input processing (VT switch back).
    pub fn resume(&mut self) {
        self.source.resume();
    }

    /// Translate a raw libinput event into a [`SeatEvent`].
    pub fn translate(&mut self, event: InputEvent) -> SeatEvent {
        match event.state {
            KeyState::Pressed => {
                // Feed the state machine first so modifiers are current.
                self.xkb.update_key(event.keycode, crate::xkb::KeyDirection::Pressed);

                // Printable characters (letters, digits, punctuation) carry
                // UTF-8 text and must be reported as `Character` so the
                // terminal can echo them.
                let keysym = self.xkb.key_keysym(event.keycode);
                let utf8 = self.xkb.key_utf8(event.keycode);
                let logical = self.xkb.key_logical_utf8(event.keycode);

                // Ctrl+Alt+F1..F12 -> XF86Switch_VT_1..12: request a VT switch.
                // XKB maps the chord to these consumer keysyms, so they must
                // be detected before character/named translation.
                if let Some(vt) = keysym_to_switch_vt(keysym) {
                    return SeatEvent::SwitchVT { vt };
                }

                // Non-character keys (arrows, Enter, Backspace, Tab, Space, ...)
                // map to a named key. Backspace produces a control char via
                // key_utf8, so it must be handled here, not as a character.
                // Space and Tab are reported as named keys (matching X11/Wayland,
                // where their `logical_key` is `Named(Space)`/`Named(Tab)`); the
                // textual form is reconstructed downstream via `Key::to_text`.
                if let Some(named) = keysym_to_named(keysym) {
                    return SeatEvent::Named { keycode: event.keycode, named };
                }

                // Printable characters that didn't map to a named key.
                if !utf8.is_empty() {
                    return SeatEvent::Character { keycode: event.keycode, text: utf8, logical };
                }

                // No character and no named key: the key is unmapped. Report it
                // distinctly instead of faking a key (previously Space), so
                // callers can decide to ignore it.
                log::debug!("Unmapped keycode {} keysym {:?}", event.keycode, keysym);
                SeatEvent::Unknown { keycode: event.keycode }
            },
            KeyState::Released => {
                self.xkb.update_key(event.keycode, crate::xkb::KeyDirection::Released);
                let keysym = self.xkb.key_keysym(event.keycode);
                let utf8 = self.xkb.key_utf8(event.keycode);
                // Mirror the pressed path: non-character keys map to a named
                // key, printable keys carry their character. Named keys carry
                // their modifier-translated utf8 too (e.g. Ctrl+Space -> NUL)
                // so the release `text_with_all_modifiers` matches X11/Wayland,
                // symmetric with the pressed `Named` branch.
                let named = keysym_to_named(keysym);
                let logical = self.xkb.key_logical_utf8(event.keycode);
                SeatEvent::Release { keycode: event.keycode, named, text: utf8, logical }
            },
        }
    }

    /// Access the underlying event source.
    pub fn source(&self) -> &E {
        &self.source
    }

    /// Mutable access to the underlying event source.
    pub fn source_mut(&mut self) -> &mut E {
        &mut self.source
    }
}

/// Map an `XF86Switch_VT_n` keysym (0x1008FE01..0x1008FE0C) to its VT number.
///
/// XKB produces these for the Ctrl+Alt+Fn chord. Returns `None` for other
/// keysyms.
fn keysym_to_switch_vt(keysym: xkbcommon::xkb::Keysym) -> Option<u32> {
    // XF86Switch_VT_1 = 0x1008FE01 .. XF86Switch_VT_12 = 0x1008FE0C.
    const XF86_SWITCH_VT_1: u32 = 0x1008FE01;
    let raw = keysym.raw();
    if (XF86_SWITCH_VT_1..XF86_SWITCH_VT_1 + 12).contains(&raw) {
        Some(raw - XF86_SWITCH_VT_1 + 1)
    } else {
        None
    }
}
