//! XKB state machine: modifier tracking + keycode translation.
//!
//! [`XkbState`] wraps an `xkbcommon::xkb::State`. Feed it key press/release
//! events with [`XkbState::update_key`], then query the translated character
//! via [`XkbState::key_utf8`] or the Keysym via [`XkbState::key_keysym`].

use crate::error::Result;
use crate::xkb::{XkbKeymap, linux_to_xkb};

use xkbcommon::xkb::{
    KeyDirection as XkbKeyDirection, Keysym, MOD_INVALID, STATE_MODS_EFFECTIVE,
    State as XkbStateInner,
};

/// Direction of a key event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyDirection {
    /// The key was pressed.
    Pressed,
    /// The key was released.
    Released,
}

impl From<KeyDirection> for XkbKeyDirection {
    fn from(dir: KeyDirection) -> Self {
        match dir {
            KeyDirection::Pressed => XkbKeyDirection::Down,
            KeyDirection::Released => XkbKeyDirection::Up,
        }
    }
}

/// An XKB state machine for a given keymap.
pub struct XkbState {
    /// The underlying xkb state.
    state: XkbStateInner,
}

impl XkbState {
    /// Create a new state machine bound to the given keymap.
    pub fn new(keymap: &XkbKeymap) -> Result<Self> {
        let state = XkbStateInner::new(keymap.keymap());
        log::debug!("Created XKB state machine");
        Ok(XkbState { state })
    }

    /// Feed a key event (Linux evdev keycode + direction) into the state.
    ///
    /// Must be called for every key press/release so that modifier state
    /// stays accurate. The return value indicates which state components
    /// changed.
    pub fn update_key(&mut self, linux_keycode: u32, direction: KeyDirection) {
        let keycode = linux_to_xkb(linux_keycode);
        let component = self.state.update_key(keycode, direction.into());
        log::trace!(
            "XKB update_key keycode={keycode:?} dir={direction:?} component={component:#x}"
        );
    }

    /// Translate a Linux keycode to its UTF-8 text given current modifiers.
    ///
    /// Returns an empty string for non-character keys (Enter, arrows, etc.).
    pub fn key_utf8(&self, linux_keycode: u32) -> String {
        let keycode = linux_to_xkb(linux_keycode);
        self.state.key_get_utf8(keycode)
    }

    /// Translate a Linux keycode to its Keysym given current modifiers.
    ///
    /// This is the canonical representation for control/function keys.
    pub fn key_keysym(&self, linux_keycode: u32) -> Keysym {
        let keycode = linux_to_xkb(linux_keycode);
        self.state.key_get_one_sym(keycode)
    }

    /// Translate a Linux keycode to its logical UTF-8 text, ignoring
    /// control/alt modifiers (only Shift/CapsLock effects are kept).
    ///
    /// Unlike [`XkbState::key_utf8`], which applies every modifier and thus
    /// yields control characters (e.g. Ctrl+P -> "\x10"), this returns the
    /// base character the key would produce without Ctrl/Alt (Ctrl+P -> "p").
    /// This mirrors how the X11/Wayland backends compute `logical_key`.
    pub fn key_logical_utf8(&self, linux_keycode: u32) -> String {
        let keycode = linux_to_xkb(linux_keycode);
        let layout = self.state.key_get_layout(keycode);
        let level = self.state.key_get_level(keycode, layout);
        let keymap = self.state.get_keymap();
        let syms = keymap.key_get_syms_by_level(keycode, layout, level);
        match syms.first() {
            Some(sym) => xkbcommon::xkb::keysym_to_utf8(*sym),
            None => xkbcommon::xkb::keysym_to_utf8(self.state.key_get_one_sym(keycode)),
        }
    }

    /// Whether the given modifier is currently active.
    pub fn is_modifier_active(&self, modifier: &str) -> bool {
        let keymap = self.state.get_keymap();
        let idx = keymap.mod_get_index(modifier);
        // `MOD_INVALID` signals that the modifier doesn't exist in the keymap.
        idx != MOD_INVALID && self.state.mod_index_is_active(idx, STATE_MODS_EFFECTIVE)
    }

    /// Whether CapsLock is currently locked on.
    pub fn caps_locked(&self) -> bool {
        self.is_modifier_active("Lock")
    }

    /// Whether Shift is currently held.
    pub fn shift_active(&self) -> bool {
        self.is_modifier_active("Shift")
    }

    /// Whether Ctrl is currently held.
    pub fn ctrl_active(&self) -> bool {
        self.is_modifier_active("Control")
    }

    /// Whether Alt is currently held.
    pub fn alt_active(&self) -> bool {
        self.is_modifier_active("Alt")
    }

    /// The underlying xkb state (for advanced queries).
    pub fn inner(&self) -> &XkbStateInner {
        &self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xkb::XkbKeymap;

    fn setup() -> XkbState {
        let keymap = XkbKeymap::default_keymap().unwrap();
        XkbState::new(&keymap).unwrap()
    }

    /// Linux keycode for letter keys (evdev: KEY_A=30, KEY_B=48, etc.).
    fn press(state: &mut XkbState, code: u32) {
        state.update_key(code, KeyDirection::Pressed);
    }

    fn release(state: &mut XkbState, code: u32) {
        state.update_key(code, KeyDirection::Released);
    }

    #[test]
    fn plain_letter_translates() {
        let state = setup();
        assert_eq!(state.key_utf8(30), "a");
    }

    #[test]
    fn shift_changes_case() {
        let mut state = setup();
        press(&mut state, 42); // KEY_LEFTSHIFT
        assert_eq!(state.key_utf8(30), "A");
        release(&mut state, 42);
        assert_eq!(state.key_utf8(30), "a");
    }

    #[test]
    fn backspace_is_keysym() {
        let state = setup();
        assert_eq!(state.key_keysym(14).raw(), 0xff08); // KEY_BackSpace
        // xkb produces the backspace control char (0x08) for this key.
        assert_eq!(state.key_utf8(14), "\u{8}");
    }

    #[test]
    fn arrow_keys_are_keysyms() {
        let state = setup();
        // KEY_UP=103, KEY_DOWN=108, KEY_LEFT=105, KEY_RIGHT=106
        assert_eq!(state.key_keysym(103).raw(), 0xff52);
        assert_eq!(state.key_keysym(108).raw(), 0xff54);
        assert_eq!(state.key_keysym(105).raw(), 0xff51);
        assert_eq!(state.key_keysym(106).raw(), 0xff53);
    }

    #[test]
    fn ctrl_activates_modifier() {
        let mut state = setup();
        assert!(!state.ctrl_active());
        press(&mut state, 29); // KEY_LEFTCTRL
        assert!(state.ctrl_active());
        release(&mut state, 29);
        assert!(!state.ctrl_active());
    }

    #[test]
    fn ctrl_plus_c_detects_modifier() {
        let mut state = setup();
        press(&mut state, 29); // KEY_LEFTCTRL
        assert!(state.ctrl_active());
        // Ctrl+C produces the ETX control character (0x03) deterministically.
        assert_eq!(state.key_utf8(46), "\u{3}");
        // The keysym under Ctrl is still 'c'.
        assert_eq!(state.key_keysym(46).raw(), 0x63);
        release(&mut state, 29);
    }

    #[test]
    fn ctrl_deterministic_outputs() {
        let mut state = setup();
        press(&mut state, 29); // KEY_LEFTCTRL
        assert_eq!(state.key_utf8(32), "\u{4}"); // Ctrl+D -> EOT
        assert_eq!(state.key_utf8(47), "\u{16}"); // Ctrl+V -> SYN
        release(&mut state, 29);
    }

    #[test]
    fn logical_key_ignores_ctrl() {
        let mut state = setup();
        // Plain 'p': logical == utf8.
        assert_eq!(state.key_logical_utf8(25), "p");
        // Ctrl+P: utf8 is the DLE control char, logical stays 'p'.
        press(&mut state, 29); // KEY_LEFTCTRL
        assert_eq!(state.key_utf8(25), "\u{10}");
        assert_eq!(state.key_logical_utf8(25), "p");
        release(&mut state, 29);
    }

    #[test]
    fn logical_key_keeps_shift_uppercase() {
        let mut state = setup();
        // Shift+P -> logical 'P' (Shift affects the level).
        press(&mut state, 42); // KEY_LEFTSHIFT
        assert_eq!(state.key_utf8(25), "P");
        assert_eq!(state.key_logical_utf8(25), "P");
        release(&mut state, 42);
        assert_eq!(state.key_logical_utf8(25), "p");
    }

    #[test]
    fn caps_lock_toggles() {
        let mut state = setup();
        assert!(!state.caps_locked());
        press(&mut state, 58); // KEY_CAPSLOCK
        release(&mut state, 58);
        assert!(state.caps_locked());
        assert_eq!(state.key_utf8(30), "A");
        press(&mut state, 58);
        release(&mut state, 58);
        assert!(!state.caps_locked());
        assert_eq!(state.key_utf8(30), "a");
    }

    #[test]
    fn shift_modifier_name() {
        let mut state = setup();
        press(&mut state, 42);
        assert!(state.shift_active());
        release(&mut state, 42);
        assert!(!state.shift_active());
    }

    /// Create a state bound to the `us(intl)` layout (has dead keys).
    fn setup_intl() -> XkbState {
        let keymap = crate::xkb::XkbKeymap::new(&crate::xkb::XkbKeymapConfig {
            layout: "us".into(),
            variant: "intl".into(),
            ..Default::default()
        })
        .unwrap();
        XkbState::new(&keymap).unwrap()
    }

    #[test]
    fn dead_acute_is_detected_in_intl_layout() {
        let mut state = setup_intl();
        // KEY_APOSTROPHE (40) is dead acute in us(intl).
        press(&mut state, 40);
        // A dead key produces no character but a dead keysym.
        assert_eq!(state.key_utf8(40), "");
        assert_eq!(state.key_keysym(40).raw(), 0xfe51); // XK_dead_acute
        release(&mut state, 40);
    }

    #[test]
    fn dead_grave_is_detected_in_intl_layout() {
        let mut state = setup_intl();
        // KEY_GRAVE (41) is dead grave in us(intl).
        press(&mut state, 41);
        assert_eq!(state.key_utf8(41), "");
        assert_eq!(state.key_keysym(41).raw(), 0xfe50); // XK_dead_grave
        release(&mut state, 41);
    }

    #[test]
    fn intl_layout_still_types_plain_letters() {
        let mut state = setup_intl();
        press(&mut state, 30); // 'a'
        assert_eq!(state.key_utf8(30), "a");
        release(&mut state, 30);
    }

    /// Linux evdev keycodes used by the modifier-matrix tests.
    ///
    /// Space=57, Tab=15, P=25, V=47, Shift=42, Ctrl=29, Alt=56.
    const SPACE: u32 = 57;
    const TAB: u32 = 15;
    const KEY_P: u32 = 25;
    const KEY_V: u32 = 47;
    const SHIFT: u32 = 42;
    const CTRL: u32 = 29;
    const ALT: u32 = 56;

    /// The logical key for a chord must only reflect Shift/CapsLock, never
    /// Ctrl/Alt — matching X11/Wayland where `logical_key` is the base key.
    #[test]
    fn modifier_matrix_logical_ignores_ctrl_alt() {
        // Plain.
        let state = setup();
        assert_eq!(state.key_logical_utf8(SPACE), " ");
        assert_eq!(state.key_logical_utf8(KEY_P), "p");
        assert_eq!(state.key_logical_utf8(KEY_V), "v");

        // + Shift (uppercases letters; Space unchanged).
        let mut state = setup();
        press(&mut state, SHIFT);
        assert_eq!(state.key_logical_utf8(SPACE), " ");
        assert_eq!(state.key_logical_utf8(KEY_P), "P");
        assert_eq!(state.key_logical_utf8(KEY_V), "V");
        release(&mut state, SHIFT);

        // + Ctrl (logical unchanged; utf8 becomes control char).
        let mut state = setup();
        press(&mut state, CTRL);
        assert_eq!(state.key_logical_utf8(SPACE), " ");
        assert_eq!(state.key_logical_utf8(KEY_P), "p");
        assert_eq!(state.key_logical_utf8(KEY_V), "v");
        release(&mut state, CTRL);

        // + Shift + Ctrl (Shift uppercases; Ctrl still ignored).
        let mut state = setup();
        press(&mut state, SHIFT);
        press(&mut state, CTRL);
        assert_eq!(state.key_logical_utf8(SPACE), " ");
        assert_eq!(state.key_logical_utf8(KEY_P), "P");
        assert_eq!(state.key_logical_utf8(KEY_V), "V");
        release(&mut state, CTRL);
        release(&mut state, SHIFT);

        // + Alt (logical unchanged).
        let mut state = setup();
        press(&mut state, ALT);
        assert_eq!(state.key_logical_utf8(KEY_P), "p");
        assert_eq!(state.key_logical_utf8(SPACE), " ");
        release(&mut state, ALT);

        // + Ctrl + Shift + Alt.
        let mut state = setup();
        press(&mut state, CTRL);
        press(&mut state, SHIFT);
        press(&mut state, ALT);
        assert_eq!(state.key_logical_utf8(KEY_P), "P");
        assert_eq!(state.key_logical_utf8(SPACE), " ");
        release(&mut state, ALT);
        release(&mut state, SHIFT);
        release(&mut state, CTRL);
    }

    /// Ctrl+Shift+Space must keep Space as the logical key (matching X11),
    /// so the `Space` binding (ToggleViMode) fires.
    #[test]
    fn ctrl_shift_space_keeps_space_logical() {
        let mut state = setup();
        press(&mut state, CTRL);
        press(&mut state, SHIFT);
        // keysym stays space.
        assert_eq!(state.key_keysym(SPACE).raw(), 0x20);
        // utf8 under Ctrl+Shift is the NUL control char (non-empty).
        assert_eq!(state.key_utf8(SPACE), "\u{0}");
        // logical is the base space character.
        assert_eq!(state.key_logical_utf8(SPACE), " ");
        release(&mut state, SHIFT);
        release(&mut state, CTRL);
    }

    /// Ctrl+Shift+V: utf8 is SYN (0x16) regardless of Shift, logical is 'V'.
    #[test]
    fn ctrl_shift_v_logical_and_text() {
        let mut state = setup();
        press(&mut state, CTRL);
        press(&mut state, SHIFT);
        assert_eq!(state.key_utf8(KEY_V), "\u{16}");
        assert_eq!(state.key_logical_utf8(KEY_V), "V");
        release(&mut state, SHIFT);
        release(&mut state, CTRL);
    }

    /// Plain Space/Tab must be named keys, not characters (X11 parity).
    #[test]
    fn space_tab_are_named_keys() {
        let state = setup();
        assert_eq!(state.key_keysym(SPACE).raw(), 0x20);
        assert_eq!(state.key_keysym(TAB).raw(), 0xff09);
        // utf8 still yields the textual form for the terminal.
        assert_eq!(state.key_utf8(SPACE), " ");
        assert_eq!(state.key_utf8(TAB), "\t");
    }
}
