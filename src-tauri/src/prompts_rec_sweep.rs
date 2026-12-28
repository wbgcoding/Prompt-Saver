use super::*;

// An mp4 that never reached its stop path has no top-level "moov" atom, so it is a crash
// leftover rather than merely in use. Walks only box headers (size + fourcc), never the
// payload, and needs no ffmpeg. size==1 means a 64-bit largesize follows; size==0 means the
// box runs to EOF.
pub(crate) fn mp4_has_moov(path: &std::path::Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = fs::File::open(path) else { return false };
    let Ok(len) = f.metadata().map(|m| m.len()) else { return false };
    let mut pos: u64 = 0;
    let mut header = [0u8; 8];
    while pos + 8 <= len {
        if f.seek(SeekFrom::Start(pos)).is_err() || f.read_exact(&mut header).is_err() {
            return false;
        }
        let size32 = u32::from_be_bytes(header[0..4].try_into().unwrap()) as u64;
        let is_moov = &header[4..8] == b"moov";
        let box_size = match size32 {
            1 => {
                let mut ext = [0u8; 8];
                if f.read_exact(&mut ext).is_err() {
                    return false;
                }
                u64::from_be_bytes(ext)
            }
            0 => len.saturating_sub(pos),
            n => n,
        };
        if box_size < 8 {
            return false; // malformed: stop rather than loop forever
        }
        // A moov box whose declared size runs past the file length means a crash right after the
        // header landed, so accepting the header alone would let truncated recordings pass as
        // healthy.
        if is_moov {
            return pos.saturating_add(box_size) <= len;
        }
        pos = pos.saturating_add(box_size);
    }
    false
}

// Only mp4 gets the moov check: the only format the recorder ever writes
// before an optional post-stop conversion. A non-mp4 file here is either
// mid-conversion output or something else, neither of which this sweep judges.
pub(crate) fn recording_is_broken(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("mp4")) && !mp4_has_moov(path)
}

// Beside a take, this empty file says the take was in the capture folder while that folder was
// the recording folder: it is a saved recording, whatever the setting says later.
const SAVED_MARK: &str = ".saved";

pub(crate) fn saved_mark_path(take: &Path) -> PathBuf {
    let mut name = take.as_os_str().to_os_string();
    name.push(SAVED_MARK);
    PathBuf::from(name)
}

// Whether `staging` is the recording folder `save_dir`. While it is, and once more when it stops
// being it, every take in there is marked as saved.
fn mark_saved_takes(staging: &Path, save_dir: &Path) -> bool {
    static CHOSEN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    // In this order a recording folder on a share is compared by its text alone.
    let now = path_matches_configured_dir(save_dir, staging);
    {
        let mut chosen = CHOSEN.lock().unwrap_or_else(|e| e.into_inner());
        match (now, chosen.iter().position(|p| p == staging)) {
            (true, None) => chosen.push(staging.to_path_buf()),
            (false, Some(left)) => drop(chosen.swap_remove(left)),
            (false, None) => return false,
            (true, Some(_)) => {}
        }
    }
    let Ok(entries) = fs::read_dir(staging) else { return now };
    for e in entries.flatten() {
        let take = e.path();
        if !is_video_folder_file(&take) || saved_mark_path(&take).is_file() {
            continue;
        }
        if let Err(err) = fs::write(saved_mark_path(&take), b"") {
            append_crash_log(&format!("recording sweep: saved mark not written: {err}"));
        }
    }
    now
}

// Called with every settings write, so no change of the recording folder goes unseen.
pub(crate) fn keep_saved_takes(data: &Path, settings: &Settings) {
    let custom = settings.ui_texts.get("recordingDir").cloned().unwrap_or_default();
    mark_saved_takes(&data.join("recordings"), &recording_dir(&custom));
}

// A finished export that landed in the capture folder is a saved file, not an undecided take.
pub(crate) fn mark_saved_export(data: &Path, export: &Path) {
    let swept = export.file_name().is_some_and(|n| is_app_recording_name(&n.to_string_lossy()));
    if swept && export.parent().is_some_and(|p| path_matches_configured_dir(p, &data.join("recordings"))) {
        log_err("recording saved mark", fs::write(saved_mark_path(export), b""));
    }
}

// Removes recordings in <data>/recordings that nobody decided on. They sit there from the
// moment WGC finishes writing until the post-capture menu decides attach, save or discard;
// one never decided on (app closed with the menu open) would otherwise stay forever.
// Age-gated like sweep_stale_temp_files rather than immediate, since a recording open in
// that menu is legitimately unreferenced: only files older than STALE_TEMP_FILE_AGE
// qualify. Runs once at startup.
pub(crate) fn sweep_stale_recordings(
    app: &AppHandle,
    plan: &RecordingSweepPlan,
    broken_grace: Duration,
) -> (u32, u64) {
    // A read-only instance judges "unreferenced" against a store that may be stale and must not
    // delete files in the folder another machine owns.
    let staging = data_dir(app).join("recordings");
    // After a jump of the clock no file's age can be trusted.
    // saves_into ahead of the pauses: it marks the takes, which must not wait for a later run.
    if data_dir_write_blocked_quiet() || plan.saves_into(&staging) || plan.held_back || age_purges_paused() {
        return (0, 0);
    }
    sweep_stale_recordings_sparing(&staging, &plan.referenced, &[], broken_grace, plan.retention, || plan.snapshot_refs(&data_dir(app)))
}

// Split out from sweep_stale_recordings so it is testable against a plain tempdir. Three
// independent reasons to remove a file: it is old and nobody has decided on it, it is a
// broken (moov-less) mp4 past a much shorter grace period, or it is past the retention
// window (90 days unless changed). Every path in protected (the current recording's output
// and mic sidecar, the video editor's open source and its sidecar) is excluded
// unconditionally, since deleting a file mid-capture or under an open editor is far worse.
// Retention only touches unreferenced files: a recording attached to a saved prompt is
// never a candidate.
#[cfg(test)]
pub(crate) fn sweep_stale_recordings_in(
    dir: &Path,
    referenced: &std::collections::HashSet<String>,
    protected: &[PathBuf],
    broken_grace: Duration,
    retention_age: Option<Duration>,
) -> (u32, u64) {
    sweep_stale_recordings_sparing(dir, referenced, protected, broken_grace, retention_age, SnapshotRefs::default)
}

// The sweep that also spares what the retained snapshots name: they hold the database only, so a
// restored prompt finds its recording again only if the file stayed. `snapshots` is read when
// there is something to delete, and follows the attachment sweep where it cannot be read.
pub(crate) fn sweep_stale_recordings_sparing(
    dir: &Path,
    referenced: &std::collections::HashSet<String>,
    protected: &[PathBuf],
    broken_grace: Duration,
    retention_age: Option<Duration>,
    snapshots: impl FnOnce() -> SnapshotRefs,
) -> (u32, u64) {
    let Ok(entries) = fs::read_dir(dir) else { return (0, 0) };
    let norm = pending_key;
    // A "<name>.mic.wav" sidecar is referenced whenever its recording is (the mp4 may be
    // attached while the editor has not yet merged the two tracks). A "<name>.cam.json" sidecar
    // follows the same rule for its video (webm or mp4), or it would age out while the
    // recording is still attached.
    let named_in = |set: &std::collections::HashSet<String>, path: &Path| {
        set.contains(&norm(&path.to_string_lossy()))
            || mic_sidecar_video_path(path).is_some_and(|v| set.contains(&norm(&v.to_string_lossy())))
            || keys_sidecar_video_path(path).is_some_and(|v| set.contains(&norm(&v.to_string_lossy())))
            || camera::sidecar_video_path(path).is_some_and(|v| set.contains(&norm(&v.to_string_lossy())))
    };
    let mut candidates: Vec<(PathBuf, u64)> = Vec::new();
    for e in entries.flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if !is_app_recording_name(&name) {
            continue;
        }
        // A saved mark goes only once its take is gone, and counts as no removed file.
        if let Some(take) = name.strip_suffix(SAVED_MARK) {
            if !path.with_file_name(take).is_file() {
                log_err("recording sweep remove saved mark", fs::remove_file(&path));
            }
            continue;
        }
        let marked = |take: &Path| saved_mark_path(take).is_file();
        if marked(&path)
            || mic_sidecar_video_path(&path).is_some_and(|v| marked(&v))
            || keys_sidecar_video_path(&path).is_some_and(|v| marked(&v))
            || camera::sidecar_video_path(&path).is_some_and(|v| marked(&v))
        {
            continue;
        }
        if !path.is_file() || protected.iter().any(|p| p == &path) || camera::is_kept_abandoned(&path) || is_kept_by_marker(&path) {
            continue;
        }
        let is_referenced = named_in(referenced, &path);
        let Ok(meta) = e.metadata() else { continue };
        let age = meta.modified().ok().and_then(|t| SystemTime::now().duration_since(t).ok());
        let stale_undecided = !is_referenced && age.is_some_and(|a| a >= STALE_TEMP_FILE_AGE);
        let broken = !is_referenced && age.is_some_and(|a| a >= broken_grace) && recording_is_broken(&path);
        let aged_out = !is_referenced && retention_age.is_some_and(|r| age.is_some_and(|a| a >= r));
        if stale_undecided || broken || aged_out {
            candidates.push((path, meta.len()));
        }
    }
    if candidates.is_empty() {
        return (0, 0);
    }
    let snap = snapshots();
    if snap.all_unknown {
        return (0, 0);
    }
    let mut count = 0u32;
    let mut bytes = 0u64;
    for (path, size) in candidates {
        if named_in(&snap.files, &path) {
            continue;
        }
        if let Some(cut) = snap.unreadable_after {
            // The earlier of created/modified: a copy keeps its source's modified time.
            let meta = fs::metadata(&path).ok();
            let born = meta.as_ref().and_then(|m| [m.created().ok(), m.modified().ok()].into_iter().flatten().min());
            if born.is_none_or(|t| t < cut) {
                continue;
            }
        }
        if fs::remove_file(&path).is_ok() {
            count += 1;
            bytes += size;
        }
    }
    (count, bytes)
}

// Startup's one-shot result: Db is not managed yet in setup() and no window exists to toast
// into, so the frontend collects it early in its init via take_recording_sweep_notice().
pub(crate) static PENDING_SWEEP_NOTICE: Mutex<Option<(u32, u64)>> = Mutex::new(None);

// True while the startup sweep thread is still walking the recording folder.
pub(crate) static STARTUP_SWEEP_RUNNING: AtomicBool = AtomicBool::new(false);

// The sweep runs off the setup thread, so the window's one early ask may come before it is done:
// wait for it briefly (a slow share past the bound simply shows no notice this run).
#[tauri::command(async)]
pub(crate) fn take_recording_sweep_notice() -> Option<(u32, u64)> {
    for _ in 0..60 {
        if !STARTUP_SWEEP_RUNNING.load(Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    PENDING_SWEEP_NOTICE.lock().unwrap_or_else(|e| e.into_inner()).take()
}

// How long a recording may sit unfinished before the sweep treats it as broken
// (minutes), and how often the periodic sweep runs (minutes).
pub(crate) const REC_BROKEN_GRACE_MIN: f64 = 5.0;
pub(crate) const REC_SWEEP_EVERY_MIN: f64 = 60.0;

pub(crate) fn recording_broken_grace() -> Duration {
    Duration::from_secs((REC_BROKEN_GRACE_MIN * 60.0) as u64)
}

// How long a KEPT recording (referenced or not) is allowed to age before
// an unreferenced one becomes fair game for the sweep above: 0 disables this
// leg; a new install ships 90 days.
pub(crate) fn recording_retention_age(settings: &Settings) -> Option<Duration> {
    let days = ui_value(settings, "recordingRetentionDays");
    if days <= 0.0 {
        None
    } else {
        Some(Duration::from_secs((days as u64).saturating_mul(86_400)))
    }
}

// Runs every REC_SWEEP_EVERY_MIN minutes.
pub(crate) fn recording_sweep_interval() -> Duration {
    Duration::from_secs((REC_SWEEP_EVERY_MIN * 60.0) as u64)
}

// Shared by the periodic job and "once a recording ends": both run after
// Db/RecordingState are managed and a window exists, so both can just
// emit: unlike the startup path above, which cannot.
pub(crate) fn sweep_recordings_and_notify(app: &AppHandle) {
    let (count, bytes) = sweep_recordings_now_result(app);
    if count > 0 {
        append_crash_log(&format!("recording sweep: removed {count} file(s), {bytes} bytes"));
        let _ = app.emit("recording-sweep-done", serde_json::json!({ "count": count, "bytes": bytes }));
    }
}

pub(crate) fn sweep_recordings_now_result(app: &AppHandle) -> (u32, u64) {
    if data_dir_write_blocked_quiet() {
        return (0, 0);
    }
    let Some(state) = app.try_state::<Db>() else { return (0, 0) };
    // Read under the lock, swept without it: the file work can be slow on a share.
    let plan = RecordingSweepPlan::of(&lock(&state)).hold_back_if(SETTINGS_LOCKED.load(Ordering::Relaxed));
    plan.run(&data_dir(app), &protected_recording_paths(app))
}

// What a sweep needs from the store, read once so the files are handled with the lock released:
// the paths prompts still hold, how long an unreferenced recording may age, and the discard
// trash's age limit (None when that leg is off).
pub(crate) struct RecordingSweepPlan {
    referenced: std::collections::HashSet<String>,
    retention: Option<Duration>,
    discard: Option<DiscardSweep>,
    // The folder recordings are saved to.
    save_dir: PathBuf,
    // Nothing may be deleted: the store was not read completely.
    held_back: bool,
    // The backup folder from the settings.
    backup_choice: String,
}

struct DiscardSweep {
    recordings: PathBuf,
    screenshots: PathBuf,
    age: Duration,
}

impl DiscardSweep {
    fn of(settings: &Settings) -> Option<Self> {
        let keep_h = ui_value(settings, "recDiscardKeepH");
        if keep_h <= 0.0 {
            return None;
        }
        let text = |k: &str| settings.ui_texts.get(k).cloned().unwrap_or_default();
        Some(DiscardSweep {
            recordings: discard_trash_dir(&recording_dir(&text("recordingDir"))),
            screenshots: discard_trash_dir(&crate::snip::screenshot_dir(&text("screenshotDir"))),
            age: Duration::from_secs((keep_h * 3600.0) as u64),
        })
    }

    // The screenshot folder's holding folder ages out at the same age.
    fn run(&self) -> (u32, u64) {
        let (c, b) = discarded_stale_in(&self.recordings, self.age);
        let (sc, sb) = discarded_screenshots_stale_in(&self.screenshots, self.age);
        (c + sc, b + sb)
    }
}

impl RecordingSweepPlan {
    pub(crate) fn of(store: &Store) -> Self {
        RecordingSweepPlan {
            referenced: orphan_referenced_set(store),
            retention: recording_retention_age(&store.settings),
            discard: DiscardSweep::of(&store.settings),
            save_dir: recording_dir(&store.settings.ui_texts.get("recordingDir").cloned().unwrap_or_default()),
            held_back: store.prompts_locked,
            backup_choice: store.settings.ui_texts.get("backupDir").cloned().unwrap_or_default(),
        }
    }

    // What the retained snapshots of the data folder `dir` name. With unreadable settings the
    // chosen backup folder is unknown.
    fn snapshot_refs(&self, dir: &Path) -> SnapshotRefs {
        retained_snapshot_refs(dir, (!SETTINGS_LOCKED.load(Ordering::Relaxed)).then_some(self.backup_choice.as_str()))
    }

    // For the running app, where an unreadable settings row does not lock the prompts but leaves
    // only the default ages to judge by.
    pub(crate) fn hold_back_if(mut self, locked: bool) -> Self {
        self.held_back |= locked;
        self
    }

    // Chosen as the save folder, the staging folder holds saved recordings, which never age out.
    fn saves_into(&self, staging: &Path) -> bool {
        mark_saved_takes(staging, &self.save_dir)
    }

    // The recording folder inside `dir` and the discard trash, in one total. `protected` is what a
    // running app is using right now (empty for a run with no app).
    pub(crate) fn run(&self, dir: &Path, protected: &[PathBuf]) -> (u32, u64) {
        let staging = dir.join("recordings");
        let saved_here = self.saves_into(&staging);
        // Everything here goes by age, so not after a jump of the clock. "Clean up now" still does it.
        if self.held_back || age_purges_paused() {
            return (0, 0);
        }
        let (mut count, mut bytes) = if saved_here {
            (0, 0)
        } else {
            sweep_stale_recordings_sparing(&staging, &self.referenced, protected, recording_broken_grace(), self.retention, || self.snapshot_refs(dir))
        };
        let (c, b) = self.discard.as_ref().map_or((0, 0), DiscardSweep::run);
        count += c;
        bytes += b;
        (count, bytes)
    }
}

// A discarded recording sits in the recording folder's "verworfen" subfolder (the one discard
// trash) and is stale-eligible past recDiscardKeepH with no referenced check (a discarded
// recording is attached to nothing). recDiscardKeepH <= 0 disables this leg.
pub(crate) fn sweep_discarded_recordings(app: &AppHandle) -> (u32, u64) {
    if data_dir_write_blocked_quiet() {
        return (0, 0);
    }
    let Some(state) = app.try_state::<Db>() else { return (0, 0) };
    let plan = RecordingSweepPlan::of(&lock(&state)).hold_back_if(SETTINGS_LOCKED.load(Ordering::Relaxed));
    match plan.discard {
        Some(discard) if !plan.held_back => discard.run(),
        _ => (0, 0),
    }
}

// The discarded-recordings row's on-demand trigger. The combined sweep (periodic job, end of a
// recording, command line) also runs this leg in its total; a dedicated command keeps the
// retention panel's rows from double-reporting.
#[tauri::command(async)]
pub(crate) fn sweep_discarded_recordings_now(app: AppHandle) -> (u32, u64) {
    if data_dir_write_blocked(&app) {
        return (0, 0);
    }
    sweep_discarded_recordings(&app)
}

pub(crate) fn discarded_stale_in(dir: &Path, age: Duration) -> (u32, u64) {
    let Ok(entries) = fs::read_dir(dir) else { return (0, 0) };
    let mut count = 0u32;
    let mut bytes = 0u64;
    for e in entries.flatten() {
        let path = e.path();
        if !is_video_folder_file(&path) { continue; }
        let Ok(meta) = e.metadata() else { continue };
        let Some(elapsed) = meta.modified().ok().and_then(|t| SystemTime::now().duration_since(t).ok()) else { continue };
        if elapsed < age { continue; }
        let size = meta.len();
        if fs::remove_file(&path).is_ok() {
            count += 1;
            bytes += size;
            log_err("prompts_rec_sweep remove time marker", fs::remove_file(time_marker_path(&path)));
            log_err("prompts_rec_sweep remove file wav", fs::remove_file(path.with_extension("mic.wav")));
            // The key-overlay sidecar goes with its video.
            log_err("prompts_rec_sweep remove file path", fs::remove_file(sidecar_path(&path, KEYS_SIDECAR_EXT)));
            log_err("prompts_rec_sweep remove file path", fs::remove_file(sidecar_path(&path, CAM_SIDECAR_EXT)));
        }
    }
    (count, bytes)
}

// Every path the sweep must never touch beyond what referenced covers: the active
// recording's output and mic sidecar (no db entry yet), and the video editor's open source
// and its not-yet-muxed sidecar, which would otherwise be fair game after the stale/broken
// grace period.
pub(crate) fn protected_recording_paths(app: &AppHandle) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = active_recording_path(app) {
        push_recording_with_sidecars(&mut out, &p);
    }
    out.extend(protected_take_paths());
    // The live camera take: unreferenced and, while paused, not growing, so its age alone would
    // make it fair game for the sweep a screen recording's stop triggers.
    if let Some(cam) = app.try_state::<camera::CameraState>() {
        out.extend(camera::live_session_paths(&cam.0.lock().unwrap_or_else(|e| e.into_inner())));
    }
    let mut editor_sources = Vec::new();
    if let Some(state) = app.try_state::<VideoEditorPending>() {
        editor_sources.push(state.lock().clone());
    }
    // A source offered to the open editor is protected next to the one it shows.
    editor_sources.extend(VE_PENDING_REQUEST.lock().unwrap_or_else(|e| e.into_inner()).clone());
    for (src, _origin_dir, overlay) in editor_sources {
        if !src.is_empty() {
            push_recording_with_sidecars(&mut out, Path::new(&src));
        }
        if !overlay.is_empty() {
            let overlay = PathBuf::from(overlay);
            out.push(sidecar_path(&overlay, CAM_SIDECAR_EXT));
            out.push(overlay);
        }
    }
    out
}

// Earlier parts of a "finish and continue" take that the result dialog is
// deciding on. None is referenced by a prompt yet and they can be older than
// the sweep age, so the sweep must leave them alone until the dialog has
// saved or discarded them.
pub(crate) static REC_RESULT_PARTS: Mutex<Vec<RecordingPartInfo>> = Mutex::new(Vec::new());

// The same parts while a Save copies them: taken out of the list above for the duration, but
// still not the sweep's to delete.
pub(crate) static REC_PARTS_SAVING: Mutex<Vec<RecordingPartInfo>> = Mutex::new(Vec::new());

// The file the result dialog currently shows (the raw capture, then the
// converted copy). It sits unreferenced for as long as the dialog stays open,
// which can outlast the sweep age.
pub(crate) static REC_RESULT_PENDING: Mutex<Option<PathBuf>> = Mutex::new(None);

fn push_recording_with_sidecars(out: &mut Vec<PathBuf>, video: &Path) {
    out.push(video.with_extension("mic.wav"));
    #[cfg(windows)]
    out.push(sidecar_path(video, KEYS_SIDECAR_EXT));
    out.push(sidecar_path(video, CAM_SIDECAR_EXT));
    out.push(video.to_path_buf());
}

// Parts of a chain that is still recording, parts waiting in the result
// dialog and the file the dialog shows, each with its sidecars.
pub(crate) fn protected_take_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let parts: Vec<String> = REC_SESSION_PARTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .chain(REC_RESULT_PARTS.lock().unwrap_or_else(|e| e.into_inner()).iter())
        .chain(REC_PARTS_SAVING.lock().unwrap_or_else(|e| e.into_inner()).iter())
        .flat_map(|p| [Some(p.path.clone()), p.mic_wav_path.clone()])
        .flatten()
        .collect();
    for p in parts {
        push_recording_with_sidecars(&mut out, Path::new(&p));
    }
    if let Some(p) = REC_RESULT_PENDING.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        push_recording_with_sidecars(&mut out, p);
    }
    if let Some(p) = EDITOR_FILE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        push_recording_with_sidecars(&mut out, p);
    }
    out
}

// The file the open prompt editor holds: a recording attached there is referenced by no prompt
// until the save.
static EDITOR_FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

// The editor reports its attached file on open and on every change, and null when it closes.
// `discarded` says it is done with the earlier file, saved or not.
#[tauri::command(async)]
pub(crate) fn set_editor_recording(app: AppHandle, state: State<'_, Db>, path: Option<String>, discarded: Option<bool>) {
    let named = orphan_referenced_set(&lock(&state));
    editor_holds(&data_dir(&app).join("recordings"), path, discarded.unwrap_or(false), &named);
}

// A capture the editor holds carries the keep marker, so it outlasts a crash; one a saved prompt
// names needs none.
pub(crate) fn editor_holds(staging: &Path, path: Option<String>, discarded: bool, named: &std::collections::HashSet<String>) {
    let next = path.filter(|p| !p.is_empty()).map(PathBuf::from);
    // Held across the marker work, so a release arriving meanwhile cannot undo it.
    let mut held = EDITOR_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let before = std::mem::replace(&mut *held, next.clone());
    if let Some(before) = before.filter(|b| discarded && Some(b) != next.as_ref()) {
        for file in undecided_take_files(staging, Some(before), &[]) {
            if keep_marker_path(&file).is_file() {
                log_err("keep marker of a discarded file", fs::remove_file(keep_marker_path(&file)));
            }
        }
    }
    let mut files = undecided_take_files(staging, next, &[]);
    files.retain(|f| !named.contains(&pending_key(&f.to_string_lossy())));
    mark_takes_for_keep(&files);
}

// Of the file the result dialog shows and the parts it decides on, those still in the capture
// folder.
pub(crate) fn undecided_take_files(staging: &Path, shown: impl IntoIterator<Item = PathBuf>, parts: &[RecordingPartInfo]) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = shown.into_iter().chain(parts.iter().map(|p| PathBuf::from(&p.path))).collect();
    // The folder first: it is judged on the text for a network path, so no host is contacted.
    files.retain(|f| f.parent().is_some_and(|d| path_matches_configured_dir(d, staging)) && f.is_file());
    files
}

// At a quit or a session end nothing offers an undecided take again, and the stale sweep would
// delete it: it gets the keep marker, so the next start moves it into the recordings folder.
pub(crate) fn keep_undecided_takes(staging: &Path) -> usize {
    let shown = REC_RESULT_PENDING.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut parts = REC_RESULT_PARTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    parts.extend(REC_PARTS_SAVING.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned());
    // A take attached in a prompt editor that was never saved counts as undecided too.
    let editor = EDITOR_FILE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    mark_takes_for_keep(&undecided_take_files(staging, shown.into_iter().chain(editor), &parts))
}

// The result dialog reports the file it shows on open and after every change
// of that path (conversion, move), and null when it closes.
#[tauri::command(async)]
pub(crate) fn set_pending_recording(app: AppHandle, path: Option<String>) {
    show_pending_take(&data_dir(&app).join("recordings"), path);
}

// The shown take and the parts waiting with it are marked at once, so a crash or power loss with
// the dialog open loses none of them. null never removes a marker: the window also sends it when
// it unloads at a quit.
pub(crate) fn show_pending_take(staging: &Path, path: Option<String>) {
    let shown = path.filter(|p| !p.is_empty()).map(PathBuf::from);
    let before = std::mem::replace(&mut *REC_RESULT_PENDING.lock().unwrap_or_else(|e| e.into_inner()), shown.clone());
    let Some(shown) = shown else { return };
    // A converted copy took the raw file's place.
    if let Some(before) = before.filter(|b| *b != shown && b.with_extension("") == shown.with_extension("")) {
        log_err("keep marker of a converted take", fs::remove_file(keep_marker_path(&before)));
    }
    let parts = REC_RESULT_PARTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    mark_takes_for_keep(&undecided_take_files(staging, Some(shown), &parts));
}

// The dialog decided against keeping these files where they are (discard, or attach to a new
// prompt): their markers go.
#[tauri::command(async)]
pub(crate) fn release_recording_take(app: AppHandle, path: String, take: Option<String>) {
    release_take(&data_dir(&app).join("recordings"), &path, take.as_deref());
}

pub(crate) fn release_take(staging: &Path, path: &str, take: Option<&str>) {
    let mut parts = REC_RESULT_PARTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    parts.retain(|p| Some(p.take.as_str()) == take);
    let files = undecided_take_files(staging, Some(PathBuf::from(path)), &parts);
    // The editor may have taken the file over before this release arrived.
    let held = EDITOR_FILE.lock().unwrap_or_else(|e| e.into_inner());
    for file in files.iter().filter(|f| held.as_ref() != Some(*f)) {
        log_err("keep marker of a released take", fs::remove_file(keep_marker_path(file)));
    }
}

#[cfg(windows)]
pub(crate) fn active_recording_path(app: &AppHandle) -> Option<PathBuf> {
    app.try_state::<RecordingState>()?.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.output_path.clone())
}

// A trashed prompt owns its files until purged: leaving trash out of this scan would let an
// unrelated cleanup sweep away a file a trashed prompt needs to be restorable.
pub(crate) fn orphan_referenced_set(store: &Store) -> std::collections::HashSet<String> {
    let norm = pending_key;
    store
        .prompts
        .iter()
        .chain(store.trash.iter())
        .flat_map(|p| [p.file_path.clone(), p.icon_path.clone()])
        .filter(|s| !s.is_empty())
        .map(|s| norm(&s))
        .collect()
}
