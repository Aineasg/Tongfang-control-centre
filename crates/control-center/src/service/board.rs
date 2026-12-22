//! The state the service publishes, and a way to wait for it to change.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use crate::messages::{Message, Telemetry};

/// Kept for a window that is not there yet; older ones are dropped.
const MESSAGES_KEPT: usize = 5;

#[derive(Default)]
struct Shared {
    telemetry: Mutex<Telemetry>,
    changes: Mutex<u64>,
    changed: Condvar,
}

#[derive(Clone, Default)]
pub(crate) struct Board {
    shared: Arc<Shared>,
}

/// A poisoned lock only means a panic was caught; the data is still usable.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Board {
    pub(crate) fn lock(&self) -> MutexGuard<'_, Telemetry> {
        locked(&self.shared.telemetry)
    }

    /// Tell every connection that there is something new.
    pub(crate) fn redraw(&self) {
        *locked(&self.shared.changes) += 1;
        self.shared.changed.notify_all();
    }

    pub(crate) fn say(&self, text: impl Into<String>, is_error: bool) {
        let text = text.into();
        if is_error {
            log::warn!("{text}");
        }
        let mut telemetry = self.lock();
        telemetry.messages.push(Message { text, is_error });
        let extra = telemetry.messages.len().saturating_sub(MESSAGES_KEPT);
        telemetry.messages.drain(..extra);
    }

    /// Wait until something was published after `seen`, or for `longest`.
    pub(crate) fn wait_for_change(&self, seen: &mut u64, longest: Duration) {
        let changes = locked(&self.shared.changes);
        let (changes, _) = self
            .shared
            .changed
            .wait_timeout_while(changes, longest, |now| *now == *seen)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *seen = *changes;
    }
}
