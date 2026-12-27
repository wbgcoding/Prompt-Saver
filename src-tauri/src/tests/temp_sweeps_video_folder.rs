use super::*;
use super::md_sync_common::*;

// The pending set is one per process: whoever stages takes a turn, so "nothing in flight" holds.
static STAGING_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn staging_turn() -> std::sync::MutexGuard<'static, ()> {
    STAGING_TURN.lock().unwrap_or_else(|e| e.into_inner())
}

// The race: a staged copy sits in <data>/files while no prompt references it yet;
// a concurrent sweep (whose referenced sets lack it) must leave it alone, and it
// must still survive once the insert completed and the pending entry is released.
#[test]
fn sweep_keeps_a_staged_copy_while_the_add_is_in_flight() {
    let _turn = staging_turn();
    let base = staging_test_dir("race");
    let files = base.join("files");
    let orig = base.join("orig.txt");
    fs::write(&orig, b"data").unwrap();
    let mut staged = StagedCopies::new();
    let copy = staged.stage(&files, &orig.to_string_lossy());
    assert_ne!(copy, orig.to_string_lossy());
    assert!(Path::new(&copy).is_file());
    let empty = std::collections::HashSet::new();
    sweep_orphan_files_in(&files, &empty, || Some(std::collections::HashSet::new()), SnapshotRefs::default);
    assert!(Path::new(&copy).is_file(), "an in-flight staged copy was swept");
    // the insert completes: the store references it, the pending entry goes away
    staged.commit();
    drop(staged);
    let mut live = std::collections::HashSet::new();
    live.insert(copy.replace('/', "\\").to_lowercase());
    sweep_orphan_files_in(&files, &empty, || Some(live), SnapshotRefs::default);
    assert!(Path::new(&copy).is_file(), "a referenced copy was swept after the insert");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn a_panic_with_a_live_guard_keeps_the_staged_copy_but_releases_the_pending_entry() {
    let _turn = staging_turn();
    let base = staging_test_dir("panic");
    let files = base.join("files");
    let orig = base.join("orig.txt");
    fs::write(&orig, b"data").unwrap();
    let mut copy = String::new();
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut staged = StagedCopies::new();
        copy = staged.stage(&files, &orig.to_string_lossy());
        panic!("boom");
    }));
    assert!(res.is_err());
    assert!(Path::new(&copy).is_file(), "a copy staged before a panic must survive");
    let pending = PENDING_ATTACHMENTS.lock().unwrap_or_else(|e| e.into_inner());
    assert!(!pending.as_ref().is_some_and(|s| s.contains(&pending_key(&copy))), "pending entry released");
    drop(pending);
    let _ = fs::remove_dir_all(&base);
}

// A failed add (validation error after staging) must not leave the copy behind.
#[test]
fn a_failed_add_leaves_no_staged_copy_behind() {
    let _turn = staging_turn();
    let base = staging_test_dir("fail");
    let files = base.join("files");
    let orig = base.join("orig.txt");
    fs::write(&orig, b"data").unwrap();
    let copy = {
        let mut staged = StagedCopies::new();
        staged.stage(&files, &orig.to_string_lossy())
        // dropped without commit: the add failed
    };
    assert!(!Path::new(&copy).exists(), "the copy of a failed add stayed on disk");
    assert!(!pending_attachments_contain(&copy), "the pending entry leaked");
    assert!(orig.is_file(), "the user's original must never be touched");
    let _ = fs::remove_dir_all(&base);
}

// The data folder move asks this: an add or update between its copy and its save must count, and
// one that ended in either way must not.
#[test]
fn a_staged_copy_counts_as_a_save_in_flight_until_it_is_released() {
    let _turn = staging_turn();
    let base = staging_test_dir("inflight");
    let files = base.join("files");
    let orig = base.join("orig.txt");
    fs::write(&orig, b"data").unwrap();
    assert!(!attachment_save_in_flight());
    for commit in [true, false] {
        let mut staged = StagedCopies::new();
        staged.stage(&files, &orig.to_string_lossy());
        assert!(attachment_save_in_flight());
        if commit {
            staged.commit();
        }
        drop(staged);
        assert!(!attachment_save_in_flight(), "commit={commit}");
    }
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn video_folder_durations_keep_the_order_of_the_names_and_zero_a_missing_file() {
    let dir = std::env::temp_dir().join(format!("ps-durations-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let names: Vec<String> = (0..12).map(|i| format!("rec-missing-{i}.mp4")).collect();
    let got = video_folder_file_durations_ms_impl(None, &dir, &names, &dir);
    assert_eq!(got, vec![0u64; 12], "one value per name, unknown files as 0");
    // Structural: the command runs the probes on the blocking pool, not a runtime worker.
    let src = production_sources();
    assert_eq!(src.matches("async fn video_folder_file_durations_ms(").count(), 1, "one durations command");
    let at = src.find("async fn video_folder_file_durations_ms(").unwrap();
    assert!(src[at..at + 600].contains("spawn_blocking"), "the durations command must use spawn_blocking");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn video_folder_durations_skip_foreign_dirs_and_non_bare_names() {
    assert!(is_bare_recording_name("rec-1.mp4"));
    assert!(is_bare_recording_name("rec-1.MKV"));
    for bad in ["", "rec-1", "rec-1.txt", "x.mp4", r"..\rec-1.mp4", "../rec-1.mp4", "sub/rec-1.mp4", r"C:\rec-1.mp4", r"rec-1\..\rec-2.mp4", "rec-1.mp4\\", "rec-1.mp4:s"] {
        assert!(!is_bare_recording_name(bad), "{bad:?} must be refused");
    }
    let configured = std::env::temp_dir().join(format!("ps-durations-cfg-{}", std::process::id()));
    let foreign = std::env::temp_dir().join(format!("ps-durations-foreign-{}", std::process::id()));
    fs::create_dir_all(&configured).unwrap();
    fs::create_dir_all(&foreign).unwrap();
    // A refused entry reads 0 without any probe being spawned.
    let names = vec!["rec-a.mp4".to_string(), r"..\rec-b.mp4".to_string()];
    assert_eq!(video_folder_file_durations_ms_impl(None, &foreign, &names, &configured), vec![0, 0]);
    assert_eq!(video_folder_file_durations_ms_impl(None, &configured, &names, &configured), vec![0, 0]);
    let _ = fs::remove_dir_all(&configured);
    let _ = fs::remove_dir_all(&foreign);
}

#[test]
fn take_still_output_removes_a_partial_frame_after_a_failed_run() {
    let dir = std::env::temp_dir().join(format!("ps-still-fail-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let partial = dir.join(format!("{}-still-1-2.png", brand::TEMP_PREFIX));
    fs::write(&partial, b"half a frame").unwrap();
    assert!(take_still_output(&partial, false).is_err());
    assert!(!partial.exists(), "a failed extraction must not leave its partial frame");
    let good = dir.join(format!("{}-still-1-3.png", brand::TEMP_PREFIX));
    fs::write(&good, b"frame").unwrap();
    assert_eq!(take_still_output(&good, true).unwrap(), b"frame");
    assert!(!good.exists(), "a read frame is removed as before");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sweep_stale_temp_files_also_reclaims_an_abandoned_still_frame() {
    let root = scratch_dir("sweeptest", "still");
    let sub = root.join(brand::TEMP_DIR);
    fs::create_dir_all(&sub).unwrap();
    let pid = std::process::id();
    let old = sub.join(format!("{}-still-{}-sweeptest-old.png", brand::TEMP_PREFIX, pid));
    let fresh = sub.join(format!("{}-still-{}-sweeptest-fresh.png", brand::TEMP_PREFIX, pid));
    fs::write(&old, b"x").unwrap();
    fs::write(&fresh, b"x").unwrap();
    backdate(&old, STALE_TEMP_FILE_AGE + Duration::from_secs(60));
    sweep_stale_temp_files_in(&root);
    assert!(!old.exists(), "a stale still frame must be swept");
    assert!(fresh.exists(), "a young still frame may belong to a running extraction");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn remove_own_temp_leftovers_takes_only_this_pids_files() {
    let root = std::env::temp_dir().join(format!("ps-ownexit-{}", std::process::id()));
    let dir = root.join(brand::TEMP_DIR);
    let mine_copy = dir.join(format!("{}-openedit-20260101-1000-4242", brand::TEMP_PREFIX));
    let other_copy = dir.join(format!("{}-openedit-20260101-1000-4243", brand::TEMP_PREFIX));
    fs::create_dir_all(&mine_copy).unwrap();
    fs::create_dir_all(&other_copy).unwrap();
    fs::write(mine_copy.join("a.png"), b"x").unwrap();
    let mine_still = dir.join(format!("{}-still-4242-9.png", brand::TEMP_PREFIX));
    let other_still = dir.join(format!("{}-still-4243-9.png", brand::TEMP_PREFIX));
    fs::write(&mine_still, b"x").unwrap();
    fs::write(&other_still, b"x").unwrap();
    remove_own_temp_leftovers_in(&root, 4242);
    assert!(!mine_copy.exists() && !mine_still.exists(), "this process's own scratch files go on exit");
    assert!(other_copy.exists() && other_still.exists(), "another instance's files stay");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn sweep_stale_temp_files_removes_only_its_own_stale_leftovers() {
    let dir = scratch_dir("sweeptest", "own-stale");
    let pid = std::process::id();
    let snip = dir.join(format!("{}-snip-{}.jpg", brand::TEMP_PREFIX, pid));
    let update_dir = dir.join(format!("{}-update-{}-1", brand::SLUG, pid));
    let wv2_dir = dir.join(format!("{}-wv2-{}-1", brand::SLUG, pid));
    let fresh_snip = dir.join(format!("{}-snip-{}-fresh.jpg", brand::TEMP_PREFIX, pid));
    let unrelated_ext = dir.join(format!("{}-snip-{}.png", brand::TEMP_PREFIX, pid)); // wrong extension
    let unrelated_file = dir.join(format!("ps-sweep-unrelated-{}.txt", pid));
    let ocr_subdir = dir.join(brand::TEMP_DIR);
    let ocr_png = ocr_subdir.join(format!("{}-ocr-{}.png", brand::TEMP_PREFIX, pid));
    let ocr_json = ocr_subdir.join(format!("{}-ocr-install-{}.json", brand::TEMP_PREFIX, pid));
    let ocr_script = ocr_subdir.join(format!("{}-ocr-install-{}.ps1", brand::TEMP_PREFIX, pid));
    let caps_json = ocr_subdir.join(format!("{}-ocr-caps.json", brand::TEMP_PREFIX));
    let fresh_ocr_png = ocr_subdir.join(format!("{}-ocr-{}-fresh.png", brand::TEMP_PREFIX, pid));

    fs::write(&snip, b"jpeg").unwrap();
    fs::create_dir_all(&update_dir).unwrap();
    fs::write(update_dir.join("setup.exe"), b"x").unwrap();
    fs::create_dir_all(&wv2_dir).unwrap();
    fs::write(wv2_dir.join("MicrosoftEdgeWebview2Setup.exe"), b"x").unwrap();
    fs::write(&fresh_snip, b"jpeg").unwrap();
    fs::write(&unrelated_ext, b"x").unwrap();
    fs::write(&unrelated_file, b"x").unwrap();
    fs::create_dir_all(&ocr_subdir).unwrap();
    fs::write(&ocr_png, b"png").unwrap();
    fs::write(&ocr_json, b"{}").unwrap();
    fs::write(&ocr_script, b"# elevated install").unwrap();
    fs::write(&caps_json, b"[]").unwrap();
    fs::write(&fresh_ocr_png, b"png").unwrap();
    backdate(&snip, STALE_TEMP_FILE_AGE + Duration::from_secs(60));
    backdate(&update_dir, STALE_TEMP_FILE_AGE + Duration::from_secs(60));
    backdate(&wv2_dir, STALE_TEMP_FILE_AGE + Duration::from_secs(60));
    backdate(&ocr_png, STALE_TEMP_FILE_AGE + Duration::from_secs(60));
    backdate(&ocr_json, STALE_TEMP_FILE_AGE + Duration::from_secs(60));
    backdate(&ocr_script, STALE_TEMP_FILE_AGE + Duration::from_secs(60));
    backdate(&caps_json, STALE_TEMP_FILE_AGE + Duration::from_secs(60));

    sweep_stale_temp_files_in(&dir);

    assert!(!snip.exists(), "a stale leftover snip preview must be swept");
    assert!(!update_dir.exists(), "a stale leftover update stage dir must be swept");
    assert!(!wv2_dir.exists(), "a stale leftover WebView2 bootstrapper dir must be swept");
    assert!(!ocr_png.exists(), "a stale leftover OCR image must be swept");
    assert!(!ocr_json.exists(), "a stale leftover OCR install-result json must be swept");
    assert!(!ocr_script.exists(), "a stale leftover OCR elevation script must be swept");
    assert!(!caps_json.exists(), "a stale leftover elevated capability listing must be swept");
    assert!(fresh_snip.exists(), "a snip preview still in active use must survive");
    assert!(fresh_ocr_png.exists(), "an OCR image still in active use must survive");
    assert!(unrelated_ext.exists(), "a differently-suffixed file must survive");
    assert!(unrelated_file.exists(), "an unrelated file must survive");

    let _ = fs::remove_dir_all(&dir);
}

// The clip-export sweep has its own configurable age, separate from
// STALE_TEMP_FILE_AGE: must only touch its own prefix, and must respect
// whatever age it is called with rather than the fixed constant above.
#[test]
fn sweep_clip_export_temp_respects_its_own_configurable_age() {
    let root = scratch_dir("sweeptest", "clipage");
    let dir = root.join(brand::TEMP_DIR);
    fs::create_dir_all(&dir).unwrap();
    let pid = std::process::id();
    let stale = dir.join(format!("{}-clipexport-{}-stale.mp4", brand::TEMP_PREFIX, pid));
    let fresh = dir.join(format!("{}-clipexport-{}-fresh.mp4", brand::TEMP_PREFIX, pid));
    let unrelated = dir.join(format!("{}-ocr-{}-unrelated.png", brand::TEMP_PREFIX, pid));
    fs::write(&stale, b"mp4").unwrap();
    fs::write(&fresh, b"mp4").unwrap();
    fs::write(&unrelated, b"png").unwrap();
    let age = Duration::from_secs(120);
    backdate(&stale, age + Duration::from_secs(5));
    backdate(&fresh, Duration::from_secs(5));
    backdate(&unrelated, age + Duration::from_secs(5));

    let (count, bytes) = sweep_clip_export_temp_in(&dir, age);

    assert!(!stale.exists(), "a clip-export file older than the given age must be swept");
    assert!(fresh.exists(), "a clip-export file younger than the given age must survive");
    assert!(unrelated.exists(), "a differently-prefixed file must never be touched by this sweep");
    assert_eq!(count, 1, "the swept count must report exactly the one stale file");
    assert_eq!(bytes, 3, "the swept bytes must report that one file's own size");
    let _ = fs::remove_dir_all(&root);
}

// The overview row's amount readout counts every clip-export file
// regardless of age: unlike the sweep above, a fresh file still counts.
#[test]
fn clip_export_temp_stats_counts_every_clip_export_file_regardless_of_age() {
    let root = scratch_dir("sweeptest", "clipstats");
    let dir = root.join(brand::TEMP_DIR);
    fs::create_dir_all(&dir).unwrap();
    let pid = std::process::id();
    let old = dir.join(format!("{}-clipexport-{}-statsold.mp4", brand::TEMP_PREFIX, pid));
    let young = dir.join(format!("{}-clipexport-{}-statsyoung.mp4", brand::TEMP_PREFIX, pid));
    let unrelated = dir.join(format!("{}-ocr-{}-statsunrelated.png", brand::TEMP_PREFIX, pid));
    fs::write(&old, b"mp4data").unwrap();
    fs::write(&young, b"mp4").unwrap();
    fs::write(&unrelated, b"png").unwrap();
    backdate(&old, Duration::from_secs(999_999));

    let (count, bytes) = clip_export_temp_stats_in(&dir);

    assert_eq!(count, 2, "both clip-export files, and only those, must be counted regardless of age");
    assert_eq!(bytes, 10, "bytes must sum both clip-export files own sizes");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn clip_export_path_impl_lands_in_temp_dir_with_a_safe_extension() {
    let path = clip_export_path_impl("mp4").unwrap();
    let dir = std::env::temp_dir().join(brand::TEMP_DIR);
    assert!(
        std::path::Path::new(&path).starts_with(&dir),
        "must be created inside the app's own temp subfolder"
    );
    assert!(path.ends_with(".mp4"));
    assert!(path.contains("clipexport"));
    // A hostile/garbage extension (path separators, empty) must never leak
    // into the filename: falls back to mp4 instead.
    let fallback = clip_export_path_impl("../evil").unwrap();
    assert!(fallback.ends_with(".mp4"), "an unsafe extension must fall back to mp4");
    let empty = clip_export_path_impl("").unwrap();
    assert!(empty.ends_with(".mp4"), "an empty extension must fall back to mp4");
}

#[test]
fn clip_export_ttl_is_one_hour() {
    // Never zero: a sweep with a zero age would delete a file the instant
    // it is written, mid-export.
    assert_eq!(clip_export_ttl(), Duration::from_secs(3600));
}

// What the video folder statistics count: only this app's own rec-prefixed video files (the
// extension alone would count and later clean up any matching file in a shared folder), the
// discard subfolder included because a discarded recording still occupies real disk space, and
// a missing folder reads as empty rather than as an error.
#[test]
fn video_folder_stats_counts_only_the_apps_own_known_video_files() {
    struct Case {
        tag: &'static str,
        files: &'static [(&'static str, usize)],
        folders: &'static [&'static str],
        expected: (u64, u64),
        why: &'static str,
    }
    let cases = [
        Case {
            tag: "ext",
            files: &[("rec-a.mp4", 4), ("rec-b.webm", 2), ("rec-c.gif", 3), ("notes.txt", 24)],
            folders: &["MP4"], // a directory named like an extension is not a file
            expected: (3, 4 + 2 + 3),
            why: "only the three video files must be counted, not the txt or the subfolder",
        },
        Case {
            tag: "prefix",
            files: &[("rec-mine.mp4", 4), ("someone-elses-video.mp4", 6)],
            folders: &[],
            expected: (1, 4),
            why: "only the app's own rec-prefixed file must be counted",
        },
        Case {
            tag: "discard",
            files: &[("rec-a.mp4", 4), ("verworfen/rec-b.mp4", 2)],
            folders: &[],
            expected: (2, 4 + 2),
            why: "a discarded recording still occupies real disk space in this folder",
        },
    ];
    for case in cases {
        let dir = scratch_dir("video-stats", case.tag);
        for d in case.folders {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        for (name, size) in case.files {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![b'x'; *size]).unwrap();
        }
        assert_eq!(video_folder_stats_impl(&dir.to_string_lossy(), &dir), Ok(case.expected), "{}: {}", case.tag, case.why);
        let _ = fs::remove_dir_all(&dir);
    }

    let missing = scratch_dir("video-stats", "missing");
    let _ = fs::remove_dir_all(&missing); // guarantee it really does not exist
    let gone = video_folder_stats_impl(&missing.to_string_lossy(), &missing);
    assert!(gone.is_err(), "a chosen folder that is gone is not an empty one: {gone:?}");
}

// The working copy of a file opened for editing keeps its folder time from the moment it was
// copied; the sweep must not take it away from an editor that is still running.
#[test]
fn sweep_stale_temp_files_keeps_working_copies_of_living_processes() {
    let root = scratch_dir("sweeptest", "openedit");
    let sub = root.join(brand::TEMP_DIR);
    let mine = sub.join(format!("{}-openedit-20260101-1000-{}", brand::TEMP_PREFIX, std::process::id()));
    let gone = sub.join(format!("{}-openedit-20260101-1000-4000000001", brand::TEMP_PREFIX));
    for d in [&mine, &gone] {
        fs::create_dir_all(d).unwrap();
        fs::write(d.join("clip.mp4"), b"x").unwrap();
        backdate(d, STALE_TEMP_FILE_AGE + Duration::from_secs(60));
    }
    sweep_stale_temp_files_in(&root);
    assert!(mine.join("clip.mp4").exists(), "a long edit lost its source file");
    assert!(!gone.exists(), "a copy whose process is gone is still swept");
    let _ = fs::remove_dir_all(&root);
}

// Old pdfium copies are removed, and only those: files named pdfium-*.dll directly in the folder.
#[test]
fn the_pdfium_sweep_removes_only_old_dll_copies_directly_in_the_folder() {
    let dir = std::env::temp_dir().join(format!("ps-test-pdfium-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("nested")).unwrap();
    for name in ["pdfium-3.1.0.dll", "pdfium-test-7.dll", "ffmpeg.exe", "pdfium.dll", "pdfium-3.1.0.txt", "notpdfium-1.dll"] {
        fs::write(dir.join(name), b"x").unwrap();
    }
    fs::write(dir.join("nested").join("pdfium-9.dll"), b"x").unwrap();
    fs::create_dir(dir.join("pdfium-folder.dll")).unwrap();

    remove_old_pdfium_copies_in(&dir);

    let mut left: Vec<String> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["ffmpeg.exe", "nested", "notpdfium-1.dll", "pdfium-3.1.0.txt", "pdfium-folder.dll", "pdfium.dll"]);
    assert!(dir.join("nested").join("pdfium-9.dll").exists(), "never recursive");
    remove_old_pdfium_copies_in(&dir.join("missing")); // a missing folder is not an error
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_attachment_sweep_removes_only_the_apps_own_copies() {
    let base = staging_test_dir("own-copies");
    let files = base.join("files");
    fs::create_dir_all(&files).unwrap();
    let own = files.join("p1760000000000000000_3_holiday.jpg");
    let mine = ["holiday.jpg", "photo_2024_01.jpg", "p_1_a.png", "p1_x_a.png", "p1_0.png"];
    fs::write(&own, b"x").unwrap();
    for name in mine {
        fs::write(files.join(name), b"x").unwrap();
    }
    let empty = std::collections::HashSet::new();
    sweep_orphan_files_in(&files, &empty, || Some(std::collections::HashSet::new()), SnapshotRefs::default);
    assert!(!own.exists(), "an unreferenced copy of the app goes");
    for name in mine {
        assert!(files.join(name).exists(), "{name} is the user's and stays");
    }
    let _ = fs::remove_dir_all(&base);
}
