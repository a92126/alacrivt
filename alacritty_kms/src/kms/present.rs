//! Frame presentation: get a rendered GBM buffer onto the display.
//!
//! This module ties together the DRM/KMS plumbing needed to show a rendered
//! frame:
//!
//! 1. After `eglSwapBuffers`, the renderer's GL commands are in the GBM front buffer.
//!    [`PresentContext::present`] locks it.
//! 2. The locked buffer is wrapped in a DRM framebuffer ([`DrmFramebuffer`]).
//! 3. On the first frame, the CRTC is configured via `drmModeSetCrtc` (binding the connector + mode
//!    + framebuffer). Subsequent frames use a page flip.
//! 4. The previously displayed framebuffer is destroyed once a newer frame is flipped, keeping the
//!    display valid at all times.
//!
//! The DRM device is shared behind a `Mutex` so the event loop (reading flip
//! completions) and the presentation path (issuing flips) can both use it.

use std::sync::{Arc, Mutex};

use crate::error::{Error, Result};
use crate::gbm::GbmSurface;
use crate::kms::device::DrmDevice;
use crate::kms::framebuffer::DrmFramebuffer;
use crate::kms::{ConnectorInfo, CrtcInfo, ModeInfo};

use crate::traits::DrmDeviceOps as _;

/// The color depth / bits-per-pixel used for `AddFB` of an XRGB8888 surface.
const XRGB8888_DEPTH: u32 = 24;
const XRGB8888_BPP: u32 = 32;

/// Presents rendered GBM buffers to a DRM connector/CRTC.
///
/// Shares the underlying [`DrmDevice`] with the event loop so flip completion
/// events and new flips can be interleaved. All mutable state is guarded by an
/// internal mutex so a single `Arc<PresentContext>` can be shared between the
/// event loop and the window.
pub struct PresentContext {
    /// The DRM device (shared with the event loop).
    device: Arc<Mutex<DrmDevice>>,
    /// The CRTC that scans out the frames.
    crtc: CrtcInfo,
    /// The connector driving the display.
    connector: ConnectorInfo,
    /// The display mode (resolution + refresh rate).
    mode: ModeInfo,
    /// Mutable presentation state.
    state: Mutex<PresentState>,
}

/// Mutable state owned by [`PresentContext`].
struct PresentState {
    /// Whether the CRTC has been configured (first frame done).
    initialized: bool,
    /// The framebuffer + GBM buffer currently being scanned out.
    ///
    /// Both are kept alive until a newer frame replaces them: the GBM buffer
    /// must not be released while DRM is still scanning it out (releasing it
    /// early lets the pool hand the same buffer to the next frame → tearing),
    /// and the DRM framebuffer must be explicitly destroyed (dropping it only
    /// warns).
    current_fb: Option<(DrmFramebuffer, gbm::BufferObject<()>)>,
    /// Saved CRTC state, restored on drop.
    saved_crtc: Option<crate::kms::device::SavedCrtcState>,
}

impl PresentContext {
    /// Create a presenter for the given device/connector/CRTC/mode.
    pub fn new(
        device: Arc<Mutex<DrmDevice>>,
        crtc: CrtcInfo,
        connector: ConnectorInfo,
        mode: ModeInfo,
    ) -> Result<Self> {
        Ok(PresentContext {
            device,
            crtc,
            connector,
            mode,
            state: Mutex::new(PresentState {
                initialized: false,
                current_fb: None,
                saved_crtc: None,
            }),
        })
    }

    /// Lock the rendered front buffer and present it.
    ///
    /// Must be called once after each `eglSwapBuffers`.
    ///
    /// # Safety
    /// The caller must have swapped a frame into the front buffer exactly once
    /// before calling this.
    pub unsafe fn present(&self, surface: &GbmSurface) -> Result<()> {
        let (width, height) = surface.dimensions();

        // SAFETY: caller guarantees exactly one swap since the last present.
        let buffer = unsafe { surface.lock_front_buffer_raw()? };

        let mut device = self
            .device
            .lock()
            .map_err(|_| Error::InvalidState("DRM device lock poisoned".into()))?;

        let card = device.inner()?;
        let fb =
            DrmFramebuffer::create_from_gbm_buffer(card, &buffer, XRGB8888_DEPTH, XRGB8888_BPP)?;

        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::InvalidState("present state lock poisoned".into()))?;

        let result = if !state.initialized {
            // Save the original CRTC state once, so we can restore it on drop.
            state.saved_crtc = Some(device.save_crtc(self.crtc.handle, &[self.connector.handle])?);

            let fb_info = fb.info(width, height);
            device.set_mode(self.crtc, self.connector.clone(), self.mode.clone(), fb_info)
        } else {
            let fb_info = fb.info(width, height);
            device.page_flip(self.crtc, fb_info, false)
        };

        match result {
            Ok(()) => {
                if !state.initialized {
                    state.initialized = true;
                    log::info!(
                        "KMS present: first frame set_crtc on crtc {} ({}x{})",
                        self.crtc.handle,
                        width,
                        height
                    );
                } else {
                    log::trace!("KMS present: page flip on crtc {}", self.crtc.handle);
                }

                // The previous framebuffer is now replaced on screen: release
                // its GBM buffer and destroy the DRM framebuffer.
                if let Some((old_fb, _old_buffer)) = state.current_fb.take() {
                    let _ = device.destroy_framebuffer(old_fb);
                }

                state.current_fb = Some((fb, buffer));

                Ok(())
            },
            // On failure (e.g. EBUSY when the previous flip hasn't completed)
            // drop the new framebuffer, releasing its GBM buffer, so nothing
            // leaks. The next render will re-present.
            Err(e) => {
                let _ = device.destroy_framebuffer(fb);
                Err(e)
            },
        }
    }

    /// Suspend presentation: restore the original CRTC state, release DRM
    /// master and drop our framebuffers so another VT/session can take over.
    ///
    /// Called from the libseat `disable_seat` callback on a VT switch away.
    pub fn suspend(&self) -> Result<()> {
        let device = self
            .device
            .lock()
            .map_err(|_| Error::InvalidState("DRM device lock poisoned".into()))?;
        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::InvalidState("present state lock poisoned".into()))?;

        // Restore the pre-takeover CRTC state and drop our framebuffer so the
        // other VT can scan out the console.
        if let Some(saved) = state.saved_crtc.take() {
            let _ = device.restore_crtc(saved);
        }
        if let Some((fb, _buffer)) = state.current_fb.take() {
            let _ = device.destroy_framebuffer(fb);
        }

        // Hand DRM master to the other VT.
        use crate::traits::DrmDeviceOps as _;
        let _ = device.release_master();

        state.initialized = false;
        log::info!("KMS present suspended (VT switched away)");

        Ok(())
    }

    /// Resume presentation after a VT switch back.
    ///
    /// Re-acquires DRM master; the next [`PresentContext::present`] re-runs
    /// the first-frame `set_crtc` path. Called from the libseat `enable_seat`
    /// callback.
    pub fn resume(&self) -> Result<()> {
        if let Ok(device) = self.device.lock() {
            use crate::traits::DrmDeviceOps as _;
            let _ = device.acquire_master();
        }
        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::InvalidState("present state lock poisoned".into()))?;
        state.initialized = false;
        log::info!("KMS present resumed (VT switched back)");
        Ok(())
    }
}

impl Drop for PresentContext {
    fn drop(&mut self) {
        // Restore the original CRTC state (the display the user had before
        // we took it over), then destroy our own framebuffers.
        if let Ok(device) = self.device.lock() {
            if let Ok(mut state) = self.state.lock() {
                if let Some(saved) = state.saved_crtc.take() {
                    let _ = device.restore_crtc(saved);
                }
                if let Some((fb, _buffer)) = state.current_fb.take() {
                    let _ = device.destroy_framebuffer(fb);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xrgb8888_depth_and_bpp() {
        assert_eq!(XRGB8888_DEPTH, 24);
        assert_eq!(XRGB8888_BPP, 32);
    }
}
