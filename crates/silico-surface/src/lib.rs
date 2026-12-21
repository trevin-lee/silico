//! The viewport's view in the GPUI window on macOS (docs/design/gpui-port.md, section 3): an
//! `NSView` hosting a `CAMetalLayer`, which GPUI shows as a native view (`gpui::NativeView`,
//! composited beneath the window's GPUI content, so elements painted after it cover it) and
//! which the viewport's own wgpu device draws into as a surface. GPUI decides the view's
//! frame, whether it's hidden, and its order; the viewport decides the layer's scale and its
//! drawable's size, which GPUI leaves alone. The view takes no mouse and no keys of its own:
//! the viewport covers it with a GPUI element that takes them.
//!
//! An FFI crate: `unsafe` is permitted here and nowhere else (ARCHITECTURE.md, invariant 8),
//! for AppKit's and QuartzCore's calls, GPUI's attachment of a native view, and wgpu's surface
//! on a layer. Elsewhere than macOS it's empty: GPUI shows native views on macOS alone.

// FFI crate: `unsafe` is permitted here and nowhere else (see ARCHITECTURE.md).
#![allow(unsafe_code)]

use std::fmt;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::MetalView;

/// Why the view couldn't be made, shown, or drawn into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SurfaceError {
    /// AppKit's views are made on the main thread alone, and this wasn't it.
    NotMainThread,
    /// The view is already in the window: one view is shown once.
    Attached,
    /// GPUI couldn't show the view, with its reason.
    Attach(String),
    /// wgpu couldn't make a surface on the layer, with its reason.
    Surface(String),
}

impl fmt::Display for SurfaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SurfaceError::NotMainThread => write!(
                f,
                "the viewport's view can only be made on the main thread, which AppKit's views are made on"
            ),
            SurfaceError::Attached => {
                write!(f, "the viewport's view is already shown in the window")
            }
            SurfaceError::Attach(why) => {
                write!(f, "the window can't show the viewport's view: {why}")
            }
            SurfaceError::Surface(why) => {
                write!(f, "the viewport's view can't be drawn into: {why}")
            }
        }
    }
}

impl std::error::Error for SurfaceError {}
