// How long a loaded speech model stays in memory after its last use, as the expert setting that
// both the GPU worker pool and the CPU model cache follow. The release timers sleep on this clock,
// so a changed setting wakes them and the new time counts for a model that is already waiting.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

pub(crate) const KEEP_KEY: &str = "whisperKeepMin";

pub(crate) struct KeepClock {
    millis: AtomicU64,
    generation: Mutex<u64>,
    changed: Condvar,
}

impl KeepClock {
    pub(crate) const fn new(keep: Duration) -> Self {
        Self { millis: AtomicU64::new(keep.as_millis() as u64), generation: Mutex::new(0), changed: Condvar::new() }
    }

    pub(crate) fn keep(&self) -> Duration {
        Duration::from_millis(self.millis.load(Ordering::Relaxed))
    }

    // The counter a timer reads before it works out how long to sleep.
    pub(crate) fn generation(&self) -> u64 {
        *self.generation.lock().unwrap_or_else(|e| e.into_inner())
    }

    // Sets the time; true when it differs from the one in force, which also wakes every sleeping timer.
    pub(crate) fn set(&self, keep: Duration) -> bool {
        let new = keep.as_millis() as u64;
        if self.millis.swap(new, Ordering::Relaxed) == new {
            return false;
        }
        *self.generation.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.changed.notify_all();
        true
    }

    // Sleeps up to `max`, or until the time was changed after `seen` was read.
    pub(crate) fn nap(&self, max: Duration, seen: u64) {
        let guard = self.generation.lock().unwrap_or_else(|e| e.into_inner());
        let _ = self.changed.wait_timeout_while(guard, max, |g| *g == seen);
    }
}

pub(crate) static CLOCK: KeepClock = KeepClock::new(Duration::from_secs(60 * 60));

// The stored minutes of a settings snapshot as a duration.
pub(crate) fn keep_of(settings: &crate::Settings) -> Duration {
    let minutes = crate::ui_value(settings, KEEP_KEY);
    Duration::from_secs((minutes * 60.0).round() as u64)
}

// Called wherever settings were just written or loaded.
pub(crate) fn sync_from(settings: &crate::Settings) {
    CLOCK.set(keep_of(settings));
}
