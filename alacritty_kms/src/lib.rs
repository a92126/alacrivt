//! DRM/KMS backend library for alacritty.
//!
//! This crate provides the low-level display and input abstractions needed to
//! run alacritty on a Linux virtual terminal without X11 or Wayland. It wraps
//! the DRM/KMS kernel subsystem and GBM buffer management into safe, testable
//! Rust types.
//!
//! ## Module overview
//!
//! - [`kms`] — DRM device, connector, CRTC and framebuffer management
//! - [`gbm`] — GBM device and surface for GPU buffer allocation
//! - [`traits`] — Abstract traits for headless testing of KMS logic
//! - [`error`] — Unified error type

pub mod egl;
pub mod error;
pub mod gbm;
pub mod input;
pub mod kms;
pub mod seat;
pub mod traits;
pub mod xkb;

pub use error::{Error, Result};
