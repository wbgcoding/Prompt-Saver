use super::*;

// ---------------------------------------------------------------------------
// Local speech recognition commands: the model catalog, the consented download and the
// removal of a model. The logic lives in `whisper.rs`; these are the thin Tauri wrappers.
// ---------------------------------------------------------------------------

// The setting that picks the dictation engine (a `ui_texts` entry): "whisper" (local, offline)
// or "windows" (Microsoft's online recognition). A value that was never written is "windows":
// an install from before the local engine became the default keeps working as it did.
pub(crate) const VOICE_ENGINE_KEY: &str = "voiceEngine";
pub(crate) const VOICE_ENGINE_WHISPER: &str = "whisper";

// What a fresh install (and a settings reset) starts on: the local engine, so nothing is sent
// anywhere until the user picks the online one. Left unset where the engine cannot run (a
// processor without AVX2, or a build without it), which then dictates through Windows.
pub(crate) fn seed_default_voice_engine(settings: &mut Settings, profile: &SystemProfile) {
    if cfg!(feature = "whisper") && whisper_supported(profile) {
        settings.ui_texts.entry(VOICE_ENGINE_KEY.to_string()).or_insert_with(|| VOICE_ENGINE_WHISPER.to_string());
    }
}

#[derive(Serialize, Clone)]
pub(crate) struct WhisperModelInfo {
    pub(crate) id: &'static str,
    pub(crate) file: &'static str,
    pub(crate) bytes: u64,
    pub(crate) label_key: &'static str,
    pub(crate) quality_key: &'static str,
    pub(crate) page_url: &'static str,
    pub(crate) min_ram_gb: u32,
    pub(crate) downloaded: bool,
    // Dedicated graphics memory the model needs to run on the card.
    pub(crate) vram_bytes: u64,
    // A file the user picked: listed after the built-in models, never downloaded or deleted.
    pub(crate) custom: bool,
    // The name of a custom model (its file name without the extension).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) name: Option<String>,
}

#[derive(Serialize, Clone)]
pub(crate) struct WhisperCatalog {
    pub(crate) models: Vec<WhisperModelInfo>,
    pub(crate) recommended: &'static str,
    pub(crate) profile: SystemProfile,
    pub(crate) vad_downloaded: bool,
    pub(crate) downloading: bool,
    // False on a processor without AVX2: the engine cannot run there.
    pub(crate) supported: bool,
    pub(crate) adapter: Option<String>,
}

pub(crate) fn build_catalog(
    dir: Option<&Path>,
    profile: SystemProfile,
    gpu: Option<GpuFit>,
    custom: &[&'static WhisperModel],
) -> WhisperCatalog {
    let models = WHISPER_MODELS
        .iter()
        .chain(custom.iter().copied())
        .map(|m| WhisperModelInfo {
            id: m.id,
            file: m.asset.file,
            bytes: m.asset.bytes,
            label_key: m.label_key,
            quality_key: m.quality_key,
            page_url: m.page_url,
            min_ram_gb: m.min_ram_gb,
            downloaded: dir.is_some_and(|d| model_downloaded(d, m)),
            vram_bytes: required_bytes(m.asset.bytes).min(u128::from(u64::MAX)) as u64,
            custom: m.is_custom(),
            name: m
                .is_custom()
                .then(|| Path::new(m.asset.file).file_stem().map(|s| s.to_string_lossy().into_owned()))
                .flatten(),
        })
        .collect();
    WhisperCatalog {
        models,
        recommended: recommend(&profile, gpu),
        supported: whisper_supported(&profile),
        profile,
        vad_downloaded: dir.is_some_and(vad_downloaded),
        downloading: WHISPER_DOWNLOAD_RUNNING.load(Ordering::SeqCst),
        adapter: None,
    }
}

// The models with their downloaded state, the one that suits this PC and the PC's profile.
#[tauri::command(async)]
pub(crate) fn whisper_catalog(state: State<'_, Db>) -> WhisperCatalog {
    // A download cut off by an exit or a crash leaves its partial file behind; holding the
    // download slot while sweeping keeps a download from starting under the sweep.
    if let (Some(dir), Some(_claim)) = (whisper_dir(), FlagClaim::take(&WHISPER_DOWNLOAD_RUNNING)) {
        sweep_partial_downloads(&dir);
    }
    let dir = whisper_dir();
    let (flags, custom) = {
        let store = lock(&state);
        crate::whisper_custom::sync_from_settings(&store.settings);
        (store.settings.ui_flags.clone(), crate::whisper_custom::registered())
    };
    let catalog = build_catalog(dir.as_deref(), system_profile(), gpu_fit_for_recommendation(&flags), &custom);
    #[cfg(feature = "whisper")]
    {
        let mut catalog = catalog;
        if let Some(dir) = dir {
            let store = lock(&state);
            let settings = &store.settings;
            if crate::whisper_gpu::enabled(&settings.ui_flags) {
                let chosen = settings.ui_texts.get("whisperModel").map_or("", String::as_str);
                catalog.adapter = pick_session_model(&|m| model_downloaded(&dir, m), chosen, catalog.recommended)
                    .and_then(|model| crate::whisper_gpu::catalog_adapter(model, &dir));
            }
        }
        catalog
    }
    #[cfg(not(feature = "whisper"))]
    {
        let _ = state;
        catalog
    }
}

// The first model a user downloads also switches dictation to Whisper; later downloads leave
// a deliberate choice of engine alone.
pub(crate) fn engine_after_download(was_first: bool, current: Option<&str>) -> Option<&'static str> {
    (was_first && current != Some(VOICE_ENGINE_WHISPER)).then_some(VOICE_ENGINE_WHISPER)
}

// Deletes a downloaded model; refused while a dictation session holds it or while that very
// model downloads (the delete would take the partial file the download is writing).
#[tauri::command(async)]
pub(crate) fn delete_whisper_model(state: State<Db>, model: String) -> Result<(), String> {
    let m = whisper_model(&model).ok_or_else(|| WHISPER_ERR_UNKNOWN.to_string())?;
    if crate::whisper_queue::WHISPER_QUEUE.is_current(m.id) {
        return Err(WHISPER_ERR_BUSY.to_string());
    }
    let dir = whisper_dir().ok_or_else(|| "target dir: no per-user folder".to_string())?;
    // A background check that is reading this file stops first; the file may be about to go. A check
    // on another file goes on.
    let cancelled = crate::whisper_prehash::cancel_for(&dir.join(m.asset.file));
    #[cfg(feature = "whisper")]
    let release_idle = crate::whisper_gpu::release_pooled_model;
    #[cfg(not(feature = "whisper"))]
    let release_idle = |_: &str| {};
    let result = delete_model_releasing(&dir, m, &WHISPER_ACTIVE_MODEL, &release_idle);
    // What the stopped check was on is gone or still there; either way the files that remain are
    // checked in the background again.
    #[cfg(feature = "whisper")]
    if cancelled {
        let store = lock(&state);
        let text = |k: &str| store.settings.ui_texts.get(k).cloned().unwrap_or_default();
        crate::whisper_prehash::schedule(&text("whisperModel"), &text(VOICE_ENGINE_KEY), &store.settings.ui_flags, crate::whisper_prehash::SETTING_DELAY);
    }
    #[cfg(not(feature = "whisper"))]
    let _ = (&state, cancelled);
    result
}

// Hands the user to the folder that holds the downloaded models, so a file can be copied out or
// removed by hand. The path is always the app's own `whisper_dir()`, never taken from the
// frontend; `explorer` gets exactly one argument, no shell involved.
pub(crate) const WHISPER_ERR_FOLDER_OPEN: &str = "whisper-folder-open-failed";

#[tauri::command(async)]
pub(crate) fn open_whisper_folder() -> Result<(), String> {
    let fail = |e: String| {
        append_crash_log(&format!("model folder could not be opened: {e}"));
        WHISPER_ERR_FOLDER_OPEN.to_string()
    };
    let dir = whisper_dir().ok_or_else(|| fail("no per-user folder".to_string()))?;
    fs::create_dir_all(&dir)
        .and_then(|_| std::process::Command::new(crate::webview2::windows_dir_exe("explorer.exe")).arg(&dir).spawn().map(|_| ()))
        .map_err(|e| fail(e.to_string()))
}

// ---------- Test hooks ----------

// Two commands exist only for the automated tests: they act when the process was started with
// PROMPT_SAVER_TEST_HOOKS=1 (read once at start-up) and refuse otherwise.
pub(crate) const TEST_HOOKS_ENV: &str = "PROMPT_SAVER_TEST_HOOKS";
pub(crate) const TEST_HOOKS_OFF: &str = "test-hooks-off";
// The biggest WAV file the file command reads.
#[cfg_attr(not(feature = "whisper"), allow(dead_code))]
const TEST_WAV_MAX_BYTES: u64 = 200 * 1024 * 1024;
static TEST_HOOKS: AtomicBool = AtomicBool::new(false);

pub(crate) fn init_test_hooks() {
    TEST_HOOKS.store(std::env::var(TEST_HOOKS_ENV).is_ok_and(|v| v == "1"), Ordering::SeqCst);
}

// A UNC or device path (\\server\share, //server/share, \\?\...): the file hook reads local
// files only, so opening it can never send the account's credentials to another machine.
pub(crate) fn is_network_or_device_path(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() >= 2 && matches!(b[0], b'\\' | b'/') && matches!(b[1], b'\\' | b'/')
}

pub(crate) fn require_test_hooks(on: bool) -> Result<(), String> {
    if on {
        Ok(())
    } else {
        Err(TEST_HOOKS_OFF.to_string())
    }
}

// A WAV file through the same pipeline a dictation session uses; returns the phrases' texts.
// `model` is a catalog id (default: the one a session would pick), `lang` a BCP-47 tag or "auto".
#[tauri::command(async)]
pub(crate) fn whisper_transcribe_file(path: String, model: Option<String>, lang: Option<String>) -> Result<Vec<String>, String> {
    require_test_hooks(TEST_HOOKS.load(Ordering::SeqCst))?;
    if is_network_or_device_path(&path) {
        return Err("wav-not-local".to_string());
    }
    #[cfg(feature = "whisper")]
    {
        let dir = whisper_dir().ok_or_else(|| "no per-user folder".to_string())?;
        let chosen = model.unwrap_or_default();
        let m = pick_session_model(&|m| model_downloaded(&dir, m), &chosen, recommend(&system_profile(), None))
            .ok_or_else(|| "voice-whisper-no-model".to_string())?;
        let len = fs::metadata(&path).map_err(|e| e.to_string())?.len();
        if len > TEST_WAV_MAX_BYTES {
            return Err("wav-too-large".to_string());
        }
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        let code = lang.as_deref().and_then(crate::whisper_audio::whisper_lang);
        crate::whisper_engine::real::transcribe_file(m, &bytes, code)
    }
    #[cfg(not(feature = "whisper"))]
    {
        let _ = (path, model, lang);
        Err("voice-whisper-no-model".to_string())
    }
}

// Arms the damaged-download hook: the next model download is corrupted once.
#[tauri::command]
pub(crate) fn whisper_test_corrupt_next_download() -> Result<(), String> {
    require_test_hooks(TEST_HOOKS.load(Ordering::SeqCst))?;
    WHISPER_CORRUPT_NEXT.store(true, Ordering::SeqCst);
    Ok(())
}
