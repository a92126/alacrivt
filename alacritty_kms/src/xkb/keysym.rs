//! Keysym → named key mapping.
//!
//! [`keysym_to_named`] converts an XKB Keysym to a [`NamedKey`], the KMS
//! backend's representation of non-character keys. The [`NamedKey`] variant
//! names mirror winit's `winit::keyboard::NamedKey` so the M4 winit backend
//! can map them trivially.
//!
//! Character keys (letters, digits, punctuation) are *not* covered here;
//! they are handled via [`crate::xkb::XkbState::key_utf8`].

use xkbcommon::xkb::Keysym;

/// A named (non-character) key, mirroring winit's `NamedKey` variant names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(clippy::upper_case_acronyms)]
pub enum NamedKey {
    Alt,
    AltGraph,
    CapsLock,
    Control,
    Fn,
    FnLock,
    NumLock,
    ScrollLock,
    Shift,
    Symbol,
    SymbolLock,
    Meta,
    Hyper,
    Super,
    Enter,
    Tab,
    Space,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    End,
    Home,
    PageDown,
    PageUp,
    Backspace,
    Clear,
    Copy,
    CrSel,
    Cut,
    Delete,
    EraseEof,
    ExSel,
    Insert,
    Paste,
    Redo,
    Undo,
    Accept,
    Again,
    Attn,
    Cancel,
    ContextMenu,
    Escape,
    Execute,
    Find,
    Help,
    Pause,
    Play,
    Props,
    Select,
    ZoomIn,
    ZoomOut,
    BrightnessDown,
    BrightnessUp,
    Eject,
    LogOff,
    Power,
    PowerOff,
    PrintScreen,
    Hibernate,
    Standby,
    WakeUp,
    AllCandidates,
    Alphanumeric,
    CodeInput,
    Compose,
    Convert,
    FinalMode,
    GroupFirst,
    GroupLast,
    GroupNext,
    GroupPrevious,
    ModeChange,
    NextCandidate,
    NonConvert,
    PreviousCandidate,
    Process,
    SingleCandidate,
    HangulMode,
    HanjaMode,
    JunjaMode,
    Eisu,
    Hankaku,
    Hiragana,
    HiraganaKatakana,
    KanaMode,
    KanjiMode,
    Katakana,
    Romaji,
    Zenkaku,
    ZenkakuHankaku,
    Soft1,
    Soft2,
    Soft3,
    Soft4,
    ChannelDown,
    ChannelUp,
    Close,
    MailForward,
    MailReply,
    MailSend,
    MediaClose,
    MediaFastForward,
    MediaPause,
    MediaPlay,
    MediaPlayPause,
    MediaRecord,
    MediaRewind,
    MediaStop,
    MediaTrackNext,
    MediaTrackPrevious,
    AudioVolumeDown,
    AudioVolumeMute,
    AudioVolumeUp,
    MediaAudioRandom,
    LaunchApp1,
    LaunchApp2,
    LaunchControlPanel,
    LaunchMail,
    LaunchMediaPlayer,
    LaunchScreenSaver,
    BrowserBack,
    BrowserFavorites,
    BrowserForward,
    BrowserHome,
    BrowserRefresh,
    BrowserSearch,
    BrowserStop,
    MediaAudioPrev,
    MediaAudioNext,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    F13,
    F14,
    F15,
    F16,
    F17,
    F18,
    F19,
    F20,
    F21,
    F22,
    F23,
    F24,
    F25,
    F26,
    F27,
    F28,
    F29,
    F30,
    F31,
    F32,
    F33,
    F34,
    F35,
    F36,
    F37,
    F38,
    F39,
    F40,
}

/// Keysym ranges used by the mapping.
#[allow(non_upper_case_globals)]
mod range {
    pub const KEY_Left: u32 = 0xff51;
    pub const KEY_Up: u32 = 0xff52;
    pub const KEY_Right: u32 = 0xff53;
    pub const KEY_Down: u32 = 0xff54;
    pub const KEY_Prior: u32 = 0xff55; // PageUp
    pub const KEY_Next: u32 = 0xff56; // PageDown
    pub const KEY_End: u32 = 0xff57;
    pub const KEY_Home: u32 = 0xff50;
    pub const KEY_Return: u32 = 0xff0d;
    pub const KEY_BackSpace: u32 = 0xff08;
    pub const KEY_Tab: u32 = 0xff09;
    pub const KEY_Escape: u32 = 0xff1b;
    pub const KEY_Delete: u32 = 0xffff;
    pub const KEY_Insert: u32 = 0xff63;
    pub const KEY_Shift_L: u32 = 0xffe1;
    pub const KEY_Shift_R: u32 = 0xffe2;
    pub const KEY_Control_L: u32 = 0xffe3;
    pub const KEY_Control_R: u32 = 0xffe4;
    pub const KEY_Alt_L: u32 = 0xffe9;
    pub const KEY_Alt_R: u32 = 0xffea;
    pub const KEY_Meta_L: u32 = 0xffe7;
    pub const KEY_Meta_R: u32 = 0xffe8;
    pub const KEY_Super_L: u32 = 0xffeb;
    pub const KEY_Super_R: u32 = 0xffec;
    pub const KEY_Hyper_L: u32 = 0xffed;
    pub const KEY_Hyper_R: u32 = 0xffee;
    pub const KEY_Caps_Lock: u32 = 0xffe5;
    pub const KEY_Num_Lock: u32 = 0xff7f;
    pub const KEY_Scroll_Lock: u32 = 0xff14;
    pub const KEY_Pause: u32 = 0xff13;
    pub const KEY_Print: u32 = 0xff61;
    pub const KEY_Menu: u32 = 0xff67;
    pub const KEY_Space: u32 = 0x0020;
    pub const KEY_ISO_Level3_Shift: u32 = 0xfe03; // AltGr
    pub const KEY_KP_Enter: u32 = 0xff8d;
    pub const KEY_KP_Home: u32 = 0xff95;
    pub const KEY_KP_Left: u32 = 0xff96;
    pub const KEY_KP_Up: u32 = 0xff97;
    pub const KEY_KP_Right: u32 = 0xff98;
    pub const KEY_KP_Down: u32 = 0xff99;
    pub const KEY_KP_Prior: u32 = 0xff9a; // KP PageUp
    pub const KEY_KP_Next: u32 = 0xff9b; // KP PageDown
    pub const KEY_KP_End: u32 = 0xff9c;
    pub const KEY_KP_Insert: u32 = 0xff9e;
    pub const KEY_KP_Delete: u32 = 0xff9f;
    pub const KEY_XF86_AudioLowerVolume: u32 = 0x1008ff11;
    pub const KEY_XF86_AudioMute: u32 = 0x1008ff12;
    pub const KEY_XF86_AudioRaiseVolume: u32 = 0x1008ff13;
    pub const KEY_XF86_AudioPlay: u32 = 0x1008ff14;
    pub const KEY_XF86_AudioStop: u32 = 0x1008ff15;
    pub const KEY_XF86_AudioPrev: u32 = 0x1008ff16;
    pub const KEY_XF86_AudioNext: u32 = 0x1008ff17;
    pub const KEY_XF86_AudioRewind: u32 = 0x1008ff18;
    pub const KEY_XF86_AudioForward: u32 = 0x1008ff19;
}

/// Map an XKB Keysym to a [`NamedKey`], or `None` if it's a character key.
#[allow(non_upper_case_globals)]
pub fn keysym_to_named(sym: Keysym) -> Option<NamedKey> {
    use range::*;
    let raw = sym.raw();
    Some(match raw {
        KEY_Return => NamedKey::Enter,
        KEY_Tab => NamedKey::Tab,
        KEY_BackSpace => NamedKey::Backspace,
        KEY_Escape => NamedKey::Escape,
        KEY_Delete => NamedKey::Delete,
        KEY_Insert => NamedKey::Insert,
        KEY_Home => NamedKey::Home,
        KEY_End => NamedKey::End,
        KEY_Prior => NamedKey::PageUp,
        KEY_Next => NamedKey::PageDown,
        KEY_Left => NamedKey::ArrowLeft,
        KEY_Up => NamedKey::ArrowUp,
        KEY_Right => NamedKey::ArrowRight,
        KEY_Down => NamedKey::ArrowDown,
        KEY_Shift_L | KEY_Shift_R => NamedKey::Shift,
        KEY_Control_L | KEY_Control_R => NamedKey::Control,
        KEY_Alt_L | KEY_Alt_R => NamedKey::Alt,
        KEY_Meta_L | KEY_Meta_R => NamedKey::Meta,
        KEY_Super_L | KEY_Super_R => NamedKey::Super,
        KEY_Hyper_L | KEY_Hyper_R => NamedKey::Hyper,
        KEY_Caps_Lock => NamedKey::CapsLock,
        KEY_Num_Lock => NamedKey::NumLock,
        KEY_Scroll_Lock => NamedKey::ScrollLock,
        KEY_Pause => NamedKey::Pause,
        KEY_Print => NamedKey::PrintScreen,
        KEY_Menu => NamedKey::ContextMenu,
        KEY_Space => NamedKey::Space,
        KEY_ISO_Level3_Shift => NamedKey::AltGraph,
        // Keypad navigation keys (mapped to their main-key equivalents).
        KEY_KP_Enter => NamedKey::Enter,
        KEY_KP_Home => NamedKey::Home,
        KEY_KP_Left => NamedKey::ArrowLeft,
        KEY_KP_Up => NamedKey::ArrowUp,
        KEY_KP_Right => NamedKey::ArrowRight,
        KEY_KP_Down => NamedKey::ArrowDown,
        KEY_KP_Prior => NamedKey::PageUp,
        KEY_KP_Next => NamedKey::PageDown,
        KEY_KP_End => NamedKey::End,
        KEY_KP_Insert => NamedKey::Insert,
        KEY_KP_Delete => NamedKey::Delete,
        // Media / volume keys.
        KEY_XF86_AudioLowerVolume => NamedKey::AudioVolumeDown,
        KEY_XF86_AudioMute => NamedKey::AudioVolumeMute,
        KEY_XF86_AudioRaiseVolume => NamedKey::AudioVolumeUp,
        KEY_XF86_AudioPlay => NamedKey::MediaPlay,
        KEY_XF86_AudioStop => NamedKey::MediaStop,
        KEY_XF86_AudioPrev => NamedKey::MediaAudioPrev,
        KEY_XF86_AudioNext => NamedKey::MediaAudioNext,
        KEY_XF86_AudioRewind => NamedKey::MediaRewind,
        KEY_XF86_AudioForward => NamedKey::MediaFastForward,
        _ if (0xff00..0xff12).contains(&raw) => {
            // Function keys F1..F19 (0xffbe..0xffd0) are handled below;
            // 0xff00-0xff12 are miscellaneous named keys we don't map yet.
            return None;
        },
        _ if (0xffbe..=0xffe0).contains(&raw) => {
            // XKB defines F1 = 0xffbe .. F35 = 0xffe0.
            let index = (raw - 0xffbe) as u8;
            function_key(index)?
        },
        _ => return None,
    })
}

/// Construct the [`NamedKey::F1`]..[`NamedKey::F35`] variant by index.
///
/// XKB only defines F1..=F35 keysyms (0xffbe..=0xffe0), so F36..F40 are
/// unreachable and remain unmapped.
fn function_key(index: u8) -> Option<NamedKey> {
    Some(match index {
        0 => NamedKey::F1,
        1 => NamedKey::F2,
        2 => NamedKey::F3,
        3 => NamedKey::F4,
        4 => NamedKey::F5,
        5 => NamedKey::F6,
        6 => NamedKey::F7,
        7 => NamedKey::F8,
        8 => NamedKey::F9,
        9 => NamedKey::F10,
        10 => NamedKey::F11,
        11 => NamedKey::F12,
        12 => NamedKey::F13,
        13 => NamedKey::F14,
        14 => NamedKey::F15,
        15 => NamedKey::F16,
        16 => NamedKey::F17,
        17 => NamedKey::F18,
        18 => NamedKey::F19,
        19 => NamedKey::F20,
        20 => NamedKey::F21,
        21 => NamedKey::F22,
        22 => NamedKey::F23,
        23 => NamedKey::F24,
        24 => NamedKey::F25,
        25 => NamedKey::F26,
        26 => NamedKey::F27,
        27 => NamedKey::F28,
        28 => NamedKey::F29,
        29 => NamedKey::F30,
        30 => NamedKey::F31,
        31 => NamedKey::F32,
        32 => NamedKey::F33,
        33 => NamedKey::F34,
        34 => NamedKey::F35,
        _ => return None,
    })
}

/// Convert a Keysym to a human-readable name (for logging).
pub fn keysym_to_text(sym: Keysym) -> String {
    sym.name().map(|s| s.to_string()).unwrap_or_else(|| format!("{:#x}", sym.raw()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use xkbcommon::xkb::Keysym;

    fn sym(raw: u32) -> Keysym {
        Keysym::new(raw)
    }

    #[test]
    fn navigation_keys() {
        assert_eq!(keysym_to_named(sym(0xff51)), Some(NamedKey::ArrowLeft));
        assert_eq!(keysym_to_named(sym(0xff52)), Some(NamedKey::ArrowUp));
        assert_eq!(keysym_to_named(sym(0xff53)), Some(NamedKey::ArrowRight));
        assert_eq!(keysym_to_named(sym(0xff54)), Some(NamedKey::ArrowDown));
        assert_eq!(keysym_to_named(sym(0xff55)), Some(NamedKey::PageUp));
        assert_eq!(keysym_to_named(sym(0xff56)), Some(NamedKey::PageDown));
    }

    #[test]
    fn editing_keys() {
        assert_eq!(keysym_to_named(sym(0xff08)), Some(NamedKey::Backspace));
        assert_eq!(keysym_to_named(sym(0xff0d)), Some(NamedKey::Enter));
        assert_eq!(keysym_to_named(sym(0xffff)), Some(NamedKey::Delete));
        assert_eq!(keysym_to_named(sym(0xff63)), Some(NamedKey::Insert));
        assert_eq!(keysym_to_named(sym(0xff1b)), Some(NamedKey::Escape));
        assert_eq!(keysym_to_named(sym(0xff09)), Some(NamedKey::Tab));
    }

    #[test]
    fn modifier_keys() {
        assert_eq!(keysym_to_named(sym(0xffe1)), Some(NamedKey::Shift));
        assert_eq!(keysym_to_named(sym(0xffe2)), Some(NamedKey::Shift));
        assert_eq!(keysym_to_named(sym(0xffe3)), Some(NamedKey::Control));
        assert_eq!(keysym_to_named(sym(0xffe9)), Some(NamedKey::Alt));
        assert_eq!(keysym_to_named(sym(0xffe7)), Some(NamedKey::Meta));
        assert_eq!(keysym_to_named(sym(0xffeb)), Some(NamedKey::Super));
        assert_eq!(keysym_to_named(sym(0xffe5)), Some(NamedKey::CapsLock));
        assert_eq!(keysym_to_named(sym(0xff7f)), Some(NamedKey::NumLock));
    }

    #[test]
    fn function_keys() {
        assert_eq!(keysym_to_named(sym(0xffbe)), Some(NamedKey::F1));
        assert_eq!(keysym_to_named(sym(0xffc9)), Some(NamedKey::F12));
        assert_eq!(keysym_to_named(sym(0xffd0)), Some(NamedKey::F19));
    }

    #[test]
    fn function_keys_full_range() {
        // XKB defines F1 (0xffbe) .. F35 (0xffe0).
        for index in 0..35u8 {
            let raw = 0xffbe + index as u32;
            let expected = function_key(index);
            assert_eq!(keysym_to_named(sym(raw)), expected, "F{} keysym {raw:#x}", index + 1);
        }
        // F36+ has no XKB keysym; a raw value past F35 (0xffe0) that isn't a
        // defined modifier/media key is unmapped. 0xffe1 is Shift_L, so use a
        // value with no mapping instead.
        assert_eq!(keysym_to_named(sym(0xffe6)), None); // XK_ISO_Level3_Latch
    }

    #[test]
    fn function_key_returns_none_out_of_range() {
        assert_eq!(function_key(35), None);
        assert_eq!(function_key(200), None);
    }

    #[test]
    fn keypad_navigation_keys() {
        assert_eq!(keysym_to_named(sym(0xff8d)), Some(NamedKey::Enter)); // KP_Enter
        assert_eq!(keysym_to_named(sym(0xff95)), Some(NamedKey::Home)); // KP_Home
        assert_eq!(keysym_to_named(sym(0xff96)), Some(NamedKey::ArrowLeft)); // KP_Left
        assert_eq!(keysym_to_named(sym(0xff97)), Some(NamedKey::ArrowUp)); // KP_Up
        assert_eq!(keysym_to_named(sym(0xff98)), Some(NamedKey::ArrowRight)); // KP_Right
        assert_eq!(keysym_to_named(sym(0xff99)), Some(NamedKey::ArrowDown)); // KP_Down
        assert_eq!(keysym_to_named(sym(0xff9a)), Some(NamedKey::PageUp)); // KP_Prior
        assert_eq!(keysym_to_named(sym(0xff9b)), Some(NamedKey::PageDown)); // KP_Next
        assert_eq!(keysym_to_named(sym(0xff9c)), Some(NamedKey::End)); // KP_End
        assert_eq!(keysym_to_named(sym(0xff9e)), Some(NamedKey::Insert)); // KP_Insert
        assert_eq!(keysym_to_named(sym(0xff9f)), Some(NamedKey::Delete)); // KP_Delete
    }

    #[test]
    fn media_keys() {
        assert_eq!(keysym_to_named(sym(0x1008ff11)), Some(NamedKey::AudioVolumeDown));
        assert_eq!(keysym_to_named(sym(0x1008ff12)), Some(NamedKey::AudioVolumeMute));
        assert_eq!(keysym_to_named(sym(0x1008ff13)), Some(NamedKey::AudioVolumeUp));
        assert_eq!(keysym_to_named(sym(0x1008ff14)), Some(NamedKey::MediaPlay));
        assert_eq!(keysym_to_named(sym(0x1008ff15)), Some(NamedKey::MediaStop));
        assert_eq!(keysym_to_named(sym(0x1008ff16)), Some(NamedKey::MediaAudioPrev));
        assert_eq!(keysym_to_named(sym(0x1008ff17)), Some(NamedKey::MediaAudioNext));
        assert_eq!(keysym_to_named(sym(0x1008ff18)), Some(NamedKey::MediaRewind));
        assert_eq!(keysym_to_named(sym(0x1008ff19)), Some(NamedKey::MediaFastForward));
    }

    #[test]
    fn kp_begin_remains_unmapped() {
        // KP_Begin (0xff9d) has no natural NamedKey counterpart.
        assert_eq!(keysym_to_named(sym(0xff9d)), None);
    }

    #[test]
    fn character_keys_are_none() {
        assert_eq!(keysym_to_named(sym(0x0061)), None); // 'a'
        assert_eq!(keysym_to_named(sym(0x0031)), None); // '1'
        assert_eq!(keysym_to_named(sym(0x0020)), Some(NamedKey::Space));
    }

    #[test]
    fn alt_gr_maps() {
        assert_eq!(keysym_to_named(sym(0xfe03)), Some(NamedKey::AltGraph));
    }

    #[test]
    fn text_conversion() {
        assert_eq!(keysym_to_text(sym(0xff08)), "XK_BackSpace");
    }
}
