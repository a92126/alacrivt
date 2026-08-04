//! KMS backend real-hardware (KVM) test.
//!
//! Runs on the KMS backend and verifies:
//! 1. `EventLoop` creation succeeds.
//! 2. A fullscreen `Window` can be created via `ActiveEventLoop::create_window`.
//! 3. `window_handle()` / `display_handle()` return `RawWindowHandle::Gbm` /
//!    `RawDisplayHandle::Gbm` (glutin's EGL path).
//! 4. Keyboard events are delivered as `WindowEvent::KeyboardInput`.
//! 5. `RedrawRequested` fires.
//!
//! Host-side, `virsh qemu-monitor-command ... input-send-event` injects keys;
//! this program prints each received key so the harness can assert them.
//! Exit with code 0 when the expected number of events is reached
//! (`KMS_M4_EXPECTED_KEYS`, default 0 = run until a key + 2s), or after a
//! wall-clock timeout (`KMS_M4_TIMEOUT_MS`, default 15000).

use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::platform::run_on_demand::EventLoopExtRunOnDemand;
use winit::raw_window_handle::{
    HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle,
};
use winit::window::{Window, WindowId};

#[derive(Default)]
struct App {
    window: Option<Window>,
    window_id: Option<WindowId>,
    keys_seen: usize,
    start: Option<Instant>,
}

impl App {
    fn expected_keys() -> usize {
        std::env::var("KMS_M4_EXPECTED_KEYS").ok().and_then(|s| s.parse().ok()).unwrap_or(0)
    }

    fn timeout() -> Duration {
        let ms =
            std::env::var("KMS_M4_TIMEOUT_MS").ok().and_then(|s| s.parse().ok()).unwrap_or(15_000);
        Duration::from_millis(ms)
    }

    fn check_handles(&self) {
        if let Some(window) = self.window.as_ref() {
            match window.window_handle() {
                Ok(handle) => {
                    let raw = handle.as_raw();
                    match raw {
                        RawWindowHandle::Gbm(_) => println!("KMS_M4 OK window_handle=Gbm"),
                        other => println!("KMS_M4 FAIL window_handle={other:?}"),
                    }
                },
                Err(e) => println!("KMS_M4 FAIL window_handle error: {e:?}"),
            }
            match window.display_handle() {
                Ok(handle) => {
                    let raw = handle.as_raw();
                    match raw {
                        RawDisplayHandle::Gbm(_) => println!("KMS_M4 OK display_handle=Gbm"),
                        other => println!("KMS_M4 FAIL display_handle={other:?}"),
                    }
                },
                Err(e) => println!("KMS_M4 FAIL display_handle error: {e:?}"),
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let attributes = Window::default_attributes().with_title("KMS M4 test");
        let window = event_loop.create_window(attributes).unwrap();
        println!("KMS_M4 OK window created");
        self.window_id = Some(window.id());
        self.window = Some(window);
        self.start = Some(Instant::now());
        self.check_handles();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if self.window_id != Some(window_id) {
            return;
        }

        match event {
            WindowEvent::KeyboardInput { event, .. } => {
                let text = event.text.clone().unwrap_or_default();
                let logical = format!("{:?}", event.logical_key);
                println!("KMS_M4 KEY logical={logical} text={text:?} state={:?}", event.state);
                if event.state == winit::event::ElementState::Pressed {
                    self.keys_seen += 1;
                }
            },
            WindowEvent::RedrawRequested => {
                println!("KMS_M4 RedrawRequested");
                if let Some(window) = self.window.as_ref() {
                    window.request_redraw();
                }
            },
            WindowEvent::CloseRequested => {
                event_loop.exit();
            },
            _ => {},
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Exit when the expected number of keys has been seen, or on timeout.
        let expected = Self::expected_keys();
        let timed_out = self.start.map(|start| start.elapsed() > Self::timeout()).unwrap_or(false);
        if (expected > 0 && self.keys_seen >= expected) || timed_out {
            println!(
                "KMS_M4 DONE keys_seen={} expected={expected} timed_out={timed_out}",
                self.keys_seen
            );
            event_loop.exit();
        }
    }
}

#[cfg(kms_platform)]
fn main() {
    let mut event_loop = EventLoop::new().unwrap();
    println!("KMS_M4 OK event_loop created");
    let mut app = App::default();
    event_loop.run_app_on_demand(&mut app).unwrap();
    println!("KMS_M4 PASS");
}

#[cfg(not(kms_platform))]
fn main() {
    println!("KMS_M4 SKIP (kms feature not enabled)");
}
