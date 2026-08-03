//! DRM/KMS (Kernel Mode Setting) device management.
//!
//! This module provides safe Rust wrappers around the DRM subsystem for:
//! - Opening and managing DRM device file descriptors
//! - Enumerating connectors and CRTCs
//! - Setting display modes (resolution + refresh rate)
//! - Managing framebuffers and page flips
//!
//! All concrete types wrap `drm-rs` and handle the unsafe FFI. The abstract
//! trait [`crate::traits::DrmDeviceOps`] allows testing the selection and
//! mode-setting logic without real hardware.

pub mod device;
pub mod framebuffer;
pub mod mode;
pub mod page_flip;

pub use device::{DrmDevice, DrmDeviceConfig};
pub use framebuffer::{DrmFramebuffer, FramebufferInfo};
pub use mode::ModeInfo;
pub use page_flip::DrmEvent;

use drm::control::connector::State as DrmConnectorState;

/// Lightweight, owned connector information.
///
/// This is a plain-data snapshot of a DRM connector's state at the time of
/// enumeration. It does not hold any kernel resources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectorInfo {
    /// Opaque identifier matching the DRM connector handle.
    pub handle: u32,
    /// Human-readable interface name (e.g. "HDMI-A", "eDP").
    pub interface: String,
    /// Interface instance number (e.g. 1 for "HDMI-A-1").
    pub interface_id: u32,
    /// Whether a display is physically connected.
    pub connected: bool,
    /// Physical dimensions in millimeters, if available.
    pub size_mm: Option<(u32, u32)>,
    /// Supported display modes.
    pub modes: Vec<ModeInfo>,
}

impl ConnectorInfo {
    /// Convert from a `drm-rs` connector info snapshot.
    pub(crate) fn from_drm(info: &drm::control::connector::Info) -> Self {
        let interface = info.interface().as_str().to_string();
        let connected = info.state() == DrmConnectorState::Connected;
        let modes = info.modes().iter().map(|m| ModeInfo::from_drm(m)).collect();

        ConnectorInfo {
            handle: info.handle().into(),
            interface,
            interface_id: info.interface_id(),
            connected,
            size_mm: info.size(),
            modes,
        }
    }

    /// Pick the preferred (or first available) mode for this connector.
    ///
    /// DRM marks the best mode with `ModeTypeFlags::PREFERRED`. If none is
    /// marked preferred, the first mode in the list is returned.
    pub fn preferred_mode(&self) -> Option<&ModeInfo> {
        if self.modes.is_empty() {
            return None;
        }
        // Prefer the first mode marked as preferred; fall back to modes[0].
        self.modes
            .iter()
            .find(|m| m.preferred)
            .or_else(|| self.modes.first())
    }
}

/// Lightweight, owned CRTC information.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CrtcInfo {
    /// Opaque identifier matching the DRM CRTC handle.
    pub handle: u32,
    /// Bitmask of encoders this CRTC can pair with.
    pub possible_encoders_mask: u32,
}

impl CrtcInfo {
    /// Convert from a `drm-rs` CRTC handle.
    pub(crate) fn from_handle(handle: drm::control::crtc::Handle) -> Self {
        CrtcInfo {
            handle: handle.into(),
            possible_encoders_mask: 0,
        }
    }
}

/// Select the first connected connector from a list.
///
/// Returns [`None`](Option::None) if no connector has a display attached.
pub fn find_connected_connector(connectors: &[ConnectorInfo]) -> Option<&ConnectorInfo> {
    connectors.iter().find(|c| c.connected)
}

/// Select a CRTC that is compatible with the given connector's encoder.
///
/// In a simplified model (suitable for a single-display KMS terminal), we
/// just pick the first available CRTC. Real compositors check the encoder's
/// `possible_crtcs` bitmask, but for a full-screen terminal occupying one
/// display, the first CRTC is almost always correct.
pub fn select_crtc(crtcs: &[CrtcInfo]) -> Option<&CrtcInfo> {
    crtcs.first()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mock_connector(handle: u32, connected: bool, modes: Vec<ModeInfo>) -> ConnectorInfo {
        ConnectorInfo {
            handle,
            interface: "HDMI-A".into(),
            interface_id: handle,
            connected,
            size_mm: Some((530, 300)),
            modes,
        }
    }

    fn mock_mode(preferred: bool) -> ModeInfo {
        ModeInfo {
            width: 1920,
            height: 1080,
            refresh_rate: 60,
            preferred,
            name: "1920x1080".into(),
        }
    }

    #[test]
    fn find_connected_returns_first_connected() {
        let connectors = vec![
            mock_connector(1, false, vec![]),
            mock_connector(2, true, vec![mock_mode(false)]),
            mock_connector(3, true, vec![mock_mode(false)]),
        ];
        let result = find_connected_connector(&connectors);
        assert_eq!(result.map(|c| c.handle), Some(2));
    }

    #[test]
    fn find_connected_returns_none_if_all_disconnected() {
        let connectors = vec![mock_connector(1, false, vec![])];
        assert!(find_connected_connector(&connectors).is_none());
    }

    #[test]
    fn preferred_mode_prefers_flagged_mode() {
        let modes = vec![
            mock_mode(false),
            mock_mode(true),
            mock_mode(false),
        ];
        let connector = mock_connector(1, true, modes);
        let preferred = connector.preferred_mode().unwrap();
        assert!(preferred.preferred);
    }

    #[test]
    fn preferred_mode_falls_back_to_first() {
        let modes = vec![mock_mode(false), mock_mode(false)];
        let connector = mock_connector(1, true, modes);
        let preferred = connector.preferred_mode().unwrap();
        assert!(!preferred.preferred);
        assert_eq!(preferred.name, "1920x1080");
    }

    #[test]
    fn preferred_mode_none_if_no_modes() {
        let connector = mock_connector(1, true, vec![]);
        assert!(connector.preferred_mode().is_none());
    }

    #[test]
    fn select_crtc_returns_first() {
        let crtcs = vec![
            CrtcInfo { handle: 10, possible_encoders_mask: 0xFF },
            CrtcInfo { handle: 20, possible_encoders_mask: 0xFF },
        ];
        let selected = select_crtc(&crtcs).unwrap();
        assert_eq!(selected.handle, 10);
    }

    #[test]
    fn select_crtc_none_if_empty() {
        assert!(select_crtc(&[]).is_none());
    }
}
