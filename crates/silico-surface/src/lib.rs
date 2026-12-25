//! The viewport's view in the GPUI window on macOS (docs/design/gpui-port.md, section 3): an
//! `NSView` hosting a `CAMetalLayer`, which GPUI shows as a native view (`gpui::NativeView`,
//! composited beneath the window's GPUI content, so elements painted after it cover it) and
//! which the viewport's own wgpu device draws into as a surface. GPUI decides the view's
//! frame, whether it's hidden, and its order; the viewport decides the layer's scale and its
//! drawable's size, which GPUI leaves alone. The view takes no mouse and no keys of its own:
//! the viewport covers it with a GPUI element that takes them.
//!
//! And the quits macOS asks for, asked about before they end the app ([`QuitRequests`]), which
//! neither GPUI does nor winit, the egui app's: all that app takes of this crate, the view
//! being the feature `view`'s.
//!
//! An FFI crate, where `unsafe` is permitted (ARCHITECTURE.md, invariant 8, which names it),
//! for AppKit's, QuartzCore's, and the Objective-C runtime's calls, GPUI's attachment of a
//! native view, and wgpu's surface on a layer. Elsewhere than macOS it holds only its errors:
//! GPUI shows native views, and macOS asks its apps to quit, on macOS alone.

// FFI crate: `unsafe` is permitted here (ARCHITECTURE.md, invariant 8).
#![allow(unsafe_code)]

use std::ffi::CStr;
use std::fmt;

#[cfg(all(target_os = "macos", feature = "view"))]
mod macos;
#[cfg(all(target_os = "macos", feature = "view"))]
pub use macos::MetalView;
#[cfg(target_os = "macos")]
mod quit;
#[cfg(target_os = "macos")]
pub use quit::{QuitRequests, unhide};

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

/// Why the quits macOS asks for can't be caught: it then ends the app without asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuitError {
    /// AppKit asks on the main thread alone, and this wasn't it.
    NotMainThread,
    /// The app has no delegate class of this name, the one it was looked for by.
    NoDelegate(&'static CStr),
    /// The app's delegate answers them itself, or they're caught already.
    Answered,
}

impl fmt::Display for QuitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QuitError::NotMainThread => write!(
                f,
                "the quits macOS asks for can only be caught on the main thread, which AppKit asks on"
            ),
            QuitError::NoDelegate(name) => write!(
                f,
                "the quits macOS asks for can't be caught: the app has no delegate class named {}",
                name.to_string_lossy()
            ),
            QuitError::Answered => write!(
                f,
                "the quits macOS asks for can't be caught: the app's delegate answers them already"
            ),
        }
    }
}

impl std::error::Error for QuitError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_quits_cant_be_caught_is_said() {
        for (error, said) in [
            (
                QuitError::NotMainThread,
                "the quits macOS asks for can only be caught on the main thread, which AppKit asks on",
            ),
            (
                QuitError::NoDelegate(c"SomeDelegate"),
                "the quits macOS asks for can't be caught: the app has no delegate class named SomeDelegate",
            ),
            (
                QuitError::Answered,
                "the quits macOS asks for can't be caught: the app's delegate answers them already",
            ),
        ] {
            assert_eq!(error.to_string(), said);
        }
    }
}
