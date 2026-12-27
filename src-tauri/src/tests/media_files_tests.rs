use super::*;

// The checks below compare multi-line source text; a checkout with Windows line endings
// must read the same as one with Unix endings.
macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

#[test]
fn copy_mic_sidecar_alongside_brings_the_microphone_track_to_the_open_editor_copy() {
    let dir = std::env::temp_dir().join(format!("ps-openedit-mic-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("rec-x.mp4");
    let dest = dir.join("rec-x-copy.mp4");
    fs::write(&src, b"video").unwrap();
    copy_mic_sidecar_alongside(&src, &dest);
    assert!(!dest.with_extension("mic.wav").exists(), "no sidecar, nothing to copy");
    fs::write(src.with_extension("mic.wav"), b"RIFF").unwrap();
    copy_mic_sidecar_alongside(&src, &dest);
    assert_eq!(fs::read(dest.with_extension("mic.wav")).unwrap(), b"RIFF");
    assert!(src.with_extension("mic.wav").is_file(), "the original stays untouched");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_oversized_mic_sidecar_is_not_copied_to_the_open_editor_copy() {
    let dir = std::env::temp_dir().join(format!("ps-openedit-mic-big-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("rec-x.mp4");
    let dest = dir.join("copy.mp4");
    fs::write(&src, b"video").unwrap();
    fs::write(src.with_extension("mic.wav"), vec![0u8; 2 * 1024 * 1024]).unwrap();
    copy_mic_sidecar_capped(&src, &dest, 1.0);
    assert!(!dest.with_extension("mic.wav").exists(), "past the ceiling, the sidecar stays behind");
    copy_mic_sidecar_capped(&src, &dest, 4.0);
    assert!(dest.with_extension("mic.wav").is_file());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_editor_work_copy_is_recognised_only_inside_its_own_temp_folders() {
    let root = std::env::temp_dir().join(format!("ps-openedit-root-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let work = root.join(format!("{}-openedit-1-2", brand::TEMP_PREFIX));
    let other = root.join("somewhere-else");
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(work.join("nested")).unwrap();
    fs::create_dir_all(&other).unwrap();
    let copy = work.join("My clip.mp4");
    let stray = other.join("My clip.mp4");
    let nested = work.join("nested").join("My clip.mp4");
    for f in [&copy, &stray, &nested] {
        fs::write(f, b"v").unwrap();
    }
    assert!(is_editor_work_copy_in(&root, &copy));
    assert!(!is_editor_work_copy_in(&root, &stray), "another folder under the temp root is not a work folder");
    assert!(!is_editor_work_copy_in(&root, &nested), "only the work folder's own files count");
    assert!(!is_editor_work_copy_in(&root, &work.join("missing.mp4")));
    assert!(!is_editor_work_copy_in(&other, &copy), "a different temp root does not match");
    let _ = fs::remove_dir_all(&root);
}

pub(super) fn part_info(dir: &Path, name: &str) -> RecordingPartInfo {
    let path = dir.join(name);
    fs::write(&path, b"video").unwrap();
    RecordingPartInfo { path: path.to_string_lossy().to_string(), mic_wav_path: None, pending_crop: None, take: String::new() }
}

#[test]
fn place_recording_parts_moves_each_part_with_its_name() {
    let base = std::env::temp_dir().join(format!("ps-test-place-parts-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let src = base.join("recordings");
    let dest = base.join("saved");
    fs::create_dir_all(&src).unwrap();
    let mut parts = vec![part_info(&src, "rec-2026-01-01-00-00-00_part2.mp4"), part_info(&src, "notes.mp4")];
    fs::write(src.join("rec-2026-01-01-00-00-00_part2.mic.wav"), b"mic").unwrap();
    let (saved, failed) = place_recording_parts(&mut parts, std::slice::from_ref(&src), &dest);
    assert_eq!((saved, failed), (1, 1), "a file that is no recording of ours is refused");
    assert!(dest.join("rec-2026-01-01-00-00-00_part2.mp4").is_file());
    assert!(dest.join("rec-2026-01-01-00-00-00_part2.mic.wav").is_file(), "the sidecar travels along");
    assert_eq!(parts.len(), 1, "a saved part leaves the list, a failed one stays");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn discard_recording_parts_in_moves_parts_to_the_holding_folder() {
    let dir = std::env::temp_dir().join(format!("ps-test-discard-parts-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mut parts = vec![part_info(&dir, "rec-2026-01-01-00-00-00_part2.mp4"), part_info(&dir, "rec-2026-01-01-00-00-00_part3.mp4")];
    let moved = discard_recording_parts_in(&mut parts, std::slice::from_ref(&dir), &dir);
    assert_eq!(moved, 2);
    assert!(parts.is_empty());
    assert!(dir.join("verworfen").join("rec-2026-01-01-00-00-00_part3.mp4").is_file());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_removed_take_takes_every_sidecar_with_it() {
    let dir = std::env::temp_dir().join(format!("ps-take-sidecars-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    // A file where the holding folder would go makes the move fail, so the take is removed.
    fs::write(dir.join("verworfen"), b"").unwrap();
    let video = dir.join("rec-take.mp4");
    fs::write(&video, b"v").unwrap();
    for ext in ["mic.wav", KEYS_SIDECAR_EXT, CAM_SIDECAR_EXT] {
        fs::write(sidecar_path(&video, ext), b"s").unwrap();
    }
    discard_or_remove_take(&video, &dir);
    assert!(!video.exists());
    for ext in ["mic.wav", KEYS_SIDECAR_EXT, CAM_SIDECAR_EXT] {
        assert!(!sidecar_path(&video, ext).exists(), "{ext} was left behind");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sidecar_path_sits_next_to_the_recording_as_its_own_extension() {
    assert_eq!(
        sidecar_path(Path::new("C:/data/recordings/rec-1.mp4"), KEYS_SIDECAR_EXT),
        PathBuf::from("C:/data/recordings/rec-1.keys.json")
    );
    assert_eq!(
        sidecar_path(Path::new("C:/data/recordings/rec-cam-1.webm"), CAM_SIDECAR_EXT),
        PathBuf::from("C:/data/recordings/rec-cam-1.cam.json")
    );
}

#[test]
fn native_helpers_live_in_the_per_user_app_folder() {
    let base = std::ffi::OsString::from("C:/Users/Public/example/AppData/Local");
    let dir = local_app_dir_in(Some(base)).unwrap();
    assert!(dir.starts_with("C:/Users/Public/example/AppData/Local") && dir.ends_with(brand::DATA_FOLDER));
    assert!(local_app_dir_in(None).is_none());
    assert!(local_app_dir_in(Some(std::ffi::OsString::new())).is_none());
}

#[test]
fn a_network_path_is_refused_before_any_file_check() {
    let root = std::env::temp_dir().join(format!("ps-recloc-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let allowed = [root.clone()];
    let missing = root.join("rec-gone.mp4");
    assert!(is_recording_source_location(&allowed, &missing), "the location check never needs the file");
    assert!(!is_own_recording_source(&allowed, &missing));
    assert!(!is_recording_source_location(&allowed, Path::new(r"\host\share\rec-1.mp4")));
    assert!(!is_recording_source_location(&allowed, Path::new("//host/share/rec-1.mp4")));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_tiff_reaches_the_editor_as_a_png() {
    let dir = std::env::temp_dir().join(format!("ps-tiff-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("scan.tif");
    image::RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255])).save_with_format(&file, image::ImageFormat::Tiff).unwrap();
    let (kind, fmt) = detect_media_kind(&file, None).expect("a tiff is an image");
    assert_eq!(kind, "image");
    let url = editor_image_data_url(&file, fmt).expect("converts");
    let png = file.with_file_name("plain.png");
    image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255])).save(&png).unwrap();
    let plain = editor_image_data_url(&png, Some(image::ImageFormat::Png)).expect("passes through");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(url.starts_with("data:image/png;base64,"), "the webview cannot decode tiff");
    assert_eq!(decode_image_mem(&data_url_bytes(&url)).map(|i| (i.width(), i.height())), Some((3, 2)));
    assert!(plain.starts_with("data:image/png;base64,"));
}

#[test]
fn every_folder_dialog_title_is_translated_in_every_language() {
    let purposes = ["screenshot", "videoExport", "recording", "sync", "data", "backups"];
    let en: Vec<&str> = purposes.iter().map(|p| crate::snip::folder_picker_title(p, "en").unwrap()).collect();
    for lang in crate::model::LANG_CODES {
        let titles: Vec<&str> = purposes.iter().map(|p| crate::snip::folder_picker_title(p, lang).unwrap()).collect();
        for (i, t) in titles.iter().enumerate() {
            assert_ne!(*t, en[i], "{lang} still shows the English title for {}", purposes[i]);
            assert!(!t.is_empty());
        }
        let mut sorted = titles.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), purposes.len(), "{lang} reuses one title for two purposes");
    }
}

// Structural fix, no red unit test: the old spelling produced the same path as the constant today.
#[test]
fn the_key_sidecar_is_always_named_through_the_shared_builder() {
    let src = source!("../media_files.rs");
    assert!(!src.contains("with_extension(\"keys.json\")"));
    assert_eq!(crate::media_files::sidecar_path(Path::new("a/rec.mp4"), crate::media_files::KEYS_SIDECAR_EXT), Path::new("a/rec.keys.json"));
}

// Structural fix, no red unit test: a modal dialog cannot be opened in a test.
#[test]
fn the_media_dialogs_wait_on_a_blocking_thread() {
    for (name, src, anchors) in [
        ("images", source!("../images.rs"), &["fn pick_file_path", "fn pick_media_file_path"][..]),
        ("media_files", source!("../media_files.rs"), &["fn save_recording_as", "fn pick_export_folder"][..]),
        ("snip save", source!("../snip_save.rs"), &["fn save_screenshot_as"][..]),
        ("snip grants", source!("../snip_grants.rs"), &["fn pick_folder"][..]),
    ] {
        for anchor in anchors {
            let at = src.find(anchor).unwrap_or_else(|| panic!("{name}: {anchor}"));
            let body = &src[at..];
            let end = body.find("
}
").unwrap();
            let body = &body[..end];
            assert!(body.contains("spawn_blocking"), "{name} {anchor} must open its dialog on a blocking thread");
        }
    }
}

#[test]
fn a_running_parts_save_is_marked_in_flight_and_quit_waits_for_it() {
    let part = |n: &str| RecordingPartInfo { path: n.to_string(), mic_wav_path: None, pending_crop: None, take: String::new() };
    let shared = std::sync::Mutex::new(vec![part("ps-q6-inflight.mp4")]);
    let (started_tx, started_rx) = std::sync::mpsc::channel::<()>();
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|s| {
        let shared = &shared;
        s.spawn(move || {
            with_parts_outside_lock(shared, |parts| {
                started_tx.send(()).unwrap();
                go_rx.recv().unwrap();
                parts.clear();
            })
        });
        started_rx.recv().unwrap();
        // The list is empty while the copy runs, yet the sweep must still see the part as taken.
        assert!(shared.lock().unwrap().is_empty());
        assert!(protected_take_paths().contains(&PathBuf::from("ps-q6-inflight.mp4")));
        // Quit gives up only after its bounded wait, and goes on as soon as the save is done.
        assert!(!wait_for_part_saves(std::time::Duration::from_millis(100)), "a save is still running");
        go_tx.send(()).unwrap();
        assert!(wait_for_part_saves(std::time::Duration::from_secs(20)));
    });
    // Both quit routes wait: the app's exit event and the take saved on quit.
    let lib = source!("../lib.rs");
    assert!(lib.contains("wait_for_part_saves(REC_PARTS_QUIT_WAIT)"));
    let media = source!("../media_files.rs");
    let quit = media.split("pub(crate) fn save_take_on_quit").nth(1).unwrap().split("pub(crate) async fn save_recording_parts").next().unwrap();
    assert!(quit.contains("wait_for_part_saves(REC_PARTS_QUIT_WAIT)"));
}

// The dialog backend needs a single-threaded COM apartment. A pool thread that already joined
// the multithreaded one (audio does) would make every dialog return "nothing picked".
#[cfg(windows)]
#[test]
fn dialogs_run_on_a_thread_without_a_com_apartment() {
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let fresh = floating::on_dialog_thread(|| unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() });
    assert_eq!(fresh, Some(true), "the dialog thread must be free to pick its own apartment");
}

#[test]
fn every_native_dialog_call_runs_inside_the_dialog_thread_helper() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        for call in [".pick_folder()", ".pick_file()", ".pick_files()", ".save_file()"] {
            for (at, _) in src.match_indices(call) {
                let head = &src[..at];
                let fn_start = head.rfind("\nfn ").max(head.rfind("\nasync fn ")).max(head.rfind(" fn ")).unwrap_or(0);
                assert!(head[fn_start..].contains("on_dialog_thread("), "{}: {call} must run inside on_dialog_thread", path.display());
                checked += 1;
            }
        }
    }
    assert!(checked >= 16, "the scan must actually see the dialog calls, saw {checked}");
}

#[cfg(windows)]
#[test]
fn move_file_never_leaves_a_copy_when_the_source_is_held_open() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = std::env::temp_dir().join(format!("ps-move-held-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("rec-held.mp4");
    let dst = dir.join("moved.mp4");
    fs::write(&src, b"video").unwrap();
    // Shared for reading only: renaming or deleting the file is a sharing violation.
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&src).unwrap();
    assert!(move_file(&src, &dst).is_err(), "a held file cannot be moved");
    assert!(!dst.exists(), "no second copy of the take is left behind");
    drop(held);
    assert!(move_file(&src, &dst).is_ok());
    assert_eq!(fs::read(&dst).unwrap(), b"video");
    assert!(!src.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn move_file_copies_only_after_a_cross_device_rename_error() {
    let src = source!("../media_files.rs");
    let body = &src[src.find("pub(crate) fn move_file(").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    assert!(body.contains("raw_os_error() != Some(CROSS_DEVICE_ERROR)"), "other rename errors are returned");
    assert!(body.contains("copy_then_remove(src, dst)"));
    let copy = &src[src.find("fn copy_keeping_marker(").unwrap()..];
    let copy = &copy[..copy.find("
}
").unwrap()];
    assert!(copy.contains("let _ = fs::remove_file(dst);"), "a failed source remove undoes the copy");
}

#[test]
fn the_discard_and_sweep_commands_run_off_the_main_thread() {
    let media = source!("../media_files.rs");
    let at = media.find("pub(crate) fn discard_recording_file(").unwrap();
    assert!(media[..at].trim_end().ends_with("#[tauri::command(async)]"), "discard_recording_file must be an async command");
    let prompts = prompts_source();
    let at = prompts.find("pub(crate) fn sweep_discarded_recordings_now(").unwrap();
    assert!(prompts[..at].trim_end().ends_with("#[tauri::command(async)]"));
}

#[test]
fn two_editor_copies_opened_in_the_same_second_never_share_a_folder() {
    let a = openedit_dir_name("2026-01-01_10-00-00", next_openedit_seq(), 4242);
    let b = openedit_dir_name("2026-01-01_10-00-00", next_openedit_seq(), 4242);
    assert_ne!(a, b);
    assert!(a.ends_with("-4242") && a.starts_with(&format!("{}-openedit-", brand::TEMP_PREFIX)), "the sweeps read the pid from the end: {a}");
}

// Structural: the network gate sits at the top of every command that stats or opens a
// renderer-supplied path, ahead of the first file system call.
#[test]
fn path_commands_refuse_a_foreign_network_path_before_touching_it() {
    let gate = "is_foreign_network_path(&path, &own_storage_dirs(";
    let editor = source!("../media_files.rs");
    let body = editor.split("pub(crate) async fn open_file_in_editor").nth(1).unwrap();
    let (head, _) = body.split_once("PathBuf::from(&path)").unwrap();
    assert!(head.contains(gate), "open_file_in_editor gates before the path is touched");
    let drafts = source!("../drafts.rs");
    let body = drafts.split("pub(crate) async fn stat_file").nth(1).unwrap();
    let (head, _) = body.split_once("std::fs::metadata").unwrap();
    assert!(head.contains(gate), "stat_file gates before the stat");
}

// A windows-subsystem release build discards stderr, so a sidecar relocation failure goes to
// the crash log instead.
#[test]
fn sidecar_relocation_failures_reach_the_crash_log() {
    let src = source!("../media_files.rs");
    let body = src.split("pub(crate) fn move_mic_sidecar_alongside").nth(1).unwrap();
    let body = body.split("pub(crate) fn place_in_dir").next().unwrap();
    assert!(!body.contains("eprintln!"), "stderr is lost in a release build");
    assert_eq!(body.matches("append_crash_log(").count(), 3, "mic, key-overlay and camera failures are all logged");
}

#[test]
fn the_cross_device_move_lands_the_file_whole_and_leaves_no_temp_copy() {
    let dir = std::env::temp_dir().join(format!("ps-move-copy-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("a.mp4");
    let dst = dir.join("b.mp4");
    fs::write(&src, b"take").unwrap();
    copy_then_remove(&src, &dst).unwrap();
    assert_eq!(fs::read(&dst).unwrap(), b"take");
    assert!(!src.exists());
    let names: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(names.len(), 1, "no hidden temp left behind: {names:?}");
    // A missing source fails without leaving a half file at the destination.
    let missing = dir.join("none.mp4");
    let other = dir.join("c.mp4");
    assert!(copy_then_remove(&missing, &other).is_err());
    assert!(!other.exists());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_quit_save_copies_the_parts_without_holding_the_shared_list() {
    let src = source!("../media_files.rs");
    let at = src.find("pub(crate) fn save_take_on_quit(").unwrap();
    let end = at + src[at..].find("\n}\n").unwrap();
    let body = &src[at..end];
    assert!(body.contains("with_parts_outside_lock(&REC_RESULT_PARTS"));
    assert!(!body.contains("REC_RESULT_PARTS.lock()"));
}

#[test]
fn the_overlay_picker_lists_only_types_the_export_accepts() {
    for ext in OVERLAY_IMAGE_EXTS.iter().chain(OVERLAY_VIDEO_EXTS.iter()) {
        assert!(EXPORT_MEDIA_EXTS.contains(ext), "{ext} is offered by the picker but refused by the export");
    }
    let body = source!("../images.rs");
    let cmd = body.split("pub(crate) async fn pick_file_path").nth(1).unwrap().split("pub(crate) async fn pick_media_file_path").next().unwrap();
    assert!(cmd.contains("OVERLAY_IMAGE_EXTS") && cmd.contains("OVERLAY_VIDEO_EXTS") && cmd.contains("set_directory"), "the picker takes a kind, its types and a start folder");
}

#[test]
fn the_picker_for_opening_a_file_offers_every_picture_and_video_type() {
    let body = source!("../images.rs");
    let cmd = body.split("pub(crate) async fn pick_media_file_path").nth(1).unwrap().split("pub(crate) async fn load_image_file").next().unwrap();
    assert!(cmd.contains("OVERLAY_IMAGE_EXTS") && cmd.contains("OVERLAY_VIDEO_EXTS"), "both lists feed the filter");
    assert!(!cmd.contains("\"png\""), "no list of its own beside them");
}

#[test]
fn the_video_editor_pickers_name_their_kind_and_share_one_in_flight_guard() {
    let js = source!("../../../ui/videoOverlays.js");
    assert!(!js.contains("invoke(\"pick_file_path\")"), "every picker passes its kind");
    assert_eq!(js.matches("pickPath(").count(), 5, "one definition and four call sites");
    assert!(js.contains("let picking = false;") && js.contains("kind: \"image\"") && js.contains("kind: \"video\""));
}

// Taking the parts out and listing them as in flight is one step: while the second half waits,
// the shared list stays locked, so the sweep never finds a part in neither.
#[test]
fn the_taken_parts_are_never_in_neither_list() {
    use std::time::{Duration, Instant};
    let part = |n: &str| RecordingPartInfo { path: n.to_string(), mic_wav_path: None, pending_crop: None, take: String::new() };
    for _ in 0..60 {
        let shared = std::sync::Mutex::new(vec![part("ps-handover.mp4")]);
        let in_flight = REC_PARTS_SAVING.lock().unwrap_or_else(|e| e.into_inner());
        let (held, empty_and_free) = std::thread::scope(|s| {
            let worker = s.spawn(|| with_parts_outside_lock(&shared, |_| {}));
            let began = Instant::now();
            let mut locked_since = None;
            let seen = loop {
                match shared.try_lock() {
                    Ok(list) if list.is_empty() => break (false, true),
                    Ok(_) => locked_since = None,
                    Err(_) if locked_since.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(200) => break (true, false),
                    Err(_) => {}
                }
                // Another test's save holds the gate and may itself need the in-flight list.
                if locked_since.is_none() && began.elapsed() > Duration::from_secs(1) {
                    break (false, false);
                }
                std::thread::sleep(Duration::from_millis(1));
            };
            drop(in_flight);
            worker.join().unwrap();
            seen
        });
        assert!(!empty_and_free, "the parts left the list before they were listed as in flight");
        if held {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("the save never got its turn");
}

// Two "finish and continue" takes wait in the result list at once when a new result arrives
// while the dialog still shows the earlier take: each take's Save or Discard moves only its
// own parts, and no part file of either is left behind.
#[test]
fn two_waiting_takes_keep_their_own_parts() {
    let base = std::env::temp_dir().join(format!("ps-test-two-takes-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let src = base.join("recordings");
    let saved = base.join("saved");
    fs::create_dir_all(&src).unwrap();
    let first_parts = vec![part_info(&src, "rec-2026-01-01-00-00-00_part1.mp4"), part_info(&src, "rec-2026-01-01-00-00-00_part2.mp4")];
    let second_parts = vec![part_info(&src, "rec-2026-01-01-01-00-00_part1.mp4")];
    let list = std::sync::Mutex::new(Vec::new());
    register_result_parts(&list, "first-last.mp4", &first_parts);
    register_result_parts(&list, "second-last.mp4", &second_parts);
    assert_eq!(list.lock().unwrap().len(), 3, "the second take does not replace the first take's parts");
    // The displaced first take is saved: only its two parts move.
    let allowed = vec![src.clone()];
    let (n_saved, n_failed) = with_parts_outside_lock_for(&list, Some("first-last.mp4"), |parts| place_recording_parts(parts, &allowed, &saved));
    assert_eq!((n_saved, n_failed), (2, 0));
    assert!(saved.join("rec-2026-01-01-00-00-00_part1.mp4").is_file());
    assert!(saved.join("rec-2026-01-01-00-00-00_part2.mp4").is_file());
    assert!(!saved.join("rec-2026-01-01-01-00-00_part1.mp4").exists(), "the new take's part stays");
    assert!(src.join("rec-2026-01-01-01-00-00_part1.mp4").is_file());
    {
        let left = list.lock().unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].take, "second-last.mp4");
    }
    // The new take is discarded: its part goes to the holding folder, the list ends empty.
    let mut mine = split_take_parts(&mut list.lock().unwrap(), Some("second-last.mp4"));
    assert_eq!(discard_recording_parts_in(&mut mine, &allowed, &src), 1);
    assert!(src.join("verworfen").join("rec-2026-01-01-01-00-00_part1.mp4").is_file());
    assert!(list.lock().unwrap().is_empty());
    let loose: Vec<_> = fs::read_dir(&src).unwrap().flatten().filter(|e| e.path().is_file()).collect();
    assert!(loose.is_empty(), "no part file of either take is left in the recordings folder");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn a_failed_part_of_one_take_stays_listed_for_that_take_only() {
    let base = std::env::temp_dir().join(format!("ps-test-two-takes-fail-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let src = base.join("recordings");
    fs::create_dir_all(&src).unwrap();
    let list = std::sync::Mutex::new(Vec::new());
    register_result_parts(&list, "a.mp4", &[part_info(&src, "notes-a.mp4")]);
    register_result_parts(&list, "b.mp4", &[part_info(&src, "rec-2026-01-01-02-00-00_part1.mp4")]);
    let allowed = vec![src.clone()];
    let (n_saved, n_failed) = with_parts_outside_lock_for(&list, Some("a.mp4"), |parts| place_recording_parts(parts, &allowed, &base.join("saved")));
    assert_eq!((n_saved, n_failed), (0, 1), "a file that is no recording of ours is refused");
    let takes: Vec<String> = list.lock().unwrap().iter().map(|p| p.take.clone()).collect();
    assert_eq!(takes, vec!["a.mp4".to_string(), "b.mp4".to_string()]);
    let _ = fs::remove_dir_all(&base);
}

// Discarding a take's parts moves files (a full copy across drives): the shared list must not
// stay locked meanwhile, or a new stop registering its parts and the stale sweep would block.
#[test]
fn discarding_a_take_keeps_the_part_list_unlocked_while_files_move() {
    let mf = source!("../media_files.rs");
    let cmd = &mf[mf.find("pub(crate) fn discard_recording_parts(").unwrap()..];
    let cmd = &cmd[..cmd.find("\n}\n").unwrap()];
    assert!(!cmd.contains("REC_RESULT_PARTS.lock()"), "the command never holds the list lock itself");
    let helper = &mf[mf.find("pub(crate) fn discard_take_parts(").unwrap()..];
    let helper = &helper[..helper.find("\n}\n").unwrap()];
    assert!(helper.contains("with_parts_outside_lock_for(shared, Some(take)"), "the move runs outside the lock, gated like a save");

    let base = std::env::temp_dir().join(format!("ps-test-discard-take-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let src = base.join("recordings");
    fs::create_dir_all(&src).unwrap();
    let list = std::sync::Mutex::new(Vec::new());
    register_result_parts(&list, "a.mp4", &[part_info(&src, "rec-2026-01-01-03-00-00_part1.mp4"), part_info(&src, "notes-a.mp4")]);
    register_result_parts(&list, "b.mp4", &[part_info(&src, "rec-2026-01-01-04-00-00_part1.mp4")]);
    let allowed = vec![src.clone()];
    assert_eq!(discard_take_parts(&list, "a.mp4", &allowed, &src), 1, "only the recording part of the take moves");
    assert!(src.join("verworfen").join("rec-2026-01-01-03-00-00_part1.mp4").is_file());
    assert!(src.join("rec-2026-01-01-04-00-00_part1.mp4").is_file(), "the other take is untouched");
    let left: Vec<(String, String)> = list.lock().unwrap().iter().map(|p| (p.take.clone(), Path::new(&p.path).file_name().unwrap().to_string_lossy().to_string())).collect();
    assert_eq!(left, vec![("a.mp4".to_string(), "notes-a.mp4".to_string()), ("b.mp4".to_string(), "rec-2026-01-01-04-00-00_part1.mp4".to_string())], "a refused part stays listed for its take, ahead of the other take");
    let _ = fs::remove_dir_all(&base);
}

fn fn_body<'a>(src: &'a str, signature: &str) -> &'a str {
    let at = src.find(signature).unwrap_or_else(|| panic!("{signature} not found"));
    let rest = &src[at..];
    &rest[..rest.find("\n}\n").unwrap_or(rest.len())]
}

#[test]
fn recording_saves_move_off_the_runtime() {
    let src = source!("../media_files.rs");
    for sig in ["async fn save_recording_now(", "async fn copy_recording_to_clipboard("] {
        let body = fn_body(&src, sig);
        let spawn = body.find("spawn_blocking").unwrap_or_else(|| panic!("{sig} spawns a blocking worker"));
        let place = body.find("place_in_dir(").unwrap_or_else(|| panic!("{sig} places the file"));
        assert!(spawn < place, "{sig}: the move must run on a blocking worker");
    }
    let body = fn_body(&src, "async fn save_recording_as(");
    let focus = body.find("win.set_focus()").expect("the dialog hands focus back");
    let last = body.rfind("spawn_blocking").expect("a blocking worker");
    let moved = body.find("move_take_with_sidecars(").expect("save_recording_as moves the file");
    assert!(focus < last, "the move has its own worker after the dialog one");
    assert!(last < moved, "the move must run on that worker");
}

#[test]
fn detect_media_kind_does_not_decode_the_pixels() {
    let dir = scratch_dir("media-files", "kind-header");
    let big = dir.join("big.bin");
    let pixels = image::RgbImage::from_fn(1200, 800, |x, y| image::Rgb([(x % 251) as u8, (y % 241) as u8, ((x + y) % 239) as u8]));
    image::DynamicImage::ImageRgb8(pixels).save_with_format(&big, image::ImageFormat::Jpeg).unwrap();
    assert_eq!(detect_media_kind(&big, None), Some(("image", Some(image::ImageFormat::Jpeg))));

    // A picture whose header is complete but whose pixel data is cut short is classified from the
    // header alone; it opens in the editor as a partial image.
    let cut = dir.join("cut.jpg");
    let bytes = fs::read(&big).unwrap();
    fs::write(&cut, &bytes[..bytes.len() / 3]).unwrap();
    assert_eq!(detect_media_kind(&cut, None).map(|(k, _)| k), Some("image"));

    // Cut inside the header: still not an image.
    let stub = dir.join("stub.jpg");
    fs::write(&stub, &bytes[..100]).unwrap();
    assert!(detect_media_kind(&stub, None).is_none());
    let text = dir.join("words.png");
    fs::write(&text, b"plain words that only wear an image extension").unwrap();
    assert!(detect_media_kind(&text, None).is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn detect_media_kind_keeps_the_decode_size_ceiling() {
    let dir = scratch_dir("media-files", "kind-limit");
    let wide = dir.join("wide.png");
    image::GrayImage::from_pixel(crate::images::MAX_DECODE_DIM + 1, 1, image::Luma([7])).save(&wide).unwrap();
    assert!(detect_media_kind(&wide, None).is_none(), "a picture past the decode ceiling is no editor image");
    let fine = dir.join("fine.png");
    image::GrayImage::from_pixel(crate::images::MAX_DECODE_DIM, 1, image::Luma([7])).save(&fine).unwrap();
    assert_eq!(detect_media_kind(&fine, None).map(|(k, _)| k), Some("image"));
    let _ = fs::remove_dir_all(&dir);
}

// A TIFF whose header reads but whose strip data is not there: the image crate classifies it, the
// re-encode fails, and the file then gets the old second chance as a video before it is refused.
fn tiff_with_a_missing_strip(path: &Path) {
    let entries: [(u16, u16, u32); 9] = [(256, 3, 4), (257, 3, 4), (258, 3, 8), (259, 3, 1), (262, 3, 1), (273, 4, 4096), (277, 3, 1), (278, 3, 4), (279, 4, 16)];
    let mut b = vec![b'I', b'I', 42, 0, 8, 0, 0, 0];
    b.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, value) in entries {
        b.extend(tag.to_le_bytes());
        b.extend(kind.to_le_bytes());
        b.extend(1u32.to_le_bytes());
        b.extend(value.to_le_bytes());
    }
    b.extend(0u32.to_le_bytes());
    fs::write(path, b).unwrap();
}

#[test]
fn an_image_that_cannot_be_decoded_still_gets_the_video_probe() {
    let dir = scratch_dir("media-files", "kind-fallback");
    let tif = dir.join("clip.tif");
    tiff_with_a_missing_strip(&tif);
    let (kind, fmt) = detect_media_kind(&tif, None).expect("the header alone passes as an image");
    assert_eq!(kind, "image");
    assert_eq!(editor_image_data_url(&tif, fmt), Err("not-media".to_string()), "the re-encode cannot read its pixels");
    let asked = std::cell::Cell::new(0);
    let as_video = editor_image_or_video(&tif, fmt, |_| {
        asked.set(asked.get() + 1);
        true
    });
    assert!(matches!(as_video, Ok(ImageOrVideo::Video)), "a probe that finds a video wins");
    assert_eq!(asked.get(), 1);
    assert_eq!(editor_image_or_video(&tif, fmt, |_| false).err(), Some("not-media".to_string()), "no probe hit: refused as before");
    // A picture that decodes never asks the probe.
    let good = dir.join("ok.tif");
    image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255])).save_with_format(&good, image::ImageFormat::Tiff).unwrap();
    let shown = editor_image_or_video(&good, Some(image::ImageFormat::Tiff), |_| panic!("a readable image needs no probe"));
    assert!(matches!(shown, Ok(ImageOrVideo::Image(url)) if url.starts_with("data:image/png;base64,")));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_kind_check_reads_the_header_not_the_pixels() {
    let src = source!("../media_files.rs");
    let body = fn_body(&src, "fn detect_media_kind(");
    assert!(!body.contains("decode_image_file("), "classifying must not decode the whole picture");
}

#[test]
fn a_failed_video_copy_leaves_no_working_folder() {
    let root = scratch_dir("media-files", "video-copy");
    let work_dir = root.join("work");
    fs::create_dir_all(&work_dir).unwrap();
    let dest = work_dir.join("clip.mp4");
    let result = copy_video_working_copy(&root.join("gone.mp4"), &dest, &work_dir);
    assert!(result.is_err(), "a missing source cannot be copied");
    assert!(!work_dir.exists(), "the failed copy must not leave its working folder behind");

    let src = root.join("clip-src.mp4");
    fs::write(&src, b"video bytes").unwrap();
    let work_ok = root.join("work-ok");
    fs::create_dir_all(&work_ok).unwrap();
    let dest_ok = work_ok.join("clip.mp4");
    copy_video_working_copy(&src, &dest_ok, &work_ok).expect("a readable source copies");
    assert_eq!(fs::read(&dest_ok).unwrap(), b"video bytes");
    assert!(work_ok.is_dir(), "a good copy keeps its folder");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_lost_video_copy_worker_removes_the_working_folder() {
    let src = source!("../media_files.rs");
    let body = fn_body(&src, "async fn open_file_in_editor(");
    let video = &body[body.find("Some((\"video\"").expect("the video branch")..];
    let spawn = video.find("spawn_blocking").expect("the copy runs on a blocking worker");
    let tail = &video[spawn..];
    assert!(tail.contains("copy_video_working_copy("), "the worker uses the cleaning copy");
    assert!(tail.contains("remove_dir_all(&work_dir)"), "a failed join removes the working folder too");
}

fn take_payload(path: &Path) -> RecordingStoppedPayload {
    RecordingStoppedPayload {
        path: path.to_string_lossy().to_string(),
        dropped_frames: 0,
        encode_error: None,
        mic_wav_path: None,
        canvas_note: None,
        needs_crop: false,
        resize_crop_at_ms: None,
        parts: Vec::new(),
    }
}

// A session end has seconds in all: neither a running parts save nor a running crop may hold the
// take back, and only a rename on the same volume is tried.
#[test]
fn the_session_end_save_waits_for_nothing_and_moves_by_rename() {
    let base = std::env::temp_dir().join(format!("ps-test-session-save-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let staging = base.join("recordings");
    let dest = base.join("saved");
    fs::create_dir_all(&staging).unwrap();
    let take = staging.join("rec-2026-01-01-00-00-00.mp4");
    fs::write(&take, b"video").unwrap();
    let allowed = vec![staging.clone()];
    let shared = std::sync::Mutex::new(Vec::<RecordingPartInfo>::new());
    let (started_tx, started_rx) = std::sync::mpsc::channel::<()>();
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|s| {
        let shared = &shared;
        s.spawn(move || {
            with_parts_outside_lock(shared, |_| {
                started_tx.send(()).unwrap();
                go_rx.recv().unwrap();
            })
        });
        started_rx.recv().unwrap();
        // A parts save is running (it holds the gate for as long as it copies).
        let began = std::time::Instant::now();
        save_take_at_session_end(&take_payload(&take), &allowed, &dest);
        assert!(began.elapsed() < std::time::Duration::from_secs(5), "the session-end save waited for a running save");
        go_tx.send(()).unwrap();
    });
    assert!(!take.exists(), "the take left staging");
    assert!(dest.join("rec-2026-01-01-00-00-00.mp4").is_file(), "the take is in the recordings folder");
    assert!(!keep_marker_path(&take).exists(), "a take that moved needs no marker");
    let src = source!("../media_files.rs");
    let at = src.find("pub(crate) fn save_take_at_session_end(").unwrap();
    let body = &src[at..at + src[at..].find("\n}\n").unwrap()];
    assert!(!body.contains("wait_for_"), "the session-end save must not wait");
    assert!(!body.replace("remove_file(", "").contains("move_file("), "the session-end save must not copy across drives");
    let quit = &src[src.find("pub(crate) fn save_take_on_quit(").unwrap()..];
    let quit = &quit[..quit.find("\n}\n").unwrap()];
    assert!(quit.find("save_take_at_session_end(").unwrap() < quit.find("wait_for_part_saves(").unwrap(), "the session end branches off before any wait");
    let _ = fs::remove_dir_all(&base);
}

// The markers go down before the encoder is closed; if the process then ends, the sweep still
// leaves the take (and its sidecars) alone and the next start moves it into the recordings folder.
#[test]
fn a_take_marked_before_the_flush_survives_the_sweep_and_the_start_moves_it() {
    let base = std::env::temp_dir().join(format!("ps-test-session-premark-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let staging = base.join("recordings");
    let dest = base.join("saved");
    fs::create_dir_all(&staging).unwrap();
    let take = staging.join("rec-2026-01-01-00-00-00.mp4");
    let part = staging.join("rec-2026-01-01-00-00-00-part1.mp4");
    for f in [&take, &part] {
        fs::write(f, b"video").unwrap();
    }
    let parts = vec![RecordingPartInfo { path: part.to_string_lossy().to_string(), mic_wav_path: None, pending_crop: None, take: String::new() }];
    let paths = session_end_keep_paths(&take, &parts);
    assert_eq!(paths, vec![take.clone(), part.clone()], "the take and every earlier part");
    assert_eq!(mark_takes_for_keep(&paths), 2);
    assert!(keep_marker_path(&take).is_file() && keep_marker_path(&part).is_file());
    // The process is ended here: no save ran. An old, undecided take would be swept, a marked one not.
    for f in [&take, &part, &keep_marker_path(&take), &keep_marker_path(&part)] {
        backdate(f, STALE_TEMP_FILE_AGE + Duration::from_secs(60));
    }
    let empty = std::collections::HashSet::new();
    assert_eq!(sweep_stale_recordings_in(&staging, &empty, &[], Duration::from_secs(60), None).0, 0);
    assert_eq!(rescue_marked_takes(&staging, &dest), 2);
    assert!(dest.join("rec-2026-01-01-00-00-00.mp4").is_file() && dest.join("rec-2026-01-01-00-00-00-part1.mp4").is_file());
    // When the save does run, it moves the take, hands back the new place and drops the marker.
    let take2 = staging.join("rec-2026-01-01-00-00-09.mp4");
    fs::write(&take2, b"video").unwrap();
    mark_takes_for_keep(std::slice::from_ref(&take2));
    let at = save_take_at_session_end(&take_payload(&take2), std::slice::from_ref(&staging), &dest).expect("the take's place");
    assert!(at.starts_with(&dest) && at.is_file(), "{at:?}");
    assert!(!take2.exists() && !keep_marker_path(&take2).exists());
    // A take that cannot move stays marked and is reported where it stays.
    let take3 = staging.join("rec-2026-01-01-00-00-19.mp4");
    fs::write(&take3, b"video").unwrap();
    mark_takes_for_keep(std::slice::from_ref(&take3));
    let blocked = base.join("blocked");
    fs::write(&blocked, b"x").unwrap();
    let at = save_take_at_session_end(&take_payload(&take3), std::slice::from_ref(&staging), &blocked);
    assert_eq!(at, Some(take3.clone()));
    assert!(keep_marker_path(&take3).is_file());
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn a_take_the_session_end_cannot_move_gets_a_keep_marker_and_the_start_moves_it() {
    let base = std::env::temp_dir().join(format!("ps-test-session-keep-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let staging = base.join("recordings");
    let dest = base.join("saved");
    fs::create_dir_all(&staging).unwrap();
    let take = staging.join("rec-2026-01-01-00-00-00.mp4");
    let mic = staging.join("rec-2026-01-01-00-00-00.mic.wav");
    fs::write(&take, b"video").unwrap();
    fs::write(&mic, b"RIFF").unwrap();
    // A destination that cannot be made (a file sits where the folder should be).
    let blocked = base.join("blocked");
    fs::write(&blocked, b"x").unwrap();
    save_take_at_session_end(&take_payload(&take), std::slice::from_ref(&staging), &blocked);
    assert!(take.is_file(), "the take stays in staging");
    assert!(keep_marker_path(&take).is_file(), "and says it is to be kept");
    // The sweep leaves the marked take, its sidecar and the marker alone, however old.
    let other = staging.join("rec-2026-01-01-00-00-09.mp4");
    fs::write(&other, b"video").unwrap();
    for f in [&take, &mic, &keep_marker_path(&take), &other] {
        backdate(f, STALE_TEMP_FILE_AGE + Duration::from_secs(60));
    }
    let empty = std::collections::HashSet::new();
    let (count, _) = sweep_stale_recordings_in(&staging, &empty, &[], Duration::from_secs(60), None);
    assert_eq!(count, 1, "only the unmarked old take goes");
    assert!(take.is_file() && mic.is_file() && keep_marker_path(&take).is_file());
    assert!(!other.exists());
    // The next start moves it into the recordings folder, sidecar with it, and drops the marker.
    assert_eq!(rescue_marked_takes(&staging, &dest), 1);
    assert!(!take.exists() && !mic.exists() && !keep_marker_path(&take).exists());
    assert!(dest.join("rec-2026-01-01-00-00-00.mp4").is_file());
    assert!(dest.join("rec-2026-01-01-00-00-00.mic.wav").is_file());
    // A marker whose take is gone is only removed.
    let lone = keep_marker_path(&staging.join("rec-gone.mp4"));
    fs::write(&lone, b"").unwrap();
    assert_eq!(rescue_marked_takes(&staging, &dest), 0);
    assert!(!lone.exists());
    let _ = fs::remove_dir_all(&base);
}

// A quit with a cropped window recording owes the take's crop and the crop of every earlier part
// that still has one; a take that needs none, or whose rect is gone, owes no crop of its own.
#[test]
fn a_quit_owes_the_crops_of_the_take_and_its_pending_parts() {
    let take_path = PathBuf::from("C:\\Clips\\rec-take.mp4");
    let mut take = take_payload(&take_path);
    take.needs_crop = true;
    let rect = (4, 6, 640, 360);
    let pending: PendingRecCrop = vec![(take_path.clone(), rect)];
    let part = |name: &str, crop: Option<(u32, u32, u32, u32)>, of: &str| RecordingPartInfo {
        path: format!("C:\\Clips\\{name}"),
        mic_wav_path: None,
        pending_crop: crop,
        take: of.to_string(),
    };
    let with_crop = part("rec-part1.mp4", Some((2, 2, 320, 200)), &take.path);
    let without_crop = part("rec-part2.mp4", None, &take.path);
    let other_take = part("rec-other.mp4", Some((8, 8, 100, 100)), "C:\\Clips\\rec-later.mp4");
    let parts = vec![with_crop.clone(), without_crop, other_take];
    let (own, earlier) = quit_crop_jobs(&take, &pending, &parts);
    assert_eq!(own, Some((take_path.clone(), rect)));
    assert_eq!(earlier, vec![(PathBuf::from(&with_crop.path), (2, 2, 320, 200))], "only this take's part that kept a crop");
    take.needs_crop = false;
    assert_eq!(quit_crop_jobs(&take, &pending, &parts).0, None, "a take with the full canvas needs no crop");
    take.needs_crop = true;
    assert_eq!(quit_crop_jobs(&take, &[], &parts).0, None, "no rect left, nothing to crop");
}

#[test]
fn only_cut_off_ffmpeg_copies_nobody_has_open_are_removed() {
    let dir = std::env::temp_dir().join(format!("ps-cut-off-tools-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let own = format!(".ffmpeg-{}-7.tmp", std::process::id());
    let gone = [".ffmpeg-1-123.tmp", ".migrate-1-ffmpeg.exe.tmp"];
    let stays = [".ffmpeg-2-456.tmp", "other.tmp", ".ffmpeg-notes.tmp", "ffmpeg.exe", own.as_str()];
    for name in gone.iter().chain(&stays) {
        std::fs::write(dir.join(name), b"x").unwrap();
    }
    let held = std::fs::File::open(dir.join(".ffmpeg-2-456.tmp")).unwrap();
    assert_eq!(remove_cut_off_tool_files(&dir), 2);
    drop(held);
    for name in gone {
        assert!(!dir.join(name).exists(), "{name}");
    }
    for name in stays {
        assert!(dir.join(name).exists(), "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_take_placed_in_the_former_recording_folder_stays_a_source() {
    let dir = std::env::temp_dir().join(format!("ps-take-former-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let (staging, former, current) = (dir.join("staging"), dir.join("former"), dir.join("current"));
    for d in [&staging, &former, &current] {
        fs::create_dir_all(d).unwrap();
    }
    let take = former.join("rec-x.mp4");
    fs::write(&take, b"video").unwrap();
    let without = take_dirs_with([staging.clone(), current.clone()], None);
    assert!(!is_own_recording_source(&without, &take));
    let with = take_dirs_with([staging, current], Some(former));
    assert!(is_own_recording_source(&with, &take), "Save, Copy and Discard still reach it");
    let _ = fs::remove_dir_all(&dir);
    // What the dialog and the editor do with that take afterwards asks for the same folders.
    let sources = [
        (source!("../video_editor_mux.rs"), "fn mux_mic_track("),
        (source!("../video_editor_export_guard.rs"), "fn reveal_export_output("),
        (source!("../video_editor_export_guard.rs"), "fn export_dest_rules("),
        (source!("../ffmpeg.rs"), "fn convert_recording("),
    ];
    for (src, name) in sources {
        let at = src.find(name).unwrap_or_else(|| panic!("{name}"));
        let body = &src[at..at + src[at..].find("\n}\n").unwrap()];
        assert!(body.contains("take_source_dirs("), "{name}");
    }
}

#[test]
fn the_file_save_as_wrote_is_accepted_by_its_exact_path() {
    let written = Path::new("D:/elsewhere/holiday.mp4");
    remember_saved_as_take(written);
    assert!(is_saved_as_take(written), "Copy takes it where it lies");
    assert!(!is_saved_as_take(Path::new("D:/elsewhere/other.mp4")));
}

#[test]
fn a_failed_discard_is_told_apart_from_a_file_already_gone() {
    let dir = std::env::temp_dir().join(format!("ps-discard-miss-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("rec-x.mp4");
    let text = file.to_string_lossy().to_string();
    assert!(discard_miss(std::slice::from_ref(&dir), &text).is_ok(), "gone: nothing to tell");
    fs::write(&file, b"video").unwrap();
    assert!(discard_miss(std::slice::from_ref(&dir), &text).is_err(), "still there");
    let _ = fs::remove_dir_all(&dir);
}
