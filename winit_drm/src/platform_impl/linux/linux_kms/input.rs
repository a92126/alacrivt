//! Input event translation for the KMS backend.
//!
//! Translates raw libinput events (via [`alacritty_kms::input::Seat`]) into
//! winit `WindowEvent`s. This is pure translation logic and is tested
//! headlessly with mock event sources.

use crate::dpi::PhysicalPosition;
use crate::event::{ElementState, KeyEvent, WindowEvent};
use crate::keyboard::{Key, KeyLocation, NamedKey, PhysicalKey};
use crate::platform_impl::linux::linux_kms::window::DeviceId;
use crate::platform_impl::linux::WindowId as LinuxWindowId;

use alacritty_kms::input::seat::SeatEvent;
use alacritty_kms::xkb::{NamedKey as KmsNamedKey, XkbKeymap, XkbState};
use smol_str::SmolStr;

/// A translated keyboard event from the KMS seat.
///
/// Produced by [`KmsKeyboard::translate`]; consumed by the event loop's
/// input dispatch (wired during the KVM integration phase).
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KmsKeyEvent {
    /// The physical key code.
    pub(crate) physical_key: PhysicalKey,
    /// The logical key.
    pub(crate) logical_key: Key,
    /// Text produced by the key, if any.
    pub(crate) text: Option<SmolStr>,
    /// Whether the key is pressed or released.
    pub(crate) state: ElementState,
}

/// Map a KMS `NamedKey` to a winit `NamedKey`.
///
/// Returns `None` for KMS variants that have no winit `NamedKey` counterpart
/// (e.g. F36-F40 which XKB doesn't define, or `MediaAudioRandom`); callers
/// fall back to `Key::Unidentified`.
fn map_named_key(key: KmsNamedKey) -> Option<NamedKey> {
    use KmsNamedKey::*;
    Some(match key {
        Alt => NamedKey::Alt,
        AltGraph => NamedKey::AltGraph,
        CapsLock => NamedKey::CapsLock,
        Control => NamedKey::Control,
        Fn => NamedKey::Fn,
        FnLock => NamedKey::FnLock,
        NumLock => NamedKey::NumLock,
        ScrollLock => NamedKey::ScrollLock,
        Shift => NamedKey::Shift,
        Meta => NamedKey::Meta,
        Hyper => NamedKey::Hyper,
        Super => NamedKey::Super,
        Enter => NamedKey::Enter,
        Tab => NamedKey::Tab,
        Space => NamedKey::Space,
        ArrowDown => NamedKey::ArrowDown,
        ArrowLeft => NamedKey::ArrowLeft,
        ArrowRight => NamedKey::ArrowRight,
        ArrowUp => NamedKey::ArrowUp,
        End => NamedKey::End,
        Home => NamedKey::Home,
        PageDown => NamedKey::PageDown,
        PageUp => NamedKey::PageUp,
        Backspace => NamedKey::Backspace,
        Clear => NamedKey::Clear,
        Copy => NamedKey::Copy,
        CrSel => NamedKey::CrSel,
        Cut => NamedKey::Cut,
        Delete => NamedKey::Delete,
        EraseEof => NamedKey::EraseEof,
        ExSel => NamedKey::ExSel,
        Insert => NamedKey::Insert,
        Paste => NamedKey::Paste,
        Redo => NamedKey::Redo,
        Undo => NamedKey::Undo,
        Accept => NamedKey::Accept,
        Again => NamedKey::Again,
        Attn => NamedKey::Attn,
        Cancel => NamedKey::Cancel,
        ContextMenu => NamedKey::ContextMenu,
        Escape => NamedKey::Escape,
        Execute => NamedKey::Execute,
        Find => NamedKey::Find,
        Help => NamedKey::Help,
        Pause => NamedKey::Pause,
        Play => NamedKey::Play,
        Props => NamedKey::Props,
        Select => NamedKey::Select,
        ZoomIn => NamedKey::ZoomIn,
        ZoomOut => NamedKey::ZoomOut,
        BrightnessDown => NamedKey::BrightnessDown,
        BrightnessUp => NamedKey::BrightnessUp,
        Eject => NamedKey::Eject,
        LogOff => NamedKey::LogOff,
        Power => NamedKey::Power,
        PowerOff => NamedKey::PowerOff,
        PrintScreen => NamedKey::PrintScreen,
        Hibernate => NamedKey::Hibernate,
        Standby => NamedKey::Standby,
        WakeUp => NamedKey::WakeUp,
        Compose => NamedKey::Compose,
        MediaPlay => NamedKey::MediaPlay,
        MediaStop => NamedKey::MediaStop,
        MediaRewind => NamedKey::MediaRewind,
        MediaFastForward => NamedKey::MediaFastForward,
        MediaTrackPrevious => NamedKey::MediaTrackPrevious,
        MediaTrackNext => NamedKey::MediaTrackNext,
        AudioVolumeDown => NamedKey::AudioVolumeDown,
        AudioVolumeMute => NamedKey::AudioVolumeMute,
        AudioVolumeUp => NamedKey::AudioVolumeUp,
        F1 => NamedKey::F1,
        F2 => NamedKey::F2,
        F3 => NamedKey::F3,
        F4 => NamedKey::F4,
        F5 => NamedKey::F5,
        F6 => NamedKey::F6,
        F7 => NamedKey::F7,
        F8 => NamedKey::F8,
        F9 => NamedKey::F9,
        F10 => NamedKey::F10,
        F11 => NamedKey::F11,
        F12 => NamedKey::F12,
        F13 => NamedKey::F13,
        F14 => NamedKey::F14,
        F15 => NamedKey::F15,
        F16 => NamedKey::F16,
        F17 => NamedKey::F17,
        F18 => NamedKey::F18,
        F19 => NamedKey::F19,
        F20 => NamedKey::F20,
        F21 => NamedKey::F21,
        F22 => NamedKey::F22,
        F23 => NamedKey::F23,
        F24 => NamedKey::F24,
        F25 => NamedKey::F25,
        F26 => NamedKey::F26,
        F27 => NamedKey::F27,
        F28 => NamedKey::F28,
        F29 => NamedKey::F29,
        F30 => NamedKey::F30,
        F31 => NamedKey::F31,
        F32 => NamedKey::F32,
        F33 => NamedKey::F33,
        F34 => NamedKey::F34,
        F35 => NamedKey::F35,
        // F36-F40 have no XKB keysym and no winit NamedKey counterpart.
        F36 | F37 | F38 | F39 | F40 | LaunchControlPanel | MediaAudioRandom => return None,
        // LaunchControlPanel has no winit counterpart.
        _ => return None,
    })
}

/// Whether a key event is a modifier key (which never autorepeats).
pub(crate) fn event_is_modifier(event: &crate::event::KeyEvent) -> bool {
    matches!(
        event.logical_key,
        Key::Named(
            NamedKey::Alt
                | NamedKey::AltGraph
                | NamedKey::CapsLock
                | NamedKey::Control
                | NamedKey::Fn
                | NamedKey::FnLock
                | NamedKey::Hyper
                | NamedKey::Meta
                | NamedKey::NumLock
                | NamedKey::ScrollLock
                | NamedKey::Shift
                | NamedKey::Super
                | NamedKey::Symbol
                | NamedKey::SymbolLock
        )
    )
}

/// A minimal xkb-based keyboard translator.
///
/// Owns an `XkbState` and translates Linux keycodes to winit key events.
/// Also tracks the current modifier state for `ModifiersChanged` events.
pub(crate) struct KmsKeyboard {
    /// The XKB state machine (tracks modifiers + key translation).
    state: XkbState,
    /// The current modifier state.
    mods: crate::keyboard::ModifiersState,
}

impl KmsKeyboard {
    /// Create a keyboard translator with the default keymap.
    pub(crate) fn new() -> Self {
        let keymap = XkbKeymap::default_keymap().expect("failed to load default keymap");
        let state = XkbState::new(&keymap).expect("failed to create xkb state");
        KmsKeyboard { state, mods: crate::keyboard::ModifiersState::empty() }
    }

    /// Feed a key event into the xkb state machine and refresh modifiers.
    fn update_modifiers(&mut self, event: &SeatEvent) {
        // Feed the xkb state machine so modifier state stays accurate for
        // keys that carry a keycode (characters and releases).
        if let (Some(keycode), Some(direction)) = (event.keycode(), event.direction()) {
            self.state.update_key(keycode, direction);
        }

        // Modifier keys are reported by the seat as `Named`/`Release`; derive
        // their state directly from the event.
        use KmsNamedKey::*;
        let named = match event {
            SeatEvent::Named { named, .. } => Some(*named),
            SeatEvent::Release { named, .. } => *named,
            _ => None,
        };
        if let Some(named) = named {
            match named {
                Control => {
                    self.mods.set(
                        crate::keyboard::ModifiersState::CONTROL,
                        matches!(event, SeatEvent::Named { .. }),
                    );
                },
                Shift => {
                    self.mods.set(
                        crate::keyboard::ModifiersState::SHIFT,
                        matches!(event, SeatEvent::Named { .. }),
                    );
                },
                Alt => {
                    self.mods.set(
                        crate::keyboard::ModifiersState::ALT,
                        matches!(event, SeatEvent::Named { .. }),
                    );
                },
                Super | Meta => {
                    self.mods.set(
                        crate::keyboard::ModifiersState::SUPER,
                        matches!(event, SeatEvent::Named { .. }),
                    );
                },
                _ => {},
            }
        }
    }

    /// The current modifier state.
    pub(crate) fn modifiers(&self) -> crate::keyboard::ModifiersState {
        self.mods
    }

    /// Translate a seat event into a winit keyboard event (or None).
    #[allow(dead_code)]
    pub(crate) fn translate(&mut self, event: &SeatEvent) -> Option<KmsKeyEvent> {
        self.update_modifiers(event);

        match event {
            SeatEvent::Character { keycode, text, logical } => {
                // Reconstruct the physical key from the keycode so the
                // `physical_key` matches the keyboard position.
                let physical_key = self.physical_key(*keycode);
                Some(KmsKeyEvent {
                    physical_key,
                    logical_key: Key::Character(logical.clone().into()),
                    text: Some(text.clone().into()),
                    state: ElementState::Pressed,
                })
            },
            SeatEvent::Named { keycode, named } => {
                // Reconstruct the physical key from the keycode.
                let physical_key = self.physical_key(*keycode);
                let logical_key = match map_named_key(*named) {
                    Some(key) => Key::Named(key),
                    None => Key::Unidentified(crate::keyboard::NativeKey::Unidentified),
                };
                // Use the modifier-translated utf8 (e.g. Ctrl+Space -> NUL)
                // so `text_with_all_modifiers` matches X11/Wayland, which
                // derive it from `xkb_state_key_get_utf8`. Without this,
                // the `Key::to_text` fallback emits a plain space for
                // Ctrl+Space and applications like tmux can't bind it.
                let text = self.state.key_utf8(*keycode);
                Some(KmsKeyEvent {
                    physical_key,
                    logical_key,
                    text: (!text.is_empty()).then(|| text.into()),
                    state: ElementState::Pressed,
                })
            },
            SeatEvent::Unknown { .. } => None,
            SeatEvent::SwitchVT { .. } => None,
            SeatEvent::Release { keycode, named, text, logical } => {
                // Reconstruct the released key from the keycode so the
                // physical key matches the pressed counterpart, and rebuild
                // the logical key from the carried character/named mapping.
                let physical_key = self.physical_key(*keycode);
                let logical_key = named
                    .and_then(map_named_key)
                    .map(Key::Named)
                    .or_else(|| {
                        (!logical.is_empty()).then(|| Key::Character(logical.clone().into()))
                    })
                    .unwrap_or(Key::Unidentified(crate::keyboard::NativeKey::Unidentified));
                Some(KmsKeyEvent {
                    physical_key,
                    logical_key,
                    text: (!text.is_empty()).then(|| text.clone().into()),
                    state: ElementState::Released,
                })
            },
        }
    }

    /// Translate a Linux evdev keycode to a winit `PhysicalKey`.
    fn physical_key(&self, linux_keycode: u32) -> PhysicalKey {
        use crate::keyboard::KeyCode;
        // Map common evdev keycodes to winit KeyCode. This covers the
        // alphanumeric block; uncommon keys fall back to Unidentified.
        let code = match linux_keycode {
            1 => KeyCode::Escape,
            2 => KeyCode::Digit1,
            3 => KeyCode::Digit2,
            4 => KeyCode::Digit3,
            5 => KeyCode::Digit4,
            6 => KeyCode::Digit5,
            7 => KeyCode::Digit6,
            8 => KeyCode::Digit7,
            9 => KeyCode::Digit8,
            10 => KeyCode::Digit9,
            11 => KeyCode::Digit0,
            14 => KeyCode::Backspace,
            15 => KeyCode::Tab,
            16 => KeyCode::KeyQ,
            17 => KeyCode::KeyW,
            18 => KeyCode::KeyE,
            19 => KeyCode::KeyR,
            20 => KeyCode::KeyT,
            21 => KeyCode::KeyY,
            22 => KeyCode::KeyU,
            23 => KeyCode::KeyI,
            24 => KeyCode::KeyO,
            25 => KeyCode::KeyP,
            26 => KeyCode::BracketLeft,
            27 => KeyCode::BracketRight,
            28 => KeyCode::Enter,
            29 => KeyCode::ControlLeft,
            30 => KeyCode::KeyA,
            31 => KeyCode::KeyS,
            32 => KeyCode::KeyD,
            33 => KeyCode::KeyF,
            34 => KeyCode::KeyG,
            35 => KeyCode::KeyH,
            36 => KeyCode::KeyJ,
            37 => KeyCode::KeyK,
            38 => KeyCode::KeyL,
            39 => KeyCode::Semicolon,
            40 => KeyCode::Quote,
            41 => KeyCode::Backquote,
            42 => KeyCode::ShiftLeft,
            43 => KeyCode::Backslash,
            44 => KeyCode::KeyZ,
            45 => KeyCode::KeyX,
            46 => KeyCode::KeyC,
            47 => KeyCode::KeyV,
            48 => KeyCode::KeyB,
            49 => KeyCode::KeyN,
            50 => KeyCode::KeyM,
            51 => KeyCode::Comma,
            52 => KeyCode::Period,
            53 => KeyCode::Slash,
            54 => KeyCode::ShiftRight,
            56 => KeyCode::AltLeft,
            57 => KeyCode::Space,
            58 => KeyCode::CapsLock,
            59 => KeyCode::F1,
            60 => KeyCode::F2,
            61 => KeyCode::F3,
            62 => KeyCode::F4,
            63 => KeyCode::F5,
            64 => KeyCode::F6,
            65 => KeyCode::F7,
            66 => KeyCode::F8,
            67 => KeyCode::F9,
            68 => KeyCode::F10,
            87 => KeyCode::F11,
            88 => KeyCode::F12,
            100 => KeyCode::AltRight,
            103 => KeyCode::ArrowUp,
            105 => KeyCode::ArrowLeft,
            106 => KeyCode::ArrowRight,
            108 => KeyCode::ArrowDown,
            _ => return PhysicalKey::Unidentified(crate::keyboard::NativeKeyCode::Unidentified),
        };
        PhysicalKey::Code(code)
    }
}

/// Translate a seat event into a winit `WindowEvent`.
#[allow(dead_code)]
pub(crate) fn seat_event_to_window_event(
    keyboard: &mut KmsKeyboard,
    _window_id: LinuxWindowId,
    device_id: DeviceId,
    event: &SeatEvent,
) -> Option<WindowEvent> {
    match event {
        SeatEvent::Character { .. } | SeatEvent::Named { .. } | SeatEvent::Release { .. } => {
            let key_event = keyboard.translate(event)?;
            let KmsKeyEvent { physical_key, logical_key, text, state } = key_event;
            // `text_with_all_modifiers` carries the character including Ctrl
            // effects (e.g. Ctrl+C -> 0x03), matching the seat's translation.
            // Named keys (Enter -> "\r", Tab -> "\t", Backspace) fall back to
            // their textual representation so applications receive the char.
            let text_with_all_modifiers =
                text.clone().or_else(|| logical_key.to_text().map(SmolStr::from));
            Some(WindowEvent::KeyboardInput {
                device_id: crate::event::DeviceId(crate::platform_impl::linux::DeviceId::Kms(
                    device_id,
                )),
                event: KeyEvent {
                    physical_key,
                    logical_key: logical_key.clone(),
                    text,
                    location: KeyLocation::Standard,
                    state,
                    repeat: false,
                    platform_specific: crate::platform_impl::linux::KeyEventExtra {
                        text_with_all_modifiers,
                        key_without_modifiers: logical_key,
                    },
                },
                is_synthetic: false,
            })
        },
        SeatEvent::Unknown { .. } | SeatEvent::SwitchVT { .. } => None,
    }
}

/// Build a `WindowEvent::CursorMoved` event.
#[allow(dead_code)]
pub(crate) fn cursor_moved_event(
    device_id: DeviceId,
    window_id: LinuxWindowId,
    x: f64,
    y: f64,
) -> WindowEvent {
    let _ = window_id;
    WindowEvent::CursorMoved {
        device_id: crate::event::DeviceId(crate::platform_impl::linux::DeviceId::Kms(device_id)),
        position: PhysicalPosition::new(x, y),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyboard::KeyCode;

    #[test]
    fn named_key_mapping_roundtrips() {
        assert_eq!(map_named_key(KmsNamedKey::Enter), Some(NamedKey::Enter));
        assert_eq!(map_named_key(KmsNamedKey::ArrowUp), Some(NamedKey::ArrowUp));
        assert_eq!(map_named_key(KmsNamedKey::Backspace), Some(NamedKey::Backspace));
        assert_eq!(map_named_key(KmsNamedKey::Control), Some(NamedKey::Control));
        assert_eq!(map_named_key(KmsNamedKey::F1), Some(NamedKey::F1));
        assert_eq!(map_named_key(KmsNamedKey::AudioVolumeUp), Some(NamedKey::AudioVolumeUp));
        // Unreachable / unmappable keys fall back to None.
        assert_eq!(map_named_key(KmsNamedKey::F36), None);
        assert_eq!(map_named_key(KmsNamedKey::MediaAudioRandom), None);
    }

    #[test]
    fn keyboard_translates_character() {
        let mut kb = KmsKeyboard::new();
        let event = SeatEvent::Character { keycode: 30, text: "a".into(), logical: "a".into() };
        let translated = kb.translate(&event).unwrap();
        assert_eq!(translated.logical_key, Key::Character("a".into()));
        assert_eq!(translated.state, ElementState::Pressed);
        // Physical key is reconstructed from the keycode.
        assert_eq!(translated.physical_key, PhysicalKey::Code(KeyCode::KeyA));
    }

    #[test]
    fn keyboard_translates_named() {
        let mut kb = KmsKeyboard::new();
        let event = SeatEvent::Named { keycode: 28, named: KmsNamedKey::Enter };
        let translated = kb.translate(&event).unwrap();
        assert_eq!(translated.logical_key, Key::Named(NamedKey::Enter));
    }

    #[test]
    fn named_text_matches_x11_utf8() {
        // Ctrl+Space must carry the NUL control char (not a plain space) so
        // applications like tmux can bind C-Space — matching X11's
        // `xkb_state_key_get_utf8` behavior.
        let mut kb = KmsKeyboard::new();
        kb.translate(&SeatEvent::Named { keycode: 29, named: KmsNamedKey::Control }).unwrap();
        let translated =
            kb.translate(&SeatEvent::Named { keycode: 57, named: KmsNamedKey::Space }).unwrap();
        assert_eq!(translated.logical_key, Key::Named(NamedKey::Space));
        assert_eq!(translated.text.as_deref(), Some("\0"));
    }

    #[test]
    fn plain_space_text_is_space() {
        // Unmodified Space keeps its text as a space (no Ctrl control char).
        let mut kb = KmsKeyboard::new();
        let translated =
            kb.translate(&SeatEvent::Named { keycode: 57, named: KmsNamedKey::Space }).unwrap();
        assert_eq!(translated.text.as_deref(), Some(" "));
    }

    #[test]
    fn window_event_from_character() {
        let mut kb = KmsKeyboard::new();
        let event = SeatEvent::Character { keycode: 48, text: "b".into(), logical: "b".into() };
        let wev =
            seat_event_to_window_event(&mut kb, LinuxWindowId::dummy(), DeviceId::dummy(), &event)
                .unwrap();
        match wev {
            WindowEvent::KeyboardInput { event, .. } => {
                assert_eq!(event.logical_key, Key::Character("b".into()));
                assert_eq!(event.text.as_deref(), Some("b"));
            },
            other => panic!("expected KeyboardInput, got {other:?}"),
        }
    }

    #[test]
    fn window_event_from_named() {
        let mut kb = KmsKeyboard::new();
        let event = SeatEvent::Named { keycode: 28, named: KmsNamedKey::Enter };
        let wev =
            seat_event_to_window_event(&mut kb, LinuxWindowId::dummy(), DeviceId::dummy(), &event)
                .unwrap();
        match wev {
            WindowEvent::KeyboardInput { event, .. } => {
                assert_eq!(event.logical_key, Key::Named(NamedKey::Enter));
                // Named Enter now carries its key_utf8 text ("\r") directly,
                // matching X11's `text`/`text_with_all_modifiers`.
                assert_eq!(event.text.as_deref(), Some("\r"));
                assert_eq!(event.state, ElementState::Pressed);
                use crate::platform::modifier_supplement::KeyEventExtModifierSupplement;
                assert_eq!(event.text_with_all_modifiers(), Some("\r"));
            },
            other => panic!("expected KeyboardInput, got {other:?}"),
        }
    }

    #[test]
    fn window_event_from_release() {
        let mut kb = KmsKeyboard::new();
        let event = SeatEvent::Release {
            keycode: 28,
            named: Some(KmsNamedKey::Enter),
            text: String::new(),
            logical: String::new(),
        };
        let wev =
            seat_event_to_window_event(&mut kb, LinuxWindowId::dummy(), DeviceId::dummy(), &event)
                .unwrap();
        match wev {
            WindowEvent::KeyboardInput { event, .. } => {
                assert_eq!(event.logical_key, Key::Named(NamedKey::Enter));
                assert_eq!(event.state, ElementState::Released);
            },
            other => panic!("expected KeyboardInput, got {other:?}"),
        }
    }

    #[test]
    fn window_event_from_character_release() {
        let mut kb = KmsKeyboard::new();
        let event =
            SeatEvent::Release { keycode: 30, named: None, text: "a".into(), logical: "a".into() };
        let wev =
            seat_event_to_window_event(&mut kb, LinuxWindowId::dummy(), DeviceId::dummy(), &event)
                .unwrap();
        match wev {
            WindowEvent::KeyboardInput { event, .. } => {
                assert_eq!(event.logical_key, Key::Character("a".into()));
                assert_eq!(event.text.as_deref(), Some("a"));
                assert_eq!(event.state, ElementState::Released);
                assert_eq!(event.physical_key, PhysicalKey::Code(KeyCode::KeyA));
            },
            other => panic!("expected KeyboardInput, got {other:?}"),
        }
    }

    #[test]
    fn unknown_events_are_dropped() {
        let mut kb = KmsKeyboard::new();
        let event = SeatEvent::Unknown { keycode: 192 };
        let wev =
            seat_event_to_window_event(&mut kb, LinuxWindowId::dummy(), DeviceId::dummy(), &event);
        assert!(wev.is_none());
    }

    #[test]
    fn cursor_moved_event_builds_position() {
        let wev = cursor_moved_event(DeviceId::dummy(), LinuxWindowId::dummy(), 640.0, 400.0);
        match wev {
            WindowEvent::CursorMoved { position, .. } => {
                assert_eq!(position, PhysicalPosition::new(640.0, 400.0));
            },
            other => panic!("expected CursorMoved, got {other:?}"),
        }
    }

    #[test]
    fn physical_key_mapping_breadth() {
        let kb = KmsKeyboard::new();
        // Common evdev keycodes map to the expected winit KeyCode.
        assert_eq!(kb.physical_key(30), PhysicalKey::Code(KeyCode::KeyA));
        assert_eq!(kb.physical_key(28), PhysicalKey::Code(KeyCode::Enter));
        assert_eq!(kb.physical_key(2), PhysicalKey::Code(KeyCode::Digit1));
        assert_eq!(kb.physical_key(57), PhysicalKey::Code(KeyCode::Space));
        assert_eq!(kb.physical_key(103), PhysicalKey::Code(KeyCode::ArrowUp));
        // Unmapped keycodes fall back to Unidentified.
        assert!(matches!(kb.physical_key(999), PhysicalKey::Unidentified(_)));
    }

    #[test]
    fn character_with_control_keycode() {
        // Ctrl+C: seat produces the ETX control character with the 'c' keycode.
        // The logical key is the base 'c', while text carries the control char.
        let mut kb = KmsKeyboard::new();
        let event = SeatEvent::Character { keycode: 46, text: "\u{3}".into(), logical: "c".into() };
        let translated = kb.translate(&event).unwrap();
        assert_eq!(translated.logical_key, Key::Character("c".into()));
        assert_eq!(translated.physical_key, PhysicalKey::Code(KeyCode::KeyC));
    }

    #[test]
    fn modifier_tracking_on_ctrl_press_release() {
        let mut kb = KmsKeyboard::new();
        assert!(kb.modifiers().is_empty());

        // Ctrl press -> CONTROL modifier active.
        kb.translate(&SeatEvent::Named { keycode: 29, named: KmsNamedKey::Control }).unwrap();
        assert!(kb.modifiers().contains(crate::keyboard::ModifiersState::CONTROL));

        // Ctrl release -> CONTROL modifier cleared.
        kb.translate(&SeatEvent::Release {
            keycode: 29,
            named: Some(KmsNamedKey::Control),
            text: String::new(),
            logical: String::new(),
        })
        .unwrap();
        assert!(kb.modifiers().is_empty());
    }

    #[test]
    fn modifier_tracking_on_shift_press_release() {
        let mut kb = KmsKeyboard::new();
        kb.translate(&SeatEvent::Named { keycode: 42, named: KmsNamedKey::Shift }).unwrap();
        assert!(kb.modifiers().contains(crate::keyboard::ModifiersState::SHIFT));

        kb.translate(&SeatEvent::Release {
            keycode: 42,
            named: Some(KmsNamedKey::Shift),
            text: String::new(),
            logical: String::new(),
        })
        .unwrap();
        assert!(!kb.modifiers().contains(crate::keyboard::ModifiersState::SHIFT));
    }

    #[test]
    fn text_with_all_modifiers_carries_control_char() {
        // Ctrl+C: the seat translates 'c' under ctrl to 0x03; winit must
        // expose that same character via `text_with_all_modifiers`.
        let mut kb = KmsKeyboard::new();
        let event = SeatEvent::Character { keycode: 46, text: "\u{3}".into(), logical: "c".into() };
        let wev =
            seat_event_to_window_event(&mut kb, LinuxWindowId::dummy(), DeviceId::dummy(), &event)
                .unwrap();
        match wev {
            WindowEvent::KeyboardInput { event, .. } => {
                use crate::platform::modifier_supplement::KeyEventExtModifierSupplement;
                assert_eq!(event.text_with_all_modifiers(), Some("\u{3}"));
            },
            other => panic!("expected KeyboardInput, got {other:?}"),
        }
    }

    #[test]
    fn modifier_keys_are_not_repeatable() {
        // Ctrl/Shift/Alt must not autorepeat; arrow/letter keys must.
        let is_modifier = |key: Key| {
            event_is_modifier(&crate::event::KeyEvent {
                physical_key: PhysicalKey::Code(KeyCode::KeyA),
                logical_key: key.clone(),
                text: None,
                location: KeyLocation::Standard,
                state: crate::event::ElementState::Pressed,
                repeat: false,
                platform_specific: crate::platform_impl::linux::KeyEventExtra {
                    text_with_all_modifiers: None,
                    key_without_modifiers: key,
                },
            })
        };

        assert!(is_modifier(Key::Named(NamedKey::Control)));
        assert!(is_modifier(Key::Named(NamedKey::Shift)));
        assert!(is_modifier(Key::Named(NamedKey::Alt)));
        assert!(is_modifier(Key::Named(NamedKey::Super)));
        assert!(!is_modifier(Key::Named(NamedKey::ArrowDown)));
        assert!(!is_modifier(Key::Character("a".into())));
        assert!(!is_modifier(Key::Named(NamedKey::Enter)));
    }

    #[test]
    fn named_event_carries_keycode() {
        // Named events must carry a keycode so autorepeat can track the key.
        let event = SeatEvent::Named { keycode: 103, named: KmsNamedKey::ArrowUp };
        assert_eq!(event.keycode(), Some(103));
    }
}
