//! Who to ask for a frame when something changes off the UI thread: what the app gave to be
//! called ([`Wake::set`]), once it has. Shared with the threads that keep the app's own files
//! (`crate::pane_widths`), and the egui app's that keep its recent documents, warm the
//! workers, and make Select Other's boxes; none knows either toolkit.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use silico_core::disk::DISK_CHECK_INTERVAL;

/// How long past [`DISK_CHECK_INTERVAL`] the idle frame comes: a comparison is due once the
/// last one ended a whole interval ago, so a frame exactly an interval after the one that
/// started it would come a little early, and the next comparison a whole interval late
/// (#267's idle cadence). This much covers a comparison's own read on any likely file.
pub const IDLE_MARGIN: Duration = Duration::from_millis(100);

/// The delay of the frame the app asks for when nothing it waits on has answered: one each
/// [`DISK_CHECK_INTERVAL`], whose `status` starts the next comparison (docs/design/m5.0-app.md, section 3, *Idle*).
pub const IDLE_FRAME: Duration = DISK_CHECK_INTERVAL.saturating_add(IDLE_MARGIN);

/// What asks the app for a frame, once given; something told before then is seen by the frame
/// the app draws as it gives it.
#[derive(Clone, Default)]
pub struct Wake(Arc<Mutex<Option<Waker>>>);

type Waker = Arc<dyn Fn() + Send + Sync>;

impl Wake {
    /// `waker` called from now on.
    pub fn set(&self, waker: impl Fn() + Send + Sync + 'static) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(waker));
    }

    /// A frame asked for, if the app has given what asks: called with no lock held, so what
    /// it runs may set another.
    pub fn wake(&self) {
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
