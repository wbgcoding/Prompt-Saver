// Loading the selected speech model in the background after the app starts (the expert switch
// "load model at app start"), so the first dictation finds it in memory. The load runs behind the
// background file check, on a thread of the lowest priority, without a window or a sound. A
// dictation that is clicked while it still runs joins it: the loading thread goes back to normal
// priority, the loading bar shows its progress and the click waits for the same model instead of
// loading a second copy.
use crate::whisper_progress::LoadStage;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub(crate) const PRELOAD_KEY: &str = "whisperPreload";
const TICK: Duration = Duration::from_millis(100);

// Whether the app loads the model at start for these settings: the switch is on (it ships off),
// dictation is not switched off, and the engine is the local one.
pub(crate) fn wanted(ui_flags: &HashMap<String, bool>, engine: &str) -> bool {
    engine == crate::whisper_cmds::VOICE_ENGINE_WHISPER && ui_flags.get(PRELOAD_KEY) == Some(&true) && ui_flags.get("voice") != Some(&false)
}

// Whether writing this switch changes what the background load does.
pub(crate) fn flag_changes_load(key: &str) -> bool {
    key == PRELOAD_KEY || key == "whisperGpu" || key == "voice"
}

fn pack(stage: LoadStage, pct: u8) -> u16 {
    let s = match stage {
        LoadStage::Verify => 0u16,
        LoadStage::Load => 1,
        LoadStage::Warm => 2,
    };
    (s << 8) | pct as u16
}

fn unpack(v: u16) -> (LoadStage, u8) {
    let stage = match v >> 8 {
        0 => LoadStage::Verify,
        1 => LoadStage::Load,
        _ => LoadStage::Warm,
    };
    (stage, (v & 0xff) as u8)
}

// Who loads and whether a dictation waits for it. Both sit behind one lock, so a click that comes
// before the loading thread has noted itself still counts.
#[derive(Default)]
struct Loader {
    urgent: bool,
    #[cfg(windows)]
    thread: Option<u32>,
}

// One background load that is running.
pub(crate) struct Run {
    progress: AtomicU16,
    loader: Mutex<Loader>,
    over: Mutex<bool>,
    ended: Condvar,
}

impl Run {
    pub(crate) fn report(&self, stage: LoadStage, pct: u8) {
        self.progress.store(pack(stage, pct), Ordering::Relaxed);
    }

    // Called by the loading thread: it steps back behind the rest of the app unless a dictation
    // already waits for this load.
    pub(crate) fn lower_this_thread(&self) {
        #[cfg(windows)]
        {
            use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_LOWEST};
            let mut loader = self.loader.lock().unwrap_or_else(|e| e.into_inner());
            if loader.urgent {
                return;
            }
            // SAFETY: plain queries and the pseudo handle of the calling thread.
            unsafe {
                loader.thread = Some(GetCurrentThreadId());
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
            }
        }
    }

    // A dictation waits now: the loading thread gets its normal priority back.
    fn hurry(&self) {
        let mut loader = self.loader.lock().unwrap_or_else(|e| e.into_inner());
        if std::mem::replace(&mut loader.urgent, true) {
            return;
        }
        #[cfg(windows)]
        if let Some(thread) = loader.thread {
            lift_to_normal(thread);
        }
    }

    #[cfg(test)]
    pub(crate) fn is_urgent(&self) -> bool {
        self.loader.lock().unwrap_or_else(|e| e.into_inner()).urgent
    }

    fn finish(&self) {
        *self.over.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.ended.notify_all();
    }

    // True once the load is over; false when `timeout` ran out first.
    fn wait(&self, timeout: Duration) -> bool {
        let over = self.over.lock().unwrap_or_else(|e| e.into_inner());
        let (over, _) = self.ended.wait_timeout_while(over, timeout, |over| !*over).unwrap_or_else(|e| e.into_inner());
        *over
    }
}

#[cfg(windows)]
fn lift_to_normal(thread: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenThread, SetThreadPriority, THREAD_PRIORITY_NORMAL, THREAD_SET_INFORMATION};
    // SAFETY: the handle is used here only and closed again.
    unsafe {
        if let Ok(handle) = OpenThread(THREAD_SET_INFORMATION, false, thread) {
            let _ = SetThreadPriority(handle, THREAD_PRIORITY_NORMAL);
            let _ = CloseHandle(handle);
        }
    }
}

// The place where the one background load announces itself.
pub(crate) struct Slot {
    current: Mutex<Option<Arc<Run>>>,
}

// Held for as long as the load runs; dropping it ends the load for everyone waiting on it.
pub(crate) struct Started<'a> {
    slot: &'a Slot,
    run: Arc<Run>,
}

impl Started<'_> {
    pub(crate) fn run(&self) -> Arc<Run> {
        self.run.clone()
    }
}

impl Drop for Started<'_> {
    fn drop(&mut self) {
        self.slot.current.lock().unwrap_or_else(|e| e.into_inner()).take();
        self.run.finish();
    }
}

impl Slot {
    pub(crate) const fn new() -> Self {
        Self { current: Mutex::new(None) }
    }

    fn running(&self) -> Option<Arc<Run>> {
        self.current.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    #[cfg(test)]
    pub(crate) fn is_running(&self) -> bool {
        self.running().is_some()
    }

    // Claims the slot; None while another background load holds it.
    pub(crate) fn begin(&self) -> Option<Started<'_>> {
        let mut current = self.current.lock().unwrap_or_else(|e| e.into_inner());
        if current.is_some() {
            return None;
        }
        let progress = AtomicU16::new(pack(LoadStage::Verify, 0));
        let run = Arc::new(Run { progress, loader: Mutex::default(), over: Mutex::new(false), ended: Condvar::new() });
        *current = Some(run.clone());
        Some(Started { slot: self, run })
    }

    // Waits for the running background load, if there is one, and hands its progress on. True when
    // one ran to its end while waiting; false when there was none or `give_up` said so.
    pub(crate) fn join(&self, progress: &mut dyn FnMut(LoadStage, u8), give_up: &dyn Fn() -> bool) -> bool {
        let Some(run) = self.running() else { return false };
        run.hurry();
        loop {
            let (stage, pct) = unpack(run.progress.load(Ordering::Relaxed));
            progress(stage, pct);
            if run.wait(TICK) {
                return true;
            }
            if give_up() {
                return false;
            }
        }
    }

    // Waits until no background load runs (a model file is about to be deleted or moved).
    pub(crate) fn wait_idle(&self, timeout: Duration) -> bool {
        match self.running() {
            None => true,
            Some(run) => run.wait(timeout),
        }
    }
}

pub(crate) static SLOT: Slot = Slot::new();

#[cfg(feature = "whisper")]
pub(crate) use real::{reschedule, stop};

#[cfg(feature = "whisper")]
mod real {
    use super::*;
    use crate::whisper_engine::real as engine;
    use crate::whisper_gpu::GpuChoice;
    use crate::whisper_prehash::Followup;
    use crate::whisper_progress::LoadReporter;
    use crate::{append_crash_log, lock, Db};
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc;
    use tauri::{AppHandle, Manager};

    // Moves the background file check, and the load behind it when the switch is on, to what the
    // settings say now. Any check or load that runs for older settings is given up.
    pub(crate) fn reschedule(app: &AppHandle, delay: Duration) {
        let Some(state) = app.try_state::<Db>() else { return };
        let (chosen, engine_id, flags) = {
            let g = lock(&state);
            let text = |k: &str| g.settings.ui_texts.get(k).cloned().unwrap_or_default();
            (text("whisperModel"), text(crate::whisper_cmds::VOICE_ENGINE_KEY), g.settings.ui_flags.clone())
        };
        let then: Option<Followup> = wanted(&flags, &engine_id).then(|| {
            let (app, chosen, flags) = (app.clone(), chosen.clone(), flags.clone());
            Box::new(move |stopped: &(dyn Fn() -> bool + Sync)| load(&app, &chosen, &flags, stopped)) as Followup
        });
        crate::whisper_prehash::schedule_then(&chosen, &engine_id, &flags, delay, then);
    }

    // Gives up a pending or running background check and load (the app exits, a model file is
    // about to go) and waits a moment for the load to let go of the files.
    pub(crate) fn stop() {
        crate::whisper_prehash::cancel();
        SLOT.wait_idle(Duration::from_secs(5));
    }

    // The background load: runs on the check's thread, gives way to a dictation that already runs.
    fn load(app: &AppHandle, chosen: &str, flags: &HashMap<String, bool>, stopped: &(dyn Fn() -> bool + Sync)) {
        // A change before this point has given this load up already.
        let epoch = crate::whisper_gpu::settings_epoch();
        // A load for older settings that is still winding down goes first.
        let started = loop {
            if let Some(started) = SLOT.begin() {
                break started;
            }
            if stopped() {
                return;
            }
            SLOT.wait_idle(TICK);
        };
        if crate::whisper::WHISPER_ACTIVE_MODEL.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
            return;
        }
        let Some(dir) = crate::whisper::whisper_dir() else { return };
        if crate::whisper::chosen_custom_missing(&dir, chosen) {
            return;
        }
        let Some(model) = crate::whisper::session_model_for(&dir, chosen, flags) else { return };
        let use_gpu = GpuChoice::from_flags(flags);
        let (run, loader_run) = (started.run(), started.run());
        // Nothing is shown for this load itself: the progress is kept for a click that joins it.
        let progress = Arc::new(LoadReporter::timed(move |stage, pct| run.report(stage, pct), Duration::ZERO, Duration::ZERO));
        let abort = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let (load_app, load_dir, load_abort, load_progress) = (app.clone(), dir, abort.clone(), progress.clone());
        let spawned = std::thread::Builder::new().name("whisper-preload".into()).spawn(move || {
            loader_run.lower_this_thread();
            let loaded = engine::load_engine(&load_app, model, &load_dir, load_abort, use_gpu, epoch, &load_progress).map(|built| {
                // The model stays in memory, idle, for the keep time: the pool takes the worker
                // when the engine is dropped, the cache is told the session is over.
                drop(built);
                engine::release_model();
            });
            let _ = tx.send(loaded);
        });
        if spawned.is_err() {
            return;
        }
        let result = loop {
            match rx.recv_timeout(TICK) {
                Ok(r) => break r,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    progress.tick();
                    if stopped() {
                        abort.store(true, Ordering::Relaxed);
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break Err("the loader ended without a result".to_string()),
            }
        };
        match result {
            // Given up while it loaded: whatever it left in memory is not wanted.
            Ok(()) if stopped() => engine::free_idle_model(),
            Ok(()) => {}
            Err(e) if !stopped() => append_crash_log(&format!("voice: the background model load did not finish: {e}")),
            // Given up: the error is only the stop itself.
            Err(_) => {}
        }
        drop(started);
    }
}
