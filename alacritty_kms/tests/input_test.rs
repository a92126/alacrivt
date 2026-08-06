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

    fn suspend(&mut self) {}

    fn resume(&mut self) {}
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
    assert_eq!(events, vec![SeatEvent::Character {
        keycode: 30,
        text: "a".into(),
        logical: "a".into()
    }]);
}

#[test]
fn shift_then_letter_gives_uppercase() {
    let mut seat = seat_with(vec![press(42), press(30)]); // Shift + a
    let events = seat.poll().unwrap();
    assert_eq!(events, vec![
        SeatEvent::Named { keycode: 42, named: NamedKey::Shift },
        SeatEvent::Character { keycode: 30, text: "A".into(), logical: "A".into() },
    ]);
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
        SeatEvent::Named { keycode: 14, named: NamedKey::Backspace },
        SeatEvent::Named { keycode: 28, named: NamedKey::Enter },
        // Tab produces real text, not a named key.
        SeatEvent::Character { keycode: 15, text: "\t".into(), logical: "\t".into() },
        SeatEvent::Named { keycode: 103, named: NamedKey::ArrowUp },
        SeatEvent::Named { keycode: 1, named: NamedKey::Escape },
    ]);
}

#[test]
fn space_translates_to_character() {
    let mut seat = seat_with(vec![press(57)]); // KEY_SPACE
    let events = seat.poll().unwrap();
    assert_eq!(events, vec![SeatEvent::Character {
        keycode: 57,
        text: " ".into(),
        logical: " ".into()
    }]);
}

#[test]
fn release_events_are_flagged() {
    let mut seat = seat_with(vec![press(30), release(30)]); // 'a' press + release
    let events = seat.poll().unwrap();
    assert_eq!(events, vec![
        SeatEvent::Character { keycode: 30, text: "a".into(), logical: "a".into() },
        SeatEvent::Release { keycode: 30, named: None, text: "a".into(), logical: "a".into() },
    ]);
}

#[test]
fn ctrl_c_produces_control_and_character() {
    let mut seat = seat_with(vec![press(29), press(46)]); // Ctrl + c
    let events = seat.poll().unwrap();
    // Ctrl itself is a named key; 'c' under ctrl yields the ETX control char (0x03).
    assert_eq!(events[0], SeatEvent::Named { keycode: 29, named: NamedKey::Control });
    assert_eq!(events[1], SeatEvent::Character {
        keycode: 46,
        text: "\u{3}".into(),
        logical: "c".into()
    });
}

#[test]
fn ctrl_d_and_ctrl_v_deterministic() {
    let mut seat = seat_with(vec![press(29), press(32), press(47)]); // Ctrl + d, v
    let events = seat.poll().unwrap();
    // Ctrl+D -> EOT (0x04), Ctrl+V -> SYN (0x16).
    assert_eq!(events[0], SeatEvent::Named { keycode: 29, named: NamedKey::Control });
    assert_eq!(events[1], SeatEvent::Character {
        keycode: 32,
        text: "\u{4}".into(),
        logical: "d".into()
    });
    assert_eq!(events[2], SeatEvent::Character {
        keycode: 47,
        text: "\u{16}".into(),
        logical: "v".into()
    });
}

#[test]
fn unmapped_keys_are_unknown_not_space() {
    let mut seat = seat_with(vec![press(124)]); // KEY_CODE (unmapped, XK_NoSymbol)
    let events = seat.poll().unwrap();
    // Regression: previously faked as Named(Space); must be Unknown now.
    assert_eq!(events, vec![SeatEvent::Unknown { keycode: 124 }]);
}

#[test]
fn media_key_maps_to_named() {
    // KEY_PLAYPAUSE (164) maps to XF86AudioPlay -> NamedKey::MediaPlay.
    let mut seat = seat_with(vec![press(164)]);
    let events = seat.poll().unwrap();
    assert_eq!(events, vec![SeatEvent::Named { keycode: 164, named: NamedKey::MediaPlay }]);
}

#[test]
fn arbitrary_unmapped_key_is_unknown() {
    // evdev has no keycodes beyond F24 (F1..F24 = 59..82), so there is no real
    // F25 keycode; keycode 192 is an arbitrary unmapped key. The general
    // fallback must be Unknown, not Space.
    let mut seat = seat_with(vec![press(192)]);
    let events = seat.poll().unwrap();
    assert!(matches!(&events[0], SeatEvent::Unknown { keycode: 192 }));
}

#[test]
fn keypad_enter_maps_to_named_enter() {
    let mut seat = seat_with(vec![press(96)]); // KEY_KPENTER
    let events = seat.poll().unwrap();
    assert_eq!(events, vec![SeatEvent::Named { keycode: 96, named: NamedKey::Enter }]);
}

#[test]
fn keypad_navigation_maps_to_arrows() {
    let mut seat = seat_with(vec![
        press(71), // KP_7 (numlock off) -> KP_Home
        press(75), // KP_4 -> KP_Left
        press(76), // KP_5 -> KP_Begin
        press(77), // KP_6 -> KP_Right
    ]);
    let events = seat.poll().unwrap();
    // KP_Home -> Home, KP_Left -> ArrowLeft, KP_Begin unmapped, KP_Right -> ArrowRight.
    assert_eq!(events, vec![
        SeatEvent::Named { keycode: 71, named: NamedKey::Home },
        SeatEvent::Named { keycode: 75, named: NamedKey::ArrowLeft },
        SeatEvent::Unknown { keycode: 76 },
        SeatEvent::Named { keycode: 77, named: NamedKey::ArrowRight },
    ]);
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
        SeatEvent::Named { keycode: 58, named: NamedKey::CapsLock },
        SeatEvent::Release {
            keycode: 58,
            named: Some(NamedKey::CapsLock),
            text: String::new(),
            logical: String::new()
        },
        SeatEvent::Character { keycode: 30, text: "A".into(), logical: "A".into() },
        SeatEvent::Release { keycode: 30, named: None, text: "A".into(), logical: "A".into() },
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
        SeatEvent::Character { keycode: 35, text: "h".into(), logical: "h".into() },
        SeatEvent::Release { keycode: 35, named: None, text: "h".into(), logical: "h".into() },
        SeatEvent::Character { keycode: 23, text: "i".into(), logical: "i".into() },
        SeatEvent::Release { keycode: 23, named: None, text: "i".into(), logical: "i".into() },
        SeatEvent::Named { keycode: 28, named: NamedKey::Enter },
        SeatEvent::Release {
            keycode: 28,
            named: Some(NamedKey::Enter),
            text: String::new(),
            logical: "\r".into()
        },
    ]);
}

// ---------------------------------------------------------------------------
// Seat backend lifecycle tests (Issue 2: seat assignment; Issue 6: dispatch).
// ---------------------------------------------------------------------------

use alacritty_kms::input::{LibinputContext, SeatBackend};
use std::sync::{Arc, Mutex};

/// A mock `SeatBackend` recording calls and simulating failures.
#[derive(Default)]
struct MockBackend {
    /// Recorded lifecycle events.
    log: Arc<Mutex<Vec<String>>>,
    /// Whether `assign_seat` should fail.
    assign_fails: bool,
    /// Whether `resume` should fail.
    resume_fails: bool,
    /// Whether `dispatch` should fail.
    dispatch_fails: bool,
    /// Keyboard events returned after dispatch.
    events: Vec<InputEvent>,
}

impl SeatBackend for MockBackend {
    fn assign_seat(&mut self, seat: &str) -> std::result::Result<(), ()> {
        self.log.lock().unwrap().push(format!("assign_seat({seat})"));
        if self.assign_fails { Err(()) } else { Ok(()) }
    }

    fn suspend(&mut self) {
        self.log.lock().unwrap().push("suspend".into());
    }

    fn resume(&mut self) -> std::result::Result<(), ()> {
        self.log.lock().unwrap().push("resume".into());
        if self.resume_fails { Err(()) } else { Ok(()) }
    }

    fn dispatch(&mut self) -> std::io::Result<()> {
        self.log.lock().unwrap().push("dispatch".into());
        if self.dispatch_fails {
            Err(std::io::Error::other("mock dispatch failure"))
        } else {
            Ok(())
        }
    }

    fn poll_fd(&self) -> i32 {
        42
    }

    fn keyboard_events(&mut self) -> Vec<InputEvent> {
        std::mem::take(&mut self.events)
    }
}

#[test]
fn seat_backend_assigns_expected_seat() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let backend = MockBackend { log: log.clone(), ..Default::default() };
    let ctx = LibinputContext::with_backend("seat0", backend).unwrap();
    assert_eq!(ctx.seat(), "seat0");
    let log: Vec<String> = log.lock().unwrap().clone();
    assert_eq!(log, ["assign_seat(seat0)"]);
}

#[test]
fn seat_backend_assign_failure_returns_libinput_error() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let backend = MockBackend { log, assign_fails: true, ..Default::default() };
    let err = LibinputContext::with_backend("seat0", backend).unwrap_err();
    assert!(matches!(err, alacritty_kms::Error::LibinputInitFailed(_)));
}

#[test]
fn suspend_resume_toggles_state() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let backend = MockBackend { log, ..Default::default() };
    let mut ctx = LibinputContext::with_backend("seat0", backend).unwrap();
    assert!(!ctx.is_suspended());

    ctx.suspend();
    assert!(ctx.is_suspended());

    ctx.resume().unwrap();
    assert!(!ctx.is_suspended());

    let log: Vec<String> = ctx.backend().log.lock().unwrap().clone();
    assert_eq!(log, ["assign_seat(seat0)", "suspend", "resume"]);
}

#[test]
fn resume_failure_propagates() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let backend = MockBackend { log, resume_fails: true, ..Default::default() };
    let mut ctx = LibinputContext::with_backend("seat0", backend).unwrap();
    ctx.suspend();
    let err = ctx.resume().unwrap_err();
    assert!(matches!(err, alacritty_kms::Error::LibinputInitFailed(_)));
    // Stay marked suspended on resume failure.
    assert!(ctx.is_suspended());
}

#[test]
fn dispatch_failure_propagates() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let backend = MockBackend { log, dispatch_fails: true, ..Default::default() };
    let mut ctx = LibinputContext::with_backend("seat0", backend).unwrap();
    let err = ctx.keyboard_events().unwrap_err();
    assert!(matches!(err, alacritty_kms::Error::LibinputInitFailed(_)));
}

#[test]
fn keyboard_events_dispatches_and_iterates() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let backend = MockBackend { log, events: vec![press(30), press(42)], ..Default::default() };
    let mut ctx = LibinputContext::with_backend("seat0", backend).unwrap();
    let events = ctx.keyboard_events().unwrap();
    assert_eq!(events, vec![press(30), press(42)]);
    // Each call dispatches first.
    let log: Vec<String> = ctx.backend().log.lock().unwrap().clone();
    assert_eq!(log, ["assign_seat(seat0)", "dispatch"]);
}

#[test]
fn keyboard_events_empty_is_idempotent() {
    // Issue 6: consecutive calls with an empty queue must not error or leak
    // events from previous calls.
    let log = Arc::new(Mutex::new(Vec::new()));
    let backend = MockBackend { log, events: vec![press(30)], ..Default::default() };
    let mut ctx = LibinputContext::with_backend("seat0", backend).unwrap();

    let first = ctx.keyboard_events().unwrap();
    assert_eq!(first, vec![press(30)]);

    let second = ctx.keyboard_events().unwrap();
    assert!(second.is_empty(), "expected empty, got {second:?}");

    let log: Vec<String> = ctx.backend().log.lock().unwrap().clone();
    assert_eq!(log, ["assign_seat(seat0)", "dispatch", "dispatch"]);
}

#[test]
fn poll_fd_from_backend() {
    let backend = MockBackend::default();
    let ctx = LibinputContext::with_backend("seat0", backend).unwrap();
    assert_eq!(ctx.poll_fd(), Some(42));
}

#[test]
fn ctrl_alt_f1_produces_switch_vt() {
    // Ctrl+Alt+F1: hold Ctrl (29) + Alt (56), press F1 (59). XKB maps the
    // chord to XF86Switch_VT_1.
    let mut seat = seat_with(vec![press(29), press(56), press(59)]);
    let events = seat.poll().unwrap();
    assert_eq!(events, vec![
        SeatEvent::Named { keycode: 29, named: NamedKey::Control },
        SeatEvent::Named { keycode: 56, named: NamedKey::Alt },
        SeatEvent::SwitchVT { vt: 1 },
    ]);
}

#[test]
fn ctrl_alt_f2_produces_switch_vt() {
    let mut seat = seat_with(vec![press(29), press(56), press(60)]); // F2 = 60
    let events = seat.poll().unwrap();
    assert_eq!(events.last(), Some(&SeatEvent::SwitchVT { vt: 2 }));
}

#[test]
fn plain_f1_is_not_switch_vt() {
    // F1 alone is a normal named key, not a VT switch.
    let mut seat = seat_with(vec![press(59)]);
    let events = seat.poll().unwrap();
    assert_eq!(events, vec![SeatEvent::Named { keycode: 59, named: NamedKey::F1 }]);
}
