//! The quits macOS asks for (the Dock's Quit, a logout, a restart), asked about before they
//! end the app. Each reaches AppKit's `terminate:`, which asks the app's delegate whether to
//! (`applicationShouldTerminate:`), and ends the app if the delegate has no such method.
//! GPUI's has none (gpui 0.3.0, and its main branch as of 2026-12-24), and its own
//! `App::on_app_quit` runs too late to refuse; nor has winit's (0.30.13), the egui app's. So
//! the method is added to the delegate's class here; it goes once GPUI has a quit that can be
//! refused, and the egui app has been removed.

use std::cell::RefCell;
use std::ffi::CStr;
use std::marker::PhantomData;
use std::ptr;
use std::rc::Rc;

use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, ffi, sel};
use objc2_app_kit::NSApplication;

use crate::QuitError;

/// `NSApplicationTerminateReply`'s `NSTerminateCancel`, an `NSUInteger`.
const CANCEL: usize = 0;
/// `NSApplicationTerminateReply`'s `NSTerminateNow`.
const NOW: usize = 1;

/// Whether the app may end now.
type MayEnd = Rc<dyn Fn() -> bool>;

thread_local! {
    /// What's asked before the app ends: the main thread's, where AppKit asks its delegate.
    static MAY_END: RefCell<Option<MayEnd>> = const { RefCell::new(None) };
}

/// The quits macOS asks for, caught: each asks [`ask`](Self::ask)'s `may_end`, and is allowed
/// till it's given. On the main thread alone: neither `Send` nor `Sync`.
pub struct QuitRequests {
    _main_thread: PhantomData<*const ()>,
}

impl QuitRequests {
    /// Catches them from now on: once, on the main thread, before GPUI's app runs, which gives
    /// AppKit its delegate. An error where GPUI's delegate isn't the class this knows, or
    /// answers `applicationShouldTerminate:` itself, as a later GPUI's may.
    pub fn catch() -> Result<QuitRequests, QuitError> {
        QuitRequests::catch_in(c"GPUIApplicationDelegate")
    }

    /// [`catch`](Self::catch), for an app whose delegate's class is named `delegate`, which
    /// has to be there already: winit makes its own as it makes its event loop.
    pub fn catch_in(delegate: &'static CStr) -> Result<QuitRequests, QuitError> {
        MainThreadMarker::new().ok_or(QuitError::NotMainThread)?;
        let class = AnyClass::get(delegate).ok_or(QuitError::NoDelegate(delegate))?;
        let method: extern "C-unwind" fn(*const AnyObject, Sel, *const AnyObject) -> usize =
            should_terminate;
        // SAFETY: a function's pointer as the untyped one the runtime takes, which calls it by
        // the type encoding below, never as `Imp`.
        let method = unsafe {
            std::mem::transmute::<
                extern "C-unwind" fn(*const AnyObject, Sel, *const AnyObject) -> usize,
                Imp,
            >(method)
        };
        // SAFETY: `class` is a registered class, which the runtime lets gain methods at any
        // time, under a lock of its own (the pointer is mutable in C's declaration alone).
        // The encoding is `should_terminate`'s, and what AppKit calls the method as: an
        // `NSUInteger` ("Q", a 64-bit Mac's), of the receiver ("@"), the selector (":"), and the
        // `NSApplication` ("@"). It adds the method only if the class has none of its own.
        let added = unsafe {
            ffi::class_addMethod(
                ptr::from_ref(class).cast_mut(),
                sel!(applicationShouldTerminate:),
                method,
                c"Q@:@".as_ptr(),
            )
        };
        if !added.as_bool() {
            return Err(QuitError::Answered);
        }
        Ok(QuitRequests {
            _main_thread: PhantomData,
        })
    }

    /// Has each ask `may_end` whether the app may end now. If not, it goes on, and a logout or
    /// a restart is called off, as other apps with unsaved documents do. Asked on the main
    /// thread, from AppKit's run loop, once for each quit, GPUI's own among them (`App::quit`,
    /// which is a `terminate:` too).
    pub fn ask(&self, may_end: impl Fn() -> bool + 'static) {
        MAY_END.set(Some(Rc::new(may_end)));
    }
}

/// Shows the app again if the person has hidden it, and brings it forward, for a question it's
/// about to ask: winit leaves a hidden app hidden. Nothing off the main thread.
pub fn unhide() {
    if let Some(main_thread) = MainThreadMarker::new() {
        NSApplication::sharedApplication(main_thread).unhide(None);
    }
}

/// `applicationShouldTerminate:`, as the app's delegate now answers it.
extern "C-unwind" fn should_terminate(_: *const AnyObject, _: Sel, _: *const AnyObject) -> usize {
    // Its own clone, so nothing is borrowed while it's asked.
    let may_end = MAY_END.with_borrow(Option::clone);
    let now = may_end.is_none_or(|may_end| may_end());
    tracing::debug!(now, "macOS asked the app to quit");
    if now { NOW } else { CANCEL }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quits_are_caught_on_the_main_thread_alone() {
        // The test harness runs each test on a thread of its own, never the main one.
        assert!(matches!(
            QuitRequests::catch(),
            Err(QuitError::NotMainThread)
        ));
    }
}
