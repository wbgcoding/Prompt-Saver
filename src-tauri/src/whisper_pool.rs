// One idle speech worker kept for a while after a dictation session, so the next session within
// the keep time starts without loading the model again. Generic over the worker and the key it
// was built for, so the timing and replacement rules run in unit tests with a stand-in.
use crate::whisper_engine::Sweep;
use std::sync::Mutex;
use crate::whisper_keep::KeepClock;
use std::time::{Duration, Instant};

struct Held<K, W> {
    key: K,
    worker: W,
    idle_since: Instant,
}

struct PoolState<K, W> {
    held: Option<Held<K, W>>,
    // A release timer is already waiting, so no second one is started.
    sweeper: bool,
}

pub(crate) struct WorkerPool<K, W> {
    inner: Mutex<PoolState<K, W>>,
}

impl<K, W> WorkerPool<K, W> {
    pub(crate) const fn new() -> Self {
        Self { inner: Mutex::new(PoolState { held: None, sweeper: false }) }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, PoolState<K, W>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    // The idle worker built for `key`; one built for anything else stays where it is.
    pub(crate) fn take(&self, key: &K) -> Option<W>
    where
        K: PartialEq,
    {
        let mut s = self.state();
        if s.held.as_ref().is_some_and(|h| h.key == *key) {
            s.held.take().map(|h| h.worker)
        } else {
            None
        }
    }

    // The session is over and its worker is still good: it waits here. True when the caller has
    // to start the release timer.
    #[cfg(test)]
    pub(crate) fn put(&self, key: K, worker: W, now: Instant) -> bool {
        self.put_while(key, worker, now, || true)
    }

    // As `put`, but `wanted` is asked under the pool lock and says whether the worker still fits
    // the settings; when it does not, the worker is freed at once and nothing is kept. A writer
    // that changes the answer first and then calls `remove_if` cannot miss a worker that is being
    // put in at the same moment.
    pub(crate) fn put_while(&self, key: K, worker: W, now: Instant, wanted: impl FnOnce() -> bool) -> bool {
        let (replaced, start_timer) = {
            let mut s = self.state();
            if !wanted() {
                drop(s);
                drop(worker);
                return false;
            }
            let replaced = s.held.replace(Held { key, worker, idle_since: now });
            let start_timer = !s.sweeper;
            s.sweeper = true;
            (replaced, start_timer)
        };
        drop(replaced);
        start_timer
    }

    // The release timer's check: frees the worker once it has been idle for `keep`.
    pub(crate) fn sweep(&self, now: Instant, keep: Duration) -> Sweep {
        let mut expired = None;
        let result = {
            let mut s = self.state();
            match s.held.as_ref().map(|h| now.saturating_duration_since(h.idle_since)) {
                None => {
                    s.sweeper = false;
                    Sweep::Done
                }
                Some(idle) if crate::whisper_audio::model_expired(idle, keep) => {
                    expired = s.held.take();
                    s.sweeper = false;
                    Sweep::Done
                }
                Some(idle) => Sweep::Wait(keep - idle),
            }
        };
        drop(expired);
        result
    }

    // Frees the idle worker when `matches` says its key is one to drop; true when one went.
    pub(crate) fn remove_if(&self, matches: impl Fn(&K) -> bool) -> bool {
        let removed = {
            let mut s = self.state();
            if s.held.as_ref().is_some_and(|h| matches(&h.key)) {
                s.held.take()
            } else {
                None
            }
        };
        removed.is_some()
    }

    // The key of the idle worker, for the window that shows what is loaded.
    pub(crate) fn held_key(&self) -> Option<K>
    where
        K: Clone,
    {
        self.state().held.as_ref().map(|h| h.key.clone())
    }
}

impl<K: Send + 'static, W: Send + 'static> WorkerPool<K, W> {
    // Starts the timer that frees the worker once it has been idle for the clock's keep time; a
    // changed keep time wakes the timer, so it counts for a worker that is already waiting. A
    // refused thread frees the worker at once instead of leaving one nothing would ever release.
    pub(crate) fn spawn_sweeper(&'static self, clock: &'static KeepClock) {
        let spawned = std::thread::Builder::new().name("whisper-pool-release".into()).spawn(move || {
            let mut seen = clock.generation();
            let mut wait = clock.keep();
            loop {
                clock.nap(wait, seen);
                seen = clock.generation();
                match self.sweep(Instant::now(), clock.keep()) {
                    Sweep::Done => break,
                    Sweep::Wait(d) => wait = d,
                }
            }
        });
        if spawned.is_err() {
            self.remove_if(|_| true);
            self.state().sweeper = false;
        }
    }
}
