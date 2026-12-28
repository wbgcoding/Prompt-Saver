use super::*;

// The checks below compare multi-line source text; a checkout with Windows line endings
// must read the same as one with Unix endings.
macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

#[test]
fn a_very_long_waveform_never_passes_the_canvas_cap() {
    let video = source!("../../../ui/videoTimeline.js");
    assert!(video.contains("Math.min(window.devicePixelRatio || 1, WAVE_MAX_PX / width)"));
    assert!(!video.contains("Math.max(1, WAVE_MAX_PX / width)"));
}

#[test]
fn a_trim_with_only_an_end_still_limits_the_export_length() {
    assert_eq!(trim_duration_secs(Some(2000), Some(5000)), Some(3.0));
    assert_eq!(trim_duration_secs(None, Some(5000)), Some(5.0));
    assert_eq!(trim_duration_secs(Some(0), Some(5000)), Some(5.0));
    assert_eq!(trim_duration_secs(Some(2000), None), None);
    assert_eq!(trim_duration_secs(Some(5000), Some(5000)), None);
    assert_eq!(trim_duration_secs(Some(6000), Some(5000)), None);
}

#[test]
fn a_busy_editor_page_gets_longer_for_its_first_answer_than_a_booting_one() {
    assert_eq!(crate::video_editor::first_answer_wait(false), Duration::from_secs(2));
    assert_eq!(crate::video_editor::first_answer_wait(true), Duration::from_secs(30));
}

#[test]
fn editor_decision_follows_the_editors_answer() {
    use std::sync::mpsc::channel;
    let short = Duration::from_millis(50);
    let (tx, rx) = channel::<String>();
    tx.send("accepted".into()).unwrap();
    assert_eq!(wait_for_editor_decision(&rx, short, short), EditorLoadDecision::Accepted);
    tx.send("refused".into()).unwrap();
    assert_eq!(wait_for_editor_decision(&rx, short, short), EditorLoadDecision::Refused);
    // A page that is still booting never answers.
    assert_eq!(wait_for_editor_decision(&rx, short, short), EditorLoadDecision::NoAnswer);
    // An unsaved-edits question gets the long window; an unanswered one is a refusal.
    tx.send("asking".into()).unwrap();
    tx.send("refused".into()).unwrap();
    assert_eq!(wait_for_editor_decision(&rx, short, short), EditorLoadDecision::Refused);
    tx.send("asking".into()).unwrap();
    assert_eq!(wait_for_editor_decision(&rx, short, short), EditorLoadDecision::Refused);
}

#[test]
fn export_source_is_allowed_only_for_own_recordings_work_copies_and_the_open_editor_file() {
    let root = std::env::temp_dir().join(format!("ps-exportsrc-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let rec_dir = root.join("recs");
    let temp_root = root.join("tmp");
    let work = temp_root.join(format!("{}-openedit-1-2", brand::TEMP_PREFIX));
    let elsewhere = root.join("elsewhere");
    for d in [&rec_dir, &work, &elsewhere] {
        fs::create_dir_all(d).unwrap();
    }
    let rec = rec_dir.join("rec-1.mp4");
    let copy = work.join("clip.mp4");
    let opened = elsewhere.join("opened.mp4");
    let foreign = elsewhere.join("private.mp4");
    for f in [&rec, &copy, &opened, &foreign] {
        fs::write(f, b"v").unwrap();
    }
    let dirs = [rec_dir.clone()];
    let editor = vec![String::new(), opened.to_string_lossy().to_string()];
    assert!(export_source_is_allowed(&dirs, &[], &temp_root, &editor, &rec));
    assert!(export_source_is_allowed(&dirs, &[], &temp_root, &[], &copy), "an editor work copy");
    assert!(export_source_is_allowed(&dirs, &[], &temp_root, &editor, &opened), "the file the editor was handed");
    assert!(!export_source_is_allowed(&dirs, &[], &temp_root, &editor, &foreign), "any other readable video");
    assert!(!export_source_is_allowed(&dirs, &[], &temp_root, &[], &opened), "nothing handed to the editor");
    assert!(!export_source_is_allowed(&dirs, &[], &temp_root, &[String::new()], &foreign));
    assert!(!export_source_is_allowed(&dirs, &[], &temp_root, &editor, &elsewhere.join("gone.mp4")));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn export_dest_is_usable_refuses_device_names_bad_characters_and_the_source_itself() {
    let dir = std::env::temp_dir().join(format!("ps-batch-dest-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("clip.mp4");
    std::fs::write(&src, b"x").unwrap();
    assert!(export_dest_is_usable(&dir.join("out.mp4"), &src));
    assert!(!export_dest_is_usable(&dir.join("CON"), &src));
    assert!(!export_dest_is_usable(&dir.join("bad?.mp4"), &src));
    assert!(!export_dest_is_usable(&dir.join("CLIP.MP4"), &src));
    assert!(!export_dest_is_usable(&src, &src));
    let _ = std::fs::remove_dir_all(&dir);
}

pub(super) fn waveform_test_pcm(samples: usize, seed: u64) -> Vec<u8> {
    let mut state = seed;
    let mut out = Vec::with_capacity(samples * 2);
    for i in 0..samples {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let mut v = (state >> 48) as i16;
        // A few exact extremes so the i16::MIN case is part of the data.
        if i % 1_000_003 == 7 {
            v = i16::MIN;
        }
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

pub(super) fn stream_peaks(pcm: &[u8], total_samples: u64, buckets: u32, seed: u64) -> Vec<f32> {
    let mut acc = PeakAccumulator::new(total_samples, buckets);
    let mut state = seed;
    let mut at = 0usize;
    while at < pcm.len() {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let n = (1 + (state >> 40) as usize % 70_001).min(pcm.len() - at);
        acc.push(&pcm[at..at + n]);
        at += n;
    }
    acc.finish()
}

#[test]
fn streamed_peaks_equal_the_whole_buffer_peaks_for_one_hour_of_audio() {
    let samples = 3600 * WAVEFORM_SAMPLE_RATE as usize;
    let pcm = waveform_test_pcm(samples, 1);
    for buckets in [4000u32, 1234, 8] {
        let want = pcm_s16le_to_peaks(&pcm, buckets);
        let got = stream_peaks(&pcm, samples as u64, buckets, 99 + buckets as u64);
        assert_eq!(got, want, "{buckets} buckets");
    }
}

#[test]
fn streamed_peaks_match_on_uneven_and_tiny_inputs() {
    for (samples, buckets) in [(100_003usize, 777u32), (5, 8), (1, 8), (0, 8), (9_999, 4000), (65_537, 64)] {
        let pcm = waveform_test_pcm(samples, 7 + samples as u64);
        let want = pcm_s16le_to_peaks(&pcm, buckets);
        let got = stream_peaks(&pcm, samples as u64, buckets, 5);
        assert_eq!(got, want, "{samples} samples, {buckets} buckets");
    }
}

#[test]
fn streamed_peaks_fold_samples_past_the_announced_length_into_the_last_bucket() {
    let mut pcm = waveform_test_pcm(1000, 3);
    // A loud sample well past the announced 800.
    pcm.extend_from_slice(&i16::MAX.to_le_bytes());
    let got = stream_peaks(&pcm, 800, 8, 1);
    assert_eq!(got.len(), 8);
    assert!(got[7] > 0.99, "the overrun sample counts in the last bucket: {got:?}");
}

#[test]
fn the_editor_opens_only_known_files() {
    let root = std::env::temp_dir().join(format!("ps-editopen-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let rec_dir = root.join("recs");
    let elsewhere = root.join("elsewhere");
    for d in [&rec_dir, &elsewhere] {
        fs::create_dir_all(d).unwrap();
    }
    let attached = elsewhere.join("clip.mp4");
    let foreign = elsewhere.join("private.mp4");
    for f in [&attached, &foreign] {
        fs::write(f, b"v").unwrap();
    }
    let mut p = test_prompt("a");
    p.file_path = attached.to_string_lossy().to_string();
    let paths = attached_media_paths(&[p, test_prompt("b")]);
    assert_eq!(paths, vec![attached.to_string_lossy().to_string()], "empty paths are not sources");
    let dirs = [rec_dir];
    let temp_root = root.join("tmp");
    assert!(export_source_is_allowed(&dirs, &[], &temp_root, &paths, &attached));
    assert!(!export_source_is_allowed(&dirs, &[], &temp_root, &paths, &foreign), "an arbitrary readable file");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_media_backfill_only_applies_to_the_entry_state_it_measured() {
    let mut p: Prompt = serde_json::from_str(r#"{"id":"a","name":"N","text":"T"}"#).unwrap();
    assert_eq!(media_backfill_target(&p), None, "no attachment, nothing to measure");
    p.file_path = "D:/old.mp4".into();
    let probed = media_backfill_target(&p).unwrap();
    assert_eq!(probed, "D:/old.mp4");
    // The attachment is replaced and measured anew while the probe ran.
    p.file_path = "D:/new.mp4".into();
    assert_ne!(media_backfill_target(&p).as_deref(), Some(probed.as_str()));
    p.media_duration_ms = 4000;
    assert_eq!(media_backfill_target(&p), None, "a measured entry is never overwritten");
    // Structural: the write step re-asks the same question under the second lock.
    let src = video_editor_source();
    assert!(src.contains("media_backfill_target(p).as_deref() == Some(media_path)"));
}

#[test]
fn closing_the_editor_releases_every_waiting_open_request_as_gone() {
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    crate::video_editor::VE_LOAD_ACKS.lock().unwrap().get_or_insert_with(std::collections::HashMap::new).insert(u64::MAX - 7, tx);
    *crate::video_editor::VE_PENDING_REQUEST.lock().unwrap() = Some(("a".into(), "b".into(), "c".into()));
    // The caller has been told "asking": it waits the long window for the person's answer.
    let waiter = std::thread::spawn(move || crate::video_editor::wait_for_editor_decision(&rx, std::time::Duration::from_secs(5), std::time::Duration::from_secs(3600)));
    crate::video_editor::VE_LOAD_ACKS.lock().unwrap().as_ref().unwrap()[&(u64::MAX - 7)].send("asking".into()).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));
    crate::video_editor::release_pending_editor_requests();
    assert_eq!(waiter.join().unwrap(), crate::video_editor::EditorLoadDecision::Gone);
    assert!(crate::video_editor::VE_PENDING_REQUEST.lock().unwrap().is_none(), "a stale offer must not outlive its window");
    let src = video_editor_source();
    let hook = src.find("tauri::WindowEvent::Destroyed =>").expect("the editor window must watch its own destruction");
    assert!(src[hook..hook + 900].contains("release_pending_editor_requests"));
}

// The open-while-closing race: a request that met a window on its way out must build a fresh
// one instead of being refused or ignored.
#[test]
fn a_request_that_met_a_closing_window_falls_through_to_building_one() {
    use crate::video_editor::{retarget_outcome, EditorLoadDecision as D, RetargetOutcome as O};
    // Destroyed answered "gone", or the window vanished before it could answer.
    assert_eq!(retarget_outcome(&D::Gone, true), O::BuildNew);
    assert_eq!(retarget_outcome(&D::Gone, false), O::BuildNew);
    assert_eq!(retarget_outcome(&D::NoAnswer, false), O::BuildNew);
    assert_eq!(retarget_outcome(&D::Accepted, false), O::BuildNew);
    // A live window keeps the old behaviour: its refusal is final, its acceptance or silence counts as opened.
    assert_eq!(retarget_outcome(&D::Refused, true), O::Done(false));
    assert_eq!(retarget_outcome(&D::Accepted, true), O::Done(true));
    assert_eq!(retarget_outcome(&D::NoAnswer, true), O::Done(true));
    // The wait itself turns the destroy message into the distinct state.
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    tx.send("gone".into()).unwrap();
    let short = Duration::from_millis(50);
    assert_eq!(wait_for_editor_decision(&rx, short, short), D::Gone);
    // Structural: the open command reaches the build path on that outcome and waits for the label to free up.
    let src = video_editor_source();
    assert!(src.contains("RetargetOutcome::BuildNew => {}"));
    assert!(src.contains("return build_video_editor(&app, &pending, request, guard).await"));
    assert!(src.contains("Err(\"editor-busy\".to_string())"));
}

#[test]
fn a_close_the_page_cannot_answer_goes_through_and_any_other_is_held_for_it() {
    use crate::video_editor::{editor_close_action, EditorCloseAction as A};
    // Page not listening yet (still booting): nobody could answer, so the close goes through.
    assert_eq!(editor_close_action(false, false, None), A::Allow);
    // Alt+F4 / taskbar close on a page that listens: held back and handed to the page.
    assert_eq!(editor_close_action(true, false, None), A::AskPage);
    // A question the page has not even confirmed seeing: held for 3 s, then the close goes through.
    assert_eq!(editor_close_action(true, false, Some(2999)), A::AskPage);
    assert_eq!(editor_close_action(true, false, Some(3000)), A::Allow);
    // The page asked and the person agreed: the one-shot permission lets it through.
    assert_eq!(editor_close_action(true, true, None), A::Allow);
    // Structural: the handler holds the close back and only flags and emits (a close handler must never
    // create or destroy a window), and a quit asks the editor before the job question.
    let src = video_editor_source();
    let at = src.find("tauri::WindowEvent::CloseRequested { api, .. } =>").expect("the editor window must watch close requests");
    let handler = &src[at..at + 700];
    assert!(handler.contains("api.prevent_close()") && handler.contains("ve-close-requested"));
    assert!(!handler.contains("WebviewWindowBuilder") && !handler.contains(".destroy()") && !handler.contains(".close()"));
    let quit = source!("../bg_ops.rs");
    let at = quit.find("pub(crate) fn request_app_quit").unwrap();
    assert!(quit[at..at + 400].contains("ask_editor_before_quit"));
    // The screenshot editor is asked right after the video editor.
    let video = quit[at..].find("ask_editor_before_quit").unwrap();
    let snip = quit[at..].find("ask_snip_editor_before_quit").expect("the quit must ask the screenshot editor");
    assert!(snip > video && snip - video < 300);
}

// The screenshot editor's close handshake: the page reports dirty/clean, a quit asks it, and
// "allow" resumes the quit while "cancel" drops it.
#[test]
fn snip_close_ack_step_covers_every_state() {
    use crate::snip::snip_close_ack_step as step;
    assert_eq!(step("dirty", false, false), (true, false, false));
    assert_eq!(step("dirty", false, true), (true, true, false));
    assert_eq!(step("clean", true, false), (false, false, false));
    assert_eq!(step("clean", true, true), (false, true, false));
    assert_eq!(step("allow", true, true), (false, false, true));
    assert_eq!(step("allow", false, false), (false, false, false));
    assert_eq!(step("cancel", true, true), (true, false, false));
    assert_eq!(step("cancel", false, true), (false, false, false));
    assert_eq!(step("other", true, true), (true, true, false));
}

// Structural fix, no red unit test: two racing Tauri window builds cannot be provoked headless; the
// source contrast pins the order (lock, then the window lookup, then the build) and the late reveal.
#[test]
fn the_editor_opens_one_window_per_burst_and_shows_it_after_the_page_loaded() {
    let src = video_editor_source();
    let lock = src.find("VE_OPEN_LOCK.lock().await").expect("the open command takes the open lock");
    let lookup = src.find("app.get_webview_window(VIDEO_WIN_LABEL) else").expect("then looks for the window");
    let build = src.find("WebviewWindowBuilder::new(app, VIDEO_WIN_LABEL").expect("and builds");
    assert!(lock < lookup && lookup < build, "lock, lookup, build in this order");
    let (builder, _) = src[build..].split_once(".build()").expect("the builder creates the window");
    assert!(builder.contains(".on_page_load("), "the window is shown when its page has loaded");
    assert!(builder.contains(".visible(false)"));
    assert!(builder.contains("require_capture_tools_for"));
    assert!(src.contains("VE_WIN_GEN.load(Ordering::SeqCst) == my_gen"));
}

// Structural fix, no red unit test: a panic inside the export task cannot be provoked here.
#[test]
fn a_failed_export_task_still_closes_its_job_row() {
    let src = video_editor_source();
    let body = src.split("pub(crate) async fn export_video(").nth(1).unwrap().split("
}
").next().unwrap();
    assert!(body.contains("result.unwrap_or_else(|e| Err(e.to_string()))"));
    assert!(!body.contains("result.map_err(|e| e.to_string())?"));
}

#[test]
fn a_superseded_filmstrip_loop_stops_before_its_first_thumbnail() {
    // Structural fix, no red unit test: the stale check sits inside the per-thumbnail loop behind a
    // real ffprobe call, so the source contrast pins the wiring and the call below pins the signature.
    let src = video_editor_source();
    assert!(src.contains("is_stale: impl Fn() -> bool"));
    assert!(src.contains("FILMSTRIP_GEN.fetch_add(1, Ordering::SeqCst);
        }"));
    let r = crate::video_editor::generate_filmstrip_blocking(
        std::path::Path::new("nope-ffmpeg"), std::path::Path::new("nope.mp4"), 3, None, || true,
    );
    assert!(r.is_err(), "the probe of a missing file fails first");
}

#[test]
fn a_reserved_device_name_with_trailing_spaces_before_the_dot_is_refused() {
    assert!(!crate::video_editor::export_file_name_is_valid("CON .mp4"));
    assert!(!crate::video_editor::export_file_name_is_valid("nul  .take2.mp4"));
    assert!(crate::video_editor::export_file_name_is_valid("CONE .mp4"));
}

// Two batch items that map to one name (rec.mp4 and rec.mkv, both exported to mp4) and a file
// already in the folder must each end up under their own name, nothing replaced.
#[test]
fn batch_exports_with_one_target_name_never_overwrite_each_other() {
    let dir = std::env::temp_dir().join(format!("ps-v24-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let dst = dir.join("rec.mp4");
    fs::write(&dst, b"already there").unwrap();
    let mut placed = Vec::new();
    for body in [&b"first"[..], &b"second"[..]] {
        let staged = dir.join(format!(".export-{}.mp4", placed.len()));
        fs::write(&staged, body).unwrap();
        placed.push(video_editor::place_staged_export(&staged, &dst).unwrap());
    }
    assert_eq!(fs::read(&dst).unwrap(), b"already there");
    assert_eq!(fs::read(dir.join("rec (2).mp4")).unwrap(), b"first");
    assert_eq!(fs::read(dir.join("rec (3).mp4")).unwrap(), b"second");
    assert_ne!(placed[0], placed[1]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn opening_the_editor_vets_the_source_by_text_first_and_off_the_async_worker() {
    let root = std::env::temp_dir().join(format!("ps-openvet-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let rec_dir = root.join("recs");
    let elsewhere = root.join("elsewhere");
    for d in [&rec_dir, &elsewhere] {
        fs::create_dir_all(d).unwrap();
    }
    let rec = rec_dir.join("rec-1.mp4");
    let foreign = elsewhere.join("private.mp4");
    let overlay = elsewhere.join("cam.webm");
    for f in [&rec, &foreign, &overlay] {
        fs::write(f, b"v").unwrap();
    }
    let dirs = [rec_dir.clone()];
    let temp_root = root.join("tmp");
    let vet = |src: &Path, ov: Option<&str>| vet_editor_open(&dirs, &[], &temp_root, &[], src, ov);
    // A network spelling, as the recording or as the overlay, is refused on its text alone.
    assert_eq!(vet(Path::new(r"\\host\share\a.mp4"), None), Err("source-not-allowed"));
    assert_eq!(vet(&rec, Some(r"\\host\share\cam.webm")), Err("source-not-allowed"));
    assert_eq!(vet(&rec, Some("//host/share/cam.webm")), Err("source-not-allowed"));
    // A file the app does not know is refused; a recording that vanished is simply not found.
    assert_eq!(vet(&foreign, None), Err("source-not-picked"));
    assert_eq!(vet(&rec_dir.join("rec-gone.mp4"), None), Err("recording file not found"));
    // An own recording passes; an overlay that no longer exists is dropped, not an error.
    assert_eq!(vet(&rec, None), Ok(String::new()));
    assert_eq!(vet(&rec, Some(&overlay.to_string_lossy())), Ok(overlay.to_string_lossy().to_string()));
    assert_eq!(vet(&rec, Some(&elsewhere.join("gone.webm").to_string_lossy())), Ok(String::new()));
    // Attachments that name another machine are never canonicalized for the comparison.
    let editor = vec![r"\\host\share\a.mp4".to_string()];
    assert!(!export_source_is_allowed(&dirs, &[], &temp_root, &editor, Path::new(r"\\host\share\a.mp4")));
    let _ = fs::remove_dir_all(&root);

    // The command vets before any is_file call and does the disk work on a blocking worker.
    let ve = video_editor_source();
    let at = ve.find("pub(crate) async fn open_video_editor").unwrap();
    let body = &ve[at..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let vet_at = body.find("vet_editor_open(").expect("vets the source");
    assert!(body[..vet_at].contains("spawn_blocking"), "the vetting runs on a blocking worker");
    assert!(!body[..vet_at].contains(".is_file()"), "no disk call before the vetting");
    assert!(body[..vet_at].contains("is_foreign_network_path("), "network spellings refused on text first");
    let allowed = &ve[ve.find("pub(crate) fn export_source_is_allowed").unwrap()..];
    let allowed = &allowed[..allowed.find("\n}\n").unwrap()];
    assert!(allowed.find("is_foreign_network_path(").is_some_and(|n| n < allowed.find("canonicalize(").unwrap()), "text check before the first canonicalize");
}

// A still taken with the playhead on the clip's very end (it just played through) used to fail:
// seeking to the duration leaves ffmpeg no frame to write. Runs the bundled ffmpeg when the
// checkout has it (it is a build input) and skips otherwise.
#[test]
fn still_frame_at_clip_end_falls_back_to_last_frame() {
    let Some(ffmpeg) = super::rec_conversion::test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-still-end-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let clip = dir.join("clip.mp4");
    use std::os::windows::process::CommandExt;
    let made = std::process::Command::new(&ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=64x64:rate=30:duration=1", "-pix_fmt", "yuv420p"])
        .arg(&clip)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .unwrap();
    assert!(made.success());
    for format in ["png", "jpeg", "webp"] {
        for at_ms in [500, 1000, 4000] {
            let bytes = extract_still_frame_blocking(&ffmpeg, &clip, at_ms, format)
                .unwrap_or_else(|e| panic!("{format} at {at_ms} ms: {e}"));
            assert!(!bytes.is_empty(), "{format} at {at_ms} ms");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_export_tile_is_titled_with_the_file_name_without_its_extension() {
    assert_eq!(export_tile_name(Path::new("C:/clips/Summer trip-edit.mp4")), "Summer trip-edit");
    assert_eq!(export_tile_name(Path::new("D:/a/clip.v2.webm")), "clip.v2");
    assert_eq!(export_tile_name(Path::new("D:/a/.hidden")), ".hidden");
}

#[test]
fn an_export_tile_needs_a_free_cell_in_the_active_view() {
    let mut s = Settings::default();
    let mut v = test_view("a");
    v.cols = 2;
    v.rows = 1;
    v.layouts.insert(grid_key(2, 1), HashMap::from([("p1".to_string(), [0, 0])]));
    s.views = vec![v];
    s.active_view = "a".to_string();
    assert!(export_tile_has_room(&s), "one cell is still free");
    s.views[0].layouts.get_mut(&grid_key(2, 1)).unwrap().insert("p2".to_string(), [1, 0]);
    assert!(!export_tile_has_room(&s), "a full grid takes no tile");
    s.views.clear();
    assert!(!export_tile_has_room(&s), "no view, no room");
}

#[test]
fn the_export_runs_the_clipboard_and_tile_steps_itself() {
    let run = |after: ExportAfter, copy_ok: bool, made: Result<(), String>| {
        let copied = std::cell::RefCell::new(Vec::new());
        let tiled = std::cell::Cell::new(false);
        let report = tauri::async_runtime::block_on(crate::video_editor::run_export_after(
            after,
            "C:/out/a.mp4".to_string(),
            |path| {
                copied.borrow_mut().push(path.to_string());
                copy_ok
            },
            async {
                tiled.set(true);
                made
            },
        ));
        (report, copied.into_inner(), tiled.get())
    };
    let (report, copied, tiled) = run(ExportAfter::default(), true, Ok(()));
    assert!(copied.is_empty() && !tiled, "nothing is done that was not asked for");
    assert_eq!((report.clipboard, report.tile), ("none", "none"));
    let (report, copied, tiled) = run(ExportAfter { clipboard: true, tile: false }, true, Ok(()));
    assert_eq!(copied, ["C:/out/a.mp4"]);
    assert!(!tiled);
    assert_eq!((report.clipboard, report.tile), ("ok", "none"));
    let (report, _, tiled) = run(ExportAfter { clipboard: true, tile: true }, false, Err("view-full".to_string()));
    assert!(tiled, "a refused clipboard does not skip the tile");
    assert_eq!((report.clipboard, report.tile), ("failed", "failed"));
    assert_eq!(report.tile_error.as_deref(), Some("view-full"));
    assert_eq!(report.dest, "C:/out/a.mp4");
}

#[test]
fn the_export_command_does_the_after_steps_and_tells_the_main_window() {
    let src = video_editor_source();
    let body = src.split("pub(crate) async fn export_video(").nth(1).unwrap().split("\n}\n").next().unwrap();
    let ok_arm = body.find("Ok(path) => {").expect("only a finished export");
    assert!(ok_arm < body.find("run_export_after(after").unwrap());
    assert!(body.contains("emit_to(\"main\", \"video-export-after\""));
    assert!(body.find("run_export_after(after").unwrap() < body.find("\"export\", \"done\"").unwrap(), "the job stays open until the steps are done");
    let tile = &src[src.find("pub(crate) async fn add_export_tile").unwrap()..];
    assert!(tile.find("export_tile_has_room").unwrap() < tile.find("add_prompt(").unwrap(), "the room check comes first");
    let call = &tile[tile.find("add_prompt(").unwrap()..];
    assert!(call.contains("None,\n        // Shows the clip's player on the tile, as a dropped video does.\n        Some(true),"), "the tile shows the player");
    let caps = source!("../../capabilities/video-editor.json");
    assert!(!caps.contains("allow-add-prompt"), "the editor reaches the store only through the export");
}

#[test]
fn an_export_request_names_its_after_steps_or_none() {
    let base = r#"{"src_path":"a","dest_path":"b","lossless_copy":false,"lossless_quality":false,"format":"mp4","total_ms":1"#;
    let plain: ExportRequest = serde_json::from_str(&format!("{base}}}")).unwrap();
    assert!(!plain.after.clipboard && !plain.after.tile);
    let both: ExportRequest = serde_json::from_str(&format!("{base},\"after\":{{\"clipboard\":true,\"tile\":true}}}}")).unwrap();
    assert!(both.after.clipboard && both.after.tile);
}

#[test]
fn export_request_paths_refuse_a_network_destination_or_media_file_on_text() {
    let none: Vec<PathBuf> = Vec::new();
    assert!(export_request_paths_refused(&none, r"\\host\share\x.mp4", &[]));
    assert!(export_request_paths_refused(&none, r"C:\out\x.mp4", &[r"\\host\share\a.png".to_string()]));
    assert!(export_request_paths_refused(&none, r"C:\out\x.mp4", &["//host/share/a.png".to_string()]));
    assert!(!export_request_paths_refused(&none, r"C:\out\x.mp4", &[r"D:\media\a.png".to_string()]));
    let share = vec![PathBuf::from(r"\\nas\rec")];
    assert!(!export_request_paths_refused(&share, r"\\nas\rec\x.mp4", &[]), "the user's own share folder keeps working");
}

#[test]
fn the_batch_export_loop_gates_an_item_on_text_before_any_file_check() {
    let src = video_editor_source();
    let batch = &src[src.find("pub(crate) async fn export_recordings_batch").unwrap()..];
    let loop_at = batch.find("for item in items").unwrap();
    let body = &batch[loop_at..loop_at + 900];
    assert!(!body.contains("!item_src.is_file() ||"), "is_file must not run ahead of the network gate");
    assert!(body.contains("export_request_paths_refused(&own_dirs, &item.dest_path"));
}

#[test]
fn an_unreadable_listing_is_an_error_not_a_recording_without_sound() {
    let gone = std::env::temp_dir().join(format!("ps-no-ffmpeg-{}", std::process::id())).join("ffmpeg.exe");
    assert!(count_audio_streams(&gone, Path::new("rec.mp4")).is_err());
}

#[test]
fn a_batch_keeps_its_destination_when_another_folder_is_picked_while_it_runs() {
    let root = std::env::temp_dir().join(format!("ps-batch-rules-{}", std::process::id()));
    let (first, second, other) = (root.join("a"), root.join("b"), root.join("src"));
    for dir in [&first, &second, &other] {
        fs::create_dir_all(dir).unwrap();
    }
    let rules = ExportDestRules { last_picked: Some(first.clone()), configured: None, trusted_src_dirs: Vec::new(), own_temp_dir: root.join("temp") };
    remember_export_dest_dir(&second);
    assert!(rules.allows(&first.join("x.mp4"), &other.join("rec.mp4")));
    assert!(!rules.allows(&second.join("x.mp4"), &other.join("rec.mp4")));

    let src = video_editor_source();
    let batch = &src[src.find("pub(crate) async fn export_recordings_batch").unwrap()..];
    let loop_at = batch.find("for item in items").unwrap();
    assert!(batch[..loop_at].contains("export_dest_rules(&app, &state)"), "read once, ahead of the loop");
    assert!(!batch[loop_at..loop_at + 2000].contains("export_dest_dir_is_authorized"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_batch_gif_is_limited_like_the_editors_gif() {
    let graphs = crate::video_graph::plain_gif_graphs();
    let (palette, video) = (graphs.palette.unwrap(), graphs.video.unwrap());
    assert!(graphs.audio.is_none());
    for graph in [&palette, &video] {
        assert!(graph.starts_with("[0:v]scale='min(iw,"), "{graph}");
        assert!(graph.contains("fps=15"), "{graph}");
    }
    assert!(palette.contains("palettegen") && video.contains("paletteuse"));

    let Some(ffmpeg) = test_ffmpeg() else { return };
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("ps-batch-gif-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 1, "2560x1440");
    let dest = dir.join("out.gif");
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let out = run_batch_job_blocking(&ffmpeg, &src.to_string_lossy(), &dest.to_string_lossy(), 1000, "gif", false, None, my_gen, |_| {}).unwrap();
    let probe = probe_recording_blocking(&ffmpeg, Path::new(&out)).unwrap();
    assert!(probe.width < 2560 && probe.height < 1440, "{}x{}", probe.width, probe.height);
    // A GIF counts its delays in hundredths of a second: 15 a second become 6 or 7 of them.
    assert!((14.0..17.0).contains(&probe.fps), "{}", probe.fps);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_re_encoded_mp4_gets_an_even_size_step_after_the_last_output_label() {
    let g = even_final_size("[0:v]trim=start=1,setpts=PTS-STARTPTS[vout]");
    assert_eq!(g, "[0:v]trim=start=1,setpts=PTS-STARTPTS[vevenin];[vevenin]scale=trunc(iw/2)*2:trunc(ih/2)*2[vout]");
    let multi = even_final_size("[0:v]split[a][b];[a][b]overlay[vout];");
    assert!(multi.ends_with("[vevenin]scale=trunc(iw/2)*2:trunc(ih/2)*2[vout]"));
    assert!(multi.contains("overlay[vevenin];"), "only the final label is renamed: {multi}");
    assert_eq!(even_final_size("[0:v]null[other]"), "[0:v]null[other]");
}

#[test]
fn the_export_args_even_the_size_for_mp4_and_avi_only() {
    let src = video_editor_source();
    let args = &src[src.find("let needs_even").unwrap()..];
    assert!(args.contains("matches!(req.format.as_str(), \"mp4\" | \"avi\")"));
    assert!(args.contains("if needs_even && graphs.video.is_none()"));
    assert!(args.contains("even_final_size(v)"));
}

#[test]
fn a_media_file_on_another_computer_is_not_reported_as_a_refused_destination() {
    let none: Vec<PathBuf> = Vec::new();
    assert_eq!(export_request_refusal(&none, r"\\host\share\x.mp4", &[]), Some("export destination not recognized"));
    assert_eq!(export_request_refusal(&none, r"C:\out\x.mp4", &[r"\\host\share\a.png".to_string()]), Some("source-not-allowed"));
    assert_eq!(export_request_refusal(&none, r"C:\out\x.mp4", &[r"D:\m\a.png".to_string()]), None);
}

#[test]
fn a_cancelled_batch_item_is_neither_a_success_nor_a_failure() {
    let src = video_editor_source();
    let at = src.find("pub(crate) async fn await_batch_export").unwrap();
    let body = &src[at..at + 1200];
    let cancelled = body.find("Err(e) if e == \"cancelled\"").expect("cancel is told apart from an error");
    let generic = body.find("Err(_) =>").unwrap();
    assert!(cancelled < generic, "the cancel arm comes before the generic failure arm");
    assert!(body[cancelled..generic].contains("None"), "a cancel is counted nowhere");
}

#[test]
fn the_batch_mic_graph_mixes_the_sidecar_or_the_second_track() {
    let two = batch_mic_graph(2, Path::new(r"C:\nope\rec.mp4")).unwrap();
    assert_eq!(two, "[0:a:0][0:a:1]amix=inputs=2:normalize=0[aout]");
    assert!(batch_mic_graph(1, Path::new(r"C:\nope\rec.mp4")).is_none(), "no sidecar, one track: audio stays as it is");
    assert_eq!(count_audio_lines("  Stream #0:0: Video: h264\n  Stream #0:1[0x2](und): Audio: aac\n  Stream #0:2: Audio: aac\n"), 2);
    let dir = std::env::temp_dir().join(format!("ps-batchmic-graph-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("rec-1.mp4");
    fs::write(dir.join("rec-1.mic.wav"), b"x").unwrap();
    let one = batch_mic_graph(1, &src).unwrap();
    assert!(one.starts_with("amovie='") && one.contains("rec-1.mic.wav'[bmic];[0:a:0][bmic]amix=inputs=2"), "{one}");
    assert!(one.ends_with("[aout]"));
    let none = batch_mic_graph(0, &src).unwrap();
    assert!(none.ends_with("[bmic]anull[aout]"), "{none}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_batch_export_keeps_the_microphone_that_still_sits_in_its_sidecar() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-batchmic-real-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "rec-mic.mp4", 1, "64x48");
    let wav = make_test_wav(&dir, "rec-mic.mic.wav", 1);
    assert_eq!(wav, src.with_extension("mic.wav"));
    let dest = dir.join("out.mp4");
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    run_batch_job_blocking(&ffmpeg, &src.to_string_lossy(), &dest.to_string_lossy(), 1000, "mp4", false, Some(2000), my_gen, |_| {})
        .expect("the batch job succeeds");
    assert_eq!(count_audio_streams(&ffmpeg, &dest).unwrap(), 1, "the mic is in the export as one stream");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_odd_sized_source_exports_to_mp4_once_an_edit_forces_a_re_encode() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-odd-real-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    // ffv1 can store an odd size; libx264 cannot, so the export has to even it.
    use std::os::windows::process::CommandExt;
    let src = dir.join("odd.mkv");
    let status = std::process::Command::new(&ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=duration=1:size=65x47:rate=15", "-c:v", "ffv1", "-pix_fmt", "yuv420p"])
        .arg(&src)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .unwrap();
    assert!(status.success());
    let dest = dir.join("out.mp4");
    let req = ExportRequest {
        draft: None,
        src_path: src.to_string_lossy().to_string(),
        dest_path: dest.to_string_lossy().to_string(),
        ops: vec![crate::video_graph::EditOp::Speed { rate: 1.0, pitch: None }],
        source: super::video_common::test_graph_source(1000, 65, 47, false),
        lossless_copy: false,
        copy_audio: CopyAudio::All,
        lossless_quality: false,
        format: "mp4".to_string(),
        video_kbps: Some(1000),
        trim_start_ms: None,
        trim_end_ms: None,
        total_ms: 1000,
        run: String::new(),
        after: Default::default(),
    };
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    super::video_common::run_editor_export(&ffmpeg, &src, &dest, &req, my_gen, |_| {}).expect("an odd source exports");
    // The no-graph re-encode takes the same fix through -vf.
    let req2 = ExportRequest { ops: Vec::new(), dest_path: dir.join("out2.mp4").to_string_lossy().to_string(), ..req };
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    super::video_common::run_editor_export(&ffmpeg, &src, &dir.join("out2.mp4"), &req2, my_gen, |_| {}).expect("an odd source exports without a graph");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_media_path_with_an_equals_sign_is_a_file_name_not_an_option_key() {
    let dir = std::env::temp_dir().join(format!("ps-graph-eq-{}", std::process::id())).join("a=b");
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("rec.mp4");
    let badge = dir.join("x=y.png");
    for p in [&src, &badge] {
        fs::write(p, b"x").unwrap();
    }
    let ff = |p: &Path| {
        let c = fs::canonicalize(p).unwrap().to_string_lossy().to_string();
        c.trim_start_matches(r"\\?\").replace('\\', "/").replace(':', r"\:")
    };
    let media = vec![badge.to_string_lossy().to_string()];
    let graph = format!("movie='{}'[i0];[0:v][i0]overlay=1:2[vout]", ff(&badge));
    assert!(validate_export_request_graphs(&src, &media, &[&graph]).is_ok(), "{graph}");
    // A real key stays a key, even framed by blanks or hidden behind an escape at the graph level.
    let other = format!("movie=' filename ={}'[i0]", ff(&badge));
    assert!(validate_export_request_graphs(&src, &media, &[&other]).is_ok());
    assert!(validate_export_request_graphs(&src, &media, &[r"[0:v]drawtext=t\extfile=C\:/x.txt[vout]"]).is_err());
    assert!(validate_export_request_graphs(&src, &media, &["[0:v]drawtext= textfile =x[vout]"]).is_err());
    assert!(validate_export_request_graphs(&src, &media, &["[0:v]drawtext=/text=x[vout]"]).is_err());
    let _ = fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn camcorder_and_still_formats_the_picker_offers_pass_the_media_type_check() {
    for name in ["clip.MTS", "a.mxf", "disc.vob", "raw.m2v", "photo.heic", "pic.jxl", "clip.mp4"] {
        assert!(has_export_media_ext(Path::new(name)), "{name}");
    }
    assert!(!has_export_media_ext(Path::new("notes.txt")));
}

#[test]
fn the_editors_export_progress_carries_a_job_tag_a_conversion_does_not() {
    let export = serde_json::to_value(ConvertProgressPayload { ms: 5, job: Some("export"), run: Some("r1".to_string()) }).unwrap();
    assert_eq!(export, serde_json::json!({"ms": 5, "job": "export", "run": "r1"}));
    let convert = serde_json::to_value(ConvertProgressPayload { ms: 5, job: None, run: None }).unwrap();
    assert_eq!(convert, serde_json::json!({"ms": 5}), "the conversion payload keeps its old shape");
}

#[test]
fn the_export_disk_probes_skip_a_network_destination_on_text() {
    assert!(check_export_disk_space(r"\\host\share\x.mp4".to_string(), "mp4".to_string(), None, false, 600_000).is_none());
    assert!(check_export_disk_space_batch(r"\\host\share".to_string(), "mp4".to_string(), None, false, vec![600_000]).is_none());
    let src = source!("../rec_cmds.rs");
    for name in ["pub(crate) fn check_export_disk_space(", "pub(crate) fn check_export_disk_space_batch("] {
        let at = src.find(name).unwrap();
        let body = &src[at..at + 900];
        assert!(body.find("is_network_path(").unwrap() < body.find("free_space_bytes(").unwrap(), "{name}: text gate first");
    }
}

#[test]
fn the_mic_mux_timeout_grows_with_the_bytes_it_copies() {
    assert_eq!(mux_timeout(0), Duration::from_secs(600));
    assert_eq!(mux_timeout((1 << 30) - 1), Duration::from_secs(600));
    assert_eq!(mux_timeout(3 << 30), Duration::from_secs(600 + 360));
}

#[test]
fn the_editor_close_flags_are_all_cleared_when_its_window_is_destroyed() {
    let src = video_editor_source();
    let at = src.find("tauri::WindowEvent::Destroyed => {").unwrap();
    let body = &src[at..at + 900];
    for flag in ["VE_CLOSE_READY", "VE_CLOSING_OK", "VE_QUIT_AFTER_CLOSE"] {
        assert!(body.contains(&format!("{flag}.store(false")), "{flag} must be reset on Destroyed");
    }
}

#[test]
fn an_export_destination_must_end_in_the_requested_format() {
    use std::path::Path;
    assert!(export_dest_ext_matches_format(Path::new(r"C:\x\clip.mp4"), "mp4"));
    assert!(export_dest_ext_matches_format(Path::new(r"C:\x\clip.GIF"), "gif"));
    assert!(!export_dest_ext_matches_format(Path::new(r"C:\x\clip.mp4"), "webm"));
    assert!(!export_dest_ext_matches_format(Path::new(r"C:\x\clip"), "mp4"));
    assert!(!export_dest_ext_matches_format(Path::new(r"C:\x\clip.exe"), "avi"));
}

// A mux killed half way (quit, crash, power loss) used to leave a recording-sized hidden file in
// the recordings folder forever. Its staged name now has the journaled export shape.
#[test]
fn a_dead_mic_mux_leftover_is_swept_like_a_staged_export() {
    use crate::ffmpeg::{journal_line, journal_write, sweep_stale_exports};
    use crate::store::local_host_name;
    let root = std::env::temp_dir().join(format!("ps-mux-leftover-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let staged = crate::video_editor::mux_staged_path(&root.join("rec-a.mp4"), 12345);
    assert_eq!(crate::ffmpeg::staged_export_pid(&staged), Some(std::process::id()), "the name carries the pid in the export shape");
    let dead = root.join(".export-4000000001-12345.mp4");
    fs::write(&dead, b"half a mux").unwrap();
    let journal = root.join("export-staging.txt");
    let host = local_host_name();
    journal_write(&journal, &[journal_line(&host, 4000000001, &dead)]);
    sweep_stale_exports(&journal, &host, |_| false);
    assert!(!dead.exists(), "a dead process's staged mux is removed at start");
    let _ = fs::remove_dir_all(&root);
}

// A late seek past the last decodable frame exits cleanly with no picture (a container longer than
// its video stream). That one slot reuses the previous thumbnail instead of failing the strip.
#[test]
fn a_filmstrip_slot_without_a_frame_reuses_the_previous_thumbnail() {
    let dir = std::env::temp_dir().join(format!("ps-filmstrip-gap-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let prev = dir.join("thumb-0000.jpg");
    let gap = dir.join("thumb-0001.jpg");
    fs::write(&prev, b"jpg").unwrap();
    assert!(crate::video_editor::reuse_previous_thumb(Some(&prev), &gap));
    assert_eq!(fs::read(&gap).unwrap(), b"jpg");
    let first = dir.join("thumb-first.jpg");
    assert!(!crate::video_editor::reuse_previous_thumb(None, &first), "the first slot has nothing to reuse");
    assert!(!first.exists());
    let _ = fs::remove_dir_all(&dir);
}

// ffmpeg writes a thumbnail under a temporary name; only a clean exit moves it into the cache, and
// a run killed at the timeout leaves nothing a later strip would serve.
#[test]
fn a_filmstrip_thumbnail_reaches_the_cache_only_after_a_clean_exit() {
    let dir = std::env::temp_dir().join(format!("ps-filmstrip-part-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let slot = dir.join("thumb-0003.jpg");
    let part = crate::video_editor::thumb_part_path(&slot);
    assert_ne!(part, slot);
    assert_eq!(part.parent(), slot.parent());
    assert_eq!(part.extension().and_then(|e| e.to_str()), Some("jpg"), "ffmpeg still picks the image muxer");

    fs::write(&part, b"half a pic").unwrap();
    assert!(crate::video_editor::finish_thumb(&part, &slot, Err("timed out".to_string())).is_err());
    assert!(!slot.exists() && !part.exists(), "a killed run leaves no cached picture and no part file");

    fs::write(&part, b"half a pic").unwrap();
    assert!(crate::video_editor::finish_thumb(&part, &slot, Ok(false)).is_err());
    assert!(!slot.exists() && !part.exists(), "a failed exit leaves nothing behind");

    assert!(crate::video_editor::finish_thumb(&part, &slot, Ok(true)).is_ok());
    assert!(!slot.exists(), "a clean exit without a picture leaves the slot empty for the caller to fill");

    fs::write(&part, b"whole pic").unwrap();
    assert!(crate::video_editor::finish_thumb(&part, &slot, Ok(true)).is_ok());
    assert_eq!(fs::read(&slot).unwrap(), b"whole pic");
    assert!(!part.exists());
    let _ = fs::remove_dir_all(&dir);
}

// Two strips of one clip run side by side after a reopen: each writes its own temp file.
#[test]
fn every_filmstrip_run_gets_its_own_temp_file() {
    let slot = std::path::Path::new("C:/cache/thumb-0003.jpg");
    let a = crate::video_editor::thumb_part_path(slot);
    let b = crate::video_editor::thumb_part_path(slot);
    assert_ne!(a, b);
    for part in [&a, &b] {
        assert_eq!(part.parent(), slot.parent());
        assert!(part.to_string_lossy().ends_with(".part.jpg"), "{}", part.display());
    }
}

#[cfg(windows)]
#[test]
fn a_filmstrip_picture_another_run_delivered_counts_as_done() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = std::env::temp_dir().join(format!("ps-filmstrip-held-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let slot = dir.join("thumb-0001.jpg");
    let part = crate::video_editor::thumb_part_path(&slot);
    fs::write(&part, b"own pic").unwrap();
    // Read sharing only: the rename of the part fails.
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&part).unwrap();
    assert!(crate::video_editor::finish_thumb(&part, &slot, Ok(true)).is_err(), "no picture reached the slot");
    fs::write(&slot, b"other run").unwrap();
    assert!(crate::video_editor::finish_thumb(&part, &slot, Ok(true)).is_ok(), "the slot holds the same picture");
    assert_eq!(fs::read(&slot).unwrap(), b"other run");
    drop(held);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_output_to_open_takes_only_a_remembered_export() {
    let dir = std::env::temp_dir().join(format!("ps-open-export-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("clip out.mp4");
    fs::write(&file, b"video").unwrap();
    let path = file.to_string_lossy().to_string();
    assert!(export_output_to_open(&[], &path).is_err(), "a file no export wrote is refused");
    remember_export_output(&file);
    assert_eq!(export_output_to_open(&[], &path).unwrap(), file, "a remembered export passes");
    assert!(export_output_to_open(&[], &format!("{path}\"")).is_err(), "a quote could break the Explorer argument");
    assert!(export_output_to_open(&[], r"\\host\share\x.mp4").is_err(), "a network spelling is refused");
    fs::remove_file(&file).unwrap();
    assert!(export_output_to_open(&[], &path).is_err(), "a remembered file that is gone is refused");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_output_to_reveal_takes_an_export_or_the_own_recording_and_nothing_else() {
    let root = std::env::temp_dir().join(format!("ps-reveal-rec-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let rec_dir = root.join("recordings");
    let other_dir = root.join("elsewhere");
    fs::create_dir_all(&rec_dir).unwrap();
    fs::create_dir_all(&other_dir).unwrap();
    let rec = rec_dir.join("rec-2026-01-01-00-00-00.mp4");
    let foreign = other_dir.join("rec-2026-01-01-00-00-01.mp4");
    let plain = rec_dir.join("holiday.mp4");
    for f in [&rec, &foreign, &plain] {
        fs::write(f, b"video").unwrap();
    }
    let dirs = std::slice::from_ref(&rec_dir);
    let text = |p: &Path| p.to_string_lossy().to_string();
    assert_eq!(export_output_to_reveal(&[], dirs, &text(&rec)).unwrap(), rec, "the recording in its folder passes");
    assert!(export_output_to_reveal(&[], dirs, &text(&foreign)).is_err(), "a recording outside the recording folders is refused");
    assert!(export_output_to_reveal(&[], dirs, &text(&plain)).is_err(), "a file the app did not name is refused");
    assert!(export_output_to_reveal(&[], dirs, &format!("{}\"", text(&rec))).is_err(), "a quote could break the Explorer argument");
    assert!(export_output_to_reveal(&[], dirs, r"\\host\share\rec-x.mp4").is_err(), "a network spelling is refused");
    fs::remove_file(&rec).unwrap();
    assert!(export_output_to_reveal(&[], dirs, &text(&rec)).is_err(), "a recording that is gone is refused");
    remember_export_output(&plain);
    assert_eq!(export_output_to_reveal(&[], &[], &text(&plain)).unwrap(), plain, "an export this session wrote still passes");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn both_post_export_commands_pass_the_gate_before_they_launch_anything() {
    let src = video_editor_source();
    for (name, gate_call, launcher) in [
        ("fn reveal_export_output", "export_output_to_reveal(", "Command::new"),
        ("fn open_export_output", "export_output_to_open(", "ShellExecuteW("),
    ] {
        let body = src.split(name).nth(1).unwrap_or_else(|| panic!("{name} is missing"));
        let body = body.split("\n}\n").next().unwrap();
        let gate = body.find(gate_call).unwrap_or_else(|| panic!("{name} skips the gate"));
        let launch = body.find(launcher).unwrap_or_else(|| panic!("{name} never launches"));
        assert!(gate < launch, "{name} must check the path before {launcher}");
    }
    let caps = source!("../../capabilities/video-editor.json");
    assert!(caps.contains("\"allow-reveal-export-output\"") && caps.contains("\"allow-open-export-output\""));
}

// A converted webm or avi take used to be muxed into an mp4 container that then replaced it
// under its old name; the staged file and the mic codec now follow the video's container.
#[test]
fn the_mic_mux_keeps_the_container_of_the_video() {
    use crate::video_editor::{mic_track_codec, mux_staged_path};
    let pid = std::process::id();
    let cases = [("rec.mp4", "mp4", "aac"), ("rec.WEBM", "webm", "libopus"), ("rec.avi", "avi", "libmp3lame"), ("rec", "mp4", "aac")];
    for (name, ext, codec) in cases {
        let video = Path::new(r"C:\r").join(name);
        let staged = mux_staged_path(&video, 7);
        assert_eq!(staged.file_name().unwrap().to_string_lossy(), format!(".export-{pid}-7.{ext}"), "{name}");
        assert_eq!(mic_track_codec(&video), codec, "{name}");
    }
}

#[test]
fn editor_opens_centered_over_the_main_window() {
    let monitors = [MonitorArea { work: PhysBox { x: 0, y: 0, w: 1920, h: 1040 }, scale: 1.0 }];
    let main = PhysBox { x: 400, y: 200, w: 800, h: 600 };
    let b = editor_box_over_main(main, &monitors, 1100, 720).unwrap();
    assert_eq!((b.w, b.h), (1100, 720));
    assert_eq!((b.x + 550, b.y + 360), (800, 500));
}

#[test]
fn editor_stays_on_a_secondary_monitor_with_negative_coordinates() {
    let monitors = [
        MonitorArea { work: PhysBox { x: 0, y: 0, w: 1920, h: 1040 }, scale: 1.0 },
        MonitorArea { work: PhysBox { x: -1600, y: -200, w: 1600, h: 860 }, scale: 1.0 },
    ];
    // Main window at the left edge of the secondary monitor: the editor is clamped inside it.
    let main = PhysBox { x: -1590, y: -190, w: 400, h: 300 };
    let b = editor_box_over_main(main, &monitors, 1100, 720).unwrap();
    assert_eq!((b.x, b.y, b.w, b.h), (-1600, -200, 1100, 720));
    // Main window near the bottom right corner of it.
    let main = PhysBox { x: -300, y: 400, w: 280, h: 240 };
    let b = editor_box_over_main(main, &monitors, 1100, 720).unwrap();
    assert_eq!((b.x + b.w as i32, b.y + b.h as i32), (0, 660));
}

#[test]
fn editor_shrinks_to_a_small_work_area_and_uses_that_monitors_scale() {
    let small = [MonitorArea { work: PhysBox { x: 100, y: 50, w: 1000, h: 600 }, scale: 1.0 }];
    let b = editor_box_over_main(PhysBox { x: 300, y: 200, w: 400, h: 300 }, &small, 1100, 720).unwrap();
    assert_eq!(b, PhysBox { x: 100, y: 50, w: 1000, h: 600 });
    let hidpi = [MonitorArea { work: PhysBox { x: 0, y: 0, w: 3840, h: 2060 }, scale: 1.5 }];
    let b = editor_box_over_main(PhysBox { x: 1500, y: 800, w: 600, h: 400 }, &hidpi, 1100, 720).unwrap();
    assert_eq!((b.w, b.h), (1650, 1080));
}

#[test]
fn editor_falls_back_when_the_main_window_is_on_no_monitor() {
    let monitors = [MonitorArea { work: PhysBox { x: 0, y: 0, w: 1920, h: 1040 }, scale: 1.0 }];
    let parked = PhysBox { x: 30000, y: 30000, w: 800, h: 600 };
    assert_eq!(editor_box_over_main(parked, &monitors, 1100, 720), None);
    assert_eq!(editor_box_over_main(parked, &[], 1100, 720), None);
}

#[test]
fn an_overlay_reaches_an_editor_that_already_shows_the_recording() {
    let req = |src: &str, overlay: &str| (src.to_string(), String::new(), overlay.to_string());
    assert!(same_file_again(&req("a.mp4", ""), &req("a.mp4", "")));
    assert!(!same_file_again(&req("a.mp4", ""), &req("a.mp4", "cam.mp4")), "the new overlay must be handed over");
    assert!(same_file_again(&req("a.mp4", "cam.mp4"), &req("a.mp4", "cam.mp4")));
    assert!(same_file_again(&req("a.mp4", "cam.mp4"), &req("a.mp4", "")));
    assert!(!same_file_again(&req("a.mp4", ""), &req("b.mp4", "")));
}

// Players and hardware decoders handle 8-bit 4:2:0 only, whatever the source holds.
#[test]
fn a_ten_bit_or_full_colour_source_comes_out_as_eight_bit_four_two_zero() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-pixfmt-real-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    use std::os::windows::process::CommandExt;
    // ffv1 holds both formats and an odd size.
    let make = |name: &str, pix_fmt: &str, size: &str| {
        let out = dir.join(name);
        let status = std::process::Command::new(&ffmpeg)
            .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("testsrc=duration=1:size={size}:rate=15"))
            .args(["-c:v", "ffv1", "-pix_fmt", pix_fmt])
            .arg(&out)
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .unwrap();
        assert!(status.success());
        out
    };
    let pix_fmt = |file: &Path| {
        let out = std::process::Command::new(&ffmpeg)
            .args(["-hide_banner", "-nostdin", "-i"]).arg(file)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&out.stderr).into_owned();
        let video = log.lines().find(|line| line.contains("Video: ")).expect("a video stream").to_owned();
        video.split_once("Video: ").unwrap().1.split(", ").nth(1).unwrap().split('(').next().unwrap().to_owned()
    };
    let mut wrong = Vec::new();
    for (src, size) in [(make("ten.mkv", "yuv420p10le", "64x48"), (64, 48)), (make("full.mkv", "yuv444p", "65x47"), (65, 47))] {
        for (format, lossless_quality) in [("mp4", false), ("mp4", true), ("webm", false), ("webm", true), ("avi", false)] {
            let dest = dir.join(format!("out-{}-{lossless_quality}.{format}", size.0));
            let req = ExportRequest {
                draft: None,
                src_path: src.to_string_lossy().to_string(),
                dest_path: dest.to_string_lossy().to_string(),
                ops: vec![crate::video_graph::EditOp::Speed { rate: 1.0, pitch: None }],
                source: super::video_common::test_graph_source(1000, size.0, size.1, false),
                lossless_copy: false,
                copy_audio: CopyAudio::All,
                lossless_quality,
                format: format.to_string(),
                video_kbps: Some(1000),
                trim_start_ms: None,
                trim_end_ms: None,
                total_ms: 1000,
                run: String::new(),
                after: Default::default(),
            };
            let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
            let out = super::video_common::run_editor_export(&ffmpeg, &src, &dest, &req, my_gen, |_| {}).expect("the export succeeds");
            let got = pix_fmt(Path::new(&out));
            if got != "yuv420p" {
                wrong.push(format!("export {format} lossless={lossless_quality} {}: {got}", size.0));
            }
        }
        for (format, lossless) in [("mp4", false), ("mp4", true), ("webm", false)] {
            // A conversion replaces its source, so each one gets a copy.
            let copy = dir.join(format!("conv-{}-{lossless}.mkv", size.0));
            fs::copy(&src, &copy).unwrap();
            match convert_recording_blocking(&ffmpeg, &copy, format, lossless, &dir, || false, |_| {}) {
                Ok(out) => {
                    let got = pix_fmt(Path::new(&out));
                    if got != "yuv420p" {
                        wrong.push(format!("conversion {format} lossless={lossless} {}: {got}", size.0));
                    }
                    fs::remove_file(out).unwrap();
                }
                Err(e) => wrong.push(format!("conversion {format} lossless={lossless} {}: {e}", size.0)),
            }
        }
    }
    let _ = fs::remove_dir_all(&dir);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// The frames of a file, or the one picture of a still, as raw RGB.
fn rgb_frames(ffmpeg: &Path, file: &Path, len: usize) -> Vec<Vec<u8>> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
        .arg(file)
        .args(["-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    out.stdout.chunks_exact(len).map(<[u8]>::to_vec).collect()
}

// The player shows the last frame at or before the position, so that is the one a saved frame holds.
#[test]
fn a_saved_frame_is_the_one_on_screen_and_always_a_still_picture() {
    let Some(ffmpeg) = super::rec_conversion::test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-still-shown-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let clip = dir.join("clip.mp4");
    use std::os::windows::process::CommandExt;
    let made = std::process::Command::new(&ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=64x64:rate=30:duration=2", "-pix_fmt", "yuv420p"])
        .arg(&clip)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .unwrap();
    assert!(made.success());
    let len = 64 * 64 * 3;
    let frames = rgb_frames(&ffmpeg, &clip, len);
    assert_eq!(frames.len(), 60);
    let mut wrong = Vec::new();
    let cases = [("png", 0, 0), ("png", 50, 1), ("png", 67, 2), ("png", 1034, 31), ("jpeg", 1034, 31), ("png", 2000, 59), ("webp", 2000, 59), ("webp", 50, 1)];
    for (format, at_ms, shown) in cases {
        let bytes = extract_still_frame_blocking(&ffmpeg, &clip, at_ms, format)
            .unwrap_or_else(|e| panic!("{format} at {at_ms} ms: {e}"));
        if format == "webp" && bytes.windows(4).any(|chunk| chunk == b"ANMF") {
            wrong.push(format!("{format} at {at_ms} ms is an animation"));
            continue;
        }
        let still = dir.join(format!("still.{}", screenshot_format_ext(format)));
        std::fs::write(&still, &bytes).unwrap();
        let got = rgb_frames(&ffmpeg, &still, len).remove(0);
        let distance = |frame: &Vec<u8>| frame.iter().zip(&got).map(|(a, b)| u64::from(a.abs_diff(*b))).sum::<u64>();
        let nearest = (0..frames.len()).min_by_key(|&i| distance(&frames[i])).unwrap();
        if nearest != shown {
            wrong.push(format!("{format} at {at_ms} ms holds frame {nearest}, the player shows {shown}"));
        }
    }
    // Very few frames: the one on screen started long before the position.
    let slides = dir.join("slides.mp4");
    let made = std::process::Command::new(&ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=64x64:rate=1/5:duration=15", "-pix_fmt", "yuv420p"])
        .arg(&slides)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .unwrap();
    assert!(made.success());
    if let Err(e) = extract_still_frame_blocking(&ffmpeg, &slides, 9000, "png") {
        wrong.push(format!("a slide show at 9 s: {e}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_system_error_is_named_by_its_windows_code_in_every_language() {
    let key = |code| classify_io_error(&std::io::Error::from_raw_os_error(code));
    for code in [5, 32, 33] {
        assert_eq!(key(code), FfmpegErrorKey::Denied, "code {code}");
    }
    for code in [2, 3] {
        assert_eq!(key(code), FfmpegErrorKey::Missing, "code {code}");
    }
    for code in [39, 112] {
        assert_eq!(key(code), FfmpegErrorKey::NoSpace, "code {code}");
    }
}

#[cfg(windows)]
#[test]
fn a_finished_export_survives_a_lock_on_it_while_it_is_placed() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = std::env::temp_dir().join(format!("ps-place-locked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let staged = dir.join("staged.mp4");
    std::fs::write(&staged, b"finished").unwrap();
    // Read and write are shared, delete is not: a rename fails as long as this handle is open.
    let hold = || std::fs::OpenOptions::new().read(true).share_mode(3).open(&staged).unwrap();

    let long = hold();
    let refused = video_editor::place_staged_export(&staged, &dir.join("out.mp4")).unwrap_err();
    assert!(refused.contains("ffErrDenied"), "{refused}");
    assert!(refused.contains("staged.mp4"), "the kept file is named: {refused}");
    assert!(staged.is_file(), "the finished export is kept");
    assert!(!dir.join("out.mp4").exists(), "the empty placeholder is removed");
    drop(long);

    let short = hold();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        drop(short);
    });
    let placed = video_editor::place_staged_export(&staged, &dir.join("out.mp4")).unwrap();
    release.join().unwrap();
    assert_eq!(std::fs::read(placed).unwrap(), b"finished");
    let _ = std::fs::remove_dir_all(&dir);
}
