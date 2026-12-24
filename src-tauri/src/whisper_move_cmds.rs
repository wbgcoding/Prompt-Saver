use super::*;
use crate::whisper_move as mv;

// The commands behind the models window's "Change location" and "Restore default": which folder
// is in use, and moving every model file to another one. The folder is only ever one the user
// just picked in the native dialog (purpose `whisperModels`), or the default.

// The purpose the folder picker is opened for; its grant is spent by `move_whisper_dir` only.
pub(crate) const PICK_PURPOSE: &str = "whisperModels";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WhisperDirStatus {
    path: String,
    default_path: String,
    // A folder was chosen (not the default).
    custom: bool,
    // The chosen folder cannot be reached right now, so the default is in use.
    missing: bool,
    moving: bool,
}

#[tauri::command(async)]
pub(crate) fn whisper_dir_status() -> WhisperDirStatus {
    let chosen = mv::choice();
    let chosen = chosen.trim();
    let path = mv::effective_dir().unwrap_or_default();
    let custom = !chosen.is_empty();
    WhisperDirStatus {
        path: path.to_string_lossy().into_owned(),
        default_path: mv::default_dir().unwrap_or_default().to_string_lossy().into_owned(),
        custom,
        missing: custom && !path_matches_configured_dir(&path, Path::new(chosen)),
        moving: mv::MOVING.load(Ordering::SeqCst),
    }
}

#[derive(Serialize, Clone)]
struct MoveProgress {
    phase: &'static str,
    done: u64,
    total: u64,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MoveOutcome {
    moved: usize,
    left: usize,
    path: String,
}

// Moves the model files to `dir` (a picked folder) or back to the default (an empty `dir`). The
// folder is chosen only when every file arrived and the choice is saved; otherwise the old folder
// stays exactly as it was.
#[tauri::command]
pub(crate) async fn move_whisper_dir(app: AppHandle, dir: String) -> Result<MoveOutcome, String> {
    let default = mv::default_dir().ok_or_else(|| mv::ERR_FAILED.to_string())?;
    let value = accept_dir_setting(&dir, &default, PICK_PURPOSE)?;
    tauri::async_runtime::spawn_blocking(move || run_move(&app, &default, &value)).await.map_err(|e| e.to_string())?
}

fn run_move(app: &AppHandle, default: &Path, value: &str) -> Result<MoveOutcome, String> {
    let busy = || WHISPER_ERR_BUSY.to_string();
    // No download starts while the files move, and none may be running or waiting.
    let _download = FlagClaim::take(&WHISPER_DOWNLOAD_RUNNING).ok_or_else(busy)?;
    let line = crate::whisper_queue::WHISPER_QUEUE.state();
    if line.current.is_some() || !line.queued.is_empty() {
        return Err(busy());
    }
    // From here the folder reads as missing: a dictation that starts now finds no model.
    let _moving = FlagClaim::take(&mv::MOVING).ok_or_else(busy)?;
    if WHISPER_ACTIVE_MODEL.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return Err(WHISPER_ERR_IN_USE.to_string());
    }
    // The background check and an idle model in memory hold the files open: let go of them.
    #[cfg(feature = "whisper")]
    {
        crate::whisper_preload::stop();
        crate::whisper_engine::real::free_idle_model();
    }
    let outcome = move_files(app, default, value);
    #[cfg(feature = "whisper")]
    crate::whisper_preload::reschedule(app, crate::whisper_prehash::SETTING_DELAY);
    outcome
}

// Writes the chosen folder into the settings and lets the own models follow their files. The
// list is read from the settings as they are now, not from before the copy: a model added or
// removed while the files moved stays that way, and only one whose file moved changes its path.
pub(crate) fn apply_dir_choice(texts: &mut HashMap<String, String>, value: &str, old: &Path, new: &Path, moved: &[String]) {
    if value.is_empty() {
        texts.remove(mv::DIR_KEY);
    } else {
        texts.insert(mv::DIR_KEY.to_string(), value.to_string());
    }
    let list = texts.get(crate::whisper_custom::SETTING).map(|json| crate::whisper_custom::parse_list(json)).unwrap_or_default();
    let (next, changes) = mv::rebase_custom(&list, old, new, moved);
    if !changes.is_empty() {
        texts.insert(crate::whisper_custom::SETTING.to_string(), crate::whisper_custom::list_to_json(&next));
        if let Some((_, id)) = changes.iter().find(|(from, _)| texts.get("whisperModel") == Some(from)) {
            texts.insert("whisperModel".to_string(), id.clone());
        }
    }
}

fn move_files(app: &AppHandle, default: &Path, value: &str) -> Result<MoveOutcome, String> {
    let old = mv::effective_dir().ok_or_else(|| mv::ERR_FAILED.to_string())?;
    let new = if value.is_empty() { default.to_path_buf() } else { PathBuf::from(value) };
    let same = path_matches_configured_dir(&new, &old);
    let state = app.state::<Db>();
    let customs = {
        let store = lock(&state);
        store.settings.ui_texts.get(crate::whisper_custom::SETTING).map(|json| crate::whisper_custom::parse_list(json)).unwrap_or_default()
    };

    let mut staged = None;
    let mut moved = Vec::new();
    if !same {
        let entries = mv::managed_entries(&old, &mv::custom_files_in(&old, &customs));
        moved = entries.iter().map(|e| e.name.clone()).collect();
        let needed = mv::total_bytes(&entries);
        let install = portable_data_dir();
        mv::check_target(&old, &new, install.as_deref(), needed, same_drive(&old, &new), &|p| free_space_bytes(p))
            .map_err(str::to_string)?;
        let mut last = std::time::Instant::now() - Duration::from_secs(1);
        let mut report = |phase: mv::Phase, done: u64, total: u64| {
            if last.elapsed() < Duration::from_millis(100) && done < total {
                return;
            }
            last = std::time::Instant::now();
            let phase = if phase == mv::Phase::Copy { "copy" } else { "verify" };
            let _ = app.emit("whisper-move", MoveProgress { phase, done, total });
        };
        staged = Some(mv::stage(&old, &new, &entries, &mv::Ops::real(), &mut report).map_err(|e| {
            if let mv::MoveError::Failed(why) = &e {
                append_crash_log(&format!("model files could not be moved: {why}"));
            }
            e.code().to_string()
        })?);
    }

    let saved = {
        let mut store = lock(&state);
        let before = store.settings.ui_texts.clone();
        apply_dir_choice(&mut store.settings.ui_texts, value, &old, &new, &moved);
        if save_settings(app, &store.settings) {
            mv::remember(&store.settings);
            crate::whisper_custom::sync_from_settings(&store.settings);
            true
        } else {
            store.settings.ui_texts = before;
            false
        }
    };
    if !saved {
        if let Some(staged) = staged {
            staged.rollback();
        }
        return Err("save-failed".to_string());
    }
    let finished = staged.map(|s| s.commit()).unwrap_or_default();
    Ok(MoveOutcome { moved: finished.moved, left: finished.left, path: mv::effective_dir().unwrap_or_default().to_string_lossy().into_owned() })
}
