//! XKB keymap loading.
//!
//! [`XkbKeymap`] wraps an `xkbcommon::xkb::Keymap` compiled from RMLVO names
//! (rules/model/layout/variant/options). The default configuration matches a
//! standard US PC-105 layout, which is sufficient for a full-screen KMS
//! terminal.

use crate::error::{Error, Result};

use xkbcommon::xkb::{Context, KEYMAP_COMPILE_NO_FLAGS, Keymap};

/// Keymap configuration (RMLVO names).
#[derive(Debug, Clone)]
pub struct XkbKeymapConfig {
    /// XKB rules file (e.g. "evdev").
    pub rules: String,
    /// Keyboard model (e.g. "pc105").
    pub model: String,
    /// Layout (e.g. "us").
    pub layout: String,
    /// Layout variant (e.g. "" for none).
    pub variant: String,
    /// Options (e.g. None for default).
    pub options: Option<String>,
}

impl Default for XkbKeymapConfig {
    fn default() -> Self {
        XkbKeymapConfig {
            rules: "evdev".into(),
            model: "pc105".into(),
            layout: "us".into(),
            variant: String::new(),
            options: None,
        }
    }
}

/// An XKB keymap.
pub struct XkbKeymap {
    /// The underlying keymap (owned).
    keymap: Keymap,
}

impl XkbKeymap {
    /// Compile a keymap from the given RMLVO configuration.
    pub fn new(config: &XkbKeymapConfig) -> Result<Self> {
        let context = Context::new(xkbcommon::xkb::CONTEXT_NO_FLAGS);

        let keymap = Keymap::new_from_names(
            &context,
            &config.rules,
            &config.model,
            &config.layout,
            &config.variant,
            config.options.clone(),
            KEYMAP_COMPILE_NO_FLAGS,
        )
        .ok_or_else(|| Error::XkbInitFailed("failed to compile keymap".into()))?;

        log::info!(
            "Loaded XKB keymap: {}/{} model={} rules={}",
            config.layout,
            config.variant,
            config.model,
            config.rules
        );

        Ok(XkbKeymap { keymap })
    }

    /// Create a keymap with the default configuration (evdev/pc105/us).
    pub fn default_keymap() -> Result<Self> {
        Self::new(&XkbKeymapConfig::default())
    }

    /// Access the underlying keymap.
    pub fn keymap(&self) -> &Keymap {
        &self.keymap
    }
}

impl std::fmt::Debug for XkbKeymap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("XkbKeymap").finish_non_exhaustive()
    }
}
