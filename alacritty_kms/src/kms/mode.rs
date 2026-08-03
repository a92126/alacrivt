//! Display mode abstraction (resolution + refresh rate).

/// Owned display mode information.
///
/// This is a plain-data snapshot of a DRM mode. It does not hold kernel
/// resources and can be freely copied and compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeInfo {
    /// Width in pixels.
    pub width: u16,
    /// Height in pixels.
    pub height: u16,
    /// Vertical refresh rate in Hz.
    pub refresh_rate: u32,
    /// Whether this mode is marked as preferred by the display.
    pub preferred: bool,
    /// Human-readable mode name (e.g. "1920x1080@60").
    pub name: String,
}

impl ModeInfo {
    /// Convert from a `drm-rs` mode.
    pub(crate) fn from_drm(mode: &drm::control::Mode) -> Self {
        let (w, h) = mode.size();
        let refresh = mode.vrefresh();
        let preferred = mode
            .mode_type()
            .contains(drm::control::ModeTypeFlags::PREFERRED);
        let name = format!("{w}x{h}@{refresh}");

        ModeInfo {
            width: w,
            height: h,
            refresh_rate: refresh,
            preferred,
            name,
        }
    }
}

impl std::fmt::Display for ModeInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.name)
    }
}
