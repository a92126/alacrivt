//! DRM page flip request and VBlank event handling.
//!
//! The page flip mechanism is the core of KMS-based rendering:
//!
//! 1. The application renders a frame into a GBM buffer (back buffer).
//! 2. It calls `page_flip()` on the DRM device, requesting that the kernel switch the CRTC to scan
//!    out from the new buffer at the next vertical blank (VBlank).
//! 3. The `page_flip` ioctl returns immediately (non-blocking).
//! 4. When the hardware completes the flip at the VBlank interrupt, the kernel writes a
//!    `drm_event_vblank` struct into the device fd's read buffer.
//! 5. The application reads the event via `receive_events()` and can now safely render the next
//!    frame into the old front buffer.
//!
//! This ensures tear-free rendering synchronized to the display's refresh
//! rate, with zero CPU usage between frames (the thread sleeps on `epoll`).

use crate::error::Result;
use crate::kms::device::DrmDevice;
use crate::kms::{CrtcInfo, FramebufferInfo};
use std::time::Duration;

// Bring the drm control device trait into scope.
use drm::control::Device as _;

/// A DRM event received from the device fd.
#[derive(Debug, Clone, Copy)]
pub enum DrmEvent {
    /// A page flip completed: the new framebuffer is now being scanned out.
    PageFlip {
        /// The CRTC that completed the flip.
        crtc_handle: u32,
        /// Frame sequence number.
        frame: u32,
        /// Time since the device was opened.
        time: Duration,
    },
    /// A VBlank event (requested via `wait_vblank`).
    Vblank {
        /// The CRTC that generated the event.
        crtc_handle: u32,
        /// Frame sequence number.
        frame: u32,
        /// Time since the device was opened.
        time: Duration,
    },
}

impl DrmEvent {
    /// Convert from a `drm-rs` event.
    pub(crate) fn from_drm(event: &drm::control::Event) -> Option<Self> {
        match event {
            drm::control::Event::PageFlip(pf) => Some(DrmEvent::PageFlip {
                crtc_handle: pf.crtc.into(),
                frame: pf.frame,
                time: pf.duration,
            }),
            drm::control::Event::Vblank(vb) => Some(DrmEvent::Vblank {
                crtc_handle: vb.crtc.into(),
                frame: vb.frame,
                time: vb.time,
            }),
            drm::control::Event::Unknown(_) => None,
        }
    }
}

/// Flags controlling page flip behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageFlipFlags {
    /// Request a VBlank event when the flip completes.
    pub request_event: bool,
    /// Request an asynchronous (non-VSynced) flip.
    pub async_flip: bool,
}

impl Default for PageFlipFlags {
    fn default() -> Self {
        PageFlipFlags { request_event: true, async_flip: false }
    }
}

impl PageFlipFlags {
    /// Convert to `drm-rs` `PageFlipFlags`.
    fn to_drm(self) -> drm::control::PageFlipFlags {
        let mut flags = drm::control::PageFlipFlags::empty();
        if self.request_event {
            flags |= drm::control::PageFlipFlags::EVENT;
        }
        if self.async_flip {
            flags |= drm::control::PageFlipFlags::ASYNC;
        }
        flags
    }
}

/// Submit a page flip request on the given DRM device.
///
/// This wraps the DRM `page_flip` ioctl. After calling this, the application
/// should poll the device fd for readability and call [`receive_events`] to
/// get the completion notification.
///
/// # Arguments
/// * `device` - The open DRM device.
/// * `crtc` - The CRTC to flip (only `handle` is used).
/// * `framebuffer` - The new framebuffer to display.
/// * `flags` - Page flip behavior flags.
pub fn request_page_flip(
    device: &DrmDevice,
    crtc: CrtcInfo,
    framebuffer: FramebufferInfo,
    flags: PageFlipFlags,
) -> Result<()> {
    let crtc_handle = drm::control::crtc::Handle::from(
        drm::control::RawResourceHandle::new(crtc.handle)
            .ok_or_else(|| crate::Error::InvalidState("invalid CRTC handle".into()))?,
    );
    let fb_handle = drm::control::framebuffer::Handle::from(
        drm::control::RawResourceHandle::new(framebuffer.handle)
            .ok_or_else(|| crate::Error::InvalidState("invalid framebuffer handle".into()))?,
    );

    device.inner()?.page_flip(crtc_handle, fb_handle, flags.to_drm(), None)?;

    Ok(())
}

/// Read DRM events from the device fd and convert to [`DrmEvent`]s.
///
/// Returns an empty vec if no events are pending (the fd is not readable).
pub fn receive_events(device: &DrmDevice) -> Vec<DrmEvent> {
    let card = match device.inner() {
        Ok(card) => card,
        Err(_) => return Vec::new(),
    };

    match card.receive_events() {
        Ok(events) => events.filter_map(|e| DrmEvent::from_drm(&e)).collect::<Vec<DrmEvent>>(),
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_flip_flags_default_requests_event() {
        let flags = PageFlipFlags::default();
        assert!(flags.request_event);
        assert!(!flags.async_flip);
    }

    #[test]
    fn page_flip_flags_to_drm_with_event() {
        let flags = PageFlipFlags { request_event: true, async_flip: false };
        let drm_flags = flags.to_drm();
        assert!(drm_flags.contains(drm::control::PageFlipFlags::EVENT));
        assert!(!drm_flags.contains(drm::control::PageFlipFlags::ASYNC));
    }

    #[test]
    fn page_flip_flags_to_drm_with_async() {
        let flags = PageFlipFlags { request_event: false, async_flip: true };
        let drm_flags = flags.to_drm();
        assert!(!drm_flags.contains(drm::control::PageFlipFlags::EVENT));
        assert!(drm_flags.contains(drm::control::PageFlipFlags::ASYNC));
    }
}
