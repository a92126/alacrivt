use log::{debug, warn};
use winit::raw_window_handle::RawDisplayHandle;

use alacritty_terminal::term::ClipboardType;

#[cfg(any(feature = "x11", target_os = "macos", windows))]
use copypasta::ClipboardContext;
use copypasta::ClipboardProvider;
use copypasta::nop_clipboard::NopClipboardContext;
#[cfg(all(feature = "wayland", not(any(target_os = "macos", windows))))]
use copypasta::wayland_clipboard;
#[cfg(all(feature = "x11", not(any(target_os = "macos", windows))))]
use copypasta::x11_clipboard::{Primary as X11SelectionClipboard, X11ClipboardContext};

pub struct Clipboard {
    clipboard: Box<dyn ClipboardProvider>,
    selection: Option<Box<dyn ClipboardProvider>>,
}

impl Clipboard {
    pub unsafe fn new(display: RawDisplayHandle) -> Self {
        match display {
            #[cfg(all(feature = "wayland", not(any(target_os = "macos", windows))))]
            RawDisplayHandle::Wayland(display) => {
                let (selection, clipboard) = unsafe {
                    wayland_clipboard::create_clipboards_from_external(display.display.as_ptr())
                };
                Self { clipboard: Box::new(clipboard), selection: Some(Box::new(selection)) }
            },
            _ => Self::default(),
        }
    }

    /// Used for tests, to handle missing clipboard provider when built without the `x11`
    /// feature, and as default clipboard value.
    pub fn new_nop() -> Self {
        Self { clipboard: Box::new(NopClipboardContext::new().unwrap()), selection: None }
    }
}

impl Default for Clipboard {
    fn default() -> Self {
        #[cfg(any(target_os = "macos", windows))]
        return Self { clipboard: Box::new(ClipboardContext::new().unwrap()), selection: None };

        #[cfg(all(feature = "x11", not(any(target_os = "macos", windows))))]
        return Self {
            clipboard: Box::new(ClipboardContext::new().unwrap()),
            selection: Some(Box::new(X11ClipboardContext::<X11SelectionClipboard>::new().unwrap())),
        };

        // KMS has no external clipboard service; use an in-memory provider so
        // copy/paste works in a standalone console.
        #[cfg(all(feature = "drm", not(any(feature = "x11", target_os = "macos", windows))))]
        return Self { clipboard: Box::new(MemoryClipboardContext::default()), selection: None };

        #[cfg(not(any(feature = "drm", feature = "x11", target_os = "macos", windows)))]
        return Self::new_nop();
    }
}

impl Clipboard {
    pub fn store(&mut self, ty: ClipboardType, text: impl Into<String>) {
        let clipboard = match (ty, &mut self.selection) {
            (ClipboardType::Selection, Some(provider)) => provider,
            // With no PRIMARY-selection provider (e.g. KMS) the selection
            // falls back to the clipboard slot, so vi-mode selection copies
            // are still pasteable via `Ctrl+Shift+V`.
            _ => &mut self.clipboard,
        };

        let text = text.into();
        clipboard.set_contents(text).unwrap_or_else(|err| {
            warn!("Unable to store text in clipboard: {err}");
        });
    }

    pub fn load(&mut self, ty: ClipboardType) -> String {
        let clipboard = match (ty, &mut self.selection) {
            (ClipboardType::Selection, Some(provider)) => provider,
            _ => &mut self.clipboard,
        };

        match clipboard.get_contents() {
            Err(err) => {
                debug!("Unable to load text from clipboard: {err}");
                String::new()
            },
            Ok(text) => text,
        }
    }
}

/// A minimal in-memory clipboard used by the KMS backend.
///
/// KMS has no window system, so there is no external clipboard service to
/// talk to. This provider keeps a single string in memory, making `Copy` /
/// `Paste` (and vi-mode selection copies) functional in a standalone
/// console environment. `ClipboardType::Selection` falls back to the same
/// slot (see [`Clipboard::store`]/[`Clipboard::load`]).
#[cfg(feature = "drm")]
#[derive(Debug, Default)]
pub struct MemoryClipboardContext {
    contents: String,
}

#[cfg(feature = "drm")]
impl ClipboardProvider for MemoryClipboardContext {
    fn get_contents(
        &mut self,
    ) -> std::result::Result<String, Box<dyn std::error::Error + Send + Sync>> {
        Ok(self.contents.clone())
    }

    fn set_contents(
        &mut self,
        contents: String,
    ) -> std::result::Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.contents = contents;
        Ok(())
    }
}

#[cfg(all(feature = "drm", test))]
mod tests {
    use super::*;

    #[test]
    fn empty_by_default() {
        let mut clipboard = MemoryClipboardContext::default();
        assert_eq!(clipboard.get_contents().unwrap(), "");
    }

    #[test]
    fn set_and_get_roundtrip() {
        let mut clipboard = MemoryClipboardContext::default();
        clipboard.set_contents("hello".into()).unwrap();
        assert_eq!(clipboard.get_contents().unwrap(), "hello");
    }

    #[test]
    fn set_overwrites() {
        let mut clipboard = MemoryClipboardContext::default();
        clipboard.set_contents("first".into()).unwrap();
        clipboard.set_contents("second".into()).unwrap();
        assert_eq!(clipboard.get_contents().unwrap(), "second");
    }

    #[test]
    fn unicode_content() {
        let mut clipboard = MemoryClipboardContext::default();
        let text = "中文テスト😀".to_string();
        clipboard.set_contents(text.clone()).unwrap();
        assert_eq!(clipboard.get_contents().unwrap(), text);
    }
}
