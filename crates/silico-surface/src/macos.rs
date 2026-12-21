//! The view and its layer, on macOS.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::NonNull;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::NSView;
use objc2_quartz_core::{CAMetalLayer, kCAGravityTopLeft};

use crate::SurfaceError;

/// An `NSView` hosting a `CAMetalLayer`: the viewport's place in the window, which GPUI
/// shows ([`MetalView::attach`]) and the viewport draws into ([`MetalView::surface`]). Made
/// and used on the main thread alone: it's neither `Send` nor `Sync`.
pub struct MetalView {
    view: Retained<NSView>,
    layer: Retained<CAMetalLayer>,
    attached: Cell<bool>,
    scale: Cell<f64>,
    /// Whether a surface has been made on the layer ([`MetalView::surface`]).
    surfaced: Cell<bool>,
}

impl MetalView {
    /// A view hosting a new layer: opaque, its drawable kept at the top left while the view
    /// is a size the drawable isn't yet (GPUI's frame moves ahead of the viewport's next
    /// drawable as the window is resized), never stretched to it. On the main thread alone.
    pub fn new() -> Result<MetalView, SurfaceError> {
        let main = MainThreadMarker::new().ok_or(SurfaceError::NotMainThread)?;
        let layer = CAMetalLayer::new();
        layer.setOpaque(true);
        layer.setNeedsDisplayOnBoundsChange(false);
        // SAFETY: one of QuartzCore's constants, alive as long as the process.
        layer.setContentsGravity(unsafe { kCAGravityTopLeft });
        let view = NSView::new(main);
        // Its layer set before it wants one: a layer-hosting view, whose layer is ours, kept
        // at the view's bounds by AppKit.
        view.setLayer(Some(&layer));
        view.setWantsLayer(true);
        tracing::debug!("the viewport's view made");
        let scale = Cell::new(layer.contentsScale());
        Ok(MetalView {
            view,
            layer,
            attached: Cell::new(false),
            scale,
            surfaced: Cell::new(false),
        })
    }

    /// The view shown in `window`, as GPUI's native view: from now on GPUI decides its
    /// frame, whether it's hidden, and its order, until the handle's last clone is dropped.
    /// Once alone: a second attachment is refused.
    pub fn attach(
        &self,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> Result<gpui::NativeView, SurfaceError> {
        if self.attached.get() {
            return Err(SurfaceError::Attached);
        }
        // SAFETY: `view` is a live NSView, retained by `self`, made by `new` in no view
        // hierarchy and attached nowhere before (the check above); nothing here sets its
        // frame, hides it, orders it, or moves it to another superview afterwards.
        let shown = unsafe { gpui::NativeView::new(NonNull::from(&*self.view).cast(), window, cx) }
            .map_err(|e| SurfaceError::Attach(format!("{e:#}")))?;
        self.attached.set(true);
        Ok(shown)
    }

    /// The layer's pixels per point: its drawable shown at `scale` pixels to the view's
    /// point (the window's backing scale, or another for a screenshot's 1x), which GPUI
    /// doesn't set. A scale not finite or not above 0 is left out.
    pub fn set_scale(&self, scale: f64) {
        if scale.is_finite() && scale > 0.0 && scale != self.scale.get() {
            self.layer.setContentsScale(scale);
            self.scale.set(scale);
        }
    }

    /// The layer's pixels per point, as the layer has it.
    pub fn scale(&self) -> f64 {
        self.layer.contentsScale()
    }

    /// A wgpu surface on the layer, of `instance` (a Metal one). The surface holds the layer
    /// itself, so it may outlive the view.
    pub fn surface(
        &self,
        instance: &wgpu::Instance,
    ) -> Result<wgpu::Surface<'static>, SurfaceError> {
        let layer: *mut c_void = Retained::as_ptr(&self.layer).cast_mut().cast();
        // SAFETY: `layer` is a live CAMetalLayer, retained by `self` for this call; wgpu's
        // Metal surface retains it again for its own life (wgpu-hal's `Surface::from_layer`).
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer))
        }
        .map_err(|e| SurfaceError::Surface(e.to_string()))?;
        self.surfaced.set(true);
        Ok(surface)
    }

    /// Whether a surface has been made on the layer: the view is one frames are drawn into.
    pub fn surfaced(&self) -> bool {
        self.surfaced.get()
    }

    /// Whether the view is seen: in a view of the window's, and neither it nor a view it's
    /// in hidden (GPUI hides the view's container while the view isn't painted).
    pub fn visible(&self) -> bool {
        // SAFETY: the view is live, retained by `self`, and on the main thread (an NSView's
        // methods are called there alone); its superview is only looked at, not kept.
        let placed = unsafe { self.view.superview() }.is_some();
        placed && !self.view.isHiddenOrHasHiddenAncestor()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_is_refused_off_the_main_thread() {
        // The test harness runs each test on a thread of its own, never the main one.
        assert!(matches!(MetalView::new(), Err(SurfaceError::NotMainThread)));
    }
}
