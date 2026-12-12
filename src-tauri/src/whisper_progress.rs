// Progress of a local speech model load, shown in the window as "Loading speech model: 42 %".
//
// The native loader has no progress callback, but it reads the model file front to back and
// uploads each tensor right after reading it, so the bytes the loading process has read are the
// progress. Windows counts them per process (ReadTransferCount). Hashing the file before the
// first use reports its own bytes. This module turns both into one monotonic percent and throttles
// the `voice-loading` events; a model that is already in memory emits nothing.
use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};

// A load that is over sooner than this shows nothing, so a warm start does not flicker.
pub(crate) const FIRST_EVENT_DELAY: Duration = Duration::from_millis(250);
// The shortest time between two events.
pub(crate) const EVENT_GAP: Duration = Duration::from_millis(100);

// The long stages of a load. The first one only runs when the file was not hashed yet in this
// run of the app; the last one is the first trial pass that builds the graphics pipelines.
#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub(crate) enum LoadStage {
    Verify,
    Load,
    Warm,
}

// Payload of the `voice-loading` event; matched in the window to its session like every voice event.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct VoiceLoadingEvent {
    pub(crate) id: u64,
    pub(crate) token: u64,
    pub(crate) stage: LoadStage,
    pub(crate) pct: u8,
}

// Share of the bar each part takes. Hashing runs at about twice the speed of loading, and a few
// percent stay for starting the loader. The rest, a fifth of the bar, is the trial pass.
const START_SHARE: f64 = 3.0;
const VERIFY_SHARE: f64 = 22.0;
const LOAD_SHARE_VERIFIED: f64 = 54.0;
const LOAD_SHARE_PLAIN: f64 = 76.0;
// Never 100 before the engine is usable; the final event says so.
const PCT_BEFORE_DONE: f64 = 99.0;
// The trial pass starts above where the load stage tops out (about 79) and takes the rest.
const WARM_FROM: f64 = 80.0;
// Seconds after which the trial pass counts as about two thirds done. Its length is not known in
// advance: a few tenths of a second with the graphics driver's pipeline cache filled, but on the
// first use of a large model the driver builds the pipelines and that takes 20 s and more. The
// bar creeps on slowly enough to keep moving that long instead of parking at the end.
const WARM_TYPICAL_SECS: f64 = 8.0;

// Overall percent of a load: `frac` is how far the given stage is (0.0 to 1.0); `verified` says
// whether the hash stage ran in this load (then it takes its share of the bar).
pub(crate) fn load_pct(stage: LoadStage, verified: bool, frac: f64) -> u8 {
    let frac = if frac.is_finite() { frac.clamp(0.0, 1.0) } else { 0.0 };
    let pct = match stage {
        LoadStage::Verify => VERIFY_SHARE * frac,
        LoadStage::Load if verified => START_SHARE + VERIFY_SHARE + LOAD_SHARE_VERIFIED * frac.min(0.99),
        LoadStage::Load => START_SHARE + LOAD_SHARE_PLAIN * frac.min(0.99),
        LoadStage::Warm => WARM_FROM + (PCT_BEFORE_DONE - WARM_FROM) * frac.min(0.99),
    };
    pct.min(PCT_BEFORE_DONE) as u8
}

// Decides which percent values become events: none in the first moments, never a lower value than
// before, nothing that adds no information, at most one per gap.
pub(crate) struct Gate {
    started: Instant,
    delay: Duration,
    gap: Duration,
    best: u8,
    last: Option<(Instant, LoadStage, u8)>,
}

impl Gate {
    pub(crate) fn new(now: Instant, delay: Duration, gap: Duration) -> Self {
        Self { started: now, delay, gap, best: 0, last: None }
    }

    pub(crate) fn accept(&mut self, now: Instant, stage: LoadStage, pct: u8) -> Option<u8> {
        self.best = self.best.max(pct);
        let pct = self.best;
        if now.duration_since(self.started) < self.delay {
            return None;
        }
        if let Some((at, last_stage, last_pct)) = self.last {
            if stage == last_stage && pct <= last_pct {
                return None;
            }
            if now.duration_since(at) < self.gap {
                return None;
            }
        }
        self.last = Some((now, stage, pct));
        Some(pct)
    }

    fn shown(&self) -> bool {
        self.last.is_some()
    }
}

type Sink = Box<dyn Fn(LoadStage, u8) + Send + Sync>;

struct Inner {
    gate: Gate,
    // The hash stage reported progress: the load stage then starts at its share.
    verified: bool,
    // A load inside this process: (bytes read when it began, file size).
    own_load: Option<(u64, u64)>,
}

// Shared by the session thread and the thread that loads the model.
pub(crate) struct LoadReporter {
    sink: Sink,
    inner: Mutex<Inner>,
}

impl LoadReporter {
    pub(crate) fn new(sink: impl Fn(LoadStage, u8) + Send + Sync + 'static) -> Self {
        Self::timed(sink, FIRST_EVENT_DELAY, EVENT_GAP)
    }

    pub(crate) fn timed(sink: impl Fn(LoadStage, u8) + Send + Sync + 'static, delay: Duration, gap: Duration) -> Self {
        Self {
            sink: Box::new(sink),
            inner: Mutex::new(Inner { gate: Gate::new(Instant::now(), delay, gap), verified: false, own_load: None }),
        }
    }

    fn report(&self, stage: LoadStage, frac: f64) {
        let out = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if stage == LoadStage::Verify {
                inner.verified = true;
            }
            let pct = load_pct(stage, inner.verified, frac);
            inner.gate.accept(Instant::now(), stage, pct)
        };
        if let Some(pct) = out {
            (self.sink)(stage, pct);
        }
    }

    // A load that runs elsewhere (the background load a click joined) reached `pct` in `stage`.
    pub(crate) fn forwarded(&self, stage: LoadStage, pct: u8) {
        let out = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.gate.accept(Instant::now(), stage, pct)
        };
        if let Some(pct) = out {
            (self.sink)(stage, pct);
        }
    }

    // The model file was hashed up to `done` of `total` bytes.
    pub(crate) fn hashed(&self, done: u64, total: u64) {
        if total > 0 {
            self.report(LoadStage::Verify, done as f64 / total as f64);
        }
    }

    // The loading process has read `read` bytes of a model file of `size` bytes.
    pub(crate) fn read_so_far(&self, read: u64, size: u64) {
        if size > 0 {
            self.report(LoadStage::Load, read as f64 / size as f64);
        }
    }

    // The model is loaded and the trial pass has been running for `elapsed`.
    pub(crate) fn warming(&self, elapsed: Duration) {
        self.report(LoadStage::Warm, 1.0 - (-elapsed.as_secs_f64() / WARM_TYPICAL_SECS).exp());
    }

    // The model is about to be loaded inside this process (the processor path): the progress is
    // what this process reads from now on, sampled by `tick` from the waiting session thread.
    pub(crate) fn begin_own_load(&self, size: u64) {
        let baseline = process_read_bytes(None).unwrap_or(0);
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).own_load = Some((baseline, size));
    }

    pub(crate) fn end_own_load(&self) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).own_load = None;
    }

    // Looks at the in-process load, if one runs.
    pub(crate) fn tick(&self) {
        let own = self.inner.lock().unwrap_or_else(|e| e.into_inner()).own_load;
        if let Some((baseline, size)) = own {
            if let Some(now) = process_read_bytes(None) {
                self.read_so_far(now.saturating_sub(baseline), size);
            }
        }
    }

    // The engine is built: the one event that ends the bar, sent only when a bar was shown.
    pub(crate) fn finish(&self) {
        let shown = self.inner.lock().unwrap_or_else(|e| e.into_inner()).gate.shown();
        if shown {
            (self.sink)(LoadStage::Load, 100);
        }
    }
}

// The longest a dictation may wait for its model, from the click on. It is longer than every wait
// inside the load (the worker's load and trial passes, the processor's fallback after them), so
// it only ends a load that stands still, and then with an error instead of a bar that never ends.
pub(crate) const LOAD_CAP: Duration = Duration::from_secs(300);

// How the wait for a loader ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LoadWait<T> {
    // The loader answered.
    Done(T),
    // The deadline came first.
    TimedOut,
    // The loader ended without an answer.
    Lost,
}

// Waits for the loader's answer in slices of `poll`, running `idle` after each slice that brought
// none, until `deadline`.
pub(crate) fn wait_for_load<T>(
    answers: &std::sync::mpsc::Receiver<T>,
    poll: Duration,
    deadline: Instant,
    idle: &mut dyn FnMut(),
) -> LoadWait<T> {
    use std::sync::mpsc::RecvTimeoutError;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match answers.recv_timeout(poll.min(left)) {
            Ok(answer) => return LoadWait::Done(answer),
            Err(RecvTimeoutError::Disconnected) => return LoadWait::Lost,
            Err(RecvTimeoutError::Timeout) if left <= poll => return LoadWait::TimedOut,
            Err(RecvTimeoutError::Timeout) => idle(),
        }
    }
}

// Bytes a process has read so far (its own when `handle` is None).
pub(crate) fn process_read_bytes(handle: Option<windows::Win32::Foundation::HANDLE>) -> Option<u64> {
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessIoCounters, IO_COUNTERS};
    let mut counters = IO_COUNTERS::default();
    // SAFETY: the handle is the caller's open process handle or the pseudo handle of this
    // process, and the counters struct lives for the call.
    unsafe {
        let handle = handle.unwrap_or_else(|| GetCurrentProcess());
        GetProcessIoCounters(handle, &mut counters).ok()?;
    }
    Some(counters.ReadTransferCount)
}
