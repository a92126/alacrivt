//! Headless tests for the KMS device abstraction layer.
//!
//! These tests exercise the DRM device logic (connector selection, CRTC
//! binding, mode setting, page flip and event dispatch) against a mock
//! implementation of [`DrmDeviceOps`]. No real DRM hardware is required:
//! the mock returns predefined connector/CRTC data and records every
//! operation so the control flow can be asserted.

use std::time::Duration;

use alacritty_kms::Result;
use alacritty_kms::kms::{
    ConnectorInfo, CrtcInfo, DrmEvent, FramebufferInfo, ModeInfo, find_connected_connector,
    select_crtc,
};
use alacritty_kms::traits::DrmDeviceOps;

/// A mock DRM device implementing [`DrmDeviceOps`].
///
/// Records every operation it receives and serves a predefined connector /
/// CRTC list. The recorded operations allow tests to assert the exact control
/// flow of the KMS logic without touching real hardware.
#[derive(Default)]
struct MockDrmDevice {
    /// Connectors this mock device exposes.
    connectors: Vec<ConnectorInfo>,
    /// CRTCs this mock device exposes.
    crtcs: Vec<CrtcInfo>,
    /// Path passed to `open`.
    opened_path: Option<String>,
    /// Whether `open` acquired master privileges.
    is_master: bool,
    /// Arguments of every `set_mode` call.
    set_mode_calls: Vec<SetModeCall>,
    /// Arguments of every `page_flip` call.
    page_flip_calls: Vec<PageFlipCall>,
    /// Events returned by `receive_events`.
    events: Vec<DrmEvent>,
}

/// Snapshot of a `set_mode` invocation.
#[derive(Debug, Clone)]
struct SetModeCall {
    crtc: CrtcInfo,
    connector: ConnectorInfo,
    mode: ModeInfo,
    framebuffer: FramebufferInfo,
}

/// Snapshot of a `page_flip` invocation.
#[derive(Debug, Clone)]
struct PageFlipCall {
    crtc: CrtcInfo,
    framebuffer: FramebufferInfo,
    non_blocking: bool,
}

impl MockDrmDevice {
    /// Add a connected connector with the given handle and mode list.
    fn with_connector(mut self, handle: u32, modes: Vec<ModeInfo>) -> Self {
        self.connectors.push(ConnectorInfo {
            handle,
            interface: "HDMI-A".into(),
            interface_id: handle,
            connected: true,
            size_mm: Some((530, 300)),
            modes,
        });
        self
    }

    /// Add a disconnected connector with the given handle.
    fn with_disconnected_connector(mut self, handle: u32) -> Self {
        self.connectors.push(ConnectorInfo {
            handle,
            interface: "VGA".into(),
            interface_id: handle,
            connected: false,
            size_mm: None,
            modes: vec![],
        });
        self
    }

    /// Add a CRTC with the given handle.
    fn with_crtc(mut self, handle: u32) -> Self {
        self.crtcs.push(CrtcInfo { handle, possible_encoders_mask: 0xFF });
        self
    }
}

impl DrmDeviceOps for MockDrmDevice {
    fn open(&mut self, path: &str) -> Result<()> {
        self.opened_path = Some(path.into());
        self.is_master = true;
        Ok(())
    }

    fn acquire_master(&self) -> Result<()> {
        Ok(())
    }

    fn release_master(&self) -> Result<()> {
        Ok(())
    }

    fn connectors(&self) -> Vec<ConnectorInfo> {
        self.connectors.clone()
    }

    fn crtcs(&self) -> Vec<CrtcInfo> {
        self.crtcs.clone()
    }

    fn set_mode(
        &mut self,
        crtc: CrtcInfo,
        connector: ConnectorInfo,
        mode: ModeInfo,
        framebuffer: FramebufferInfo,
    ) -> Result<()> {
        self.set_mode_calls.push(SetModeCall { crtc, connector, mode, framebuffer });
        Ok(())
    }

    fn page_flip(
        &mut self,
        crtc: CrtcInfo,
        framebuffer: FramebufferInfo,
        non_blocking: bool,
    ) -> Result<()> {
        self.page_flip_calls.push(PageFlipCall { crtc, framebuffer, non_blocking });
        Ok(())
    }

    fn receive_events(&mut self) -> Vec<DrmEvent> {
        self.events.clone()
    }

    fn raw_fd(&self) -> Option<i32> {
        Some(42)
    }
}

/// Create a mode with the given resolution.
fn mode(width: u16, height: u16, refresh: u32, preferred: bool) -> ModeInfo {
    ModeInfo {
        width,
        height,
        refresh_rate: refresh,
        preferred,
        name: format!("{width}x{height}@{refresh}"),
    }
}

#[test]
fn open_records_path_and_acquires_master() {
    let mut device = MockDrmDevice::default();
    device.open("/dev/dri/card1").unwrap();

    assert_eq!(device.opened_path.as_deref(), Some("/dev/dri/card1"));
    assert!(device.is_master);
}

#[test]
fn connectors_returns_mock_list() {
    let device = MockDrmDevice::default()
        .with_disconnected_connector(1)
        .with_connector(2, vec![mode(1920, 1080, 60, true)]);

    let connectors = device.connectors();
    assert_eq!(connectors.len(), 2);
    assert!(connectors.iter().any(|c| c.connected));
}

#[test]
fn find_connected_connector_selects_first_connected() {
    let connectors = vec![
        ConnectorInfo {
            handle: 1,
            interface: "VGA".into(),
            interface_id: 1,
            connected: false,
            size_mm: None,
            modes: vec![],
        },
        ConnectorInfo {
            handle: 2,
            interface: "HDMI-A".into(),
            interface_id: 1,
            connected: true,
            size_mm: Some((530, 300)),
            modes: vec![mode(1920, 1080, 60, true)],
        },
        ConnectorInfo {
            handle: 3,
            interface: "DP".into(),
            interface_id: 1,
            connected: true,
            size_mm: Some((600, 340)),
            modes: vec![],
        },
    ];

    let selected = find_connected_connector(&connectors).unwrap();
    assert_eq!(selected.handle, 2);
}

#[test]
fn find_connected_connector_returns_none_when_all_disconnected() {
    let connectors = vec![ConnectorInfo {
        handle: 1,
        interface: "VGA".into(),
        interface_id: 1,
        connected: false,
        size_mm: None,
        modes: vec![],
    }];

    assert!(find_connected_connector(&connectors).is_none());
}

#[test]
fn select_crtc_picks_first_available() {
    let device = MockDrmDevice::default().with_crtc(10).with_crtc(20);
    let crtcs = device.crtcs();

    let selected = select_crtc(&crtcs).unwrap();
    assert_eq!(selected.handle, 10);
}

#[test]
fn select_crtc_returns_none_when_empty() {
    let device = MockDrmDevice::default();
    assert!(select_crtc(&device.crtcs()).is_none());
}

#[test]
fn set_mode_forwards_arguments() {
    let mut device = MockDrmDevice::default().with_crtc(10);
    let connector = ConnectorInfo {
        handle: 2,
        interface: "HDMI-A".into(),
        interface_id: 1,
        connected: true,
        size_mm: Some((530, 300)),
        modes: vec![mode(1920, 1080, 60, true)],
    };
    let crtc = device.crtcs()[0];
    let mode = connector.modes[0].clone();
    let framebuffer = FramebufferInfo { handle: 5, width: 1920, height: 1080 };

    device.set_mode(crtc, connector.clone(), mode.clone(), framebuffer).unwrap();

    assert_eq!(device.set_mode_calls.len(), 1);
    let call = &device.set_mode_calls[0];
    assert_eq!(call.crtc.handle, 10);
    assert_eq!(call.connector.handle, 2);
    assert_eq!(call.mode, mode);
    assert_eq!(call.framebuffer, framebuffer);
}

#[test]
fn page_flip_forwards_arguments() {
    let mut device = MockDrmDevice::default().with_crtc(10);
    let crtc = device.crtcs()[0];
    let framebuffer = FramebufferInfo { handle: 5, width: 1920, height: 1080 };

    device.page_flip(crtc, framebuffer, false).unwrap();

    assert_eq!(device.page_flip_calls.len(), 1);
    let call = &device.page_flip_calls[0];
    assert_eq!(call.crtc.handle, 10);
    assert_eq!(call.framebuffer, framebuffer);
    assert!(!call.non_blocking);
}

#[test]
fn page_flip_non_blocking_flag_is_forwarded() {
    let mut device = MockDrmDevice::default().with_crtc(10);
    let crtc = device.crtcs()[0];
    let framebuffer = FramebufferInfo { handle: 5, width: 1920, height: 1080 };

    device.page_flip(crtc, framebuffer, true).unwrap();

    assert!(device.page_flip_calls[0].non_blocking);
}

#[test]
fn receive_events_returns_mock_events() {
    let mut device = MockDrmDevice {
        events: vec![
            DrmEvent::PageFlip { crtc_handle: 10, frame: 7, time: Duration::from_millis(120) },
            DrmEvent::Vblank { crtc_handle: 10, frame: 8, time: Duration::from_millis(132) },
        ],
        ..Default::default()
    };

    let events = device.receive_events();
    assert_eq!(events.len(), 2);
    assert!(matches!(events[0], DrmEvent::PageFlip { crtc_handle: 10, frame: 7, .. }));
    assert!(matches!(events[1], DrmEvent::Vblank { crtc_handle: 10, frame: 8, .. }));
}

#[test]
fn release_master_does_not_error() {
    let device = MockDrmDevice::default();
    assert!(device.release_master().is_ok());
}
