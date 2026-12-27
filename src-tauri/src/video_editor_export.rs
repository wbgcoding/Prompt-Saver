use super::*;

// The files stored as some prompt's attachment or icon: the user's own picks, which the
// editor may open from anywhere.
pub(crate) fn attached_media_paths(prompts: &[Prompt]) -> Vec<String> {
    prompts
        .iter()
        .flat_map(|p| [p.file_path.clone(), p.icon_path.clone()])
        .filter(|s| !s.is_empty())
        .collect()
}

// The sources the video editor currently has open or was just offered: only
// these (besides the app's own recordings and work copies) may be exported.
pub(super) fn open_editor_source_paths(app: &AppHandle) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(pending) = app.try_state::<VideoEditorPending>() {
        out.push(pending.lock().0.clone());
    }
    if let Some(offered) = VE_PENDING_REQUEST.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        out.push(offered.0.clone());
    }
    out
}

// Whether `src` may feed an export: one of the app's own recordings, a work
// copy the editor made of an opened file, or exactly the file the editor was
// handed. A renderer-supplied path outside those is never read.
pub(crate) fn export_source_is_allowed(
    allowed_dirs: &[PathBuf],
    own_dirs: &[PathBuf],
    temp_root: &Path,
    editor_sources: &[String],
    src: &Path,
) -> bool {
    // A network spelling is judged on its text: resolving it would contact the host. Only the
    // app's own folders (`own_dirs`) may sit on a share.
    if is_foreign_network_path(&src.to_string_lossy(), own_dirs) {
        return false;
    }
    if is_own_recording_source(allowed_dirs, src) || is_editor_work_copy_in(temp_root, src) {
        return true;
    }
    let Ok(canon) = fs::canonicalize(src) else { return false };
    editor_sources
        .iter()
        .filter(|s| !s.is_empty() && !is_foreign_network_path(s, own_dirs))
        .any(|s| fs::canonicalize(s).is_ok_and(|c| c == canon))
}

// Whether every overlay or extra clip file an export names passes the same trust rule as an
// attachment source: a file the user picked this session (or got restored from a vetted editor
// state), a stored attachment, a file in one of the app's folders, or an export this session
// wrote. `vetted` is the list saved with this source's editor state: files that passed that rule
// when the state was saved and are restored with it after a restart. A subverted page cannot make
// the export encode any other local file. The network spelling check runs before this, on the text.
pub(crate) fn export_media_trusted(
    media_paths: &[String],
    vetted: &[String],
    roots: &[PathBuf],
    stored: &std::collections::HashSet<String>,
    marked: &std::collections::BTreeSet<String>,
) -> bool {
    media_paths
        .iter()
        .all(|p| vetted.contains(p) || crate::asset_scope::source_trusted_unmarked(p, roots, stored, marked))
}

// Everything open_video_editor asks of the disk before it accepts a source, in one place so it
// can run on a blocking worker: network spellings (recording or overlay) are refused on their
// text before any file call, then the confinement check, then the file itself. Returns the
// overlay to keep (an overlay that no longer exists is dropped, not an error).
pub(crate) fn vet_editor_open(
    allowed_dirs: &[PathBuf],
    own_dirs: &[PathBuf],
    temp_root: &Path,
    editor_sources: &[String],
    src: &Path,
    overlay: Option<&str>,
) -> Result<String, &'static str> {
    if is_foreign_network_path(&src.to_string_lossy(), own_dirs) || overlay.is_some_and(|o| is_foreign_network_path(o, own_dirs)) {
        return Err("source-not-allowed");
    }
    if !export_source_is_allowed(allowed_dirs, own_dirs, temp_root, editor_sources, src) {
        return Err(if src.exists() { "source-not-allowed" } else { "recording file not found" });
    }
    if !src.is_file() {
        return Err("recording file not found");
    }
    Ok(overlay.filter(|p| Path::new(p).is_file()).map(str::to_string).unwrap_or_default())
}

// How the two steps after an export went: "ok", "failed", or "none" when not asked for.
// editor_gone tells the main window that the page which asked can no longer say so itself.
#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExportReport {
    pub(crate) dest: String,
    pub(crate) clipboard: &'static str,
    pub(crate) tile: &'static str,
    pub(crate) tile_error: Option<String>,
    pub(crate) editor_gone: bool,
}

// A failed step is only reported: the export itself is finished and stays a success.
pub(crate) async fn run_export_after(
    after: ExportAfter,
    dest: String,
    copy: impl FnOnce(&str) -> bool,
    tile: impl std::future::Future<Output = Result<(), String>>,
) -> ExportReport {
    let done = |ok: bool| if ok { "ok" } else { "failed" };
    let clipboard = if after.clipboard { done(copy(&dest)) } else { "none" };
    let (tile, tile_error) = match if after.tile { Some(tile.await) } else { None } {
        Some(made) => (done(made.is_ok()), made.err()),
        None => ("none", None),
    };
    ExportReport { dest, clipboard, tile, tile_error, editor_gone: false }
}

// Progress reuses convert_recording's "recording-convert-progress" event. The taskbar and
// running-jobs registry are updated here rather than by the editor window's JS, so a job
// keeps reporting after the window that started it has closed.
#[tauri::command]
pub(crate) async fn export_video(app: AppHandle, state: State<'_, Db>, req: ExportRequest) -> Result<ExportReport, String> {
    crate::require_capture_tools(&lock(&state).settings.ui_flags)?;
    if !is_video_format(&req.format) {
        return Err("unsupported format".to_string());
    }
    let _job = VideoJob::claim()?;
    let own_dirs = own_storage_dirs(&app, &state);
    if is_foreign_network_path(&req.src_path, &own_dirs) {
        return Err("source-not-allowed".to_string());
    }
    let media_paths = req.media_paths();
    if let Some(refusal) = export_request_refusal(&own_dirs, &req.dest_path, &media_paths) {
        return Err(refusal.to_string());
    }
    // Overlay pictures and extra clips are read by ffmpeg too: each must be a file the user handed
    // over or the app already holds, like every other path an IPC call names. The check touches
    // the disk, so it runs on a blocking worker with one snapshot of the trust data.
    if !media_paths.is_empty() {
        let (roots, stored, marked) = crate::asset_scope::trust_snapshot(&app, &state);
        let named = media_paths.clone();
        let (check_app, check_dirs, check_src) = (app.clone(), own_dirs.clone(), req.src_path.clone());
        let trusted = tauri::async_runtime::spawn_blocking(move || {
            // The files a restored editor state vetted before a restart (the editor keys its state
            // by the source path it opened).
            let vetted = db_conn(&check_app).map(|c| edit_state_prev_vetted(&c, "video", &check_src, &check_dirs)).unwrap_or_default();
            export_media_trusted(&named, &vetted, &roots, &stored, &marked)
        })
        .await
        .map_err(|e| e.to_string())?;
        if !trusted {
            return Err("source-not-allowed".to_string());
        }
    }
    let src = PathBuf::from(&req.src_path);
    if !src.is_file() {
        return Err(ffmpeg_error_json(FfmpegErrorKey::Missing, None, ""));
    }
    let editor_sources = open_editor_source_paths(&app);
    let own_temp_dir = std::env::temp_dir().join(brand::TEMP_DIR);
    if !export_source_is_allowed(&recording_source_dirs(&app, &state), &own_dirs, &own_temp_dir, &editor_sources, &src) {
        return Err("source-not-allowed".to_string());
    }
    let dst = PathBuf::from(&req.dest_path);
    // The file name is checked again here rather than trusted from the frontend's matching
    // validation, since dest_path ultimately comes from user input.
    let file_name_ok = dst.file_name().and_then(|n| n.to_str()).is_some_and(export_file_name_is_valid);
    if !file_name_ok {
        return Err("export destination not recognized".to_string());
    }
    if export_dest_is_same_as_src(&dst, &src) || !export_dest_ext_matches_format(&dst, &req.format) {
        return Err("export destination not recognized".to_string());
    }
    if !export_dest_dir_is_authorized(&app, &state, &dst, &src) {
        return Err("export destination not recognized".to_string());
    }
    let ffmpeg = ffmpeg_search_path().ok_or_else(|| "ffmpeg-missing".to_string())?;
    let (req, ffmpeg) = tauri::async_runtime::spawn_blocking(move || {
        let mut req = req;
        req.measure_sections(&ffmpeg);
        (req, ffmpeg)
    })
    .await
    .map_err(|e| e.to_string())?;
    let graphs = req.validated_graphs(&src, &media_paths)?;
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    register_editor_export_in(&EDITOR_EXPORT_GEN, &EDITOR_CANCEL_PENDING, my_gen);
    // Own registry key per job so a batch shows one row per export; "export" stays the kind the
    // frontend groups and labels by.
    let id = format!("export-{my_gen}");
    let target = req.dest_path.clone();
    let after = req.after;
    let draft = req.draft.clone().map(|edits| (req.src_path.clone(), edits));
    let editor_page = VE_PAGE_SEQ.load(Ordering::SeqCst);
    let total_ms = req.total_ms.max(1);
    let progress_app = app.clone();
    let progress_run = req.run.clone();
    let progress_target = target.clone();
    let progress_id = id.clone();
    push_bg_op(&app, &id, "export", "running", Some(0), Some(target.clone()));
    let result = tauri::async_runtime::spawn_blocking(move || {
        export_video_blocking(&ffmpeg, &src, &dst, &req, &graphs, my_gen, move |ms| {
            let _ = progress_app.emit("recording-convert-progress", ConvertProgressPayload { ms, job: Some("export"), run: Some(progress_run.clone()) });
            let pct = ((ms as u64 * 100) / total_ms).min(100) as u32;
            push_bg_op(&progress_app, &progress_id, "export", "running", Some(pct), Some(progress_target.clone()));
        })
    })
    .await;
    let _ = EDITOR_EXPORT_GEN.compare_exchange(my_gen, 0, Ordering::SeqCst, Ordering::SeqCst);
    // A panicked export task is an error result like any other, so the row below still leaves
    // "running" and the generation still leaves the cancel set.
    let result = result.unwrap_or_else(|e| Err(e.to_string()));
    // Ahead of everything else done with the file, so the recording sweep never takes it.
    if let Ok(path) = &result {
        crate::prompts::mark_saved_export(&data_dir(&app), Path::new(path));
    }
    // Before the job row closes, so a quit in between is still asked about.
    let report = match &result {
        Ok(path) => {
            // Here too, not only in the page: the editor may be closed by now.
            if let Some((target, edits)) = draft {
                let draft_app = app.clone();
                let dropped = tauri::async_runtime::spawn_blocking(move || {
                    db_conn_write(&draft_app).map(|c| edit_state_discard_exported(&c, &target, &edits))
                });
                let _ = dropped.await;
            }
            let made = add_export_tile(app.clone(), PathBuf::from(path));
            let mut report = run_export_after(after, path.clone(), |p| set_clipboard_file(p, &[]), made).await;
            report.editor_gone = !editor_is_open(&app) || VE_PAGE_SEQ.load(Ordering::SeqCst) != editor_page;
            if after.clipboard || after.tile {
                let _ = app.emit_to("main", "video-export-after", report.clone());
            }
            Some(report)
        }
        Err(_) => None,
    };
    match &result {
        Ok(_) => {
            push_bg_op(&app, &id, "export", "done", None, None);
            if let Some(actual) = export_output_to_remember(&result) {
                remember_export_output(&actual);
            }
        }
        Err(e) if e == "cancelled" => push_bg_op(&app, &id, "export", "cancelled", None, None),
        Err(_) => push_bg_op(&app, &id, "export", "error", None, None),
    }
    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).remove(&my_gen);
    report.ok_or_else(|| result.err().unwrap_or_default())
}

// ---------- Batch export: several whole recordings, one dialog ----------
