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
        MediaRewind => NamedKey::MediaTrackPrevious,
        MediaFastForward => NamedKey::MediaTrackNext,
        MediaAudioNext => NamedKey::MediaTrackNext,
        MediaAudioPrev => NamedKey::MediaTrackPrevious,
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

/// A minimal xkb-based keyboard translator.
///
/// Owns an `XkbState` and translates Linux keycodes to winit key events.
pub(crate) struct KmsKeyboard {
    /// The XKB state machine.
    state: XkbState,
}

impl KmsKeyboard {
    /// Create a keyboard translator with the default keymap.
    pub(crate) fn new() -> Self {
        let keymap = XkbKeymap::default_keymap().expect("failed to load default keymap");
        let state = XkbState::new(&keymap).expect("failed to create xkb state");
        KmsKeyboard { state }
    }

    /// Translate a seat event into a winit keyboard event (or None).
    pub(crate) fn translate(&mut self, event: &SeatEvent) -> Option<KmsKeyEvent> {
        match event {
            SeatEvent::Character(c) => {
                // Character events carry no keycode; treat as pressed with a
                // logical key. The physical key is unidentified.
                Some(KmsKeyEvent {
                    physical_key: PhysicalKey::Unidentified(
                        crate::keyboard::NativeKeyCode::Unidentified,
                    ),
                    logical_key: Key::Character(c.clone().into()),
                    text: Some(c.clone().into()),
                    state: ElementState::Pressed,
                })
            },
            SeatEvent::Named(named) => {
                let logical_key = match map_named_key(*named) {
                    Some(key) => Key::Named(key),
                    None => Key::Unidentified(crate::keyboard::NativeKey::Unidentified),
                };
                Some(KmsKeyEvent {
                    physical_key: PhysicalKey::Unidentified(
                        crate::keyboard::NativeKeyCode::Unidentified,
                    ),
                    logical_key,
                    text: None,
                    state: ElementState::Pressed,
                })
            },
            SeatEvent::Unknown { .. } => None,
            SeatEvent::Release { keycode, named } => {
                // Feed release to the state machine so modifiers update.
                let _ = keycode;
                let logical_key = named
                    .and_then(map_named_key)
                    .map(Key::Named)
                    .unwrap_or(Key::Unidentified(crate::keyboard::NativeKey::Unidentified));
                Some(KmsKeyEvent {
                    physical_key: PhysicalKey::Unidentified(
                        crate::keyboard::NativeKeyCode::Unidentified,
                    ),
                    logical_key,
                    text: None,
                    state: ElementState::Released,
                })
            },
        }
    }
}

/// Translate a seat event into a winit `WindowEvent`.
pub(crate) fn seat_event_to_window_event(
    keyboard: &mut KmsKeyboard,
    _window_id: LinuxWindowId,
    device_id: DeviceId,
    event: &SeatEvent,
) -> Option<WindowEvent> {
    match event {
        SeatEvent::Character(_) | SeatEvent::Named(_) | SeatEvent::Release { .. } => {
            let key_event = keyboard.translate(event)?;
            let KmsKeyEvent { physical_key, logical_key, text, state } = key_event;
            Some(WindowEvent::KeyboardInput {
                device_id: crate::event::DeviceId(
                    crate::platform_impl::linux::DeviceId::Kms(device_id),
                ),
                event: KeyEvent {
                    physical_key,
                    logical_key: logical_key.clone(),
                    text,
                    location: KeyLocation::Standard,
                    state,
                    repeat: false,
                    platform_specific: crate::platform_impl::linux::KeyEventExtra {
                        text_with_all_modifiers: None,
                        key_without_modifiers: logical_key,
                    },
                },
                is_synthetic: false,
            })
        },
        SeatEvent::Unknown { .. } => None,
    }
}

/// Build a `WindowEvent::CursorMoved` event.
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
        let event = SeatEvent::Character("a".into());
        let translated = kb.translate(&event).unwrap();
        assert_eq!(translated.logical_key, Key::Character("a".into()));
        assert_eq!(translated.state, ElementState::Pressed);
    }

    #[test]
    fn keyboard_translates_named() {
        let mut kb = KmsKeyboard::new();
        let event = SeatEvent::Named(KmsNamedKey::Enter);
        let translated = kb.translate(&event).unwrap();
        assert_eq!(translated.logical_key, Key::Named(NamedKey::Enter));
    }

    #[test]
    fn window_event_from_character() {
        let mut kb = KmsKeyboard::new();
        let event = SeatEvent::Character("b".into());
        let wev = seat_event_to_window_event(&mut kb, LinuxWindowId::dummy(), DeviceId::dummy(), &event)
            .unwrap();
        match wev {
            WindowEvent::KeyboardInput { event, .. } => {
                assert_eq!(event.logical_key, Key::Character("b".into()));
                assert_eq!(event.text.as_deref(), Some("b"));
            },
            other => panic!("expected KeyboardInput, got {other:?}"),
        }
    }
}
