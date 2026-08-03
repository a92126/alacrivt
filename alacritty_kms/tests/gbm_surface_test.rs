//! Headless tests for the GBM surface abstraction.
//!
//! These tests verify the buffer lifecycle (create → lock → release) and the
//! [`FramebufferInfo`] handed to DRM, using a mock implementation of
//! [`GbmSurfaceOps`]. No real GPU memory allocation is performed.

use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Arc, Mutex};

use alacritty_kms::Result;
use alacritty_kms::kms::FramebufferInfo;
use alacritty_kms::traits::GbmSurfaceOps;

/// Recorded lifecycle operation.
#[derive(Debug, Clone, PartialEq)]
enum Op {
    /// `create_surface` was called with the given dimensions.
    Create { width: u32, height: u32 },
    /// `lock_front_buffer` was called.
    Lock,
    /// `release_buffer` was called with the given framebuffer.
    Release(FramebufferInfo),
}

/// A mock GBM surface implementing [`GbmSurfaceOps`].
///
/// Records lifecycle operations so tests can assert the exact ordering of
/// buffer allocation/release without real GPU buffers.
struct MockGbmSurface {
    /// Operation history shared with the test.
    ops: Arc<Mutex<Vec<Op>>>,
    /// Width reported by `create_surface`.
    width: u32,
    /// Height reported by `create_surface`.
    height: u32,
    /// Whether a buffer is currently locked.
    locked: Arc<AtomicBool>,
    /// Handle handed out by `lock_front_buffer`.
    next_handle: Arc<AtomicU32>,
}

impl MockGbmSurface {
    fn new(ops: Arc<Mutex<Vec<Op>>>) -> Self {
        MockGbmSurface {
            ops,
            width: 0,
            height: 0,
            locked: Arc::new(AtomicBool::new(false)),
            next_handle: Arc::new(AtomicU32::new(1)),
        }
    }
}

impl GbmSurfaceOps for MockGbmSurface {
    fn create_surface(&mut self, width: u32, height: u32) -> Result<()> {
        self.width = width;
        self.height = height;
        self.ops.lock().unwrap().push(Op::Create { width, height });
        Ok(())
    }

    fn has_free_buffers(&self) -> bool {
        !self.locked.load(std::sync::atomic::Ordering::SeqCst)
    }

    unsafe fn lock_front_buffer(&self) -> Result<FramebufferInfo> {
        assert!(
            !self.locked.load(std::sync::atomic::Ordering::SeqCst),
            "lock_front_buffer called while already locked"
        );
        self.locked.store(true, std::sync::atomic::Ordering::SeqCst);
        let handle = self.next_handle.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.ops.lock().unwrap().push(Op::Lock);
        Ok(FramebufferInfo { handle, width: self.width, height: self.height })
    }

    fn release_buffer(&self, framebuffer: FramebufferInfo) {
        self.locked.store(false, std::sync::atomic::Ordering::SeqCst);
        self.ops.lock().unwrap().push(Op::Release(framebuffer));
    }

    fn raw_surface_ptr(&self) -> *mut std::ffi::c_void {
        std::ptr::null_mut()
    }

    fn raw_device_ptr(&self) -> *mut std::ffi::c_void {
        std::ptr::null_mut()
    }
}

/// Runs the standard double-buffer swap lifecycle against a mock and returns
/// the recorded operations.
fn run_swap_lifecycle() -> Vec<Op> {
    let ops = Arc::new(Mutex::new(Vec::new()));
    let mut surface = MockGbmSurface::new(ops.clone());

    surface.create_surface(800, 600).unwrap();

    let fb1 = unsafe { surface.lock_front_buffer().unwrap() };
    assert_eq!(fb1.width, 800);
    assert_eq!(fb1.height, 600);
    surface.release_buffer(fb1);

    let fb2 = unsafe { surface.lock_front_buffer().unwrap() };
    assert_eq!(fb2.handle, 2);
    surface.release_buffer(fb2);

    drop(surface);
    Arc::try_unwrap(ops).unwrap().into_inner().unwrap()
}

#[test]
fn create_surface_records_dimensions() {
    let ops = Arc::new(Mutex::new(Vec::new()));
    let mut surface = MockGbmSurface::new(ops.clone());

    surface.create_surface(1920, 1080).unwrap();

    drop(surface);
    let ops = Arc::try_unwrap(ops).unwrap().into_inner().unwrap();
    assert_eq!(ops, vec![Op::Create { width: 1920, height: 1080 }]);
}

#[test]
fn lock_front_buffer_reports_dimensions() {
    let ops = Arc::new(Mutex::new(Vec::new()));
    let mut surface = MockGbmSurface::new(ops.clone());

    surface.create_surface(800, 600).unwrap();
    let fb = unsafe { surface.lock_front_buffer().unwrap() };

    assert_eq!(fb.width, 800);
    assert_eq!(fb.height, 600);
}

#[test]
fn double_buffer_lifecycle_order() {
    let ops = run_swap_lifecycle();

    assert_eq!(ops, vec![
        Op::Create { width: 800, height: 600 },
        Op::Lock,
        Op::Release(FramebufferInfo { handle: 1, width: 800, height: 600 }),
        Op::Lock,
        Op::Release(FramebufferInfo { handle: 2, width: 800, height: 600 }),
    ]);
}

#[test]
fn each_buffer_gets_unique_handle() {
    let ops = run_swap_lifecycle();

    let releases: Vec<u32> = ops
        .iter()
        .filter_map(|op| match op {
            Op::Release(fb) => Some(fb.handle),
            _ => None,
        })
        .collect();

    assert_eq!(releases, vec![1, 2]);
}

#[test]
fn has_free_buffers_reflects_lock_state() {
    let ops = Arc::new(Mutex::new(Vec::new()));
    let mut surface = MockGbmSurface::new(ops);

    assert!(surface.has_free_buffers());
    surface.create_surface(800, 600).unwrap();

    let _fb = unsafe { surface.lock_front_buffer().unwrap() };
    assert!(!surface.has_free_buffers());

    surface.release_buffer(_fb);
    assert!(surface.has_free_buffers());
}

#[test]
fn raw_ptrs_are_null_for_mock() {
    let ops = Arc::new(Mutex::new(Vec::new()));
    let surface = MockGbmSurface::new(ops);

    assert!(surface.raw_surface_ptr().is_null());
    assert!(surface.raw_device_ptr().is_null());
}
