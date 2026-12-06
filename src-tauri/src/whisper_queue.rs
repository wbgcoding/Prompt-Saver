use super::*;
use crate::whisper_cmds::{engine_after_download, VOICE_ENGINE_KEY};
use std::collections::{HashMap, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};

// ---------------------------------------------------------------------------
// The model download queue. Downloads run one after the other (one link, one disk): a request
// for several models, or one more while a download runs, joins a first-in-first-out line that
// a single worker thread works off with the same fetch, pin check and cancel flag as ever.
// The line itself (`DownloadQueue`, `drain`) knows nothing about files or the network, so its
// order and cancel rules are tested with a fake fetcher.
// ---------------------------------------------------------------------------

// A catalog model that can be downloaded: a custom file is the user's own and never is.
fn downloadable_model(id: &str) -> Result<&'static WhisperModel, String> {
    whisper_model(id).filter(|m| !m.is_custom()).ok_or_else(|| WHISPER_ERR_UNKNOWN.to_string())
}

// What the window shows: the model downloading now and the ones waiting, in order.
#[derive(Serialize, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct QueueState {
    pub(crate) current: Option<String>,
    pub(crate) queued: Vec<String>,
}

#[derive(Default)]
struct Inner {
    current: Option<String>,
    queued: VecDeque<String>,
    // A worker owns the line: it pops until nothing is left and then clears this under the lock,
    // so an enqueue either feeds a live worker or starts a new one, never neither.
    running: bool,
    // How each finished model ended (true = this download switched the dictation engine on),
    // kept until the model is queued again.
    outcomes: HashMap<String, Result<bool, String>>,
}

impl Inner {
    fn state(&self) -> QueueState {
        QueueState { current: self.current.clone(), queued: self.queued.iter().cloned().collect() }
    }
}

#[derive(Default)]
pub(crate) struct DownloadQueue {
    inner: Mutex<Inner>,
}

impl DownloadQueue {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn state(&self) -> QueueState {
        self.lock().state()
    }

    // Appends the ids that are not already downloaded (`skip`), running or waiting; an id given
    // twice counts once. Returns the new state and whether the caller must start the worker.
    pub(crate) fn enqueue(&self, ids: &[String], skip: &dyn Fn(&str) -> bool) -> (QueueState, bool) {
        let mut inner = self.lock();
        for id in ids {
            let known = inner.current.as_deref() == Some(id.as_str()) || inner.queued.contains(id);
            if known || skip(id) {
                continue;
            }
            inner.outcomes.remove(id);
            inner.queued.push_back(id.clone());
        }
        let start = !inner.running && !inner.queued.is_empty();
        if start {
            inner.running = true;
        }
        (inner.state(), start)
    }

    // The worker's step: takes the next model and clears the cancel flag in the same locked step
    // a cancel is decided in, so a cancel meant for the finished model can never hit the next
    // one. None when the line is empty; the worker is then released.
    fn next(&self, cancel: &AtomicBool) -> Option<(String, QueueState)> {
        let mut inner = self.lock();
        match inner.queued.pop_front() {
            Some(id) => {
                inner.current = Some(id.clone());
                cancel.store(false, Ordering::SeqCst);
                Some((id, inner.state()))
            }
            None => {
                inner.current = None;
                inner.running = false;
                None
            }
        }
    }

    fn finish(&self, id: &str, outcome: Result<bool, String>) -> QueueState {
        let mut inner = self.lock();
        inner.current = None;
        inner.outcomes.insert(id.to_string(), outcome);
        inner.state()
    }

    // One model (`Some`) or everything (`None`). A waiting model just leaves the line; the one
    // downloading is stopped through the shared cancel flag.
    pub(crate) fn cancel(&self, model: Option<&str>, flag: &AtomicBool) -> QueueState {
        let mut inner = self.lock();
        match model {
            Some(id) => inner.queued.retain(|q| q != id),
            None => inner.queued.clear(),
        }
        if inner.current.is_some() && (model.is_none() || inner.current.as_deref() == model) {
            flag.store(true, Ordering::SeqCst);
        }
        inner.state()
    }

    // Empties the line and frees the worker slot after the worker thread could not be started.
    fn release(&self) -> QueueState {
        let mut inner = self.lock();
        inner.queued.clear();
        inner.running = false;
        inner.state()
    }

    // Drops the remembered result of a model, so a later read cannot see an older run's.
    pub(crate) fn forget(&self, id: &str) {
        self.lock().outcomes.remove(id);
    }

    // True while the model is downloading or waiting.
    pub(crate) fn is_pending(&self, id: &str) -> bool {
        let inner = self.lock();
        inner.current.as_deref() == Some(id) || inner.queued.iter().any(|q| q == id)
    }

    pub(crate) fn is_current(&self, id: &str) -> bool {
        self.lock().current.as_deref() == Some(id)
    }

    pub(crate) fn outcome(&self, id: &str) -> Option<Result<bool, String>> {
        self.lock().outcomes.get(id).cloned()
    }
}

// Works the line off, one model at a time, until it is empty. `fetch` downloads one model and
// says whether it switched the engine on; a failure (or a panic) ends that model only and the
// next one starts. `changed` hears the state after every change, `finished` every model's result.
pub(crate) fn drain(
    queue: &DownloadQueue,
    cancel: &AtomicBool,
    fetch: &mut dyn FnMut(&str) -> Result<bool, String>,
    changed: &dyn Fn(&QueueState),
    finished: &mut dyn FnMut(&str, &Result<bool, String>),
) {
    while let Some((id, state)) = queue.next(cancel) {
        changed(&state);
        let outcome = catch_unwind(AssertUnwindSafe(|| fetch(&id))).unwrap_or_else(|_| Err("download: internal error".to_string()));
        let state = queue.finish(&id, outcome.clone());
        finished(&id, &outcome);
        changed(&state);
    }
}

// True exactly once: for the first model that finishes while `pending` is still set, which then
// clears it. The first model a user ever downloads switches dictation to Whisper; the rest of
// the same batch does not repeat that.
pub(crate) fn take_first_success(pending: &mut bool, ok: bool) -> bool {
    let first = *pending && ok;
    if first {
        *pending = false;
    }
    first
}

pub(crate) static WHISPER_QUEUE: std::sync::LazyLock<DownloadQueue> = std::sync::LazyLock::new(DownloadQueue::default);

fn emit_queue(app: &AppHandle, state: &QueueState) {
    let _ = app.emit("whisper-queue", state);
}

// Switches dictation to the local engine after the first model of a user (see
// `engine_after_download`); true when it did and the change is saved.
fn switch_engine_after_first(app: &AppHandle) -> bool {
    let state = app.state::<Db>();
    let mut engine_set = false;
    {
        let mut store = lock(&state);
        let current = store.settings.ui_texts.get(VOICE_ENGINE_KEY).cloned();
        if let Some(engine) = engine_after_download(true, current.as_deref()) {
            store.settings.ui_texts.insert(VOICE_ENGINE_KEY.to_string(), engine.to_string());
            engine_set = save_settings(app, &store.settings);
            if !engine_set {
                // Not on disk, so not in memory either: the window keeps showing what is in effect.
                match current {
                    Some(v) => store.settings.ui_texts.insert(VOICE_ENGINE_KEY.to_string(), v),
                    None => store.settings.ui_texts.remove(VOICE_ENGINE_KEY),
                };
            }
        }
    }
    if engine_set {
        notify_float_settings(app);
    }
    engine_set
}

// The worker thread: holds the download slot for the whole run (so the catalog's sweep of stale
// partial files cannot start under a download), then drains the line.
fn run_worker(app: AppHandle) {
    let _claim = loop {
        match FlagClaim::take(&WHISPER_DOWNLOAD_RUNNING) {
            Some(claim) => break claim,
            None => std::thread::sleep(Duration::from_millis(25)),
        }
    };
    let dir = whisper_dir();
    let mut first_pending = dir.as_deref().is_some_and(|d| !any_model_downloaded(d));
    let progress_app = app.clone();
    let mut fetch = |id: &str| -> Result<bool, String> {
        let m = downloadable_model(id)?;
        let dir = dir.as_deref().ok_or_else(|| "target dir: no per-user folder".to_string())?;
        // The test hook damages the model file only, never the voice-activity file.
        let open = |url: &str| -> Result<WhisperBody, String> {
            let body = open_https(url)?;
            Ok(if url == m.asset.url { maybe_corrupt(body, &WHISPER_CORRUPT_NEXT) } else { body })
        };
        install_model(dir, &WHISPER_VAD, &m.asset, &WHISPER_DOWNLOAD_CANCEL, &open, &mut |done, total| {
            let _ = progress_app
                .emit("whisper-download-progress", serde_json::json!({ "model": m.id, "done": done, "total": total }));
        })?;
        Ok(take_first_success(&mut first_pending, true) && switch_engine_after_first(&progress_app))
    };
    drain(
        &WHISPER_QUEUE,
        &WHISPER_DOWNLOAD_CANCEL,
        &mut fetch,
        &|state| emit_queue(&app, state),
        &mut |id, outcome| {
            let _ = app.emit(
                "whisper-download-result",
                serde_json::json!({
                    "model": id,
                    "error": outcome.as_ref().err(),
                    "engine_set": outcome.as_ref().is_ok_and(|set| *set),
                }),
            );
        },
    );
}

// Puts the models into the line after one consent for the whole list; models that are already
// downloaded, running or waiting are skipped. Starts the worker when none is running.
fn queue_models(app: &AppHandle, models: &[String]) -> Result<QueueState, String> {
    let mut ids: Vec<String> = Vec::new();
    for id in models {
        let m = downloadable_model(id)?;
        if !ids.iter().any(|i| i == m.id) {
            ids.push(m.id.to_string());
        }
    }
    if ids.is_empty() {
        return Ok(WHISPER_QUEUE.state());
    }
    if !take_whisper_consent(&WHISPER_CONSENT, &ids, crate::bg_ops::now_ms()) {
        return Err(WHISPER_ERR_CONSENT.to_string());
    }
    let dir = whisper_dir().ok_or_else(|| "target dir: no per-user folder".to_string())?;
    let (state, start) = WHISPER_QUEUE.enqueue(&ids, &|id| whisper_model(id).is_some_and(|m| model_downloaded(&dir, m)));
    emit_queue(app, &state);
    if start {
        let worker_app = app.clone();
        if let Err(e) = std::thread::Builder::new().name("whisper-download-queue".into()).spawn(move || run_worker(worker_app)) {
            // No worker, so nothing would ever leave the line: take the models back out.
            emit_queue(app, &WHISPER_QUEUE.release());
            return Err(format!("download: {e}"));
        }
    }
    Ok(state)
}

// Called by the confirm dialog's accept path (and nowhere else) right before the downloads
// start: one consent covers the whole list. A renderer that skips the dialog has no consent for
// queue_whisper_downloads to use. `model` is the older single-model form of the same call.
#[tauri::command]
pub(crate) fn grant_whisper_download_consent(models: Option<Vec<String>>, model: Option<String>) -> Result<(), String> {
    let wanted = models.unwrap_or_else(|| model.into_iter().collect());
    if wanted.is_empty() {
        return Err(WHISPER_ERR_UNKNOWN.to_string());
    }
    let mut ids = Vec::new();
    for id in &wanted {
        let m = downloadable_model(id)?;
        ids.push(m.id.to_string());
    }
    *WHISPER_CONSENT.lock().unwrap_or_else(|e| e.into_inner()) = Some((ids, crate::bg_ops::now_ms().max(1)));
    Ok(())
}

// Adds the models to the download line (skipping downloaded, running and waiting ones) and
// returns the line. Progress goes out as "whisper-download-progress" ({model, done, total}),
// the line after every change as "whisper-queue" ({current, queued}) and each model's end as
// "whisper-download-result" ({model, error, engine_set}).
#[tauri::command]
pub(crate) fn queue_whisper_downloads(app: AppHandle, models: Vec<String>) -> Result<QueueState, String> {
    queue_models(&app, &models)
}

// Stops one model (waiting or running) or, without a model, the whole line.
pub(crate) fn cancel_downloads(model: Option<&str>) -> QueueState {
    WHISPER_QUEUE.cancel(model, &WHISPER_DOWNLOAD_CANCEL)
}

#[tauri::command]
pub(crate) fn cancel_whisper_download(app: AppHandle, model: Option<String>) -> QueueState {
    let state = cancel_downloads(model.as_deref());
    emit_queue(&app, &state);
    state
}

#[tauri::command]
pub(crate) fn whisper_queue_state() -> QueueState {
    WHISPER_QUEUE.state()
}

#[derive(Serialize, Clone)]
pub(crate) struct WhisperDownloadResult {
    pub(crate) model: String,
    // True when this download switched the dictation engine to Whisper (the first model).
    pub(crate) engine_set: bool,
}

// One model through the line, for a caller that wants to wait for the end of it: consent as for
// queue_whisper_downloads, then the answer once the model left the line.
#[tauri::command]
pub(crate) async fn download_whisper_model(app: AppHandle, model: String) -> Result<WhisperDownloadResult, String> {
    let m = downloadable_model(&model)?;
    WHISPER_QUEUE.forget(m.id);
    queue_models(&app, std::slice::from_ref(&model))?;
    while WHISPER_QUEUE.is_pending(m.id) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    match WHISPER_QUEUE.outcome(m.id) {
        Some(Ok(engine_set)) => Ok(WhisperDownloadResult { model: m.id.to_string(), engine_set }),
        Some(Err(e)) => Err(e),
        // Already downloaded: nothing was queued.
        None => Ok(WhisperDownloadResult { model: m.id.to_string(), engine_set: false }),
    }
}
