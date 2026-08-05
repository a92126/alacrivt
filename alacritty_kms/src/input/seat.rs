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
    Character { keycode: u32, text: String },
    /// A non-character key was pressed (arrows, Enter, Backspace, ...).
    Named(crate::xkb::NamedKey),
    /// An unmapped key was pressed (F25+, media keys, ...).
    Unknown { keycode: u32 },
    /// A key was released (keycode + whether it's a named key).
    ///
    /// `text` carries the character the key would produce under the current
    /// modifier state (empty for named/non-character keys), so downstream
    /// consumers can reconstruct the released logical key.
    Release { keycode: u32, named: Option<crate::xkb::NamedKey>, text: String },
}

impl SeatEvent {
    /// The evdev keycode this event refers to, if any.
    pub fn keycode(&self) -> Option<u32> {
        match self {
            SeatEvent::Character { keycode, .. }
            | SeatEvent::Unknown { keycode }
            | SeatEvent::Release { keycode, .. } => Some(*keycode),
            SeatEvent::Named(_) => None,
        }
    }

    /// The key direction (press or release), if the event has one.
    pub fn direction(&self) -> Option<crate::xkb::KeyDirection> {
        use crate::xkb::KeyDirection;
        match self {
            SeatEvent::Character { .. } | SeatEvent::Named(_) => Some(KeyDirection::Pressed),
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

    /// Translate a raw libinput event into a [`SeatEvent`].
    pub fn translate(&mut self, event: InputEvent) -> SeatEvent {
        match event.state {
            KeyState::Pressed => {
                // Feed the state machine first so modifiers are current.
                self.xkb.update_key(event.keycode, crate::xkb::KeyDirection::Pressed);

                // Non-character keys (arrows, Enter, Backspace, ...) map to a
                // named key. Check this first, since e.g. Backspace also
                // produces a control character via key_utf8.
                let keysym = self.xkb.key_keysym(event.keycode);
                if let Some(named) = keysym_to_named(keysym) {
                    return SeatEvent::Named(named);
                }

                // Otherwise it's a printable character (letter, digit, ...).
                let utf8 = self.xkb.key_utf8(event.keycode);
                if !utf8.is_empty() {
                    return SeatEvent::Character { keycode: event.keycode, text: utf8 };
                }

                // No character and no named key: the key is unmapped. Report it
                // distinctly instead of faking a key (previously Space), so
                // callers can decide to ignore it.
                log::debug!("Unmapped keycode {} keysym {:?}", event.keycode, keysym);
                SeatEvent::Unknown { keycode: event.keycode }
            },
            KeyState::Released => {
                self.xkb.update_key(event.keycode, crate::xkb::KeyDirection::Released);
                let named = self.xkb.key_keysym(event.keycode).pipe(keysym_to_named);
                // Mirror the pressed path: non-character keys map to a named
                // key; printable keys carry their character so the released
                // logical key can be reconstructed accurately.
                let text = match named {
                    Some(_) => String::new(),
                    None => self.xkb.key_utf8(event.keycode),
                };
                SeatEvent::Release { keycode: event.keycode, named, text }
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

/// Small helper: apply a function or return None.
trait Pipe: Sized {
    fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T;
}

impl<T: Sized> Pipe for T {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}
