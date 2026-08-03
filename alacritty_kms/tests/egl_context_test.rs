//! Headless tests for the EGL context bridge.
//!
//! These tests exercise the EGL display/surface/context creation against
//! Mesa's llvmpipe software renderer, using the "surfaceless" platform and
//! off-screen pixel-buffer surfaces. No GPU or DRM device is required.
//!
//! Set `LIBGL_ALWAYS_SOFTWARE=1` to force Mesa to use llvmpipe.

use std::sync::OnceLock;

use alacritty_kms::egl::{EglContext, EglDisplay, EglPlatform, EglSurface, EglSurfaceConfig};
use khronos_egl as egl;

/// Serializes EGL display creation across tests.
///
/// Mesa's EGL implementation is not safe when multiple displays are created
/// concurrently on different threads (llvmpipe shares global state). Tests
/// that touch EGL acquire this lock to run one at a time.
fn egl_lock() -> &'static std::sync::Mutex<()> {
    static LOCK: OnceLock<std::sync::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(()))
}

/// Run the given EGL test body holding the global EGL lock.
fn with_egl(f: impl FnOnce()) {
    let _guard = egl_lock().lock().unwrap();
    f();
}

/// Choose a config usable for off-screen (pbuffer) rendering.
fn choose_pbuffer_config(display: &EglDisplay) -> egl::Config {
    let attribs = [
        egl::RED_SIZE,
        8,
        egl::GREEN_SIZE,
        8,
        egl::BLUE_SIZE,
        8,
        egl::SURFACE_TYPE,
        egl::PBUFFER_BIT,
        egl::RENDERABLE_TYPE,
        egl::OPENGL_ES2_BIT,
        egl::NONE,
    ];
    display.choose_config(&attribs).unwrap().expect("no pbuffer EGL config found")
}

/// Create a full headless EGL context stack (display + config + surface + context).
///
/// The surface owns the display (so it can dispatch EGL calls after
/// creation); the context is a plain handle.
fn create_context_stack(width: u32, height: u32) -> (EglSurface, EglContext) {
    let display = EglDisplay::surfaceless().unwrap();
    let config = choose_pbuffer_config(&display);
    let context = display.create_context(config).unwrap();
    let surface =
        EglSurface::pbuffer(display, config, &EglSurfaceConfig { width, height }).unwrap();
    (surface, context)
}

#[test]
fn surfaceless_display_initializes() {
    with_egl(|| {
        let display = EglDisplay::surfaceless().unwrap();
        assert_eq!(display.platform(), EglPlatform::Surfaceless);
    });
}

#[test]
fn gbm_display_rejects_null_pointer() {
    // SAFETY: null pointer is checked and rejected before any EGL call.
    let err = unsafe { EglDisplay::from_gbm_device(std::ptr::null_mut()) }.unwrap_err();
    assert!(matches!(err, alacritty_kms::Error::InvalidState(_)));
}

#[test]
fn pbuffer_surface_creates() {
    with_egl(|| {
        let (surface, _context) = create_context_stack(320, 240);
        assert!(!surface.handle().as_ptr().is_null());
        assert_eq!(surface.display().platform(), EglPlatform::Surfaceless);
    });
}

#[test]
fn make_current_succeeds_on_surfaceless() {
    with_egl(|| {
        let (surface, context) = create_context_stack(320, 240);
        surface.make_current(&context.handle()).unwrap();
    });
}

#[test]
fn clear_sets_expected_pixel_color() {
    with_egl(|| {
        let (surface, context) = create_context_stack(64, 64);

        surface.make_current(&context.handle()).unwrap();
        surface.clear(1.0, 0.0, 0.0, 1.0).unwrap();

        let pixel = surface.read_pixel(0, 0).unwrap();
        // Red fill: R should be high, G and B near zero. llvmpipe converts
        // the float clear value to 8-bit; allow a small tolerance.
        assert!(pixel[0] > 240, "expected red pixel, got {pixel:?}");
        assert!(pixel[1] < 16, "expected no green, got {pixel:?}");
        assert!(pixel[2] < 16, "expected no blue, got {pixel:?}");
        assert!(pixel[3] > 200, "expected opaque alpha, got {pixel:?}");
    });
}

#[test]
fn clear_works_with_other_colors() {
    with_egl(|| {
        let (surface, context) = create_context_stack(64, 64);

        surface.make_current(&context.handle()).unwrap();

        surface.clear(0.0, 1.0, 0.0, 1.0).unwrap();
        let green = surface.read_pixel(0, 0).unwrap();
        assert!(green[1] > 240, "expected green pixel, got {green:?}");

        surface.clear(0.0, 0.0, 1.0, 1.0).unwrap();
        let blue = surface.read_pixel(0, 0).unwrap();
        assert!(blue[2] > 240, "expected blue pixel, got {blue:?}");
    });
}

#[test]
fn read_pixels_returns_expected_dimensions() {
    with_egl(|| {
        let (surface, context) = create_context_stack(32, 16);

        surface.make_current(&context.handle()).unwrap();
        surface.clear(0.5, 0.5, 0.5, 1.0).unwrap();

        let pixels = surface.read_pixels(0, 0, 32, 16).unwrap();
        assert_eq!(pixels.len(), 32 * 16);

        // Every pixel should match the cleared gray color.
        for px in &pixels {
            assert!(px[0] > 100 && px[0] < 150, "unexpected pixel {px:?}");
        }
    });
}

#[test]
fn swap_buffers_succeeds_on_pbuffer() {
    with_egl(|| {
        let (surface, context) = create_context_stack(64, 64);

        surface.make_current(&context.handle()).unwrap();
        surface.clear(0.0, 0.0, 0.0, 1.0).unwrap();
        surface.swap_buffers().unwrap();
    });
}

#[test]
fn surface_dimensions_are_configurable() {
    with_egl(|| {
        for (w, h) in [(320, 240), (1920, 1080), (800, 600)] {
            let (surface, context) = create_context_stack(w, h);
            surface.make_current(&context.handle()).unwrap();
            surface.clear(0.0, 0.0, 0.0, 1.0).unwrap();
            let pixels = surface.read_pixels(0, 0, w, h).unwrap();
            assert_eq!(pixels.len(), (w * h) as usize, "surface {w}x{h} mismatch");
        }
    });
}

#[test]
fn destroy_terminates_cleanly() {
    with_egl(|| {
        // The surface (which owns the display) must be dropped without
        // panicking or leaking the EGL resources, and EGL must still work
        // after a full teardown.
        let (surface, _context) = create_context_stack(64, 64);
        drop(surface);
        let _ = create_context_stack(64, 64);
    });
}
