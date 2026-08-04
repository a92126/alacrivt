//! Monitor (display / connector) information for the KMS backend.
//!
//! Backed by `alacritty_kms::kms::ConnectorInfo`.

use crate::dpi::{PhysicalPosition, PhysicalSize};

use alacritty_kms::kms::{ConnectorInfo, ModeInfo};

/// Handle to a monitor (display connected via a DRM connector).
#[derive(Debug, Clone)]
pub(crate) struct MonitorHandle {
    /// Connector info from the DRM device.
    pub(crate) info: ConnectorInfo,
}

impl PartialEq for MonitorHandle {
    fn eq(&self, other: &Self) -> bool {
        self.info.handle == other.info.handle
    }
}

impl Eq for MonitorHandle {}

impl std::hash::Hash for MonitorHandle {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.info.handle.hash(state);
    }
}

impl PartialOrd for MonitorHandle {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for MonitorHandle {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.info.handle.cmp(&other.info.handle)
    }
}

impl MonitorHandle {
    pub(crate) fn new(info: ConnectorInfo) -> Self {
        Self { info }
    }

    /// The display name (e.g. "HDMI-A-1").
    pub(crate) fn name(&self) -> Option<String> {
        Some(format!("{}-{}", self.info.interface, self.info.interface_id))
    }

    /// The kernel connector object ID.
    #[allow(dead_code)]
    pub(crate) fn native_identifier(&self) -> u32 {
        self.info.handle
    }

    /// Preferred display mode resolution.
    pub(crate) fn size(&self) -> PhysicalSize<u32> {
        match self.info.preferred_mode() {
            Some(mode) => PhysicalSize::new(mode.width as u32, mode.height as u32),
            None => PhysicalSize::new(0, 0),
        }
    }

    /// Monitor position is always (0, 0) for a single fullscreen display.
    pub(crate) fn position(&self) -> PhysicalPosition<i32> {
        PhysicalPosition::new(0, 0)
    }

    /// Preferred refresh rate in millihertz.
    pub(crate) fn refresh_rate_millihertz(&self) -> Option<u32> {
        self.info.preferred_mode().map(|m| m.refresh_rate * 1000)
    }

    pub(crate) fn scale_factor(&self) -> f64 {
        1.0
    }

    pub(crate) fn video_modes(
        &self,
    ) -> Box<dyn Iterator<Item = crate::platform_impl::linux::VideoModeHandle> + 'static> {
        let monitor = self.clone();
        let modes: Vec<ModeInfo> = self.info.modes.clone();
        Box::new(modes.into_iter().map(move |mode| {
            crate::platform_impl::linux::VideoModeHandle::Kms(VideoModeHandle {
                monitor: monitor.clone(),
                mode,
            })
        }))
    }
}

/// A display mode (resolution + refresh rate) of a monitor.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct VideoModeHandle {
    /// The monitor this mode belongs to.
    pub(crate) monitor: MonitorHandle,
    /// The display mode.
    pub(crate) mode: ModeInfo,
}

impl VideoModeHandle {
    pub(crate) fn size(&self) -> PhysicalSize<u32> {
        PhysicalSize::new(self.mode.width as u32, self.mode.height as u32)
    }

    pub(crate) fn bit_depth(&self) -> u16 {
        32
    }

    pub(crate) fn refresh_rate_millihertz(&self) -> u32 {
        self.mode.refresh_rate * 1000
    }

    pub(crate) fn monitor(&self) -> MonitorHandle {
        self.monitor.clone()
    }
}
