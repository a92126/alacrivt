//! Headless tests for the input subsystem: libinput event dispatch + seat
//! translation.
//!
//! A mock [`EventSource`] injects a predefined sequence of keyboard events,
//! and the [`Seat`] translates them through XKB into characters / named keys.
//! No real libinput hardware is required.

use alacritty_kms::Result;
use alacritty_kms::input::seat::SeatEvent;
use alacritty_kms::input::{EventSource, InputEvent, KeyState, Seat};
use alacritty_kms::xkb::NamedKey;

/// A mock event source replaying a scripted sequence of key events.
#[derive(Default)]
struct MockSource {
    /// The queued key events.
    queue: Vec<InputEvent>,
}

impl EventSource for MockSource {
    fn keyboard_events(&mut self) -> Result<Vec<InputEvent>> {
        Ok(std::mem::take(&mut self.queue))
    }

    fn poll_fd(&self) -> Option<i32> {
        None
    }
}

/// Build a seat with a mock source preloaded with the given events.
fn seat_with(events: Vec<InputEvent>) -> Seat<MockSource> {
    let source = MockSource { queue: events };
    Seat::with_default_keymap(source).unwrap()
}

/// Shortcut: a pressed key event.
fn press(keycode: u32) -> InputEvent {
    InputEvent { keycode, state: KeyState::Pressed }
}

/// Shortcut: a released key event.
fn release(keycode: u32) -> InputEvent {
    InputEvent { keycode, state: KeyState::Released }
}

#[test]
fn poll_returns_translated_characters() {
    let mut seat = seat_with(vec![press(30)]); // 'a'
    let events = seat.poll().unwrap();
    assert_eq!(events, vec![SeatEvent::Character("a".into())]);
}

#[test]
fn shift_then_letter_gives_uppercase() {
    let mut seat = seat_with(vec![press(42), press(30)]); // Shift + a
    let events = seat.poll().unwrap();
    assert_eq!(events, vec![SeatEvent::Named(NamedKey::Shift), SeatEvent::Character("A".into())]);
}

#[test]
fn named_keys_translate() {
    let mut seat = seat_with(vec![
        press(14),  // KEY_BACKSPACE
        press(28),  // KEY_ENTER
        press(15),  // KEY_TAB
        press(103), // KEY_UP
        press(1),   // KEY_ESC
    ]);
    let events = seat.poll().unwrap();
    assert_eq!(events, vec![
        SeatEvent::Named(NamedKey::Backspace),
        SeatEvent::Named(NamedKey::Enter),
        SeatEvent::Named(NamedKey::Tab),
        SeatEvent::Named(NamedKey::ArrowUp),
        SeatEvent::Named(NamedKey::Escape),
    ]);
}

#[test]
fn release_events_are_flagged() {
    let mut seat = seat_with(vec![press(30), release(30)]); // 'a' press + release
    let events = seat.poll().unwrap();
    assert_eq!(events, vec![SeatEvent::Character("a".into()), SeatEvent::Release {
        keycode: 30,
        named: None
    },]);
}

#[test]
fn ctrl_c_produces_control_and_character() {
    let mut seat = seat_with(vec![press(29), press(46)]); // Ctrl + c
    let events = seat.poll().unwrap();
    // Ctrl itself is a named key; 'c' under ctrl yields the control char.
    assert_eq!(events[0], SeatEvent::Named(NamedKey::Control));
    assert!(matches!(&events[1], SeatEvent::Character(c) if c == "\u{3}" || c.is_empty()));
}

#[test]
fn empty_source_returns_no_events() {
    let mut seat = seat_with(vec![]);
    let events = seat.poll().unwrap();
    assert!(events.is_empty());
}

#[test]
fn caps_lock_toggles_case() {
    let mut seat = seat_with(vec![
        press(58), // KEY_CAPSLOCK
        release(58),
        press(30), // 'a' -> should be 'A' with caps locked
        release(30),
    ]);
    let events = seat.poll().unwrap();
    assert_eq!(events, vec![
        SeatEvent::Named(NamedKey::CapsLock),
        SeatEvent::Release { keycode: 58, named: Some(NamedKey::CapsLock) },
        SeatEvent::Character("A".into()),
        SeatEvent::Release { keycode: 30, named: None },
    ]);
}

#[test]
fn poll_fd_is_exposed() {
    let source = MockSource { queue: vec![] };
    let seat = Seat::with_default_keymap(source).unwrap();
    assert_eq!(seat.source().poll_fd(), None);
}

#[test]
fn full_keyboard_sequence() {
    // Simulates typing "hi" with Enter.
    let mut seat = seat_with(vec![
        press(35), // 'h'
        release(35),
        press(23), // 'i'
        release(23),
        press(28), // Enter
        release(28),
    ]);
    let events = seat.poll().unwrap();
    assert_eq!(events, vec![
        SeatEvent::Character("h".into()),
        SeatEvent::Release { keycode: 35, named: None },
        SeatEvent::Character("i".into()),
        SeatEvent::Release { keycode: 23, named: None },
        SeatEvent::Named(NamedKey::Enter),
        SeatEvent::Release { keycode: 28, named: Some(NamedKey::Enter) },
    ]);
}
