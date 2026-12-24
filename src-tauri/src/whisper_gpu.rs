use std::collections::{HashMap, HashSet};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_ERROR_NOT_FOUND,
};

const READY_BASE_SECS: u128 = 15;
const READY_SECS_PER_GB: u128 = 10;
// The wait for the trial passes after the model is loaded: the first pass on the card builds its
// pipelines. With the driver's pipeline cache empty (first use of a model, a new driver) that took
// 20 s on a fast card for the large model, so a slower or busy card needs well more than 30 s;
// a worker given up on after that wait is lost together with the pipelines it had built.
const WARM_SECS: u64 = 60;
pub(crate) const SETTING: &str = "whisperGpu";

#[derive(Clone, Debug)]
pub(crate) struct Adapter {
    pub(crate) name: String,
    pub(crate) dedicated_bytes: u64,
    pub(crate) software: bool,
    pub(crate) luid: [u8; 8],
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Unavailable {
    NoAdapter,
    LowMemory,
    Failed,
    // The card failed so often in this run that it is not tried again.
    Parked,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct WorkerKey {
    pub(crate) model: &'static str,
    pub(crate) luid: [u8; 8],
}

// Failures in a row after which a worker is not started again in this run of the app: a card
// that hiccuped once gets another try at the next dictation start, one that keeps failing does not.
pub(crate) const MAX_GPU_FAILURES: u32 = 2;

#[derive(Default)]
pub(crate) struct FailedWorkers(HashMap<WorkerKey, u32>);

impl FailedWorkers {
    // True once the worker has failed MAX_GPU_FAILURES times in a row.
    pub(crate) fn contains(&self, key: WorkerKey) -> bool {
        self.0.get(&key).is_some_and(|&n| n >= MAX_GPU_FAILURES)
    }

    // Counts one more failure; every one is announced.
    pub(crate) fn record(&mut self, key: WorkerKey) -> Option<Unavailable> {
        let count = self.0.entry(key).or_insert(0);
        *count = count.saturating_add(1);
        Some(Unavailable::Failed)
    }

    // A session ran to its end on this worker: the failures in a row start from zero again.
    pub(crate) fn clear(&mut self, key: WorkerKey) {
        self.0.remove(&key);
    }
}

// How long the worker may take to load the model before it reports ready: a bigger file on a
// slow disk needs longer than a fixed wait. 15 s plus 10 s per GB of the model file.
pub(crate) fn ready_timeout(model_bytes: u64) -> std::time::Duration {
    let millis = READY_BASE_SECS * 1000 + u128::from(model_bytes) * READY_SECS_PER_GB * 1000 / (1 << 30);
    std::time::Duration::from_millis(millis as u64)
}

// Where a starting worker is, judged by the bytes it has read in all: the voice file goes first
// (its hash is always taken), the model file after it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LoadPhase {
    // Bytes of the model file read so far.
    Reading(u64),
    // The model file is read through; the trial passes run.
    Warming,
}

pub(crate) fn load_phase(read: u64, model_bytes: u64, vad_bytes: u64) -> LoadPhase {
    let model_read = read.saturating_sub(vad_bytes);
    if model_read >= model_bytes {
        LoadPhase::Warming
    } else {
        LoadPhase::Reading(model_read)
    }
}

// How long the trial passes after the load may take; counted from the moment the load is over.
pub(crate) fn warm_timeout() -> std::time::Duration {
    std::time::Duration::from_secs(WARM_SECS)
}

// The fallback notices already shown in this run, per model and reason, so a PC without a usable
// adapter is told once and not at every dictation start. A card that stopped working is told at
// every failure: each one moves that session to the processor.
#[derive(Default)]
pub(crate) struct ShownNotices(HashSet<(&'static str, Unavailable)>);

impl ShownNotices {
    // True the first time a (model, reason) pair is seen, and every time for a failure.
    pub(crate) fn first(&mut self, model: &'static str, reason: Unavailable) -> bool {
        self.0.insert((model, reason)) || reason == Unavailable::Failed
    }
}

pub(crate) use crate::whisper::required_bytes;

// The adapters worth trying for a model, best first: software adapters and those without room
// for the model are dropped, the rest sorted by dedicated memory, largest first. The sort is
// stable, so adapters with equal memory keep the order DXGI listed them in. A PC can list one
// card twice (a second driver entry the Vulkan runtime does not know), so the caller tries the
// candidates in order instead of trusting the first.
pub(crate) fn rank_adapters(adapters: &[Adapter], model_bytes: u64) -> Vec<Adapter> {
    let need = required_bytes(model_bytes);
    let mut ranked: Vec<Adapter> = adapters
        .iter()
        .filter(|a| !a.software && u128::from(a.dedicated_bytes) >= need)
        .cloned()
        .collect();
    ranked.sort_by_key(|a| std::cmp::Reverse(a.dedicated_bytes));
    ranked
}

// The ranked adapters, or why there is none: no hardware adapter at all, or none with room.
pub(crate) fn candidates(adapters: &[Adapter], model_bytes: u64) -> Result<Vec<Adapter>, Unavailable> {
    let ranked = rank_adapters(adapters, model_bytes);
    if !ranked.is_empty() {
        Ok(ranked)
    } else if adapters.iter().any(|a| !a.software) {
        Err(Unavailable::LowMemory)
    } else {
        Err(Unavailable::NoAdapter)
    }
}

pub(crate) fn adapters() -> windows::core::Result<Vec<Adapter>> {
    // SAFETY: DXGI returns reference-counted interfaces and initialized adapter descriptions.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut adapters = Vec::new();
        for index in 0.. {
            let adapter = match factory.EnumAdapters1(index) {
                Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => return Ok(adapters),
                result => result?,
            };
            let desc = adapter.GetDesc1()?;
            let end = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            let mut luid = [0; 8];
            luid[..4].copy_from_slice(&desc.AdapterLuid.LowPart.to_le_bytes());
            luid[4..].copy_from_slice(&desc.AdapterLuid.HighPart.to_le_bytes());
            adapters.push(Adapter {
                name: String::from_utf16_lossy(&desc.Description[..end]),
                dedicated_bytes: desc.DedicatedVideoMemory as u64,
                software: desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0,
                luid,
            });
        }
        unreachable!()
    }
}

// The best usable adapter's dedicated memory for the recommendation: the first ranked adapter
// that has not already failed for this model.
pub(crate) fn recommendation_fit(model: &'static crate::whisper::WhisperModel) -> Option<crate::whisper::GpuFit> {
    let all = adapters().ok()?;
    rank_adapters(&all, model.asset.bytes)
        .into_iter()
        .find(|a| !worker::worker_failed(WorkerKey { model: model.id, luid: a.luid }))
        .map(|a| {
            let large_failed = crate::whisper::whisper_model(crate::whisper::WHISPER_LARGE_Q5)
                .is_some_and(|large| worker::worker_failed(WorkerKey { model: large.id, luid: a.luid }));
            crate::whisper::GpuFit { dedicated_bytes: a.dedicated_bytes, software: a.software, large_failed }
        })
}

// Whether the user setting allows the graphics card. A setting that was never written reads as
// on; only an explicit off is honoured.
pub(crate) fn enabled(flags: &std::collections::HashMap<String, bool>) -> bool {
    flags.get(SETTING).copied().unwrap_or(true)
}

// How the graphics card setting stands for a session: switched off, never touched (reads as on),
// or switched on by the user. Only the last one is told about a card that cannot be used: a PC
// that never asked for the card has no use for a notice about it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GpuChoice {
    Off,
    Default,
    On,
}

impl GpuChoice {
    pub(crate) fn from_flags(flags: &std::collections::HashMap<String, bool>) -> Self {
        match flags.get(SETTING) {
            Some(false) => GpuChoice::Off,
            Some(true) => GpuChoice::On,
            None => GpuChoice::Default,
        }
    }

    pub(crate) fn uses_gpu(self) -> bool {
        self != GpuChoice::Off
    }
}

// Whether a fallback to the processor is announced: a card that failed to start always is, a
// missing adapter or too little memory only when the user switched the card on.
pub(crate) fn announces(reason: Unavailable, choice: GpuChoice) -> bool {
    match reason {
        Unavailable::Failed | Unavailable::Parked => true,
        Unavailable::NoAdapter | Unavailable::LowMemory => choice == GpuChoice::On,
    }
}

// Whether writing this text setting frees the idle worker: the dictation engine leaves Whisper, or
// another model is chosen than the one the worker holds (an empty choice means "the recommended
// one", which can still be this one).
pub(crate) fn text_setting_frees_worker(key: &str, value: &str, held_model: &str) -> bool {
    match key {
        "voiceEngine" => value != crate::whisper_cmds::VOICE_ENGINE_WHISPER,
        "whisperModel" => !value.is_empty() && value != held_model,
        _ => false,
    }
}

// Whether switching a flag frees the idle worker: only the graphics card going off does.
pub(crate) fn flag_setting_frees_worker(key: &str, enabled: bool) -> bool {
    key == SETTING && !enabled
}

// Whether the worker of a session that began at settings epoch `began` may wait for the next one:
// only when no setting that frees workers was written since (`now` is the epoch at the end).
pub(crate) fn session_may_pool(began: u64, now: u64) -> bool {
    began == now
}

pub(crate) use worker::{
    build_engine, catalog_adapter, pooled_model, release_pool, release_pooled_model, run_worker_if_requested,
    setting_flag_written, setting_text_written,
};
#[cfg(test)]
pub(crate) use worker::settings_epoch;
#[cfg(test)]
pub(crate) use worker::{rig_engine, rig_release, rig_select_gpu};
#[cfg(test)]
pub(crate) use worker::{await_inference, wait_for_exit, wait_ready, InferenceError, PoolKey, Reply, Request};

mod worker {
    use super::*;
    use crate::ffmpeg::KillOnCloseJob;
    use crate::whisper::{
        vad_downloaded, verify_engine_files_trusting, verified_stamp, whisper_dir, whisper_model, FileStamp, WhisperModel,
    };
    use crate::whisper_progress::{process_read_bytes, LoadReporter};
    use crate::whisper_audio::Transcribe;
    use crate::whisper_engine::real::{build_engine as build_checked_cpu_engine, build_engine_reporting, WhisperTranscriber};
    use crate::whisper_pool::WorkerPool;
    use serde::{de::DeserializeOwned, Deserialize, Serialize};
    use std::ffi::{c_char, c_void, CStr};
    use std::fs::File;
    use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{mpsc, Arc, LazyLock, Mutex, OnceLock};
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Emitter};
    use windows::core::{s, w, BOOL, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{
        SetHandleInformation, HANDLE, HANDLE_FLAGS, HANDLE_FLAG_INHERIT, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows::Win32::Security::SECURITY_ATTRIBUTES;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    use windows::Win32::System::Threading::{
        CreateProcessW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList, TerminateProcess,
        UpdateProcThreadAttribute, WaitForSingleObject, EXTENDED_STARTUPINFO_PRESENT, INFINITE,
        LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
        PROC_THREAD_ATTRIBUTE_JOB_LIST, STARTF_FORCEOFFFEEDBACK, STARTF_USESTDHANDLES, STARTUPINFOEXW,
    };

    const WORKER_ARG: &str = "--whisper-vulkan-worker";
    const POLL: Duration = Duration::from_millis(100);
    const INFERENCE_TIMEOUT: Duration = Duration::from_secs(60);
    const EXIT_TIMEOUT: Duration = Duration::from_secs(2);
    const MAX_MESSAGE: u64 = 8 * 1024 * 1024;
    const MAX_SAMPLES: usize =
        (crate::whisper_audio::PHRASE_MAX_SECS + 1) * crate::whisper_audio::WHISPER_RATE as usize;

    static ACTIVE_ADAPTER: Mutex<Option<(&'static str, String)>> = Mutex::new(None);
    static FAILED_WORKERS: LazyLock<Mutex<FailedWorkers>> = LazyLock::new(Mutex::default);
    static SHOWN_NOTICES: LazyLock<Mutex<ShownNotices>> = LazyLock::new(Mutex::default);
    // The worker of the last session, kept loaded for the keep time so the next dictation starts at once.
    static POOL: WorkerPool<PoolKey, GpuWorker> = WorkerPool::new();

    // What a pooled worker was built for: the model on an adapter, the model file as it was when
    // the worker loaded it (a replaced file is not the model the worker holds), and whether the
    // voice-activity file was there (the worker decides on it once, when it starts).
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) struct PoolKey {
        pub(crate) worker: WorkerKey,
        pub(crate) stamp: Option<FileStamp>,
        pub(crate) vad: bool,
    }

    // Frees the idle worker before a model file is deleted.
    pub(crate) fn release_pooled_model(model: &str) {
        POOL.remove_if(|key| key.worker.model == model);
    }

    // Frees the idle worker whatever it holds (the app exits, the card is switched off).
    pub(crate) fn release_pool() {
        POOL.remove_if(|_| true);
    }

    // The model the idle worker holds in video memory.
    pub(crate) fn pooled_model() -> Option<&'static str> {
        POOL.held_key().map(|key| key.worker.model)
    }

    // Counts the settings changes that can make a worker unfit; a session that began under an older
    // number does not hand its worker to the pool when it ends.
    static SETTINGS_EPOCH: AtomicU64 = AtomicU64::new(0);

    pub(crate) fn settings_epoch() -> u64 {
        SETTINGS_EPOCH.load(Ordering::SeqCst)
    }

    // A text setting was written: frees the idle worker when it no longer fits the settings, and
    // keeps the worker of a running session from being pooled when it ends. The number moves
    // first, so a session that ends right now sees it under the pool lock.
    pub(crate) fn setting_text_written(key: &str, value: &str) {
        // Which model a running session holds is not known here: any other choice than "the
        // recommended one" counts as a change.
        if text_setting_frees_worker(key, value, "") {
            SETTINGS_EPOCH.fetch_add(1, Ordering::SeqCst);
        }
        POOL.remove_if(|held| text_setting_frees_worker(key, value, held.worker.model));
    }

    // A flag was written: frees the idle worker when the card was switched off, and keeps the
    // worker of a running session from being pooled when it ends.
    pub(crate) fn setting_flag_written(key: &str, enabled: bool) {
        if flag_setting_frees_worker(key, enabled) {
            SETTINGS_EPOCH.fetch_add(1, Ordering::SeqCst);
            release_pool();
        }
    }

    // The adapter a model runs on: the one that worked, else the first one a start would try.
    pub(crate) fn catalog_adapter(model: &WhisperModel, dir: &Path) -> Option<String> {
        adapter_name(model.id).or_else(|| {
            let size = std::fs::metadata(dir.join(model.asset.file)).ok()?.len();
            let ranked = rank_adapters(&adapters().ok()?, size);
            ranked
                .into_iter()
                .find(|a| !worker_failed(WorkerKey { model: model.id, luid: a.luid }))
                .map(|a| a.name)
        })
    }

    fn adapter_name(model: &str) -> Option<String> {
        ACTIVE_ADAPTER
            .lock()
            .ok()?
            .as_ref()
            .filter(|(id, _)| *id == model)
            .map(|(_, name)| name.clone())
    }

    fn publish_device(app: &AppHandle, model: &'static str, adapter: Option<String>, fallback: Option<Unavailable>) {
        let next = adapter.map(|name| (model, name));
        let mut active = ACTIVE_ADAPTER.lock().unwrap_or_else(|e| e.into_inner());
        let changed = *active != next;
        *active = next;
        drop(active);
        let fallback = fallback.filter(|&reason| {
            SHOWN_NOTICES.lock().unwrap_or_else(|e| e.into_inner()).first(model, reason)
        });
        if changed || fallback.is_some() {
            let notice = fallback.map(|reason| match reason {
                Unavailable::NoAdapter => "whisperGpuNoAdapter",
                Unavailable::LowMemory => "whisperGpuLowMemory",
                Unavailable::Failed | Unavailable::Parked => "whisperGpuFailed",
            });
            let _ = app.emit("whisper-device", notice);
        }
    }

    fn record_failure(key: WorkerKey) -> Option<Unavailable> {
        FAILED_WORKERS.lock().unwrap_or_else(|e| e.into_inner()).record(key)
    }

    fn clear_failures(key: WorkerKey) {
        FAILED_WORKERS.lock().unwrap_or_else(|e| e.into_inner()).clear(key);
    }

    pub(super) fn worker_failed(key: WorkerKey) -> bool {
        FAILED_WORKERS.lock().unwrap_or_else(|e| e.into_inner()).contains(key)
    }

    pub(crate) fn build_engine(
        app: &AppHandle,
        model: &'static WhisperModel,
        dir: &Path,
        abort: Arc<AtomicBool>,
        use_gpu: GpuChoice,
        progress: &LoadReporter,
    ) -> Result<Box<dyn Transcribe + Send>, String> {
        let epoch = settings_epoch();
        if !use_gpu.uses_gpu() {
            release_pool();
        }
        let fallback = if use_gpu.uses_gpu() {
            let size = std::fs::metadata(dir.join(model.asset.file)).map(|m| m.len());
            match size
                .map_err(|_| Unavailable::NoAdapter)
                .and_then(|size| candidates(&adapters().map_err(|_| Unavailable::NoAdapter)?, size))
            {
                Ok(ranked) => {
                    let mut any_failed = false;
                    let stamp = verified_stamp(dir, model);
                    let vad = vad_downloaded(dir);
                    let vad_bytes = if vad { crate::whisper::WHISPER_VAD.bytes } else { 0 };
                    let usable: Vec<(Adapter, PoolKey)> = ranked
                        .into_iter()
                        .map(|adapter| {
                            let worker = WorkerKey { model: model.id, luid: adapter.luid };
                            (adapter, PoolKey { worker, stamp, vad })
                        })
                        .filter(|(_, pool_key)| !worker_failed(pool_key.worker))
                        .collect();
                    // Every candidate has failed too often in this run: the processor it is, said once.
                    let parked = usable.is_empty();
                    // A worker for another model or file goes before this one loads, so two models
                    // never sit in video memory at once.
                    POOL.remove_if(|held| usable.iter().all(|(_, pool_key)| pool_key != held));
                    for (adapter, pool_key) in usable {
                        let key = pool_key.worker;
                        let reused = POOL.take(&pool_key).and_then(GpuWorker::reuse);
                        let started = match reused {
                            Some(worker) => Ok(worker),
                            None => GpuWorker::start(key, model.asset.bytes, vad_bytes, stamp, &abort, progress),
                        };
                        match started {
                            Ok(worker) => {
                                publish_device(app, model.id, Some(adapter.name), None);
                                return Ok(Box::new(GpuTranscriber {
                                    gpu: Some(worker),
                                    cpu: None,
                                    app: app.clone(),
                                    model,
                                    key,
                                    stamp,
                                    vad,
                                    epoch,
                                    dir: dir.to_owned(),
                                    abort,
                                }));
                            }
                            // A load given up says nothing about the card, and nothing waits for
                            // another adapter or the processor.
                            Err(_) if abort.load(Ordering::Relaxed) => {
                                return Err("the model load was given up".to_string());
                            }
                            Err(_) => {
                                record_failure(key);
                                any_failed = true;
                            }
                        }
                    }
                    // Failures are announced when they happen, once per failed start.
                    if any_failed {
                        Some(Unavailable::Failed)
                    } else {
                        parked.then_some(Unavailable::Parked)
                    }
                }
                // The processor runs this session: a worker kept for another one would only hold video memory.
                Err(reason) => {
                    release_pool();
                    Some(reason)
                }
            }
        } else {
            None
        };
        publish_device(app, model.id, None, fallback.filter(|&reason| announces(reason, use_gpu)));
        build_engine_reporting(model, dir, abort, progress)
    }

    struct GpuTranscriber {
        gpu: Option<GpuWorker>,
        cpu: Option<Box<dyn Transcribe + Send>>,
        app: AppHandle,
        model: &'static WhisperModel,
        key: WorkerKey,
        stamp: Option<FileStamp>,
        vad: bool,
        // The settings epoch when the session began.
        epoch: u64,
        dir: PathBuf,
        abort: Arc<AtomicBool>,
    }

    impl GpuTranscriber {
        fn report_failure(&self) {
            publish_device(&self.app, self.model.id, None, record_failure(self.key));
        }

        fn run(
            &mut self,
            samples: &[f32],
            lang: Option<&str>,
            cancel: Option<Arc<AtomicBool>>,
        ) -> Result<String, String> {
            if let Some(worker) = &mut self.gpu {
                match worker.transcribe(samples, lang, &self.abort, cancel.as_deref()) {
                    Ok(text) => return Ok(text),
                    Err(InferenceError::Cancelled) => return Ok(String::new()),
                    Err(InferenceError::Failed) => {
                        self.report_failure();
                        // Drop the child before loading the CPU context.
                        self.gpu = None;
                    }
                }
            }
            if self.cpu.is_none() {
                self.cpu = Some(build_checked_cpu_engine(self.model, &self.dir, self.abort.clone())?);
            }
            let cpu = self.cpu.as_mut().expect("CPU engine loaded");
            match cancel {
                Some(cancel) => cpu.transcribe_cancellable(samples, lang, &cancel),
                None => cpu.transcribe(samples, lang),
            }
        }
    }

    impl Drop for GpuTranscriber {
        fn drop(&mut self) {
            let Some(mut worker) = self.gpu.take() else { return };
            if worker.has_failed() {
                self.report_failure();
            } else if worker.is_reusable() {
                clear_failures(self.key);
                // The model stays loaded for the next session; the worker is freed after the keep time.
                // A card, engine or model switched during the session means it is not wanted.
                let key = PoolKey { worker: self.key, stamp: self.stamp, vad: self.vad };
                if POOL.put_while(key, worker, Instant::now(), || session_may_pool(self.epoch, settings_epoch())) {
                    POOL.spawn_sweeper(&crate::whisper_keep::CLOCK);
                }
            }
        }
    }

    impl Transcribe for GpuTranscriber {
        fn transcribe(&mut self, samples: &[f32], lang: Option<&str>) -> Result<String, String> {
            self.run(samples, lang, None)
        }

        fn transcribe_cancellable(
            &mut self,
            samples: &[f32],
            lang: Option<&str>,
            cancel: &Arc<AtomicBool>,
        ) -> Result<String, String> {
            self.run(samples, lang, Some(cancel.clone()))
        }
    }

    #[derive(Serialize, Deserialize)]
    pub(crate) enum Request {
        Transcribe {
            samples: Vec<f32>,
            lang: Option<String>,
            preview: bool,
        },
        Cancel,
        // A new session starts on a worker that served an earlier one: forget what it heard.
        Reset,
    }

    #[derive(Serialize, Deserialize)]
    pub(crate) enum Reply {
        Ready([u8; 8]),
        Text(String),
        Cancelled,
        Failed,
    }

    fn write_message(msg: &impl Serialize, output: &mut impl Write) -> io::Result<()> {
        serde_json::to_writer(&mut *output, msg)?;
        output.write_all(b"\n")?;
        output.flush()
    }

    fn read_message<T: DeserializeOwned>(input: &mut impl BufRead) -> io::Result<T> {
        let mut line = Vec::new();
        input.take(MAX_MESSAGE).read_until(b'\n', &mut line)?;
        if line.last() != Some(&b'\n') {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
        }
        Ok(serde_json::from_slice(&line)?)
    }

    #[derive(Debug, Eq, PartialEq)]
    pub(crate) enum InferenceError {
        Cancelled,
        Failed,
    }

    // How often `poll` runs while the worker has not answered yet.
    const READY_POLL: Duration = Duration::from_millis(100);

    // Waits for the worker's ready message for `timeout`. `poll` runs every READY_POLL and says
    // whether the load is over and the trial passes run; the first time it does, the wait starts
    // again with `warm_timeout`, so a slow load does not eat the time the trial passes need.
    // `abort` gives the load up at once.
    pub(crate) fn wait_ready(
        replies: &mpsc::Receiver<Reply>,
        luid: [u8; 8],
        timeout: Duration,
        warm_timeout: Duration,
        abort: &AtomicBool,
        poll: &mut dyn FnMut() -> bool,
    ) -> io::Result<()> {
        let mut deadline = Instant::now() + timeout;
        let mut warming = false;
        loop {
            if abort.load(Ordering::Relaxed) {
                return Err(io::Error::from(io::ErrorKind::Interrupted));
            }
            let slice = deadline.saturating_duration_since(Instant::now()).min(READY_POLL);
            match replies.recv_timeout(slice) {
                Ok(Reply::Ready(actual)) if actual == luid => return Ok(()),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if Instant::now() >= deadline {
                        return Err(io::Error::from(io::ErrorKind::TimedOut));
                    }
                    if poll() && !warming {
                        warming = true;
                        deadline = Instant::now() + warm_timeout;
                    }
                }
                _ => return Err(io::Error::other("Vulkan model load failed")),
            }
        }
    }

    pub(crate) fn await_inference(
        replies: &mpsc::Receiver<Reply>,
        requests: &mpsc::SyncSender<Request>,
        deadline: Instant,
        abort: &AtomicBool,
        cancel: Option<&AtomicBool>,
    ) -> Result<String, InferenceError> {
        let mut sent_cancel = false;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(InferenceError::Failed);
            }
            match replies.recv_timeout(POLL.min(remaining)) {
                Ok(Reply::Text(text)) => return Ok(text),
                Ok(Reply::Cancelled) => return Err(InferenceError::Cancelled),
                Ok(_) | Err(mpsc::RecvTimeoutError::Disconnected) => return Err(InferenceError::Failed),
                Err(mpsc::RecvTimeoutError::Timeout) if abort.load(Ordering::Relaxed) => {
                    return Err(InferenceError::Cancelled);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if !sent_cancel && cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                        requests.try_send(Request::Cancel).map_err(|_| InferenceError::Failed)?;
                        sent_cancel = true;
                    }
                }
            }
        }
    }

    pub(crate) fn wait_for_exit(mut exited: impl FnMut() -> io::Result<bool>, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            match exited() {
                Ok(true) => return true,
                Ok(false) => {}
                Err(_) => return false,
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return false;
            }
            std::thread::sleep(remaining.min(Duration::from_millis(25)));
        }
    }

    struct WorkerChild(OwnedHandle);

    impl WorkerChild {
        fn handle(&self) -> HANDLE {
            HANDLE(self.0.as_raw_handle())
        }

        fn try_wait(&self) -> io::Result<bool> {
            // SAFETY: the owned process handle stays open for this call.
            match unsafe { WaitForSingleObject(self.handle(), 0) } {
                WAIT_OBJECT_0 => Ok(true),
                WAIT_TIMEOUT => Ok(false),
                _ => Err(io::Error::last_os_error()),
            }
        }

        fn kill(&self) {
            // SAFETY: the owned handle identifies the worker process.
            let _ = unsafe { TerminateProcess(self.handle(), 1) };
        }

        fn wait(self) {
            // SAFETY: the detached thread owns the process handle until this returns.
            let _ = unsafe { WaitForSingleObject(self.handle(), INFINITE) };
        }
    }

    struct SpawnAttributes(Vec<usize>);

    impl SpawnAttributes {
        fn new() -> io::Result<Self> {
            let mut size = 0;
            // SAFETY: querying with a null list writes the required buffer size.
            let _ = unsafe { InitializeProcThreadAttributeList(None, 2, Some(0), &mut size) };
            if size == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut storage = vec![0; size.div_ceil(std::mem::size_of::<usize>())];
            // SAFETY: storage is aligned and at least as large as the queried size.
            unsafe {
                InitializeProcThreadAttributeList(
                    Some(LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast())),
                    2,
                    Some(0),
                    &mut size,
                )?;
            }
            Ok(Self(storage))
        }

        fn as_ptr(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
            LPPROC_THREAD_ATTRIBUTE_LIST(self.0.as_mut_ptr().cast())
        }

        unsafe fn set_handles(&mut self, attribute: u32, handles: &[HANDLE]) -> io::Result<()> {
            // SAFETY: the caller keeps the handle array alive until the list is deleted.
            unsafe {
                UpdateProcThreadAttribute(
                    self.as_ptr(),
                    0,
                    attribute as usize,
                    Some(handles.as_ptr().cast()),
                    std::mem::size_of_val(handles),
                    None,
                    None,
                )?;
            }
            Ok(())
        }
    }

    impl Drop for SpawnAttributes {
        fn drop(&mut self) {
            // SAFETY: the initialized list is still in its original allocation.
            unsafe { DeleteProcThreadAttributeList(self.as_ptr()) };
        }
    }

    fn worker_pipe(security: &SECURITY_ATTRIBUTES, parent_reads: bool) -> io::Result<(File, OwnedHandle)> {
        let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
        // SAFETY: both output pointers and the security attributes are valid for this call.
        if !unsafe { CreatePipe(&mut read, &mut write, security, 0) }.as_bool() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: success returned two distinct handles owned by this process.
        let (read, write) = unsafe {
            (
                OwnedHandle::from_raw_handle(read.0),
                OwnedHandle::from_raw_handle(write.0),
            )
        };
        let (parent, child) = if parent_reads { (read, write) } else { (write, read) };
        // SAFETY: the parent end stays open and can be marked noninheritable.
        unsafe { SetHandleInformation(HANDLE(parent.as_raw_handle()), HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0))? };
        Ok((File::from(parent), child))
    }

    fn spawn_worker(key: WorkerKey, trusted: Option<FileStamp>) -> io::Result<(WorkerChild, KillOnCloseJob, File, File)> {
        let security = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            bInheritHandle: true.into(),
            ..Default::default()
        };
        let (input, child_input) = worker_pipe(&security, false)?;
        let (output, child_output) = worker_pipe(&security, true)?;
        // SAFETY: NUL and the security attributes are valid for this call.
        let child_error = unsafe {
            CreateFileW(
                w!("NUL"),
                FILE_GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                Some(&security),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )?
        };
        // SAFETY: opening NUL returned an owned handle.
        let child_error = unsafe { OwnedHandle::from_raw_handle(child_error.0) };
        let job = KillOnCloseJob::new().ok_or_else(|| io::Error::other("could not create Vulkan worker job"))?;
        let inherited = [
            HANDLE(child_input.as_raw_handle()),
            HANDLE(child_output.as_raw_handle()),
            HANDLE(child_error.as_raw_handle()),
        ];
        let jobs = [job.0];
        let mut attributes = SpawnAttributes::new()?;
        // SAFETY: both arrays and their handles outlive the attribute list. Assigning the job
        // at creation prevents a parent crash from stranding an unassigned worker.
        unsafe {
            attributes.set_handles(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &inherited)?;
            attributes.set_handles(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;
        }
        let mut startup = STARTUPINFOEXW::default();
        startup.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES | STARTF_FORCEOFFFEEDBACK;
        startup.StartupInfo.hStdInput = inherited[0];
        startup.StartupInfo.hStdOutput = inherited[1];
        startup.StartupInfo.hStdError = inherited[2];
        startup.lpAttributeList = attributes.as_ptr();
        // The test binary cannot serve as the worker: the measuring rig names the app's own build.
        #[cfg(test)]
        let exe_path = match std::env::var_os("WHISPER_RIG_WORKER_EXE") {
            Some(path) => PathBuf::from(path),
            None => std::env::current_exe()?,
        };
        #[cfg(not(test))]
        let exe_path = std::env::current_exe()?;
        let exe: Vec<u16> = exe_path.as_os_str().encode_wide().collect();
        let mut tail = format!("\" {WORKER_ARG} {} {:016x}", key.model, u64::from_le_bytes(key.luid));
        if let Some(stamp) = trusted {
            tail.push(' ');
            tail.push_str(&stamp.encode());
        }
        if let Some(custom) = crate::whisper_custom::lookup(key.model) {
            tail.push(' ');
            tail.push_str(&crate::whisper_custom::encode_path_arg(custom.asset.file));
        }
        if let Some(dir) = crate::whisper_move::dir_arg() {
            tail.push(' ');
            tail.push_str(&dir);
        }
        let mut command: Vec<u16> = std::iter::once(b'"' as u16)
            .chain(exe.iter().copied())
            .chain(tail.encode_utf16())
            .chain(std::iter::once(0))
            .collect();
        let exe: Vec<u16> = exe.into_iter().chain(std::iter::once(0)).collect();
        let mut process = PROCESS_INFORMATION::default();
        // SAFETY: the string buffers, startup information, attributes and handles remain
        // valid for creation. Only the listed standard handles can be inherited.
        unsafe {
            CreateProcessW(
                PCWSTR(exe.as_ptr()),
                Some(PWSTR(command.as_mut_ptr())),
                None,
                None,
                true,
                EXTENDED_STARTUPINFO_PRESENT | PROCESS_CREATION_FLAGS(crate::CREATE_NO_WINDOW),
                None,
                PCWSTR::null(),
                &startup.StartupInfo,
                &mut process,
            )?;
            let _thread = OwnedHandle::from_raw_handle(process.hThread.0);
            Ok((
                WorkerChild(OwnedHandle::from_raw_handle(process.hProcess.0)),
                job,
                input,
                output,
            ))
        }
    }

    // Native Vulkan errors can terminate the process. The model and all driver calls live in a
    // windowless child so a broken driver or lost device becomes a closed pipe in the app.
    struct GpuWorker {
        child: Option<WorkerChild>,
        job: Option<KillOnCloseJob>,
        requests: mpsc::SyncSender<Request>,
        replies: mpsc::Receiver<Reply>,
        // A request was sent and its answer has not been read: the worker is busy or an answer
        // is still on its way, so it cannot serve another session.
        outstanding: bool,
    }

    impl GpuWorker {
        fn start(
            key: WorkerKey,
            model_bytes: u64,
            vad_bytes: u64,
            trusted: Option<FileStamp>,
            abort: &AtomicBool,
            progress: &LoadReporter,
        ) -> io::Result<Self> {
            let (child, job, stdin, stdout) = spawn_worker(key, trusted)?;
            let (send, replies) = mpsc::channel();
            let (requests, outgoing) = mpsc::sync_channel(2);
            let worker = Self {
                child: Some(child),
                job: Some(job),
                requests,
                replies,
                outstanding: false,
            };
            let write_failure = send.clone();
            std::thread::Builder::new()
                .name("whisper-gpu-requests".into())
                .spawn(move || {
                    let mut output = BufWriter::new(stdin);
                    for request in outgoing {
                        if write_message(&request, &mut output).is_err() {
                            let _ = write_failure.send(Reply::Failed);
                            break;
                        }
                    }
                })?;
            std::thread::Builder::new()
                .name("whisper-gpu-replies".into())
                .spawn(move || {
                    let mut input = BufReader::new(stdout);
                    while let Ok(reply) = read_message(&mut input) {
                        if send.send(reply).is_err() {
                            return;
                        }
                    }
                    let _ = send.send(Reply::Failed);
                })?;
            // The worker reads the voice file (when there is one) and then the model file once from
            // front to back; what it has read says how far the load is. Once the whole model file is
            // read it runs its trial passes before it reports ready.
            let mut loaded_at: Option<Instant> = None;
            wait_ready(&worker.replies, key.luid, ready_timeout(model_bytes), warm_timeout(), abort, &mut || {
                let read = worker.child.as_ref().and_then(|child| process_read_bytes(Some(child.handle())));
                match read.map(|read| load_phase(read, model_bytes, vad_bytes)) {
                    Some(LoadPhase::Warming) => {
                        progress.warming(loaded_at.get_or_insert_with(Instant::now).elapsed());
                        true
                    }
                    Some(LoadPhase::Reading(read)) => {
                        progress.read_so_far(read, model_bytes);
                        false
                    }
                    None => false,
                }
            })?;
            Ok(worker)
        }

        fn has_failed(&mut self) -> bool {
            self.replies.try_iter().any(|reply| matches!(reply, Reply::Failed))
                || self
                    .child
                    .as_ref()
                    .is_some_and(|child| matches!(child.try_wait(), Ok(true)))
        }

        // Whether the worker can serve the next session: alive and with no answer owed.
        fn is_reusable(&mut self) -> bool {
            !self.outstanding && !self.has_failed()
        }

        // A worker taken from the pool, told to forget the earlier session; None when it cannot
        // take the message or has died meanwhile.
        fn reuse(mut self) -> Option<Self> {
            (self.is_reusable() && self.requests.try_send(Request::Reset).is_ok()).then_some(self)
        }

        fn transcribe(
            &mut self,
            samples: &[f32],
            lang: Option<&str>,
            abort: &AtomicBool,
            cancel: Option<&AtomicBool>,
        ) -> Result<String, InferenceError> {
            if abort.load(Ordering::Relaxed) || cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err(InferenceError::Cancelled);
            }
            let deadline = Instant::now() + INFERENCE_TIMEOUT;
            self.requests
                .try_send(Request::Transcribe {
                    samples: samples.to_vec(),
                    lang: lang.map(str::to_owned),
                    preview: cancel.is_some(),
                })
                .map_err(|_| InferenceError::Failed)?;
            self.outstanding = true;
            let result = await_inference(&self.replies, &self.requests, deadline, abort, cancel);
            // Text and the worker's own "cancelled" are answers; a stop that cut the wait short
            // (the session's abort) leaves the answer on its way.
            self.outstanding = !(result.is_ok() || (result == Err(InferenceError::Cancelled) && !abort.load(Ordering::Relaxed)));
            result
        }
    }

    // The measuring rig's stand-in for the pool: the worker of the last rig session.
    #[cfg(test)]
    static RIG_POOL: Mutex<Option<GpuWorker>> = Mutex::new(None);

    // A live session's engine on a real worker without the app around it. A worker that comes back
    // clean goes to RIG_POOL, so the next session reuses it the way the app's pool does.
    #[cfg(test)]
    pub(crate) struct RigEngine {
        worker: Option<GpuWorker>,
        abort: Arc<AtomicBool>,
    }

    // Returns the engine, the adapter's name, whether a kept worker was reused, and the time the start took.
    #[cfg(test)]
    pub(crate) fn rig_engine(
        model: &'static WhisperModel,
        dir: &Path,
        abort: Arc<AtomicBool>,
    ) -> Result<(RigEngine, String, bool, Duration), String> {
        let began = Instant::now();
        let size = std::fs::metadata(dir.join(model.asset.file)).map_err(|e| e.to_string())?.len();
        let found = adapters().map_err(|e| e.to_string())?;
        let adapter = candidates(&found, size)
            .map_err(|reason| format!("{reason:?}"))?
            .into_iter()
            .next()
            .ok_or("no adapter")?;
        let key = WorkerKey { model: model.id, luid: adapter.luid };
        let kept = RIG_POOL.lock().unwrap_or_else(|e| e.into_inner()).take().and_then(GpuWorker::reuse);
        let reused = kept.is_some();
        let worker = match kept {
            Some(worker) => worker,
            None => {
                let vad_bytes = if vad_downloaded(dir) { crate::whisper::WHISPER_VAD.bytes } else { 0 };
                // The bar events a dictation start would send, with the time they came at.
                let t0 = Instant::now();
                let progress = LoadReporter::new(move |stage, pct| println!("LOAD {:>6} ms {stage:?} {pct} %", t0.elapsed().as_millis()));
                let started = GpuWorker::start(key, model.asset.bytes, vad_bytes, verified_stamp(dir, model), &abort, &progress);
                progress.finish();
                println!("LOAD {:>6} ms worker start returned ok={}", t0.elapsed().as_millis(), started.is_ok());
                started.map_err(|e| e.to_string())?
            }
        };
        Ok((RigEngine { worker: Some(worker), abort }, adapter.name, reused, began.elapsed()))
    }

    // Lets a rig load a model on the card inside the test process, the way the worker child does,
    // so it can read the engine's own per-pass signals. Returns the adapter's name.
    #[cfg(test)]
    pub(crate) fn rig_select_gpu(model_bytes: u64) -> Result<String, String> {
        let found = adapters().map_err(|e| e.to_string())?;
        let adapter = candidates(&found, model_bytes)
            .map_err(|reason| format!("{reason:?}"))?
            .into_iter()
            .next()
            .ok_or("no adapter")?;
        let index = select_vulkan_device(adapter.luid).ok_or("no Vulkan device for the adapter")?;
        std::env::set_var("GGML_VK_VISIBLE_DEVICES", index.to_string());
        Ok(adapter.name)
    }

    // Ends the worker the rig kept.
    #[cfg(test)]
    pub(crate) fn rig_release() {
        drop(RIG_POOL.lock().unwrap_or_else(|e| e.into_inner()).take());
    }

    #[cfg(test)]
    impl RigEngine {
        fn run(&mut self, samples: &[f32], lang: Option<&str>, cancel: Option<&AtomicBool>) -> Result<String, String> {
            let worker = self.worker.as_mut().ok_or("worker gone")?;
            match worker.transcribe(samples, lang, &self.abort, cancel) {
                Ok(text) => Ok(text),
                Err(InferenceError::Cancelled) => Ok(String::new()),
                Err(InferenceError::Failed) => Err("the worker failed".to_string()),
            }
        }
    }

    #[cfg(test)]
    impl Transcribe for RigEngine {
        fn transcribe(&mut self, samples: &[f32], lang: Option<&str>) -> Result<String, String> {
            self.run(samples, lang, None)
        }

        fn transcribe_cancellable(
            &mut self,
            samples: &[f32],
            lang: Option<&str>,
            cancel: &Arc<AtomicBool>,
        ) -> Result<String, String> {
            self.run(samples, lang, Some(cancel))
        }
    }

    #[cfg(test)]
    impl Drop for RigEngine {
        fn drop(&mut self) {
            if let Some(mut worker) = self.worker.take() {
                if worker.is_reusable() {
                    *RIG_POOL.lock().unwrap_or_else(|e| e.into_inner()) = Some(worker);
                }
            }
        }
    }

    impl Drop for GpuWorker {
        fn drop(&mut self) {
            if let Some(child) = self.child.take() {
                child.kill();
                drop(self.job.take());
                if !wait_for_exit(|| child.try_wait(), EXIT_TIMEOUT) {
                    let _ = std::thread::Builder::new()
                        .name("whisper-gpu-reaper".into())
                        .spawn(move || child.wait());
                }
            }
        }
    }

    pub(crate) fn run_worker_if_requested() -> bool {
        let mut args = std::env::args_os().skip(1);
        if args.next().is_none_or(|arg| arg != WORKER_ARG) {
            return false;
        }
        if let Some(model) = args.next().and_then(|id| id.into_string().ok()) {
            if let Some(luid) = args.next().and_then(|arg| u64::from_str_radix(arg.to_str()?, 16).ok()) {
                let mut trusted = None;
                let mut path = None;
                for arg in args {
                    let Some(text) = arg.to_str() else { continue };
                    if let Some(dir) = crate::whisper_move::decode_dir_arg(text) {
                        crate::whisper_move::adopt_worker_choice(dir);
                        continue;
                    }
                    match crate::whisper_custom::decode_path_arg(text) {
                        Some(custom) => path = Some(custom),
                        None => trusted = trusted.or_else(|| FileStamp::decode(text)),
                    }
                }
                let _ = run_worker(&model, luid.to_le_bytes(), trusted, path);
            }
        }
        true
    }

    struct Job {
        samples: Vec<f32>,
        lang: Option<String>,
        preview: bool,
        cancel: Arc<AtomicBool>,
    }

    enum Work {
        Run(Job),
        Reset,
    }

    fn run_worker(id: &str, luid: [u8; 8], trusted: Option<FileStamp>, custom_path: Option<String>) -> Option<()> {
        // SAFETY: these process-wide settings only affect the worker, before it loads the driver.
        unsafe {
            SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
            _set_abort_behavior(0, WRITE_ABORT_MSG | CALL_REPORTFAULT);
            if WerSetFlags(WER_FAULT_REPORTING_NO_UI) < 0 {
                return None;
            }
        }
        let model = match custom_path {
            Some(path) => crate::whisper_custom::register_for_worker(id, &path)?,
            None => whisper_model(id)?,
        };
        let profile = crate::whisper::system_profile();
        if !crate::whisper::whisper_supported(&profile) {
            return None;
        }
        let dir = whisper_dir()?;
        let size = std::fs::metadata(dir.join(model.asset.file)).ok()?.len();
        let adapters = adapters().ok()?;
        let expected = adapters.iter().find(|a| a.luid == luid)?;
        if rank_adapters(std::slice::from_ref(expected), size).is_empty() {
            return None;
        }
        let index = select_vulkan_device(luid)?;
        // Index zero in Whisper refers to the adapter whose dedicated memory DXGI reported.
        std::env::set_var("GGML_VK_VISIBLE_DEVICES", index.to_string());
        // SAFETY: the callback only reads messages during native logging and has no user data.
        unsafe {
            whisper_log_set(Some(report_whisper_backend), std::ptr::null_mut());
        }
        let abort = Arc::new(AtomicBool::new(false));
        verify_engine_files_trusting(&dir, model, trusted).ok()?;
        let mut engine = WhisperTranscriber::for_gpu(model, &dir, abort.clone()).ok()?;
        if !GPU_STARTED.load(Ordering::Relaxed) {
            return None;
        }
        // The first pass on the card builds its pipelines; that happens here, while the loading bar
        // still shows, and not on the first phrase. The worker is warm for every later session.
        engine.warm_up();
        let mut stdout = BufWriter::new(io::stdout().lock());
        write_message(&Reply::Ready(luid), &mut stdout).ok()?;
        let (send, jobs) = mpsc::channel();
        std::thread::Builder::new()
            .name("whisper-gpu-input".into())
            .spawn(move || {
                let mut input = io::stdin().lock();
                let mut cancel = Arc::new(AtomicBool::new(false));
                while let Ok(request) = read_message::<Request>(&mut input) {
                    match request {
                        Request::Transcribe { samples, lang, preview } if samples.len() <= MAX_SAMPLES => {
                            cancel = Arc::new(AtomicBool::new(false));
                            if send
                                .send(Work::Run(Job {
                                    samples,
                                    lang,
                                    preview,
                                    cancel: cancel.clone(),
                                }))
                                .is_err()
                            {
                                break;
                            }
                        }
                        Request::Reset => {
                            if send.send(Work::Reset).is_err() {
                                break;
                            }
                        }
                        Request::Cancel => cancel.store(true, Ordering::Relaxed),
                        _ => break,
                    }
                }
                abort.store(true, Ordering::Relaxed);
            })
            .ok()?;
        for work in jobs {
            let job = match work {
                Work::Run(job) => job,
                Work::Reset => {
                    engine.reset_session();
                    continue;
                }
            };
            let result = engine.run(
                &job.samples,
                job.lang.as_deref(),
                job.preview.then(|| job.cancel.clone()),
            );
            let reply = match result {
                _ if job.cancel.load(Ordering::Relaxed) => Reply::Cancelled,
                Ok(text) => Reply::Text(text),
                Err(_) => Reply::Failed,
            };
            write_message(&reply, &mut stdout).ok()?;
        }
        Some(())
    }

    const SEM_FAILCRITICALERRORS: u32 = 0x0001;
    const SEM_NOGPFAULTERRORBOX: u32 = 0x0002;
    const WER_FAULT_REPORTING_NO_UI: u32 = 0x0020;
    const WRITE_ABORT_MSG: u32 = 0x0001;
    const CALL_REPORTFAULT: u32 = 0x0002;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetErrorMode(mode: u32) -> u32;
        fn CreatePipe(read: *mut HANDLE, write: *mut HANDLE, security: *const SECURITY_ATTRIBUTES, size: u32) -> BOOL;
    }

    #[link(name = "wer")]
    unsafe extern "system" {
        fn WerSetFlags(flags: u32) -> i32;
    }

    #[link(name = "ucrt")]
    unsafe extern "C" {
        fn _set_abort_behavior(flags: u32, mask: u32) -> u32;
    }

    static GPU_STARTED: AtomicBool = AtomicBool::new(false);
    type WhisperLog = unsafe extern "C" fn(u32, *const c_char, *mut c_void);

    unsafe extern "C" {
        fn whisper_log_set(callback: Option<WhisperLog>, user_data: *mut c_void);
    }

    unsafe extern "C" fn report_whisper_backend(_: u32, text: *const c_char, _: *mut c_void) {
        // SAFETY: Whisper supplies a nul-terminated message valid until this callback returns.
        let line = unsafe { CStr::from_ptr(text) }.to_bytes();
        if line.starts_with(b"whisper_backend_init_gpu: using Vulkan") {
            GPU_STARTED.store(true, Ordering::Relaxed);
        } else if line.starts_with(b"whisper_backend_init_gpu: failed to initialize Vulkan") {
            GPU_STARTED.store(false, Ordering::Relaxed);
        }
    }

    type Handle = *mut c_void;
    type VulkanFn = unsafe extern "system" fn();
    type WindowsProc = unsafe extern "system" fn() -> isize;
    type GetInstanceProc = unsafe extern "system" fn(Handle, *const c_char) -> Option<VulkanFn>;
    type EnumerateVersion = unsafe extern "system" fn(*mut u32) -> i32;
    type CopyBuffer = unsafe extern "system" fn(Handle, Handle, Handle, u32, *const c_void);
    type GetDeviceFeatures = unsafe extern "system" fn(Handle, *mut c_void);

    struct VulkanLoader {
        get_proc: GetInstanceProc,
        copy_buffer: CopyBuffer,
        get_device_features: GetDeviceFeatures,
    }

    static VULKAN: OnceLock<Option<VulkanLoader>> = OnceLock::new();
    const VERSION_1_0: u32 = 1 << 22;
    const VERSION_1_2: u32 = VERSION_1_0 | (2 << 12);

    unsafe extern "system" fn cpu_only_version(_: *mut u32) -> i32 {
        -3 // VK_ERROR_INITIALIZATION_FAILED
    }

    // ggml asks for Vulkan while registering its backends even when use_gpu is false. Resolve
    // the loader only in the child. In the app, the version query fails and ggml's backend
    // registration skips Vulkan. CPU dictation also works without a Vulkan runtime.
    #[unsafe(export_name = "vkGetInstanceProcAddr")]
    unsafe extern "system" fn whisper_vulkan_get_proc(instance: Handle, name: *const c_char) -> Option<VulkanFn> {
        if let Some(Some(loader)) = VULKAN.get() {
            // SAFETY: forwarded unchanged to the real Vulkan loader.
            return unsafe { (loader.get_proc)(instance, name) };
        }
        // SAFETY: callers supply a non-null nul-terminated Vulkan function name.
        (unsafe { CStr::from_ptr(name) } == c"vkEnumerateInstanceVersion").then(|| {
            // SAFETY: Vulkan stores untyped function pointers and restores the original signature.
            unsafe { std::mem::transmute::<EnumerateVersion, VulkanFn>(cpu_only_version) }
        })
    }

    // The pinned ggml build also links these two entry points directly. Resolve them here so
    // Windows can start the app on a machine without vulkan-1.dll.
    #[unsafe(export_name = "vkCmdCopyBuffer")]
    unsafe extern "system" fn whisper_vulkan_copy_buffer(
        cmd: Handle,
        src: Handle,
        dst: Handle,
        count: u32,
        regions: *const c_void,
    ) {
        let Some(Some(loader)) = VULKAN.get() else {
            std::process::abort()
        };
        // SAFETY: forward the Vulkan arguments unchanged.
        unsafe { (loader.copy_buffer)(cmd, src, dst, count, regions) };
    }

    #[unsafe(export_name = "vkGetPhysicalDeviceFeatures2")]
    unsafe extern "system" fn whisper_vulkan_get_device_features(device: Handle, features: *mut c_void) {
        let Some(Some(loader)) = VULKAN.get() else {
            std::process::abort()
        };
        // SAFETY: forward the Vulkan arguments unchanged.
        unsafe { (loader.get_device_features)(device, features) };
    }

    #[repr(C)]
    struct ApplicationInfo {
        kind: u32,
        next: *const c_void,
        name: *const c_char,
        version: u32,
        engine_name: *const c_char,
        engine_version: u32,
        api_version: u32,
    }

    #[repr(C)]
    struct InstanceCreateInfo {
        kind: u32,
        next: *const c_void,
        flags: u32,
        app: *const ApplicationInfo,
        layer_count: u32,
        layers: *const *const c_char,
        extension_count: u32,
        extensions: *const *const c_char,
    }

    #[repr(C)]
    struct DeviceIds {
        kind: u32,
        next: *mut c_void,
        device_uuid: [u8; 16],
        driver_uuid: [u8; 16],
        luid: [u8; 8],
        node_mask: u32,
        valid_luid: u32,
    }

    #[repr(C)]
    struct DeviceProperties {
        kind: u32,
        next: *mut DeviceIds,
        // Aligned storage for VkPhysicalDeviceProperties. Only the chained IDs are read.
        properties: [u64; 128],
    }

    fn select_vulkan_device(luid: [u8; 8]) -> Option<usize> {
        use std::ptr::{null, null_mut};
        VULKAN
            .get_or_init(|| {
                // SAFETY: keep the system DLL loaded for the life of this child and use the SDK ABI.
                unsafe {
                    let dll =
                        LoadLibraryExW(windows::core::w!("vulkan-1.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
                    let proc = GetProcAddress(dll, s!("vkGetInstanceProcAddr"))?;
                    let copy = GetProcAddress(dll, s!("vkCmdCopyBuffer"))?;
                    let features = GetProcAddress(dll, s!("vkGetPhysicalDeviceFeatures2"))?;
                    Some(VulkanLoader {
                        get_proc: std::mem::transmute::<WindowsProc, GetInstanceProc>(proc),
                        copy_buffer: std::mem::transmute::<WindowsProc, CopyBuffer>(copy),
                        get_device_features: std::mem::transmute::<WindowsProc, GetDeviceFeatures>(features),
                    })
                }
            })
            .as_ref()?;

        macro_rules! function {
            ($instance:expr, $name:expr, $ty:ty) => {
                // SAFETY: Vulkan gives each named entry point the exact signature stated here.
                unsafe { std::mem::transmute::<VulkanFn, $ty>(whisper_vulkan_get_proc($instance, $name.as_ptr())?) }
            };
        }
        let version = function!(null_mut(), c"vkEnumerateInstanceVersion", EnumerateVersion);
        let mut api_version = 0;
        // SAFETY: output points to storage for the API version.
        if unsafe { version(&mut api_version) } != 0 || api_version < VERSION_1_2 {
            return None;
        }
        let app = ApplicationInfo {
            kind: 0,
            next: null(),
            name: c"ggml-vulkan".as_ptr(),
            version: 1,
            engine_name: null(),
            engine_version: 0,
            api_version,
        };
        let info = InstanceCreateInfo {
            kind: 1,
            next: null(),
            flags: 0,
            app: &app,
            layer_count: 0,
            layers: null(),
            extension_count: 0,
            extensions: null(),
        };
        let create = function!(
            null_mut(),
            c"vkCreateInstance",
            unsafe extern "system" fn(*const InstanceCreateInfo, *const c_void, *mut Handle) -> i32
        );
        let mut instance = null_mut();
        // SAFETY: the structs match the Vulkan ABI. All pointers remain valid for the call.
        if unsafe { create(&info, null(), &mut instance) } != 0 {
            return None;
        }
        let destroy = function!(
            instance,
            c"vkDestroyInstance",
            unsafe extern "system" fn(Handle, *const c_void)
        );
        let result = (|| {
            let enumerate = function!(
                instance,
                c"vkEnumeratePhysicalDevices",
                unsafe extern "system" fn(Handle, *mut u32, *mut Handle) -> i32
            );
            let properties = function!(
                instance,
                c"vkGetPhysicalDeviceProperties2",
                unsafe extern "system" fn(Handle, *mut DeviceProperties)
            );
            let mut count = 0;
            // SAFETY: null asks for the device count without writing to a device array.
            if unsafe { enumerate(instance, &mut count, null_mut()) } != 0 || count == 0 {
                return None;
            }
            let mut devices = vec![null_mut(); count as usize];
            // SAFETY: the array has space for count handles and remains valid for the call.
            if unsafe { enumerate(instance, &mut count, devices.as_mut_ptr()) } != 0 {
                return None;
            }
            devices.truncate(count as usize);
            devices.into_iter().enumerate().find_map(|(index, device)| {
                let mut ids = DeviceIds {
                    kind: 1000071004,
                    next: null_mut(),
                    device_uuid: [0; 16],
                    driver_uuid: [0; 16],
                    luid: [0; 8],
                    node_mask: 0,
                    valid_luid: 0,
                };
                let mut props = DeviceProperties {
                    kind: 1000059001,
                    next: &mut ids,
                    properties: [0; 128],
                };
                // SAFETY: the device belongs to this instance and the chained output is writable.
                unsafe {
                    properties(device, &mut props);
                }
                (ids.valid_luid != 0 && ids.luid == luid).then_some(index)
            })
        })();
        // SAFETY: the instance was created above and is no longer used.
        unsafe {
            destroy(instance, null());
        }
        result
    }
}
