//! DRM device wrapper.
//!
//! This module provides [`DrmDevice`], a safe wrapper around a DRM device
//! file descriptor. It implements [`crate::traits::DrmDeviceOps`] for
//! production use and is the entry point for all DRM operations.
//!
//! ## Lifecycle
//!
//! 1. [`DrmDevice::open`] — Opens `/dev/dri/cardN` and optionally acquires DRM master privileges
//!    (requires root or libseat).
//! 2. [`DrmDevice::enumerate_connectors`] / [`DrmDevice::enumerate_crtcs`] — Enumerates display
//!    resources.
//! 3. [`DrmDevice::set_mode`] (via trait) — Binds a connector to a CRTC.
//! 4. [`DrmDevice::page_flip`] (via trait) — Submits frame flips.
//! 5. [`DrmDevice::receive_events`] (via trait) — Reads flip completion events.
//! 6. Drop — Closes the fd and releases master privileges.

use crate::error::{Error, Result};
use crate::kms::{ConnectorInfo, CrtcInfo, DrmEvent, FramebufferInfo, ModeInfo};
use crate::traits::DrmDeviceOps;

use std::fs::OpenOptions;
use std::os::unix::io::{AsFd, AsRawFd, OwnedFd};

// Bring the drm traits into scope so their methods are callable on Card.
use drm::Device as DrmBasicDevice;
use drm::control::Device as DrmControlDevice;

/// Wrapper around a DRM device file descriptor.
///
/// This struct owns the file descriptor and implements the `drm::Device` and
/// `drm::control::Device` traits via delegation to the inner `Card`.
pub(crate) struct Card(OwnedFd);

impl AsFd for Card {
    fn as_fd(&self) -> std::os::unix::io::BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl drm::Device for Card {}
impl drm::control::Device for Card {}

/// Configuration for opening a DRM device.
#[derive(Debug, Clone)]
pub struct DrmDeviceConfig {
    /// Path to the DRM device node (e.g. "/dev/dri/card0").
    pub path: String,
    /// Whether to acquire DRM master privileges immediately after opening.
    ///
    /// Requires CAP_SYS_ADMIN (root) or a pre-acquired fd from libseat.
    pub acquire_master: bool,
}

impl Default for DrmDeviceConfig {
    fn default() -> Self {
        DrmDeviceConfig { path: "/dev/dri/card0".into(), acquire_master: true }
    }
}

/// Concrete DRM device wrapper.
///
/// Owns the DRM file descriptor and provides safe access to DRM/KMS
/// operations. Implements [`DrmDeviceOps`] for use in generic KMS logic.
pub struct DrmDevice {
    /// The inner DRM card wrapper.
    card: Option<Card>,
    /// Whether we hold DRM master privileges.
    is_master: std::sync::atomic::AtomicBool,
}

// SAFETY: The underlying `Card` is an `OwnedFd`. DRM ioctls are safe to
// perform from multiple threads (the kernel serializes them on the fd), and
// the fd can be shared. `PresentContext` shares a `DrmDevice` behind a mutex
// between the event loop and the presentation path, which requires
// `Send + Sync`.
unsafe impl Send for DrmDevice {}
unsafe impl Sync for DrmDevice {}

impl DrmDevice {
    /// Open a DRM device with the given configuration.
    pub fn open(config: &DrmDeviceConfig) -> Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(&config.path).map_err(|e| {
            log::error!("Failed to open DRM device {}: {e}", config.path);
            Error::DeviceOpen(config.path.clone())
        })?;

        let owned_fd: OwnedFd = file.into();
        let card = Card(owned_fd);

        // Set O_NONBLOCK so `receive_events` returns immediately when no
        // events are pending instead of blocking the event loop. ioctls are
        // unaffected by O_NONBLOCK.
        let flags = unsafe { libc::fcntl(card.as_fd().as_raw_fd(), libc::F_GETFL) };
        if flags >= 0 {
            unsafe {
                libc::fcntl(card.as_fd().as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK)
            };
        }

        log::info!("Opened DRM device: {} (fd={})", config.path, card.as_fd().as_raw_fd());

        let mut device =
            DrmDevice { card: Some(card), is_master: std::sync::atomic::AtomicBool::new(false) };

        if config.acquire_master {
            device.acquire_master()?;
        }

        Ok(device)
    }

    /// Returns the raw file descriptor of the DRM device.
    pub fn raw_fd(&self) -> Option<i32> {
        self.card.as_ref().map(|c| c.as_fd().as_raw_fd())
    }

    /// Whether this process currently holds DRM master privileges.
    pub fn is_master(&self) -> bool {
        self.is_master.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Enumerate all connectors on the device and return their info.
    pub fn enumerate_connectors(&self) -> Result<Vec<ConnectorInfo>> {
        let card =
            self.card.as_ref().ok_or_else(|| Error::InvalidState("DRM device not open".into()))?;
        let resources = card.resource_handles().map_err(Error::from)?;

        let mut connectors = Vec::with_capacity(resources.connectors().len());
        for &conn_handle in resources.connectors() {
            let conn_info = card.get_connector(conn_handle, false).map_err(Error::from)?;
            connectors.push(ConnectorInfo::from_drm(&conn_info));
        }

        Ok(connectors)
    }

    /// Enumerate all CRTCs on the device and return their info.
    pub fn enumerate_crtcs(&self) -> Result<Vec<CrtcInfo>> {
        let card =
            self.card.as_ref().ok_or_else(|| Error::InvalidState("DRM device not open".into()))?;
        let resources = card.resource_handles().map_err(Error::from)?;

        let crtcs = resources.crtcs().iter().map(|&handle| CrtcInfo::from_handle(handle)).collect();

        Ok(crtcs)
    }

    /// Returns a reference to the inner card for direct drm-rs API access.
    pub(crate) fn inner(&self) -> Result<&Card> {
        self.card.as_ref().ok_or_else(|| Error::InvalidState("DRM device not open".into()))
    }

    /// Build a `DrmDevice` from an already-open fd.
    ///
    /// Used with [`crate::seat::SeatSession::open_device`], which returns a
    /// DRM fd with permissions granted by the seat manager (rootless access).
    pub fn open_with_fd(fd: std::os::unix::io::OwnedFd) -> Result<Self> {
        let card = Card(fd);

        // Set O_NONBLOCK so `receive_events` returns immediately when no
        // events are pending instead of blocking the event loop.
        let flags = unsafe { libc::fcntl(card.as_fd().as_raw_fd(), libc::F_GETFL) };
        if flags >= 0 {
            unsafe {
                libc::fcntl(card.as_fd().as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK)
            };
        }

        log::info!("Opened DRM device (libseat fd={})", card.as_fd().as_raw_fd());
        Ok(DrmDevice { card: Some(card), is_master: std::sync::atomic::AtomicBool::new(false) })
    }

    /// Save the current CRTC scanout state so it can be restored later.
    ///
    /// Used by the presentation path to hand the display back to whatever
    /// was scanning out before we took over (e.g. a splash screen or the
    /// text console). `connectors` records which connectors were bound to
    /// this CRTC so the restore can rebind them.
    pub fn save_crtc(&self, crtc_handle: u32, connectors: &[u32]) -> Result<SavedCrtcState> {
        let card =
            self.card.as_ref().ok_or_else(|| Error::InvalidState("DRM device not open".into()))?;
        let handle = drm::control::crtc::Handle::from(
            drm::control::RawResourceHandle::new(crtc_handle)
                .ok_or_else(|| Error::InvalidState("invalid CRTC handle".into()))?,
        );
        let info = card.get_crtc(handle).map_err(Error::from)?;
        Ok(SavedCrtcState {
            crtc: crtc_handle,
            connectors: connectors.to_vec(),
            framebuffer: info.framebuffer(),
            position: info.position(),
            mode: info.mode(),
        })
    }

    /// Restore a previously saved CRTC scanout state.
    pub fn restore_crtc(&self, state: SavedCrtcState) -> Result<()> {
        let card =
            self.card.as_ref().ok_or_else(|| Error::InvalidState("DRM device not open".into()))?;

        let crtc_handle = drm::control::crtc::Handle::from(
            drm::control::RawResourceHandle::new(state.crtc)
                .ok_or_else(|| Error::InvalidState("invalid CRTC handle".into()))?,
        );

        // Rebuild the connector handles that were bound to this CRTC.
        let connectors = state
            .connectors
            .iter()
            .filter_map(|&handle| {
                drm::control::RawResourceHandle::new(handle)
                    .map(drm::control::connector::Handle::from)
            })
            .collect::<Vec<_>>();

        // Restore the original mode/framebuffer on the original connectors.
        card.set_crtc(crtc_handle, state.framebuffer, state.position, &connectors, state.mode)
            .map_err(Error::from)?;

        Ok(())
    }

    /// Destroy a DRM framebuffer created by this device.
    pub fn destroy_framebuffer(&self, fb: crate::kms::framebuffer::DrmFramebuffer) -> Result<()> {
        let card =
            self.card.as_ref().ok_or_else(|| Error::InvalidState("DRM device not open".into()))?;
        let mut fb = fb;
        fb.destroy(card)
    }
}

/// A snapshot of a CRTC's scanout state, restorable via
/// [`DrmDevice::restore_crtc`].
#[derive(Debug, Clone)]
pub struct SavedCrtcState {
    /// The CRTC handle.
    pub crtc: u32,
    /// Connector handles bound to this CRTC.
    pub connectors: Vec<u32>,
    /// The framebuffer being scanned out.
    pub framebuffer: Option<drm::control::framebuffer::Handle>,
    /// The position on screen.
    pub position: (u32, u32),
    /// The display mode.
    pub mode: Option<drm::control::Mode>,
}

impl DrmDeviceOps for DrmDevice {
    fn open(&mut self, path: &str) -> Result<()> {
        let config = DrmDeviceConfig { path: path.into(), acquire_master: true };
        let new_device = DrmDevice::open(&config)?;
        *self = new_device;
        Ok(())
    }

    fn acquire_master(&self) -> Result<()> {
        let card =
            self.card.as_ref().ok_or_else(|| Error::InvalidState("DRM device not open".into()))?;
        card.acquire_master_lock().map_err(|_| Error::MasterAcquireFailed)?;
        self.is_master.store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    fn release_master(&self) -> Result<()> {
        let card =
            self.card.as_ref().ok_or_else(|| Error::InvalidState("DRM device not open".into()))?;
        card.release_master_lock().map_err(Error::from)?;
        self.is_master.store(false, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    fn connectors(&self) -> Vec<ConnectorInfo> {
        self.enumerate_connectors().unwrap_or_default()
    }

    fn crtcs(&self) -> Vec<CrtcInfo> {
        self.enumerate_crtcs().unwrap_or_default()
    }

    fn set_mode(
        &mut self,
        crtc: CrtcInfo,
        connector: ConnectorInfo,
        mode: ModeInfo,
        framebuffer: FramebufferInfo,
    ) -> Result<()> {
        let card =
            self.card.as_ref().ok_or_else(|| Error::InvalidState("DRM device not open".into()))?;

        let crtc_handle = drm::control::crtc::Handle::from(
            drm::control::RawResourceHandle::new(crtc.handle)
                .ok_or_else(|| Error::InvalidState("invalid CRTC handle".into()))?,
        );
        let conn_handle = drm::control::connector::Handle::from(
            drm::control::RawResourceHandle::new(connector.handle)
                .ok_or_else(|| Error::InvalidState("invalid connector handle".into()))?,
        );

        // Re-fetch connector to find the matching drm-rs Mode by resolution+refresh.
        let conn_info = card.get_connector(conn_handle, false).map_err(Error::from)?;
        let drm_mode = conn_info
            .modes()
            .iter()
            .find(|m| {
                let (w, h) = m.size();
                w == mode.width && h == mode.height && m.vrefresh() == mode.refresh_rate
            })
            .copied()
            .ok_or(Error::NoModeAvailable)?;

        let fb_handle = drm::control::framebuffer::Handle::from(
            drm::control::RawResourceHandle::new(framebuffer.handle)
                .ok_or_else(|| Error::InvalidState("invalid framebuffer handle".into()))?,
        );

        card.set_crtc(crtc_handle, Some(fb_handle), (0, 0), &[conn_handle], Some(drm_mode))
            .map_err(Error::from)?;

        log::info!(
            "Set CRTC {} to mode {} on connector {}",
            crtc.handle,
            mode.name,
            connector.handle
        );

        Ok(())
    }

    fn page_flip(
        &mut self,
        crtc: CrtcInfo,
        framebuffer: FramebufferInfo,
        non_blocking: bool,
    ) -> Result<()> {
        let card =
            self.card.as_ref().ok_or_else(|| Error::InvalidState("DRM device not open".into()))?;

        let crtc_handle = drm::control::crtc::Handle::from(
            drm::control::RawResourceHandle::new(crtc.handle)
                .ok_or_else(|| Error::InvalidState("invalid CRTC handle".into()))?,
        );
        let fb_handle = drm::control::framebuffer::Handle::from(
            drm::control::RawResourceHandle::new(framebuffer.handle)
                .ok_or_else(|| Error::InvalidState("invalid framebuffer handle".into()))?,
        );

        let mut flags = drm::control::PageFlipFlags::EVENT;
        if non_blocking {
            flags |= drm::control::PageFlipFlags::ASYNC;
        }

        card.page_flip(crtc_handle, fb_handle, flags, None).map_err(Error::from)?;

        Ok(())
    }

    fn receive_events(&mut self) -> Vec<DrmEvent> {
        let card = match self.card.as_ref() {
            Some(c) => c,
            None => return Vec::new(),
        };
        match card.receive_events() {
            Ok(events) => events.filter_map(|e| DrmEvent::from_drm(&e)).collect(),
            Err(_) => Vec::new(),
        }
    }

    fn raw_fd(&self) -> Option<i32> {
        self.card.as_ref().map(|c| c.as_fd().as_raw_fd())
    }
}

impl Drop for DrmDevice {
    fn drop(&mut self) {
        if self.is_master.load(std::sync::atomic::Ordering::SeqCst) {
            if let Some(card) = &self.card {
                let _ = card.release_master_lock();
                log::debug!("Released DRM master privileges on drop");
            }
        }
    }
}

impl std::fmt::Debug for DrmDevice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DrmDevice")
            .field("fd", &self.raw_fd())
            .field("is_master", &self.is_master)
            .finish()
    }
}
