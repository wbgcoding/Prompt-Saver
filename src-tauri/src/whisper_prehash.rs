// The SHA-256 check of the selected speech model, done in the background shortly after the app
// starts instead of on the first dictation click. The check is once per file and run (see
// `whisper::verified_against_pin`); a click that arrives while the background pass is still
// reading the file joins it and waits for the same result, with the loading bar, instead of
// reading the file a second time.
use crate::whisper::{verify_in_background, WhisperAsset};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

// The first paint and the first window get the disk and the cores before the pass starts.
pub(crate) const START_DELAY: Duration = Duration::from_secs(3);
// After a settings change the user is probably in the settings, so the wait can be short.
pub(crate) const SETTING_DELAY: Duration = Duration::from_secs(1);
const TICK: Duration = Duration::from_millis(100);

// A pass that is reading one file right now.
pub(crate) struct Pass {
    path: PathBuf,
    done: AtomicU64,
    // A dictation click waits for this pass: it no longer runs at background priority.
    urgent: AtomicBool,
    finished: Mutex<bool>,
    ended: Condvar,
}

impl Pass {
    fn new(path: &Path) -> Self {
        Self { path: path.to_path_buf(), done: AtomicU64::new(0), urgent: AtomicBool::new(false), finished: Mutex::new(false), ended: Condvar::new() }
    }

    fn finish(&self) {
        *self.finished.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.ended.notify_all();
    }

    // True once the pass is over; false when `timeout` ran out first.
    fn wait(&self, timeout: Duration) -> bool {
        let finished = self.finished.lock().unwrap_or_else(|e| e.into_inner());
        let (finished, _) = self.ended.wait_timeout_while(finished, timeout, |over| !*over).unwrap_or_else(|e| e.into_inner());
        *finished
    }
}

// Normally one; a pass that was told to stop may still be winding down while the next one begins.
static CURRENT: Mutex<Vec<Arc<Pass>>> = Mutex::new(Vec::new());
// Bumped by `cancel`: a pass or a start delay that began under an older number gives up.
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn end(pass: &Arc<Pass>) {
    CURRENT.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| !Arc::ptr_eq(p, pass));
    pass.finish();
}

// The right to read one file for its hash: held while the bytes are read, so the background pass
// and a dictation click never read the same big file at once. Dropping it ends the pass.
pub(crate) struct Claim(Arc<Pass>);

impl Drop for Claim {
    fn drop(&mut self) {
        end(&self.0);
    }
}

// Called before a file is read for its hash, by the click path and by the background pass. When
// another pass is on this very file, waits for it (reporting how far it got) and looks again;
// the caller looks at the verified-files cache afterwards and hashes only if the other pass left
// it empty. None when `give_up` says so while waiting.
pub(crate) fn claim(path: &Path, progress: &mut dyn FnMut(u64), give_up: &dyn Fn() -> bool) -> Option<Claim> {
    loop {
        let running = {
            let mut current = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
            match current.iter().find(|p| p.path == path) {
                Some(pass) => pass.clone(),
                None => {
                    let pass = Arc::new(Pass::new(path));
                    current.push(pass.clone());
                    return Some(Claim(pass));
                }
            }
        };
        running.urgent.store(true, Ordering::Relaxed);
        loop {
            progress(running.done.load(Ordering::Relaxed));
            if running.wait(TICK) {
                break;
            }
            if give_up() {
                return None;
            }
        }
        progress(running.done.load(Ordering::Relaxed));
    }
}

// Gives up every pending or running background pass (a model is deleted, the app exits).
pub(crate) fn cancel() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
}

// Waits `delay` in short steps; false when `stopped` says to give up.
fn pause(delay: Duration, stopped: &dyn Fn() -> bool) -> bool {
    let mut left = delay;
    while !left.is_zero() {
        if stopped() {
            return false;
        }
        let step = left.min(TICK);
        std::thread::sleep(step);
        left -= step;
    }
    !stopped()
}

// The background pass: after `delay`, hashes each file in turn at background priority.
fn run(files: &[(PathBuf, &'static WhisperAsset)], delay: Duration, stopped: &dyn Fn() -> bool) {
    if !pause(delay, stopped) {
        return;
    }
    let mut low = low_priority::enter();
    for (path, asset) in files {
        if stopped() {
            return;
        }
        // A click that is hashing this file right now is waited for; its verdict is used.
        let Some(claimed) = claim(path, &mut |_| {}, stopped) else { break };
        let pass = &claimed.0;
        verify_in_background(path, asset, &mut |done| {
            pass.done.store(done, Ordering::Relaxed);
            if low && pass.urgent.load(Ordering::Relaxed) {
                low_priority::leave();
                low = false;
            }
            !stopped()
        });
    }
    if low {
        low_priority::leave();
    }
}

// What runs on the pass's thread once every file is checked, unless the pass was given up
// meanwhile: it is handed the pass's own stop test.
pub(crate) type Followup = Box<dyn FnOnce(&(dyn Fn() -> bool + Sync)) + Send>;

// Starts the background pass on its own thread; `pick` names the files once the thread runs
// (finding the model asks for the graphics adapters, which the caller must not wait for).
fn spawn(delay: Duration, pick: impl FnOnce() -> Vec<(PathBuf, &'static WhisperAsset)> + Send + 'static, then: Option<Followup>) {
    let generation = GENERATION.load(Ordering::SeqCst);
    let _ = std::thread::Builder::new().name("whisper-prehash".into()).spawn(move || {
        let stopped = || GENERATION.load(Ordering::SeqCst) != generation;
        if !pause(delay, &stopped) {
            return;
        }
        let files = pick();
        run(&files, Duration::ZERO, &stopped);
        if let Some(then) = then {
            if !stopped() {
                then(&stopped);
            }
        }
    });
}

// The files a dictation start verifies for this model: the model file (a custom file is checked
// by its own rules) and the voice-activity file when it is downloaded.
pub(crate) fn files_for(dir: &Path, model: &'static crate::whisper::WhisperModel) -> Vec<(PathBuf, &'static WhisperAsset)> {
    let mut files = Vec::new();
    if !model.is_custom() {
        files.push((dir.join(model.asset.file), &model.asset));
    }
    if crate::whisper::vad_downloaded(dir) {
        files.push((dir.join(crate::whisper::WHISPER_VAD.file), &crate::whisper::WHISPER_VAD));
    }
    files
}

// Whether writing this text setting moves the file the background check is on.
pub(crate) fn setting_changes_pass(key: &str) -> bool {
    key == "whisperModel" || key == crate::whisper_cmds::VOICE_ENGINE_KEY
}

// Replaces any pending or running pass by one for the model these settings would load, when the
// engine is the local one. Called at start and again when the model or the engine changes; `then`
// runs on the same thread once the files are checked.
pub(crate) fn schedule_then(chosen: &str, engine: &str, ui_flags: &HashMap<String, bool>, delay: Duration, then: Option<Followup>) {
    cancel();
    if engine != crate::whisper_cmds::VOICE_ENGINE_WHISPER {
        return;
    }
    let (chosen, flags) = (chosen.to_string(), ui_flags.clone());
    spawn(
        delay,
        move || {
            let Some(dir) = crate::whisper::whisper_dir() else { return Vec::new() };
            if crate::whisper::chosen_custom_missing(&dir, &chosen) {
                return Vec::new();
            }
            crate::whisper::session_model_for(&dir, &chosen, &flags).map(|m| files_for(&dir, m)).unwrap_or_default()
        },
        then,
    );
}

// What the background pass runs the hash under: the lowest disk and processor priority of the
// thread, so a dictation or a prompt copy at the same moment never waits for it.
pub(crate) mod low_priority {
    #[cfg(windows)]
    pub(crate) fn enter() -> bool {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
        // SAFETY: the pseudo handle of the calling thread; the mode ends on the same thread.
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN).is_ok() }
    }

    #[cfg(windows)]
    pub(crate) fn leave() {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_END};
        // SAFETY: as in `enter`.
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END) };
    }

    #[cfg(not(windows))]
    pub(crate) fn enter() -> bool {
        false
    }

    #[cfg(not(windows))]
    pub(crate) fn leave() {}
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    pub(crate) fn run_pass(files: &[(PathBuf, &'static WhisperAsset)], stopped: &dyn Fn() -> bool) {
        run(files, Duration::ZERO, stopped);
    }

    // Starts a pass the way `run` does and hands back a way to end it, to play the other side of a
    // click that joins it.
    pub(crate) fn open_pass(path: &Path) -> impl FnOnce(u64) + Send {
        let held = claim(path, &mut |_| {}, &|| false).expect("never gives up");
        move |done| {
            held.0.done.store(done, Ordering::Relaxed);
            drop(held);
        }
    }

    // Whether another reader is waiting for the pass on this file.
    pub(crate) fn is_urgent(path: &Path) -> bool {
        let current = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
        current.iter().find(|p| p.path == path).is_some_and(|p| p.urgent.load(Ordering::Relaxed))
    }

    // The click path's wait for a pass on this file, without reading it afterwards.
    pub(crate) fn wait_for_pass(path: &Path, progress: &mut dyn FnMut(u64)) {
        drop(claim(path, progress, &|| false));
    }

    pub(crate) fn pause_for(delay: Duration, stopped: &dyn Fn() -> bool) -> bool {
        pause(delay, stopped)
    }
}
