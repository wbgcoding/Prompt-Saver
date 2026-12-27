use super::*;

// ---------- Disk space check (recording start, mid-recording, export) ----------

// Walks up to the nearest existing ancestor: the destination folder may not exist yet (a
// fresh recordings or export folder), but the drive it will land on does. GetDiskFreeSpaceExW
// resolves whichever drive the path sits on, never a fixed "C:\", so a target on a secondary
// drive is checked correctly.
#[cfg(windows)]
pub(crate) fn free_space_bytes(path: &std::path::Path) -> std::io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut probe = path;
    while !probe.exists() {
        match probe.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => probe = parent,
            _ => break,
        }
    }
    // The call wants a directory: a live recording file resolves to its folder.
    if probe.is_file() {
        if let Some(parent) = probe.parent().filter(|p| !p.as_os_str().is_empty()) {
            probe = parent;
        }
    }
    let wide: Vec<u16> = probe.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut free_available = 0u64;
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free_available), None, None) }
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(free_available)
}

// The drive letter a path resolves under ("C:"), for the disk-space warning message. Empty
// when the path has no such prefix, which does not happen for the absolute paths this app
// deals in; a message missing the drive is harmless either way.
pub(crate) fn drive_label(path: &std::path::Path) -> String {
    match path.components().next() {
        Some(std::path::Component::Prefix(p)) => p.as_os_str().to_string_lossy().into_owned(),
        _ => String::new(),
    }
}

// Audio bytes written per second of recording, in kbps: one AAC track (REC_AUDIO_KBPS) for any
// active source, plus the uncompressed 16-bit PCM mic sidecar when both sources are on.
pub(crate) fn recording_audio_kbps(system: bool, mic: bool) -> u32 {
    let aac = if system || mic { REC_AUDIO_KBPS } else { 0 };
    let sidecar = if system && mic { REC_AUDIO_SAMPLE_RATE * REC_AUDIO_CHANNELS * 16 / 1000 } else { 0 };
    aac + sidecar
}

// Bitrate times time, with the audio surcharge from recording_audio_kbps: good enough for a
// warning message, not a byte-exact prediction.
pub(crate) fn estimate_recording_seconds_remaining(free_bytes: u64, video_kbps: u32, audio_kbps: u32) -> u64 {
    let total_kbps = video_kbps as u64 + audio_kbps as u64;
    let bytes_per_sec = (total_kbps * 1000) / 8;
    if bytes_per_sec == 0 {
        return 0;
    }
    free_bytes / bytes_per_sec
}

#[derive(serde::Serialize)]
pub(crate) struct RecDiskWarning {
    pub(crate) drive: String,
    pub(crate) free_mb: u64,
    pub(crate) est_seconds: u64,
}

// Pure so the threshold decision has a unit test beyond the AppHandle/Db wiring.
pub(crate) fn recording_disk_warning(drive: String, free_bytes: u64, warn_mb: f64, video_kbps: u32, audio_kbps: u32) -> Option<RecDiskWarning> {
    let free_mb = free_bytes / (1024 * 1024);
    if free_mb as f64 >= warn_mb {
        return None;
    }
    Some(RecDiskWarning { drive, free_mb, est_seconds: estimate_recording_seconds_remaining(free_bytes, video_kbps, audio_kbps) })
}

// Free space below this many MB triggers the low-disk warning.
pub(crate) const REC_DISK_WARN_MB: f64 = 500.0;
// Bitrate of the recorded audio tracks.
pub(crate) const REC_AUDIO_KBPS: u32 = 192;

#[cfg(windows)]
#[tauri::command(async)]
pub(crate) fn check_recording_disk_space(app: AppHandle, db: State<Db>) -> Option<RecDiskWarning> {
    let dir = data_dir(&app).join("recordings");
    let free = free_space_bytes(&dir).ok()?;
    let (warn_mb, video_kbps, audio_kbps) = {
        let g = db.lock().unwrap_or_else(|e| e.into_inner());
        (
            REC_DISK_WARN_MB,
            ui_value(&g.settings, "recBitrateKbps") as u32,
            recording_audio_kbps(g.settings.ui_flags.get("recAudioSystem") != Some(&false), g.settings.ui_flags.get("recAudioMic") != Some(&false)),
        )
    };
    recording_disk_warning(drive_label(&dir), free, warn_mb, video_kbps, audio_kbps)
}

#[derive(serde::Serialize)]
pub(crate) struct ExportDiskWarning {
    pub(crate) drive: String,
    pub(crate) free_mb: u64,
    pub(crate) needed_mb: u64,
}

// needed_bytes already includes the headroom the caller wants (see check_export_disk_space:
// the estimate plus a working-file margin); this only compares it against what is free.
pub(crate) fn export_disk_warning(drive: String, free_bytes: u64, needed_bytes: u64) -> Option<ExportDiskWarning> {
    let free_mb = free_bytes / (1024 * 1024);
    let needed_mb = needed_bytes / (1024 * 1024);
    if free_mb >= needed_mb {
        return None;
    }
    Some(ExportDiskWarning { drive, free_mb, needed_mb })
}

#[cfg(windows)]
#[tauri::command(async)]
pub(crate) fn check_export_disk_space(dest_path: String, format: String, video_kbps: Option<u32>, lossless_quality: bool, duration_ms: u64) -> Option<ExportDiskWarning> {
    // Decided on the text before any file system call: probing a UNC or mapped share would make
    // this machine contact that host with the user's credentials, and the export itself refuses
    // such a destination anyway.
    if is_network_path(&dest_path) {
        return None;
    }
    let dest = std::path::Path::new(&dest_path);
    let free = free_space_bytes(dest).ok()?;
    let est = estimate_export_bytes(&format, video_kbps, lossless_quality, duration_ms);
    let needed = est.bytes.or(est.high_bytes).unwrap_or(0);
    // A generous margin rather than a byte-exact one: covers filesystem overhead and any working
    // file ffmpeg creates alongside the final output.
    let needed_with_margin = needed + needed / 5;
    export_disk_warning(drive_label(dest), free, needed_with_margin)
}

// The batch-export dialog's version of the check above: the same per-file estimate summed
// over every selected recording, because a batch's real risk is running out of space partway
// through a later file, not the first.
#[cfg(windows)]
#[tauri::command(async)]
pub(crate) fn check_export_disk_space_batch(dest_dir: String, format: String, video_kbps: Option<u32>, lossless_quality: bool, durations_ms: Vec<u64>) -> Option<ExportDiskWarning> {
    if is_network_path(&dest_dir) {
        return None;
    }
    let dest = std::path::Path::new(&dest_dir);
    let free = free_space_bytes(dest).ok()?;
    let needed: u64 = durations_ms
        .iter()
        .map(|d| {
            let est = estimate_export_bytes(&format, video_kbps, lossless_quality, *d);
            est.bytes.or(est.high_bytes).unwrap_or(0)
        })
        .sum();
    let needed_with_margin = needed + needed / 5;
    export_disk_warning(drive_label(dest), free, needed_with_margin)
}

// The target half of what start_recording resolves from the picker. A separate function
// because finish_and_continue_recording never resolves a target this way: it reopens against
// RecSession.target, whatever the running session is capturing now.
#[cfg(windows)]
pub(crate) fn resolve_recording_target(
    target_kind: &str, target_id: i64, region_x: i32, region_y: i32, region_w: u32, region_h: u32,
) -> Result<recording::RecTarget, String> {
    match target_kind {
        "monitor" => Ok(recording::RecTarget::Monitor(target_id as isize)),
        "window" => Ok(recording::RecTarget::Window(target_id as isize)),
        "region" => Ok(recording::RecTarget::Region {
            monitor: target_id as isize, x: region_x, y: region_y, w: region_w, h: region_h,
        }),
        _ => Err("invalid recording target".to_string()),
    }
}

// Everything but the target that start_recording reads from the settings store to build one
// recording::start() call. A continued part reuses the running session's values instead.
#[cfg(windows)]
pub(crate) fn resolve_recording_settings(db: &State<Db>) -> (bool, recording::AudioConfig, u32, u32, String, (u32, u32), f64, f64, f64) {
    // recCursor ships on; only an explicit false switches it off. recAudioSystem and recAudioMic
    // both ship on too: the mic is captured by default into its own track (see start()'s
    // both_active path) but is not audible until the user brings it up in the editor. A stored
    // user value (including an explicit opt-out) wins either way.
    let g = db.lock().unwrap_or_else(|e| e.into_inner());
    let audio = recording::AudioConfig {
        system: g.settings.ui_flags.get("recAudioSystem") != Some(&false),
        mic: g.settings.ui_flags.get("recAudioMic") != Some(&false),
        mic_device_id: g.settings.ui_texts.get("recMicDevice").cloned().unwrap_or_default(),
        kbps: REC_AUDIO_KBPS,
    };
    let show_cursor = g.settings.ui_flags.get("recCursor") != Some(&false);
    // The quality step (small/high/lossless) only picks the slider's default in the UI; the
    // native H.264 encoder always takes this bitrate as is. "Lossless" is produced afterward by
    // convert_recording's CRF-0 re-encode, so this value's size barely matters for that step (see
    // the recQuality tooltip).
    let video_kbps = ui_value(&g.settings, "recBitrateKbps") as u32;
    // Every monitor is capped to this fps regardless of its refresh rate unless overridden here;
    // a 60/144Hz screen would otherwise always record at 30.
    let video_fps = ui_value(&g.settings, "recFps") as u32;
    // The canvas a Window recording uses. It defaults to the window's own size (resize-unsafe)
    // rather than every display; the "every display" candidate chain is opt-in via this setting,
    // offered the first time a recording hits the resize problem (see the recording-captured
    // payload's resize_crop_at_ms). No expert-menu row yet (a future menu writes it directly).
    let canvas_mode = sanitize_canvas_mode(g.settings.ui_texts.get("recCanvasMode").map(String::as_str).unwrap_or("window")).to_string();
    // One fixed ceiling governs both the width and the height of the canvas.
    let canvas_ceiling = (REC_CANVAS_MAX_PX, REC_CANVAS_MAX_PX);
    // The mid-recording disk-space watch's threshold; check_recording_disk_space uses the same
    // value before the start.
    let disk_warn_mb = REC_DISK_WARN_MB;
    // Safety nets: the time limit is off (0) unless the user sets it; the size ceiling is
    // the default of recMaxMb unless the user sets another value (0 = no ceiling).
    let max_min = ui_value(&g.settings, "recMaxMin");
    let max_mb = rec_bar::rec_max_mb(&g);
    (show_cursor, audio, video_kbps, video_fps, canvas_mode, canvas_ceiling, disk_warn_mb, max_min, max_mb)
}

// start_recording's check-then-act window: rec_can_start passes while RecordingState is still
// empty, then the capture start runs on a blocking thread and publishes the session only when
// it returns, so a second start racing through that gap would see the same empty state and
// pass the same check. The claim is taken together with the rec_can_start check under the
// same RecordingState lock, and released by RecStartingGuard on every exit path (early
// return, panic, normal finish) so a refused or failed start never locks out the next one.
#[cfg(windows)]
pub(crate) static REC_STARTING: AtomicBool = AtomicBool::new(false);

// Set once a stop or cancel has closed the take's file while it still holds the claim: the
// claim keeps refusing a new start, the session end no longer waits for it.
#[cfg(windows)]
pub(crate) static REC_FILE_CLOSED: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
pub(crate) struct RecStartingGuard;
#[cfg(windows)]
impl Drop for RecStartingGuard {
    fn drop(&mut self) {
        // The mark first: it must never be read together with the next claim.
        REC_FILE_CLOSED.store(false, Ordering::SeqCst);
        REC_STARTING.store(false, Ordering::SeqCst);
    }
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub(crate) async fn start_recording(
    app: AppHandle,
    rstate: State<'_, RecordingState>,
    db: State<'_, Db>,
    target_kind: String,
    target_id: i64,
    region_x: i32,
    region_y: i32,
    region_w: u32,
    region_h: u32,
) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    {
        let guard = rstate.0.lock().unwrap_or_else(|e| e.into_inner());
        let phase = guard.as_ref().map(|s| s.phase).unwrap_or(RecPhase::Idle);
        if !rec_can_start(phase) {
            return Err("recording-busy".to_string());
        }
        if REC_STARTING.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            return Err("recording-busy".to_string());
        }
    }
    let _rec_starting_guard = RecStartingGuard;
    // Asked after the claim: set_data_dir claims its own flag first and then looks for this one.
    if crate::snip::DATA_MOVE_BUSY.load(Ordering::SeqCst) {
        return Err("data-move-busy".to_string());
    }
    let target = resolve_recording_target(&target_kind, target_id, region_x, region_y, region_w, region_h)?;
    let (show_cursor, mut audio, video_kbps, video_fps, canvas_mode, canvas_ceiling, disk_warn_mb, max_min, max_mb) = resolve_recording_settings(&db);
    // Read once, before the blocking capture start; keyOverlay defaults to off, so the common
    // case installs no hook.
    let (key_overlay_on, key_overlay_hold_ms, key_overlay_shortcuts_only) = {
        let g = db.lock().unwrap_or_else(|e| e.into_inner());
        (keylog::enabled(&g.settings.ui_flags), keylog::HOLD_MS, keylog::shortcuts_only(&g.settings.ui_flags))
    };
    let dir = data_dir(&app).join("recordings");
    // With screenshots of the app allowed, app windows over a recorded region would be in the
    // video, and otherwise they still hide what is recorded: they are put away for the recording.
    if let Some(region) = recording::outline_rect_for_target(target) {
        if hide_app_windows_for_recording(&app, region) {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        }
    }
    let mic_app = app.clone();
    let session = tauri::async_runtime::spawn_blocking(move || {
        // The microphone is looked up by name when its id is gone, away from the async threads.
        if audio.mic && !audio.mic_device_id.is_empty() {
            audio.mic_device_id = crate::mic_choice::current(&mic_app, "recMicDevice").0;
        }
        let out_path = recording::new_output_path(&dir)?;
        recording::start(
            target, out_path, audio, &canvas_mode,
            recording::RecStartOptions { show_cursor, video_kbps, video_fps, canvas_ceiling, disk_warn_mb, max_min, max_mb },
        )
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    let session = match session {
        Ok(s) => s,
        Err(e) => {
            // A refused start (the encoder rejected the type, the target is gone) must leave nothing
            // behind: no control bar, and the composer's record button back to idle. recording::start has
            // already deleted the empty output file.
            super::rec_bar::hide_rec_bar(app.clone());
            restore_app_windows_after_recording(&app);
            let _ = app.emit("recording-cancelled", ());
            return Err(e);
        }
    };
    // Started before the session is published: a stop/cancel racing in right after the publish
    // would otherwise see a live recording with no key-overlay capture yet, leaving the hook
    // installed with nothing recording, and the next recording's maybe_start would no-op against
    // that orphan ("never a second hook") and miss its keys.
    keylog::maybe_start(key_overlay_on, key_overlay_hold_ms, keylog::mono_ms(), key_overlay_shortcuts_only);
    recording::align_key_overlay_start(&session);
    // Region only: Monitor/Window recordings keep the OS capture border and get no outline window
    // (see outline_rect_for_target).
    let outline = {
        let g = db.lock().unwrap_or_else(|e| e.into_inner());
        rec_outline_request(&g.settings, recording::outline_rect_for_target(target))
    };
    if let Some((rect, color)) = outline {
        show_rec_outline(&app, rect, &color);
    }
    *rstate.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(session);
    // A fresh recording never inherits an earlier chain's closed parts; only
    // finish_and_continue_recording adds to this list.
    REC_SESSION_PARTS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    // Released before the window work below: it waits for the window thread, which a session
    // end keeps busy while its stop waits for this claim.
    drop(_rec_starting_guard);
    // The stop/pause hotkeys are live only while a recording runs, and this is the transition into
    // that state. The same goes for the tray's two extra rows.
    rearm_hotkeys(&app);
    apply_tray_menu(&app);
    emit_recording_state(&app);
    Ok(())
}

// Tells every window (the main window's record button) where the recording stands, from the
// session itself, so the button follows without polling.
#[cfg(windows)]
pub(crate) fn emit_recording_state(app: &AppHandle) {
    let phase = app
        .try_state::<RecordingState>()
        .and_then(|rstate| rstate.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.phase));
    let _ = app.emit("recording-state", rec_state_name(phase));
}

// One target switch at a time: the first-frame wait runs without the recording lock, so a
// second pick (or the same one twice) would start another capture whose commit could land
// after the newer one and leave the older pick as the final target.
#[cfg(windows)]
static SWITCH_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
struct SwitchInFlightGuard;
#[cfg(windows)]
impl Drop for SwitchInFlightGuard {
    fn drop(&mut self) {
        SWITCH_IN_FLIGHT.store(false, Ordering::SeqCst);
    }
}

// Swaps a running recording's source rather than starting a new one: the control bar's
// target-switch button, enabled (see RecordingStatus::target_switch_enabled) only for a window
// recording using a placement canvas. Only a "window" pick is accepted; a monitor or region
// target never fits an already-built placement canvas, and the encoder is never rebuilt for
// one. A failure leaves the current recording untouched and is also broadcast as an event,
// since the separate control-bar window has nowhere to show it.
#[cfg(windows)]
#[tauri::command]
pub(crate) async fn switch_recording_target(
    app: AppHandle,
    rstate: State<'_, RecordingState>,
    target_kind: String,
    target_id: i64,
) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    if target_kind != "window" {
        let _ = app.emit("recording-target-switch-failed", "recording-target-switch-window-only");
        return Err("recording-target-switch-window-only".to_string());
    }
    {
        let guard = rstate.0.lock().unwrap_or_else(|e| e.into_inner());
        let phase = guard.as_ref().map(|s| s.phase).unwrap_or(RecPhase::Idle);
        if phase != RecPhase::Recording {
            let _ = app.emit("recording-target-switch-failed", "recording-target-switch-not-supported");
            return Err("recording-target-switch-not-supported".to_string());
        }
    }
    if SWITCH_IN_FLIGHT.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        let _ = app.emit("recording-target-switch-failed", "recording-busy");
        return Err("recording-busy".to_string());
    }
    let _switch_guard = SwitchInFlightGuard;
    let new_hwnd = target_id as isize;
    // The window's own rect only names its corner; target_fits_canvas needs the display it sits
    // on, as monitor_rect_for_window gives window_canvas_candidates for the "current display" tier.
    let new_monitor = external_window_rect(new_hwnd).and_then(monitor_rect_for_window);
    // spawn_blocking cannot borrow the request-scoped State, so it is re-fetched from the cloned
    // 'static AppHandle, as stop_recording_now does.
    let app2 = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let rstate = app2.state::<RecordingState>();
        // The lock is held only to read the session and to swap the handles; the wait for the new
        // capture's first frame runs without it, so status polls, hotkeys and the tray menu are never
        // stalled by a slow window.
        let pending = {
            let guard = rstate.0.lock().unwrap_or_else(|e| e.into_inner());
            let session = guard.as_ref().ok_or_else(|| "no active recording".to_string())?;
            recording::begin_switch_target(session, new_hwnd, new_monitor)?
        };
        let pending = recording::wait_switch_first_frame(pending)?;
        let mut guard = rstate.0.lock().unwrap_or_else(|e| e.into_inner());
        recording::commit_switch_target(guard.as_mut(), pending)
    })
    .await
    .map_err(|e| e.to_string())?;
    match &result {
        Err(e) => {
            let _ = app.emit("recording-target-switch-failed", e);
        }
        Ok(()) => {
            // The control bar follows (and auto-stops with) the window it was started for: it must move
            // on to the new one, or closing the old window would end a recording that no longer shows it.
            *REC_BAR_TARGET.lock().unwrap_or_else(|e| e.into_inner()) = ("window".to_string(), new_hwnd);
            let following = REC_BAR_FOLLOWING.load(Ordering::SeqCst);
            spawn_rec_bar_follow(app.clone(), new_hwnd);
            REC_BAR_FOLLOWING.store(following, Ordering::SeqCst);
            if following {
                if let Some(win) = app.get_webview_window("rec-bar") {
                    position_rec_bar(&win, "window", new_hwnd);
                }
            }
        }
    }
    result
}

#[cfg(windows)]
pub(crate) enum ContinueOutcome {
    Continued(Box<recording::RecSession>, RecordingContinuedPayload),
    // The switch failed after the old file was already closed for good, with no way back to "still
    // recording", so this names the finished take instead of a failed no-op (the String is the
    // error the command still returns to the caller).
    StoppedInstead(String),
}

// The "finish and continue" button: closes the running file like Stop, then opens the next
// one with the same target, audio sources and canvas/resolution settings, so a long recording
// splits into playable parts without setting anything up again. It takes no target or
// settings parameters: both come off the session being closed (RecSession.target, kept
// current across a live target switch; the rest as resolve_recording_settings resolved them
// at that session's start), so a value changed mid-recording only takes effect at the next
// recording.
#[cfg(windows)]
#[tauri::command]
pub(crate) async fn finish_and_continue_recording(
    app: AppHandle,
    rstate: State<'_, RecordingState>,
    db: State<'_, Db>,
) -> Result<RecordingContinuedPayload, String> {
    crate::require_capture_tools_for(&app)?;
    // Read once, as in start_recording: keyOverlay's setting is not re-resolved off the closing
    // session (it carries no copy), and restarting capture for the continuation part needs it.
    let (key_overlay_on, key_overlay_hold_ms, key_overlay_shortcuts_only) = {
        let g = db.lock().unwrap_or_else(|e| e.into_inner());
        (keylog::enabled(&g.settings.ui_flags), keylog::HOLD_MS, keylog::shortcuts_only(&g.settings.ui_flags))
    };
    let session = {
        let mut guard = rstate.0.lock().unwrap_or_else(|e| e.into_inner());
        let s = guard.take().ok_or_else(|| "no active recording".to_string())?;
        if !rec_can_finish(s.phase) {
            *guard = Some(s);
            return Err("nothing to stop".to_string());
        }
        // The riskiest moment for a file switch is right after the encoder has barely begun. The
        // frontend keeps this button dead for the first five seconds too; this is the backend's own
        // refusal in case that guard is bypassed (a stale button state, a direct call).
        if now_ms().saturating_sub(s.started_at_ms) < 5_000 {
            *guard = Some(s);
            return Err("recording-too-young-to-continue".to_string());
        }
        // The state stays empty for the whole stop-and-restart below, which looks idle to a start
        // request: holding the start claim until the new session is published keeps a second capture
        // from starting in that gap.
        if REC_STARTING.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            *guard = Some(s);
            return Err("recording-busy".to_string());
        }
        s
    };
    let _rec_starting_guard = RecStartingGuard;
    // Every part keeps the first file's name stem, not the previous part's already-numbered
    // one; read before this part is pushed onto the list.
    let base_path = {
        let parts = REC_SESSION_PARTS.lock().unwrap_or_else(|e| e.into_inner());
        match parts.first() {
            Some(p) => PathBuf::from(p.path.as_str()),
            None => session.output_path.clone(),
        }
    };
    let target = session.target;
    let (show_cursor, audio, video_kbps, video_fps, canvas_mode, canvas_ceiling, disk_warn_mb, max_min, max_mb) = (
        session.show_cursor, session.audio_config.clone(), session.video_kbps, session.video_fps,
        session.canvas_mode.clone(), session.canvas_ceiling, session.disk_warn_mb, session.max_min, session.max_mb,
    );
    let app2 = app.clone();
    let closure_result: ContinueOutcome = tauri::async_runtime::spawn_blocking(move || {
        let switch_start = std::time::Instant::now();
        // Mark the switch instant before touching the old capture: keys from here on belong to the
        // switch or the new part. Taken before recording::stop returns (the encoder flush can take a
        // moment) so the old part's last keys do not bleed in and the new part's clock does not
        // start late.
        let switch_instant_ms = keylog::mono_ms();
        keylog::cut_off_at(switch_instant_ms);
        // The bar's mute state belongs to the take, not one file: read it off the closing session
        // so the next part starts the same way.
        let carry_system_muted = session.system_queue.as_ref().is_some_and(|q| q.is_muted());
        let carry_mic_muted = session.mic_queue.as_ref().is_some_and(|q| q.is_muted());
        let carry_paused = session.phase == RecPhase::Paused;
        let (path, dropped, encode_error, mic_wav_path, canvas_note, crop_rect, canvas_size, resize_crop_at_ms) =
            recording::stop(session);
        let needs_crop = crop_rect.is_some_and(|(x, y, w, h)| x > 0 || y > 0 || w < canvas_size.0 || h < canvas_size.1);
        let part_number = REC_SESSION_PARTS.lock().unwrap_or_else(|e| e.into_inner()).len() as u32 + 2;
        let out_path = recording::continuation_output_path(&base_path, part_number);
        // Close out the part that just finished (its own sidecar, timed from its own start) before
        // the continuation starts: the new part's first frame rebases the key clock of whatever
        // capture sits in the slot, which must not be the old part's. maybe_start is a no-op while a
        // hook is running, so without this the last part's sidecar would hold the whole chain's keys.
        keylog::maybe_stop_and_write(&path);
        let start_part = if carry_paused { recording::start_paused } else { recording::start };
        match start_part(
            target, out_path.clone(), audio, &canvas_mode,
            recording::RecStartOptions { show_cursor, video_kbps, video_fps, canvas_ceiling, disk_warn_mb, max_min, max_mb },
        ) {
            Ok(mut new_session) => {
                if carry_system_muted {
                    if let Some(q) = &new_session.system_queue {
                        q.set_muted(true);
                    }
                }
                if carry_mic_muted {
                    if let Some(q) = &new_session.mic_queue {
                        q.set_muted(true);
                    }
                }
                // The new part's clock zero is the instant its capture came up, not switch_instant_ms
                // (taken before recording::stop; setup in recording::start can take longer, which would
                // shift every offset early). Keys typed in between are captured by neither side: the old
                // capture is cut off and the new hook is installed by maybe_start below.
                let new_start_ms = keylog::mono_ms();
                keylog::maybe_start(key_overlay_on, key_overlay_hold_ms, new_start_ms, key_overlay_shortcuts_only);
                recording::align_key_overlay_start(&new_session);
                if carry_paused {
                    do_pause_recording(&mut new_session);
                }
                // Crop during the next part when ffmpeg is available. A per-job cancel flag
                // lets a whole-take cancel wait for ffmpeg before deleting the file. The
                // result dialog can offer the download for any crop that had to wait.
                let owed = crop_rect.filter(|_| needs_crop);
                // On the list before the crop starts, so a crop that fails finds its part there.
                REC_SESSION_PARTS.lock().unwrap_or_else(|e| e.into_inner()).push(RecordingPartInfo {
                    path: path.to_string_lossy().to_string(),
                    mic_wav_path: mic_wav_path.map(|p| p.to_string_lossy().to_string()),
                    pending_crop: None,
                    take: String::new(),
                });
                if let Some(rect) = owed {
                    if let Some(ffmpeg) = ffmpeg_search_path() {
                        let crop_path = path.clone();
                        let cancel_flag = Arc::new(AtomicBool::new(false));
                        let cancel_flag2 = cancel_flag.clone();
                        let spawned = std::thread::Builder::new().name("rec-continue-crop".into()).spawn(move || {
                            let cancelled = cancel_flag2.clone();
                            let result = crop_recording_blocking(&ffmpeg, &crop_path, rect, move || cancel_flag2.load(Ordering::SeqCst), |_| {});
                            if let Err(e) = result {
                                if !cancelled.load(Ordering::SeqCst) {
                                    append_crash_log(&format!("recording: a finished part was not cropped: {}", ffmpeg_error_log_text(&e)));
                                    owe_part_crop(&crop_path, rect);
                                }
                            }
                            let me = std::thread::current().id();
                            REC_INTERIM_CROPS.lock().unwrap_or_else(|e| e.into_inner()).retain(|(_, h, _)| h.thread().id() != me);
                        });
                        match spawned {
                            Ok(handle) => {
                                // The thread removes its own entry when it ends, possibly before this push, so finished
                                // handles are dropped here.
                                let mut crops = REC_INTERIM_CROPS.lock().unwrap_or_else(|e| e.into_inner());
                                crops.retain(|(_, h, _)| !h.is_finished());
                                if !handle.is_finished() {
                                    crops.push((cancel_flag, handle, path.to_string_lossy().to_string()));
                                }
                            }
                            Err(_) => {
                                append_crash_log("recording: could not start the interim-part crop thread");
                                owe_part_crop(&path, rect);
                            }
                        }
                    } else {
                        owe_part_crop(&path, rect);
                    }
                }
                ContinueOutcome::Continued(Box::new(new_session), RecordingContinuedPayload {
                    finished_part_path: path.to_string_lossy().to_string(),
                    finished_part_dropped_frames: dropped,
                    finished_part_encode_error: encode_error,
                    new_path: out_path.to_string_lossy().to_string(),
                    part_number,
                    gap_ms: switch_start.elapsed().as_millis() as u64,
                })
            }
            Err(start_err) => {
                // This file becomes the final one after all: same crop/result path as a real stop, with
                // every earlier part folded in (its key-overlay sidecar was written before the start).
                owe_crop(&mut PENDING_REC_CROP.lock().unwrap_or_else(|e| e.into_inner()), &path, crop_rect.filter(|_| needs_crop));
                // Copied, and cleared only after the result list has them: the stale sweep must find
                // the parts in one of the two lists at any moment. Held in between, so a crop that
                // fails just now marks its part in the list that lasts.
                let mut chain = REC_SESSION_PARTS.lock().unwrap_or_else(|e| e.into_inner());
                let parts = chain.clone();
                let payload = RecordingStoppedPayload {
                    path: path.to_string_lossy().to_string(),
                    dropped_frames: dropped,
                    encode_error,
                    mic_wav_path: mic_wav_path.map(|p| p.to_string_lossy().to_string()),
                    canvas_note: canvas_note.map(str::to_string),
                    needs_crop,
                    resize_crop_at_ms,
                    parts,
                };
                register_result_parts(&REC_RESULT_PARTS, &payload.path, &payload.parts);
                chain.clear();
                drop(chain);
                reveal_main_for_result(&app2);
                let _ = app2.emit("recording-captured", payload);
                ContinueOutcome::StoppedInstead(format!("recording-continue-failed-stopped:{start_err}"))
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    match closure_result {
        ContinueOutcome::Continued(new_session, payload) => {
            let paused = new_session.phase == RecPhase::Paused;
            *rstate.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(*new_session);
            drop(_rec_starting_guard); // before the window work, as in start_recording
            if paused {
                apply_tray_menu(&app); // the tray's Pause row shows Resume again
            }
            emit_recording_state(&app);
            Ok(payload)
        }
        ContinueOutcome::StoppedInstead(err) => {
            drop(_rec_starting_guard); // nothing to publish; the window work follows
            // Nothing is recording any more, so the region outline goes too.
            hide_rec_outline(&app);
            restore_app_windows_after_recording(&app);
            rearm_hotkeys(&app);
            apply_tray_menu(&app);
            emit_recording_state(&app);
            sweep_recordings_and_notify(&app);
            Err(err)
        }
    }
}

#[cfg(windows)]
#[tauri::command]
pub(crate) fn pause_recording(app: AppHandle, rstate: State<'_, RecordingState>) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    {
        let mut guard = rstate.0.lock().unwrap_or_else(|e| e.into_inner());
        let session = guard.as_mut().ok_or_else(|| "no active recording".to_string())?;
        if !rec_can_pause(session.phase) {
            return Err("not recording".to_string());
        }
        do_pause_recording(session);
    }
    apply_tray_menu(&app); // the tray's Pause row switches to Resume
    emit_recording_state(&app);
    Ok(())
}

#[cfg(windows)]
#[tauri::command]
pub(crate) fn resume_recording(app: AppHandle, rstate: State<'_, RecordingState>) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    {
        let mut guard = rstate.0.lock().unwrap_or_else(|e| e.into_inner());
        let session = guard.as_mut().ok_or_else(|| "no active recording".to_string())?;
        if !rec_can_resume(session.phase) {
            return Err("not paused".to_string());
        }
        do_resume_recording(session);
    }
    apply_tray_menu(&app); // the tray's Resume row switches back to Pause
    emit_recording_state(&app);
    Ok(())
}

// Mid-recording mute for either source, from the rec bar's audio buttons. `source` is
// "system" or "mic"; muting a source that was never active is a no-op.
#[cfg(windows)]
#[tauri::command]
pub(crate) fn set_audio_muted(app: AppHandle, rstate: State<'_, RecordingState>, source: String, muted: bool) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    let guard = rstate.0.lock().unwrap_or_else(|e| e.into_inner());
    let session = guard.as_ref().ok_or_else(|| "no active recording".to_string())?;
    let queue = match source.as_str() {
        "system" => &session.system_queue,
        "mic" => &session.mic_queue,
        _ => return Err(format!("unknown audio source: {source}")),
    };
    match queue {
        Some(q) => {
            q.set_muted(muted);
            Ok(())
        }
        None => Err(format!("{source} audio is not active this recording")),
    }
}

// Shared by the Stop command and the auto-stop path (the rec-bar's follow thread, when the
// recorded window closes): keeps the file instead of leaving a dead session running. A
// plain blocking call: the follow thread is its own OS thread, and the command reaches this
// through spawn_blocking.
#[cfg(windows)]
pub(crate) fn stop_recording_now(app: &AppHandle) -> Result<RecordingStoppedPayload, String> {
    stop_recording_with(app, StopMode::Normal, &|| {})
}

// Why a take is being stopped. A session end (logoff or shutdown) has no result dialog to
// wait for, and the process is ended a moment after the window thread answers.
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StopMode {
    Normal,
    SessionEnd,
}

// What happens after the encoder is closed, one step each, in the order the plan lists them.
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StopStep {
    HideOutline,
    RestoreWindows,
    Rearm,
    TrayMenu,
    EmitState,
    Sweep,
    // Closes the key-overlay hook, if one runs, and writes its sidecar beside the take.
    StopKeylog,
    // The result dialog takes over the take.
    ShowResult,
    // No dialog will ask: the take goes into the recordings folder as its Save would.
    SaveTake,
    // The waiting window thread may go on: nothing of the take is left to write.
    TakeClosed,
}

// The order of the post-stop work. Every window step waits for the window thread, and during
// a session end that thread is parked inside the session-end handler (global-shortcut's
// rearm blocks on it), so there the take is saved first and only then does the window work
// run; a save placed behind it would start only after the process had been told to end. The
// key overlay's stop is slow (its hook removal and consumer join each wait up to seconds, with
// calls into apps that are shutting down) and the take does not depend on it, so at a session
// end it runs after the save and writes its sidecar beside wherever the take ended up. A normal
// stop closes it first, before the result dialog can show the take.
#[cfg(windows)]
pub(crate) fn stop_plan(mode: StopMode, result_dialog_available: bool) -> Vec<StopStep> {
    use StopStep::*;
    let window_work = [HideOutline, RestoreWindows, Rearm, TrayMenu, EmitState, Sweep];
    match mode {
        StopMode::SessionEnd => [SaveTake, StopKeylog, TakeClosed].into_iter().chain(window_work).collect(),
        StopMode::Normal => {
            let last = if result_dialog_available { ShowResult } else { SaveTake };
            std::iter::once(StopKeylog).chain(window_work).chain(std::iter::once(last)).collect()
        }
    }
}

// The stop for a Windows session end: the take is saved before any window work (see stop_plan).
// `take_closed` runs between the two, so the caller's window thread is free for that work.
#[cfg(windows)]
pub(crate) fn stop_recording_for_session_end(app: &AppHandle, take_closed: &dyn Fn()) -> Result<RecordingStoppedPayload, String> {
    stop_recording_with(app, StopMode::SessionEnd, take_closed)
}

#[cfg(windows)]
fn stop_recording_with(app: &AppHandle, mode: StopMode, take_closed: &dyn Fn()) -> Result<RecordingStoppedPayload, String> {
    let rstate = app.state::<RecordingState>();
    let session = {
        let mut guard = rstate.0.lock().unwrap_or_else(|e| e.into_inner());
        let s = guard.take().ok_or_else(|| "no active recording".to_string())?;
        if !rec_can_finish(s.phase) {
            *guard = Some(s);
            return Err("nothing to stop".to_string());
        }
        // The state reads idle while the encoder flush below runs: holding the start
        // claim until this function returns keeps a new take (and its key-overlay hook)
        // from starting under the old take's teardown.
        if REC_STARTING.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            *guard = Some(s);
            return Err("recording-busy".to_string());
        }
        s
    };
    let _rec_starting_guard = RecStartingGuard;
    // At a session end the take is marked "keep" before the encoder is touched: the flush and
    // the steps after it can outlast the time Windows grants, and an unmarked file left in
    // staging is swept at the next start without a word.
    if mode == StopMode::SessionEnd {
        let parts = REC_SESSION_PARTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        mark_takes_for_keep(&session_end_keep_paths(&session.output_path, &parts));
    }
    // The encoder is closed before any window work: hiding a window waits for
    // the window thread, which sits in the session-end handler during a Windows
    // shutdown, and the file must be playable before the process is ended.
    let stopped = recording::stop(session);
    REC_FILE_CLOSED.store(true, Ordering::SeqCst);
    let (path, dropped, encode_error, mic_wav_path, canvas_note, crop_rect, canvas_size, resize_crop_at_ms) = stopped;
    // Crop only when the union of every placed frame is smaller than the canvas; a window that
    // used the whole canvas leaves nothing to trim.
    let needs_crop = crop_rect.is_some_and(|(x, y, w, h)| x > 0 || y > 0 || w < canvas_size.0 || h < canvas_size.1);
    owe_crop(&mut PENDING_REC_CROP.lock().unwrap_or_else(|e| e.into_inner()), &path, crop_rect.filter(|_| needs_crop));
    // Parts an earlier "finish and continue" chain closed (empty for a plain recording). Copied,
    // and cleared only after the result list has them: the stale sweep must find the parts in one
    // of the two lists at any moment. Held in between, so a crop that fails just now marks its
    // part in the list that lasts.
    let mut chain = REC_SESSION_PARTS.lock().unwrap_or_else(|e| e.into_inner());
    let parts = chain.clone();
    let payload = RecordingStoppedPayload {
        path: path.to_string_lossy().to_string(),
        dropped_frames: dropped,
        encode_error,
        mic_wav_path: mic_wav_path.map(|p| p.to_string_lossy().to_string()),
        canvas_note: canvas_note.map(str::to_string),
        needs_crop,
        resize_crop_at_ms,
        parts,
    };
    // The earlier parts wait for the result dialog's decision: registered before
    // the sweep below so it cannot take an old part.
    register_result_parts(&REC_RESULT_PARTS, &payload.path, &payload.parts);
    chain.clear();
    drop(chain);
    let result_dialog_available = mode == StopMode::Normal && crate::require_capture_tools_for(app).is_ok();
    // Where the take ended up after a session-end save; the key sidecar goes beside it.
    let mut take_at: Option<PathBuf> = None;
    for step in stop_plan(mode, result_dialog_available) {
        match step {
            // The outline window (region recordings only) goes on every end path, also when
            // the stop failed.
            StopStep::HideOutline => hide_rec_outline(app),
            StopStep::RestoreWindows => restore_app_windows_after_recording(app),
            // The stop/pause hotkeys and the tray's two extra rows go away the moment nothing
            // is recording, on every end path (button, hotkey, auto-stop).
            StopStep::Rearm => {
                rearm_hotkeys(app);
            }
            StopStep::TrayMenu => apply_tray_menu(app),
            StopStep::EmitState => emit_recording_state(app),
            // Safe after the state reads idle: this recording is already gone from
            // RecordingState, so a leftover cannot be the file that just finished.
            StopStep::Sweep => sweep_recordings_and_notify(app),
            // Mirrors the screenshot flow's "snip-captured": the recording bar is its own
            // window, so the main window learns of the result through this event.
            StopStep::ShowResult => {
                reveal_main_for_result(app);
                let _ = app.emit("recording-captured", payload.clone());
            }
            StopStep::StopKeylog => keylog::maybe_stop_and_write(take_at.as_deref().unwrap_or(&path)),
            StopStep::SaveTake => take_at = save_take_on_quit(app, &payload, mode == StopMode::SessionEnd),
            StopStep::TakeClosed => take_closed(),
        }
    }
    Ok(payload)
}

pub(crate) type InterimCrops = Vec<(Arc<AtomicBool>, std::thread::JoinHandle<()>, String)>;

/// Signals and joins the running interim crops of the given part files (the current take's).
/// Crops of other parts, such as an earlier take still waiting for a decision, keep running.
/// The matching entries are moved into a local first and the lock released: a crop thread's
/// last step takes the same lock to remove its own entry, so joining while holding it would
/// never return.
pub(crate) fn stop_and_join_interim_crops(crops: &Mutex<InterimCrops>, parts: &[String]) {
    let running = {
        let mut guard = crops.lock().unwrap_or_else(|e| e.into_inner());
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *guard).into_iter().partition(|(_, _, p)| parts.contains(p));
        *guard = rest;
        mine
    };
    for (flag, handle, _) in running {
        flag.store(true, Ordering::SeqCst);
        let _ = handle.join();
    }
}

/// Waits (without signalling a cancel) until every running interim crop has finished or
/// `timeout` passes; true when none is left. A crop ends by renaming its staged file over the
/// part, so a part must not be moved or deleted while one runs. The entries stay in the list:
/// each thread removes its own, and a cancel arriving meanwhile still finds them.
pub(crate) fn wait_for_interim_crops(crops: &Mutex<InterimCrops>, timeout: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if crops.lock().unwrap_or_else(|e| e.into_inner()).iter().all(|(_, h, _)| h.is_finished()) {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[cfg(windows)]
#[tauri::command]
pub(crate) async fn stop_recording(app: AppHandle, rstate: State<'_, RecordingState>) -> Result<RecordingStoppedPayload, String> {
    crate::require_capture_tools_for(&app)?;
    let _ = &rstate; // accessed via the AppHandle inside stop_recording_now, shared with the auto-stop path
    tauri::async_runtime::spawn_blocking(move || stop_recording_now(&app))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(windows)]
#[tauri::command]
pub(crate) async fn cancel_recording(app: AppHandle, rstate: State<'_, RecordingState>) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    let session = {
        let mut guard = rstate.0.lock().unwrap_or_else(|e| e.into_inner());
        let s = guard.take().ok_or_else(|| "no active recording".to_string())?;
        if !rec_can_finish(s.phase) {
            *guard = Some(s);
            return Err("nothing to cancel".to_string());
        }
        // Same claim as stop_recording_now: no new take while this one is torn down.
        if REC_STARTING.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            *guard = Some(s);
            return Err("recording-busy".to_string());
        }
        s
    };
    let _rec_starting_guard = RecStartingGuard;
    // Same as a normal stop: the outline window (if this was a region
    // recording) never survives a cancel, even one whose cleanup fails below.
    hide_rec_outline(&app);
    restore_app_windows_after_recording(&app);
    let trash_root = configured_recording_dir(&app.state::<Db>());
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        recording::cancel(session, &trash_root);
        // A cancelled take never gets a key-overlay sidecar either.
        keylog::discard();
        // A cancel discards the whole take: every part a "finish and continue" chain closed goes
        // too. Interim crops still running are signalled and joined first so the delete cannot
        // race an ffmpeg process still reading the file.
        // Only this take's own parts: an earlier take's crops belong to parts that still wait in
        // the result list and must come out cropped.
        let parts = std::mem::take(&mut *REC_SESSION_PARTS.lock().unwrap_or_else(|e| e.into_inner()));
        let part_paths: Vec<String> = parts.iter().map(|p| p.path.clone()).collect();
        stop_and_join_interim_crops(&REC_INTERIM_CROPS, &part_paths);
        // Best-effort from here: a missing file (already moved/deleted by the user) is not a
        // reason to fail an otherwise-successful cancel.
        for part in parts {
            remove_recording_part_files(&part, &trash_root);
        }
        REC_FILE_CLOSED.store(true, Ordering::SeqCst);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;
    // Give the stop/pause combination back up now that nothing is recording,
    // and drop the tray's two extra rows.
    rearm_hotkeys(&app);
    apply_tray_menu(&app);
    emit_recording_state(&app);
    sweep_recordings_and_notify(&app); // same moment as a normal stop, see above
    // The composer's record button learns of a cancel only through this event (that click
    // lives in the rec-bar window), like stop's "recording-captured".
    let _ = app.emit("recording-cancelled", ());
    Ok(())
}
