//! Who to ask for a frame when something changes off the UI thread: what the app gave to be
//! called ([`Wake::set`]), once it has. Shared with the threads that keep the app's own files
//! (`crate::pane_widths`), which know neither toolkit.

use std::sync::{Arc, Mutex, PoisonError};

/// What asks the app for a frame, once given; something told before then is seen by the frame
/// the app draws as it gives it.
#[derive(Clone, Default)]
pub(crate) struct Wake(Arc<Mutex<Option<Waker>>>);

type Waker = Arc<dyn Fn() + Send + Sync>;

impl Wake {
    /// `waker` called from now on.
    pub(crate) fn set(&self, waker: impl Fn() + Send + Sync + 'static) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(waker));
    }

    /// A frame asked for, if the app has given what asks: called with no lock held, so what
    /// it runs may set another.
    pub(crate) fn wake(&self) {
        let waker = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(waker) = waker {
            waker();
        }
    }
}
