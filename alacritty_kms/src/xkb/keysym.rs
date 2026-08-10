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
    LaunchApplication1,
    LaunchApplication2,
    LaunchCalendar,
    LaunchMusicPlayer,
    LaunchPhone,
    LaunchSpreadsheet,
    LaunchWebBrowser,
    LaunchWebCam,
    LaunchWordProcessor,
    MediaAudioTrack,
    New,
    Open,
    RandomToggle,
    Save,
    SpellCheck,
    SplitScreenToggle,
    Subtitle,
    VideoModeNext,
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
    pub const KEY_XF86_AudioRewind: u32 = 0x1008ff3e;
    pub const KEY_XF86_AudioForward: u32 = 0x1008ff97;

    // Non-alphanumeric / control keysyms (align with X11/Wayland `keysym_to_key`).
    pub const KEY_Sys_Req: u32 = 0xff15;
    pub const KEY_Break: u32 = 0xff6b;
    pub const KEY_Clear: u32 = 0xff0b;
    pub const KEY_Cancel: u32 = 0xff69;
    pub const KEY_Select: u32 = 0xff60;
    pub const KEY_Execute: u32 = 0xff62;
    pub const KEY_Undo: u32 = 0xff65;
    pub const KEY_Redo: u32 = 0xff66;
    pub const KEY_Find: u32 = 0xff68;
    pub const KEY_Help: u32 = 0xff6a;

    // IME / Japanese keysyms.
    pub const KEY_Multi_key: u32 = 0xff20;
    pub const KEY_Codeinput: u32 = 0xff37;
    pub const KEY_SingleCandidate: u32 = 0xff3c;
    pub const KEY_MultipleCandidate: u32 = 0xff3d;
    pub const KEY_PreviousCandidate: u32 = 0xff3e;
    pub const KEY_Kanji: u32 = 0xff21;
    pub const KEY_Muhenkan: u32 = 0xff22;
    pub const KEY_Henkan_Mode: u32 = 0xff23;
    pub const KEY_Romaji: u32 = 0xff24;
    pub const KEY_Hiragana: u32 = 0xff25;
    pub const KEY_Hiragana_Katakana: u32 = 0xff27;
    pub const KEY_Zenkaku: u32 = 0xff28;
    pub const KEY_Hankaku: u32 = 0xff29;
    pub const KEY_Zenkaku_Hankaku: u32 = 0xff2a;
    pub const KEY_Kana_Lock: u32 = 0xff2d;
    pub const KEY_Kana_Shift: u32 = 0xff2e;
    pub const KEY_Eisu_Shift: u32 = 0xff2f;
    pub const KEY_Eisu_toggle: u32 = 0xff30;
    pub const KEY_Mode_switch: u32 = 0xff7e;

    // ISO / group keysyms.
    pub const KEY_ISO_Level3_Latch: u32 = 0xfe04;
    pub const KEY_ISO_Level3_Lock: u32 = 0xfe05;
    pub const KEY_ISO_Next_Group: u32 = 0xfe08;
    pub const KEY_ISO_Prev_Group: u32 = 0xfe0a;
    pub const KEY_ISO_First_Group: u32 = 0xfe0c;
    pub const KEY_ISO_Last_Group: u32 = 0xfe0e;
    pub const KEY_ISO_Left_Tab: u32 = 0xfe20;
    pub const KEY_ISO_Enter: u32 = 0xfe34;

    // Keypad extras (F1-F4, Tab, Page keys).
    pub const KEY_KP_Tab: u32 = 0xff89;
    pub const KEY_KP_F1: u32 = 0xff91;
    pub const KEY_KP_F2: u32 = 0xff92;
    pub const KEY_KP_F3: u32 = 0xff93;
    pub const KEY_KP_F4: u32 = 0xff94;

    // 3270 terminal keysyms.
    pub const KEY__3270_EraseEOF: u32 = 0xfd06;
    pub const KEY__3270_Attn: u32 = 0xfd0e;
    pub const KEY__3270_Play: u32 = 0xfd16;
    pub const KEY__3270_ExSelect: u32 = 0xfd1b;
    pub const KEY__3270_CursorSelect: u32 = 0xfd1c;
    pub const KEY__3270_PrintScreen: u32 = 0xfd1d;
    pub const KEY__3270_Enter: u32 = 0xfd1e;

    // Sun proprietary keysyms.
    pub const KEY_SUN_Copy: u32 = 0x1005ff72;
    pub const KEY_SUN_Open: u32 = 0x1005ff73;
    pub const KEY_SUN_Paste: u32 = 0x1005ff74;
    pub const KEY_SUN_Cut: u32 = 0x1005ff75;
    pub const KEY_SUN_AudioLowerVolume: u32 = 0x1005ff77;
    pub const KEY_SUN_AudioMute: u32 = 0x1005ff78;
    pub const KEY_SUN_AudioRaiseVolume: u32 = 0x1005ff79;
    pub const KEY_SUN_VideoLowerBrightness: u32 = 0x1005ff7b;
    pub const KEY_SUN_VideoRaiseBrightness: u32 = 0x1005ff7c;

    // XF86 media / browser / office / launcher keysyms.
    pub const KEY_XF86_MonBrightnessUp: u32 = 0x1008ff02;
    pub const KEY_XF86_MonBrightnessDown: u32 = 0x1008ff03;
    pub const KEY_XF86_Standby: u32 = 0x1008ff10;
    pub const KEY_XF86_HomePage: u32 = 0x1008ff18;
    pub const KEY_XF86_Mail: u32 = 0x1008ff19;
    pub const KEY_XF86_Search: u32 = 0x1008ff1b;
    pub const KEY_XF86_AudioRecord: u32 = 0x1008ff1c;
    pub const KEY_XF86_Calculator: u32 = 0x1008ff1d;
    pub const KEY_XF86_Calendar: u32 = 0x1008ff20;
    pub const KEY_XF86_PowerDown: u32 = 0x1008ff21;
    pub const KEY_XF86_Back: u32 = 0x1008ff26;
    pub const KEY_XF86_Forward: u32 = 0x1008ff27;
    pub const KEY_XF86_Refresh: u32 = 0x1008ff29;
    pub const KEY_XF86_PowerOff: u32 = 0x1008ff2a;
    pub const KEY_XF86_WakeUp: u32 = 0x1008ff2b;
    pub const KEY_XF86_Eject: u32 = 0x1008ff2c;
    pub const KEY_XF86_ScreenSaver: u32 = 0x1008ff2d;
    pub const KEY_XF86_WWW: u32 = 0x1008ff2e;
    pub const KEY_XF86_Sleep: u32 = 0x1008ff2f;
    pub const KEY_XF86_Favorites: u32 = 0x1008ff30;
    pub const KEY_XF86_AudioPause: u32 = 0x1008ff31;
    pub const KEY_XF86_MyComputer: u32 = 0x1008ff33;
    pub const KEY_XF86_Calculater: u32 = 0x1008ff54;
    pub const KEY_XF86_Close: u32 = 0x1008ff56;
    pub const KEY_XF86_Copy: u32 = 0x1008ff57;
    pub const KEY_XF86_Cut: u32 = 0x1008ff58;
    pub const KEY_XF86_Excel: u32 = 0x1008ff5c;
    pub const KEY_XF86_LogOff: u32 = 0x1008ff61;
    pub const KEY_XF86_MySites: u32 = 0x1008ff67;
    pub const KEY_XF86_New: u32 = 0x1008ff68;
    pub const KEY_XF86_Open: u32 = 0x1008ff6b;
    pub const KEY_XF86_Paste: u32 = 0x1008ff6d;
    pub const KEY_XF86_Phone: u32 = 0x1008ff6e;
    pub const KEY_XF86_Reply: u32 = 0x1008ff72;
    pub const KEY_XF86_Reload: u32 = 0x1008ff73;
    pub const KEY_XF86_Save: u32 = 0x1008ff77;
    pub const KEY_XF86_Send: u32 = 0x1008ff7b;
    pub const KEY_XF86_Spell: u32 = 0x1008ff7c;
    pub const KEY_XF86_SplitScreen: u32 = 0x1008ff7d;
    pub const KEY_XF86_Video: u32 = 0x1008ff87;
    pub const KEY_XF86_Word: u32 = 0x1008ff89;
    pub const KEY_XF86_ZoomIn: u32 = 0x1008ff8b;
    pub const KEY_XF86_ZoomOut: u32 = 0x1008ff8c;
    pub const KEY_XF86_WebCam: u32 = 0x1008ff8f;
    pub const KEY_XF86_MailForward: u32 = 0x1008ff90;
    pub const KEY_XF86_Music: u32 = 0x1008ff92;
    pub const KEY_XF86_AudioRandomPlay: u32 = 0x1008ff99;
    pub const KEY_XF86_Subtitle: u32 = 0x1008ff9a;
    pub const KEY_XF86_AudioCycleTrack: u32 = 0x1008ff9b;
    pub const KEY_XF86_Suspend: u32 = 0x1008ffa7;
    pub const KEY_XF86_Hibernate: u32 = 0x1008ffa8;
    pub const KEY_XF86_Next_VMode: u32 = 0x1008fe22;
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
        KEY_XF86_AudioPrev => NamedKey::MediaTrackPrevious,
        KEY_XF86_AudioNext => NamedKey::MediaTrackNext,
        KEY_XF86_AudioRewind => NamedKey::MediaRewind,
        KEY_XF86_AudioForward => NamedKey::MediaFastForward,

        // Non-alphanumeric / control keys.
        KEY_Sys_Req => NamedKey::PrintScreen,
        KEY_Break => NamedKey::Pause,
        KEY_Clear => NamedKey::Clear,
        KEY_Cancel => NamedKey::Cancel,
        KEY_Select => NamedKey::Select,
        KEY_Execute => NamedKey::Execute,
        KEY_Undo => NamedKey::Undo,
        KEY_Redo => NamedKey::Redo,
        KEY_Find => NamedKey::Find,
        KEY_Help => NamedKey::Help,

        // IME / Japanese keys.
        KEY_Multi_key => NamedKey::Compose,
        KEY_Codeinput => NamedKey::CodeInput,
        KEY_SingleCandidate => NamedKey::SingleCandidate,
        KEY_MultipleCandidate => NamedKey::AllCandidates,
        KEY_PreviousCandidate => NamedKey::PreviousCandidate,
        KEY_Kanji => NamedKey::KanjiMode,
        KEY_Muhenkan => NamedKey::NonConvert,
        KEY_Henkan_Mode => NamedKey::Convert,
        KEY_Romaji => NamedKey::Romaji,
        KEY_Hiragana => NamedKey::Hiragana,
        KEY_Hiragana_Katakana => NamedKey::HiraganaKatakana,
        KEY_Zenkaku => NamedKey::Zenkaku,
        KEY_Hankaku => NamedKey::Hankaku,
        KEY_Zenkaku_Hankaku => NamedKey::ZenkakuHankaku,
        KEY_Kana_Lock | KEY_Kana_Shift => NamedKey::KanaMode,
        KEY_Eisu_Shift | KEY_Eisu_toggle => NamedKey::Alphanumeric,
        KEY_Mode_switch => NamedKey::ModeChange,

        // ISO / group keys.
        KEY_ISO_Level3_Latch | KEY_ISO_Level3_Lock => NamedKey::AltGraph,
        KEY_ISO_Next_Group => NamedKey::GroupNext,
        KEY_ISO_Prev_Group => NamedKey::GroupPrevious,
        KEY_ISO_First_Group => NamedKey::GroupFirst,
        KEY_ISO_Last_Group => NamedKey::GroupLast,
        KEY_ISO_Left_Tab => NamedKey::Tab,
        KEY_ISO_Enter => NamedKey::Enter,

        // Keypad extras.
        KEY_KP_Tab => NamedKey::Tab,
        KEY_KP_F1 => NamedKey::F1,
        KEY_KP_F2 => NamedKey::F2,
        KEY_KP_F3 => NamedKey::F3,
        KEY_KP_F4 => NamedKey::F4,

        // 3270 terminal keys.
        KEY__3270_Attn => NamedKey::Attn,
        KEY__3270_CursorSelect => NamedKey::CrSel,
        KEY__3270_Enter => NamedKey::Enter,
        KEY__3270_EraseEOF => NamedKey::EraseEof,
        KEY__3270_ExSelect => NamedKey::ExSel,
        KEY__3270_Play => NamedKey::Play,
        KEY__3270_PrintScreen => NamedKey::PrintScreen,

        // Sun proprietary keys.
        KEY_SUN_Copy => NamedKey::Copy,
        KEY_SUN_Open => NamedKey::Open,
        KEY_SUN_Paste => NamedKey::Paste,
        KEY_SUN_Cut => NamedKey::Cut,
        KEY_SUN_AudioLowerVolume => NamedKey::AudioVolumeDown,
        KEY_SUN_AudioMute => NamedKey::AudioVolumeMute,
        KEY_SUN_AudioRaiseVolume => NamedKey::AudioVolumeUp,
        KEY_SUN_VideoLowerBrightness => NamedKey::BrightnessDown,
        KEY_SUN_VideoRaiseBrightness => NamedKey::BrightnessUp,

        // XF86 media / browser / office / launcher keys.
        KEY_XF86_MonBrightnessUp => NamedKey::BrightnessUp,
        KEY_XF86_MonBrightnessDown => NamedKey::BrightnessDown,
        KEY_XF86_Standby | KEY_XF86_Sleep | KEY_XF86_Suspend => NamedKey::Standby,
        KEY_XF86_HomePage => NamedKey::BrowserHome,
        KEY_XF86_Mail => NamedKey::LaunchMail,
        KEY_XF86_Search => NamedKey::BrowserSearch,
        KEY_XF86_AudioRecord => NamedKey::MediaRecord,
        KEY_XF86_Calculator | KEY_XF86_Calculater => NamedKey::LaunchApplication2,
        KEY_XF86_Calendar => NamedKey::LaunchCalendar,
        KEY_XF86_PowerDown | KEY_XF86_PowerOff => NamedKey::Power,
        KEY_XF86_Back => NamedKey::BrowserBack,
        KEY_XF86_Forward => NamedKey::BrowserForward,
        KEY_XF86_Refresh | KEY_XF86_Reload => NamedKey::BrowserRefresh,
        KEY_XF86_WakeUp => NamedKey::WakeUp,
        KEY_XF86_Eject => NamedKey::Eject,
        KEY_XF86_ScreenSaver => NamedKey::LaunchScreenSaver,
        KEY_XF86_WWW => NamedKey::LaunchWebBrowser,
        KEY_XF86_Favorites | KEY_XF86_MySites => NamedKey::BrowserFavorites,
        KEY_XF86_AudioPause => NamedKey::MediaPause,
        KEY_XF86_MyComputer => NamedKey::LaunchApplication1,
        KEY_XF86_Close => NamedKey::Close,
        KEY_XF86_Copy => NamedKey::Copy,
        KEY_XF86_Cut => NamedKey::Cut,
        KEY_XF86_Excel => NamedKey::LaunchSpreadsheet,
        KEY_XF86_LogOff => NamedKey::LogOff,
        KEY_XF86_New => NamedKey::New,
        KEY_XF86_Open => NamedKey::Open,
        KEY_XF86_Paste => NamedKey::Paste,
        KEY_XF86_Phone => NamedKey::LaunchPhone,
        KEY_XF86_Reply => NamedKey::MailReply,
        KEY_XF86_Save => NamedKey::Save,
        KEY_XF86_Send => NamedKey::MailSend,
        KEY_XF86_Spell => NamedKey::SpellCheck,
        KEY_XF86_SplitScreen => NamedKey::SplitScreenToggle,
        KEY_XF86_Video => NamedKey::LaunchMediaPlayer,
        KEY_XF86_Word => NamedKey::LaunchWordProcessor,
        KEY_XF86_ZoomIn => NamedKey::ZoomIn,
        KEY_XF86_ZoomOut => NamedKey::ZoomOut,
        KEY_XF86_WebCam => NamedKey::LaunchWebCam,
        KEY_XF86_MailForward => NamedKey::MailForward,
        KEY_XF86_Music => NamedKey::LaunchMusicPlayer,
        KEY_XF86_AudioRandomPlay => NamedKey::RandomToggle,
        KEY_XF86_Subtitle => NamedKey::Subtitle,
        KEY_XF86_AudioCycleTrack => NamedKey::MediaAudioTrack,
        KEY_XF86_Hibernate => NamedKey::Hibernate,
        KEY_XF86_Next_VMode => NamedKey::VideoModeNext,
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
        assert_eq!(keysym_to_named(sym(0x1008ff16)), Some(NamedKey::MediaTrackPrevious));
        assert_eq!(keysym_to_named(sym(0x1008ff17)), Some(NamedKey::MediaTrackNext));
        assert_eq!(keysym_to_named(sym(0x1008ff3e)), Some(NamedKey::MediaRewind));
        assert_eq!(keysym_to_named(sym(0x1008ff97)), Some(NamedKey::MediaFastForward));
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

    /// Keysym -> NamedKey mappings that must match X11/Wayland's
    /// `common/xkb` `keysym_to_key`. Derived from the X11 backend's active
    /// (non-commented) keysym mappings, so both backends agree on the logical
    /// key for every named keysym.
    #[test]
    fn matches_x11_keysym_to_key() {
        let cases: &[(u32, Option<NamedKey>)] = &[
            (0x20, Some(NamedKey::Space)),                     // space
            (0xfd06, Some(NamedKey::EraseEof)),                // _3270_EraseEOF
            (0xfd0e, Some(NamedKey::Attn)),                    // _3270_Attn
            (0xfd16, Some(NamedKey::Play)),                    // _3270_Play
            (0xfd1b, Some(NamedKey::ExSel)),                   // _3270_ExSelect
            (0xfd1c, Some(NamedKey::CrSel)),                   // _3270_CursorSelect
            (0xfd1d, Some(NamedKey::PrintScreen)),             // _3270_PrintScreen
            (0xfd1e, Some(NamedKey::Enter)),                   // _3270_Enter
            (0xfe03, Some(NamedKey::AltGraph)),                // ISO_Level3_Shift
            (0xfe04, Some(NamedKey::AltGraph)),                // ISO_Level3_Latch
            (0xfe05, Some(NamedKey::AltGraph)),                // ISO_Level3_Lock
            (0xfe08, Some(NamedKey::GroupNext)),               // ISO_Next_Group
            (0xfe0a, Some(NamedKey::GroupPrevious)),           // ISO_Prev_Group
            (0xfe0c, Some(NamedKey::GroupFirst)),              // ISO_First_Group
            (0xfe0e, Some(NamedKey::GroupLast)),               // ISO_Last_Group
            (0xfe20, Some(NamedKey::Tab)),                     // ISO_Left_Tab
            (0xfe34, Some(NamedKey::Enter)),                   // ISO_Enter
            (0xff08, Some(NamedKey::Backspace)),               // BackSpace
            (0xff09, Some(NamedKey::Tab)),                     // Tab
            (0xff0b, Some(NamedKey::Clear)),                   // Clear
            (0xff0d, Some(NamedKey::Enter)),                   // Return
            (0xff13, Some(NamedKey::Pause)),                   // Pause
            (0xff14, Some(NamedKey::ScrollLock)),              // Scroll_Lock
            (0xff15, Some(NamedKey::PrintScreen)),             // Sys_Req
            (0xff1b, Some(NamedKey::Escape)),                  // Escape
            (0xff20, Some(NamedKey::Compose)),                 // Multi_key
            (0xff21, Some(NamedKey::KanjiMode)),               // Kanji
            (0xff22, Some(NamedKey::NonConvert)),              // Muhenkan
            (0xff23, Some(NamedKey::Convert)),                 // Henkan_Mode
            (0xff24, Some(NamedKey::Romaji)),                  // Romaji
            (0xff25, Some(NamedKey::Hiragana)),                // Hiragana
            (0xff27, Some(NamedKey::HiraganaKatakana)),        // Hiragana_Katakana
            (0xff28, Some(NamedKey::Zenkaku)),                 // Zenkaku
            (0xff29, Some(NamedKey::Hankaku)),                 // Hankaku
            (0xff2a, Some(NamedKey::ZenkakuHankaku)),          // Zenkaku_Hankaku
            (0xff2d, Some(NamedKey::KanaMode)),                // Kana_Lock
            (0xff2e, Some(NamedKey::KanaMode)),                // Kana_Shift
            (0xff2f, Some(NamedKey::Alphanumeric)),            // Eisu_Shift
            (0xff30, Some(NamedKey::Alphanumeric)),            // Eisu_toggle
            (0xff37, Some(NamedKey::CodeInput)),               // Codeinput
            (0xff3c, Some(NamedKey::SingleCandidate)),         // SingleCandidate
            (0xff3d, Some(NamedKey::AllCandidates)),           // MultipleCandidate
            (0xff3e, Some(NamedKey::PreviousCandidate)),       // PreviousCandidate
            (0xff50, Some(NamedKey::Home)),                    // Home
            (0xff51, Some(NamedKey::ArrowLeft)),               // Left
            (0xff52, Some(NamedKey::ArrowUp)),                 // Up
            (0xff53, Some(NamedKey::ArrowRight)),              // Right
            (0xff54, Some(NamedKey::ArrowDown)),               // Down
            (0xff55, Some(NamedKey::PageUp)),                  // Page_Up
            (0xff56, Some(NamedKey::PageDown)),                // Page_Down
            (0xff57, Some(NamedKey::End)),                     // End
            (0xff60, Some(NamedKey::Select)),                  // Select
            (0xff61, Some(NamedKey::PrintScreen)),             // Print
            (0xff62, Some(NamedKey::Execute)),                 // Execute
            (0xff63, Some(NamedKey::Insert)),                  // Insert
            (0xff65, Some(NamedKey::Undo)),                    // Undo
            (0xff66, Some(NamedKey::Redo)),                    // Redo
            (0xff67, Some(NamedKey::ContextMenu)),             // Menu
            (0xff68, Some(NamedKey::Find)),                    // Find
            (0xff69, Some(NamedKey::Cancel)),                  // Cancel
            (0xff6a, Some(NamedKey::Help)),                    // Help
            (0xff6b, Some(NamedKey::Pause)),                   // Break
            (0xff7e, Some(NamedKey::ModeChange)),              // Mode_switch
            (0xff7f, Some(NamedKey::NumLock)),                 // Num_Lock
            (0xff89, Some(NamedKey::Tab)),                     // KP_Tab
            (0xff8d, Some(NamedKey::Enter)),                   // KP_Enter
            (0xff91, Some(NamedKey::F1)),                      // KP_F1
            (0xff92, Some(NamedKey::F2)),                      // KP_F2
            (0xff93, Some(NamedKey::F3)),                      // KP_F3
            (0xff94, Some(NamedKey::F4)),                      // KP_F4
            (0xff95, Some(NamedKey::Home)),                    // KP_Home
            (0xff96, Some(NamedKey::ArrowLeft)),               // KP_Left
            (0xff97, Some(NamedKey::ArrowUp)),                 // KP_Up
            (0xff98, Some(NamedKey::ArrowRight)),              // KP_Right
            (0xff99, Some(NamedKey::ArrowDown)),               // KP_Down
            (0xff9a, Some(NamedKey::PageUp)),                  // KP_Page_Up
            (0xff9b, Some(NamedKey::PageDown)),                // KP_Page_Down
            (0xff9c, Some(NamedKey::End)),                     // KP_End
            (0xff9e, Some(NamedKey::Insert)),                  // KP_Insert
            (0xff9f, Some(NamedKey::Delete)),                  // KP_Delete
            (0xffbe, Some(NamedKey::F1)),                      // F1
            (0xffbf, Some(NamedKey::F2)),                      // F2
            (0xffc0, Some(NamedKey::F3)),                      // F3
            (0xffc1, Some(NamedKey::F4)),                      // F4
            (0xffc2, Some(NamedKey::F5)),                      // F5
            (0xffc3, Some(NamedKey::F6)),                      // F6
            (0xffc4, Some(NamedKey::F7)),                      // F7
            (0xffc5, Some(NamedKey::F8)),                      // F8
            (0xffc6, Some(NamedKey::F9)),                      // F9
            (0xffc7, Some(NamedKey::F10)),                     // F10
            (0xffc8, Some(NamedKey::F11)),                     // F11
            (0xffc9, Some(NamedKey::F12)),                     // F12
            (0xffca, Some(NamedKey::F13)),                     // F13
            (0xffcb, Some(NamedKey::F14)),                     // F14
            (0xffcc, Some(NamedKey::F15)),                     // F15
            (0xffcd, Some(NamedKey::F16)),                     // F16
            (0xffce, Some(NamedKey::F17)),                     // F17
            (0xffcf, Some(NamedKey::F18)),                     // F18
            (0xffd0, Some(NamedKey::F19)),                     // F19
            (0xffd1, Some(NamedKey::F20)),                     // F20
            (0xffd2, Some(NamedKey::F21)),                     // F21
            (0xffd3, Some(NamedKey::F22)),                     // F22
            (0xffd4, Some(NamedKey::F23)),                     // F23
            (0xffd5, Some(NamedKey::F24)),                     // F24
            (0xffd6, Some(NamedKey::F25)),                     // F25
            (0xffd7, Some(NamedKey::F26)),                     // F26
            (0xffd8, Some(NamedKey::F27)),                     // F27
            (0xffd9, Some(NamedKey::F28)),                     // F28
            (0xffda, Some(NamedKey::F29)),                     // F29
            (0xffdb, Some(NamedKey::F30)),                     // F30
            (0xffdc, Some(NamedKey::F31)),                     // F31
            (0xffdd, Some(NamedKey::F32)),                     // F32
            (0xffde, Some(NamedKey::F33)),                     // F33
            (0xffdf, Some(NamedKey::F34)),                     // F34
            (0xffe0, Some(NamedKey::F35)),                     // F35
            (0xffe1, Some(NamedKey::Shift)),                   // Shift_L
            (0xffe2, Some(NamedKey::Shift)),                   // Shift_R
            (0xffe3, Some(NamedKey::Control)),                 // Control_L
            (0xffe4, Some(NamedKey::Control)),                 // Control_R
            (0xffe5, Some(NamedKey::CapsLock)),                // Caps_Lock
            (0xffe9, Some(NamedKey::Alt)),                     // Alt_L
            (0xffea, Some(NamedKey::Alt)),                     // Alt_R
            (0xffeb, Some(NamedKey::Super)),                   // Super_L
            (0xffec, Some(NamedKey::Super)),                   // Super_R
            (0xffed, Some(NamedKey::Hyper)),                   // Hyper_L
            (0xffee, Some(NamedKey::Hyper)),                   // Hyper_R
            (0xffff, Some(NamedKey::Delete)),                  // Delete
            (0x1005ff72, Some(NamedKey::Copy)),                // SUN_Copy
            (0x1005ff73, Some(NamedKey::Open)),                // SUN_Open
            (0x1005ff74, Some(NamedKey::Paste)),               // SUN_Paste
            (0x1005ff75, Some(NamedKey::Cut)),                 // SUN_Cut
            (0x1005ff77, Some(NamedKey::AudioVolumeDown)),     // SUN_AudioLowerVolume
            (0x1005ff78, Some(NamedKey::AudioVolumeMute)),     // SUN_AudioMute
            (0x1005ff79, Some(NamedKey::AudioVolumeUp)),       // SUN_AudioRaiseVolume
            (0x1005ff7b, Some(NamedKey::BrightnessDown)),      // SUN_VideoLowerBrightness
            (0x1005ff7c, Some(NamedKey::BrightnessUp)),        // SUN_VideoRaiseBrightness
            (0x1008fe22, Some(NamedKey::VideoModeNext)),       // XF86_Next_VMode
            (0x1008ff02, Some(NamedKey::BrightnessUp)),        // XF86_MonBrightnessUp
            (0x1008ff03, Some(NamedKey::BrightnessDown)),      // XF86_MonBrightnessDown
            (0x1008ff10, Some(NamedKey::Standby)),             // XF86_Standby
            (0x1008ff11, Some(NamedKey::AudioVolumeDown)),     // XF86_AudioLowerVolume
            (0x1008ff12, Some(NamedKey::AudioVolumeMute)),     // XF86_AudioMute
            (0x1008ff13, Some(NamedKey::AudioVolumeUp)),       // XF86_AudioRaiseVolume
            (0x1008ff14, Some(NamedKey::MediaPlay)),           // XF86_AudioPlay
            (0x1008ff15, Some(NamedKey::MediaStop)),           // XF86_AudioStop
            (0x1008ff16, Some(NamedKey::MediaTrackPrevious)),  // XF86_AudioPrev
            (0x1008ff17, Some(NamedKey::MediaTrackNext)),      // XF86_AudioNext
            (0x1008ff18, Some(NamedKey::BrowserHome)),         // XF86_HomePage
            (0x1008ff19, Some(NamedKey::LaunchMail)),          // XF86_Mail
            (0x1008ff1b, Some(NamedKey::BrowserSearch)),       // XF86_Search
            (0x1008ff1c, Some(NamedKey::MediaRecord)),         // XF86_AudioRecord
            (0x1008ff1d, Some(NamedKey::LaunchApplication2)),  // XF86_Calculator
            (0x1008ff20, Some(NamedKey::LaunchCalendar)),      // XF86_Calendar
            (0x1008ff21, Some(NamedKey::Power)),               // XF86_PowerDown
            (0x1008ff26, Some(NamedKey::BrowserBack)),         // XF86_Back
            (0x1008ff27, Some(NamedKey::BrowserForward)),      // XF86_Forward
            (0x1008ff29, Some(NamedKey::BrowserRefresh)),      // XF86_Refresh
            (0x1008ff2a, Some(NamedKey::Power)),               // XF86_PowerOff
            (0x1008ff2b, Some(NamedKey::WakeUp)),              // XF86_WakeUp
            (0x1008ff2c, Some(NamedKey::Eject)),               // XF86_Eject
            (0x1008ff2d, Some(NamedKey::LaunchScreenSaver)),   // XF86_ScreenSaver
            (0x1008ff2e, Some(NamedKey::LaunchWebBrowser)),    // XF86_WWW
            (0x1008ff2f, Some(NamedKey::Standby)),             // XF86_Sleep
            (0x1008ff30, Some(NamedKey::BrowserFavorites)),    // XF86_Favorites
            (0x1008ff31, Some(NamedKey::MediaPause)),          // XF86_AudioPause
            (0x1008ff33, Some(NamedKey::LaunchApplication1)),  // XF86_MyComputer
            (0x1008ff3e, Some(NamedKey::MediaRewind)),         // XF86_AudioRewind
            (0x1008ff54, Some(NamedKey::LaunchApplication2)),  // XF86_Calculater
            (0x1008ff56, Some(NamedKey::Close)),               // XF86_Close
            (0x1008ff57, Some(NamedKey::Copy)),                // XF86_Copy
            (0x1008ff58, Some(NamedKey::Cut)),                 // XF86_Cut
            (0x1008ff5c, Some(NamedKey::LaunchSpreadsheet)),   // XF86_Excel
            (0x1008ff61, Some(NamedKey::LogOff)),              // XF86_LogOff
            (0x1008ff67, Some(NamedKey::BrowserFavorites)),    // XF86_MySites
            (0x1008ff68, Some(NamedKey::New)),                 // XF86_New
            (0x1008ff6b, Some(NamedKey::Open)),                // XF86_Open
            (0x1008ff6d, Some(NamedKey::Paste)),               // XF86_Paste
            (0x1008ff6e, Some(NamedKey::LaunchPhone)),         // XF86_Phone
            (0x1008ff72, Some(NamedKey::MailReply)),           // XF86_Reply
            (0x1008ff73, Some(NamedKey::BrowserRefresh)),      // XF86_Reload
            (0x1008ff77, Some(NamedKey::Save)),                // XF86_Save
            (0x1008ff7b, Some(NamedKey::MailSend)),            // XF86_Send
            (0x1008ff7c, Some(NamedKey::SpellCheck)),          // XF86_Spell
            (0x1008ff7d, Some(NamedKey::SplitScreenToggle)),   // XF86_SplitScreen
            (0x1008ff87, Some(NamedKey::LaunchMediaPlayer)),   // XF86_Video
            (0x1008ff89, Some(NamedKey::LaunchWordProcessor)), // XF86_Word
            (0x1008ff8b, Some(NamedKey::ZoomIn)),              // XF86_ZoomIn
            (0x1008ff8c, Some(NamedKey::ZoomOut)),             // XF86_ZoomOut
            (0x1008ff8f, Some(NamedKey::LaunchWebCam)),        // XF86_WebCam
            (0x1008ff90, Some(NamedKey::MailForward)),         // XF86_MailForward
            (0x1008ff92, Some(NamedKey::LaunchMusicPlayer)),   // XF86_Music
            (0x1008ff97, Some(NamedKey::MediaFastForward)),    // XF86_AudioForward
            (0x1008ff99, Some(NamedKey::RandomToggle)),        // XF86_AudioRandomPlay
            (0x1008ff9a, Some(NamedKey::Subtitle)),            // XF86_Subtitle
            (0x1008ff9b, Some(NamedKey::MediaAudioTrack)),     // XF86_AudioCycleTrack
            (0x1008ffa7, Some(NamedKey::Standby)),             // XF86_Suspend
            (0x1008ffa8, Some(NamedKey::Hibernate)),           // XF86_Hibernate
        ];
        for &(raw, expected) in cases {
            assert_eq!(keysym_to_named(sym(raw)), expected, "keysym {raw:#x}");
        }
    }
}
