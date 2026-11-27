use super::*;

// ---- Discard trash ----

#[test]
fn video_folder_stats_includes_the_verworfen_subfolder_in_its_totals() {
    let dir = std::env::temp_dir().join(format!("ps-video-folder-discard-stats-{}", std::process::id()));
    let trash = dir.join("verworfen");
    fs::create_dir_all(&trash).unwrap();
    fs::write(dir.join("rec-a.mp4"), b"1234").unwrap();
    fs::write(trash.join("rec-b.mp4"), b"12").unwrap();
    let (count, bytes) = video_folder_stats_impl(&dir.to_string_lossy(), &dir);
    assert_eq!(count, 2, "a discarded recording still occupies real disk space in this folder");
    assert_eq!(bytes, 4 + 2);
    let _ = fs::remove_dir_all(&dir);
}

// ---- Storage breakdown ("Speicher" section) ----

#[test]
fn scan_dir_stats_counts_files_one_level_deep_and_ignores_subfolders() {
    let dir = std::env::temp_dir().join(format!("ps-storage-scan-{}", std::process::id()));
    let nested = dir.join("nested");
    fs::create_dir_all(&nested).unwrap();
    fs::write(dir.join("a.txt"), b"12345").unwrap();
    fs::write(dir.join("b.txt"), b"12").unwrap();
    fs::write(nested.join("c.txt"), b"1234567890").unwrap();
    let (count, bytes, capped, denied) = scan_dir_stats(&dir, 100);
    assert_eq!(count, 2, "a file in a subfolder must not be counted (one level deep only)");
    assert_eq!(bytes, 5 + 2);
    assert!(!capped);
    assert!(!denied);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn backup_dir_stats_sums_the_snapshot_files_one_folder_down() {
    let dir = std::env::temp_dir().join(format!("ps-storage-backups-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for (stamp, bytes) in [("20260101-100000", 5usize), ("20260102-100000", 7)] {
        let snap = dir.join(stamp);
        fs::create_dir_all(&snap).unwrap();
        fs::write(snap.join("data.db.gz"), vec![0u8; bytes]).unwrap();
        fs::write(snap.join("names.json"), b"extra").unwrap();
    }
    fs::create_dir_all(dir.join("20260103-100000")).unwrap(); // no snapshot file: not a backup
    fs::write(dir.join("loose.txt"), b"1234567890").unwrap();
    let (count, bytes, capped, denied) = backup_dir_stats(&dir, 100);
    assert_eq!((count, bytes), (2, 22), "the row is the sum of every file inside the snapshot folders, not of the top-level folder or loose files");
    assert!(!capped && !denied);
    assert!(backup_dir_stats(&dir, 1).2, "the snapshot cap is reported");
    assert_eq!(backup_dir_stats(&dir.join("missing"), 10), (0, 0, false, false));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn scan_dir_stats_stops_at_the_entry_cap() {
    let dir = std::env::temp_dir().join(format!("ps-storage-cap-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for i in 0..6 {
        fs::write(dir.join(format!("f{i}.txt")), b"x").unwrap();
    }
    let (count, _bytes, capped, denied) = scan_dir_stats(&dir, 3);
    assert_eq!(count, 3, "the scan must stop counting at the cap, not read every file first");
    assert!(capped);
    assert!(!denied);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn scan_dir_stats_on_a_missing_folder_is_empty_not_denied() {
    let dir = std::env::temp_dir().join(format!("ps-storage-missing-{}", std::process::id()));
    assert_eq!(scan_dir_stats(&dir, 10), (0, 0, false, false));
}

// A permission failure is real Windows ACL behaviour this environment cannot
// reliably reproduce (needs elevation, and would leave a folder locked out
// for later tests): the read is injected instead, so the "must be
// reported, not concealed" contract is checked directly against the
// function's own logic.
#[test]
fn scan_dir_stats_with_reports_a_denied_folder_instead_of_hiding_it() {
    let denied_read = |_: &std::path::Path| -> std::io::Result<std::fs::ReadDir> {
        Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
    };
    let (count, bytes, capped, denied) =
        scan_dir_stats_with(std::path::Path::new("Z:/wherever"), 10, denied_read);
    assert_eq!((count, bytes, capped), (0, 0, false));
    assert!(denied, "a folder that exists but cannot be listed must be reported as denied");
}

#[test]
fn attachments_bytes_counts_a_shared_file_once_and_skips_missing_ones() {
    let dir = std::env::temp_dir().join(format!("ps-storage-attach-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let f = dir.join("report.pdf");
    fs::write(&f, b"1234567").unwrap();
    let path = f.to_string_lossy().to_string();
    let paths = vec![path.clone(), path, String::new(), "Z:/does-not-exist.pdf".to_string()];
    let (count, bytes) = attachments_bytes(&paths, &[]);
    assert_eq!(count, 1, "the same attachment referenced twice must be counted once");
    assert_eq!(bytes, 7);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn discard_recording_file_in_moves_into_verworfen_instead_of_deleting() {
    let dir = std::env::temp_dir().join(format!("ps-discard-move-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("rec-2026-01-01-00-00-00.mp4");
    fs::write(&src, b"video").unwrap();
    let moved = discard_recording_file_in(std::slice::from_ref(&dir), &dir, &src).expect("must move, not fail");
    let want = dir.join("verworfen").join("rec-2026-01-01-00-00-00.mp4");
    assert_eq!(moved, want);
    assert!(!src.exists(), "the original spot must be empty afterwards");
    assert!(moved.is_file(), "the file must really be at the new spot, not just claimed to be");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn discard_refuses_a_share_path_on_its_text() {
    // The refusal comes from the path text alone; nothing here asks the network anything.
    let foreign = [std::env::temp_dir()];
    for p in [r"\\nas.invalid\share\rec-1.mp4", "//nas.invalid/share/rec-1.mp4", r"\\?\UNC\nas.invalid\share\rec-1.mp4"] {
        assert!(discard_recording_file_in(&foreign, &foreign[0], Path::new(p)).is_none(), "{p}");
    }
}

#[test]
fn a_discarded_recording_starts_its_keep_window_at_the_discard() {
    let dir = std::env::temp_dir().join(format!("ps-discard-clock-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("rec-2026-01-01-00-00-02.mp4");
    fs::write(&src, b"video").unwrap();
    let two_days = Duration::from_secs(48 * 3600);
    fs::OpenOptions::new().write(true).open(&src).unwrap().set_modified(SystemTime::now() - two_days).unwrap();
    let moved = discard_recording_file_in(std::slice::from_ref(&dir), &dir, &src).expect("must move");
    let age = SystemTime::now().duration_since(fs::metadata(&moved).unwrap().modified().unwrap()).unwrap_or_default();
    assert!(age < Duration::from_secs(300), "the move must not carry the old write time over");
    let (count, _) = discarded_stale_in(&dir.join("verworfen"), Duration::from_secs(24 * 3600));
    assert_eq!(count, 0, "a take discarded just now is not stale");
    assert!(moved.is_file());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn discard_or_remove_take_keeps_a_cancelled_take_restorable() {
    let dir = std::env::temp_dir().join(format!("ps-cancel-take-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let take = dir.join("rec-2026-01-01-00-00-01.mp4");
    fs::write(&take, b"video").unwrap();
    fs::write(take.with_extension("mic.wav"), b"mic").unwrap();
    discard_or_remove_take(&take, &dir);
    assert!(!take.exists(), "the take leaves the recordings folder");
    assert!(dir.join("verworfen").join("rec-2026-01-01-00-00-01.mp4").is_file(), "it waits in the holding area");
    assert!(dir.join("verworfen").join("rec-2026-01-01-00-00-01.mic.wav").is_file(), "its mic track goes with it");
    // A file the holding area refuses (no rec- name) is still removed, never left behind.
    let other = dir.join("custom.mp4");
    fs::write(&other, b"video").unwrap();
    discard_or_remove_take(&other, &dir);
    assert!(!other.exists());
    assert!(!dir.join("verworfen").join("custom.mp4").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn discard_recording_file_in_refuses_a_name_without_the_rec_prefix() {
    let dir = std::env::temp_dir().join(format!("ps-discard-prefix-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("not-a-recording.mp4");
    fs::write(&src, b"video").unwrap();
    assert!(discard_recording_file_in(std::slice::from_ref(&dir), &dir, &src).is_none());
    assert!(src.is_file(), "a refused discard must leave the file untouched");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn discard_recording_file_in_refuses_a_file_outside_the_allowed_folders() {
    let dir = std::env::temp_dir().join(format!("ps-discard-outside-{}", std::process::id()));
    let other = std::env::temp_dir().join(format!("ps-discard-other-{}", std::process::id()));
    fs::create_dir_all(&other).unwrap();
    let src = other.join("rec-somewhere-else.mp4");
    fs::write(&src, b"video").unwrap();
    assert!(discard_recording_file_in(std::slice::from_ref(&dir), &dir, &src).is_none(), "dir is not in the allowed list");
    assert!(src.is_file());
    let _ = fs::remove_dir_all(&other);
}

#[test]
fn restore_discarded_recording_moves_the_file_back_to_its_original_folder() {
    let dir = std::env::temp_dir().join(format!("ps-restore-{}", std::process::id()));
    let trash = dir.join("verworfen");
    fs::create_dir_all(&trash).unwrap();
    fs::write(trash.join("rec-x.mp4"), b"video").unwrap();
    let dir_s = dir.to_string_lossy().to_string();
    assert!(restore_discarded_recording_impl(&dir_s, "rec-x.mp4", &dir));
    assert!(dir.join("rec-x.mp4").is_file());
    assert!(!trash.join("rec-x.mp4").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn restore_discarded_recording_brings_the_key_overlay_sidecar_back_too() {
    let dir = std::env::temp_dir().join(format!("ps-restore-keys-{}", std::process::id()));
    let trash = dir.join("verworfen");
    fs::create_dir_all(&trash).unwrap();
    fs::write(trash.join("rec-x.mp4"), b"video").unwrap();
    fs::write(trash.join("rec-x.keys.json"), b"{}").unwrap();
    let dir_s = dir.to_string_lossy().to_string();
    assert!(restore_discarded_recording_impl(&dir_s, "rec-x.mp4", &dir));
    assert!(dir.join("rec-x.keys.json").is_file(), "the key-overlay sidecar must travel with its recording");
    assert!(!trash.join("rec-x.keys.json").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn restore_discarded_recording_never_overwrites_a_file_already_at_the_old_spot() {
    let dir = std::env::temp_dir().join(format!("ps-restore-collide-{}", std::process::id()));
    let trash = dir.join("verworfen");
    fs::create_dir_all(&trash).unwrap();
    fs::write(trash.join("rec-x.mp4"), b"discarded copy").unwrap();
    fs::write(dir.join("rec-x.mp4"), b"a newer recording already took this name").unwrap();
    let dir_s = dir.to_string_lossy().to_string();
    assert!(!restore_discarded_recording_impl(&dir_s, "rec-x.mp4", &dir));
    assert_eq!(fs::read(dir.join("rec-x.mp4")).unwrap(), b"a newer recording already took this name");
    assert!(trash.join("rec-x.mp4").is_file(), "the discarded copy must stay put, not vanish on a failed restore");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn delete_discarded_recording_now_removes_it_for_good() {
    let dir = std::env::temp_dir().join(format!("ps-discard-delete-now-{}", std::process::id()));
    let trash = dir.join("verworfen");
    fs::create_dir_all(&trash).unwrap();
    fs::write(trash.join("rec-x.mp4"), b"video").unwrap();
    let dir_s = dir.to_string_lossy().to_string();
    assert!(delete_discarded_recording_now_impl(&dir_s, "rec-x.mp4", &dir));
    assert!(!trash.join("rec-x.mp4").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn delete_discarded_recording_now_removes_its_key_overlay_sidecar_too() {
    let dir = std::env::temp_dir().join(format!("ps-discard-delete-keys-{}", std::process::id()));
    let trash = dir.join("verworfen");
    fs::create_dir_all(&trash).unwrap();
    fs::write(trash.join("rec-x.mp4"), b"video").unwrap();
    fs::write(trash.join("rec-x.keys.json"), b"{}").unwrap();
    let dir_s = dir.to_string_lossy().to_string();
    assert!(delete_discarded_recording_now_impl(&dir_s, "rec-x.mp4", &dir));
    assert!(!trash.join("rec-x.keys.json").exists(), "a purge for good must not leave the key-overlay sidecar behind");
    let _ = fs::remove_dir_all(&dir);
}

// A cancel after finish-and-continue used to delete an earlier
// part's video and mic audio but leave its key-overlay sidecar behind --
// the one file a "fully discarded" take would otherwise still keep.
#[cfg(windows)]
#[test]
fn remove_recording_part_files_takes_the_key_overlay_sidecar_with_it() {
    let dir = std::env::temp_dir().join(format!("ps-cancel-part-keys-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let video = dir.join("rec-part-2.mp4");
    let mic = dir.join("rec-part-2.mic.wav");
    let keys = dir.join("rec-part-2.keys.json");
    fs::write(&video, b"video").unwrap();
    fs::write(&mic, b"mic").unwrap();
    fs::write(&keys, b"{}").unwrap();
    let part = RecordingPartInfo { path: video.to_string_lossy().to_string(), mic_wav_path: Some(mic.to_string_lossy().to_string()), pending_crop: None, take: String::new() };
    remove_recording_part_files(&part, &dir);
    assert!(!video.exists());
    assert!(!mic.exists());
    assert!(!keys.exists(), "cancelling a take must not leave an earlier part's recorded keys behind");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn is_bare_filename_rejects_a_path_traversal_attempt() {
    assert!(is_bare_filename("rec-x.mp4"));
    assert!(!is_bare_filename("../rec-x.mp4"));
    assert!(!is_bare_filename("sub/rec-x.mp4"));
    assert!(!is_bare_filename(""));
}

#[test]
fn discarded_stale_in_removes_only_files_past_the_configured_age() {
    let dir = std::env::temp_dir().join(format!("ps-discarded-stale-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let old = dir.join("rec-old.mp4");
    let recent = dir.join("rec-recent.mp4");
    fs::write(&old, b"old").unwrap();
    fs::write(&recent, b"recent").unwrap();
    backdate(&old, Duration::from_secs(25 * 3600));
    let (count, bytes) = discarded_stale_in(&dir, Duration::from_secs(24 * 3600));
    assert_eq!(count, 1, "only the file past the retention window is removed");
    assert_eq!(bytes, 3);
    assert!(!old.exists());
    assert!(recent.is_file(), "a recent discard must survive this sweep");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn discarded_stale_in_removes_the_key_overlay_sidecar_alongside_an_old_discard() {
    let dir = std::env::temp_dir().join(format!("ps-discarded-stale-keys-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let old = dir.join("rec-old.mp4");
    let old_keys = dir.join("rec-old.keys.json");
    fs::write(&old, b"old").unwrap();
    fs::write(&old_keys, b"{}").unwrap();
    backdate(&old, Duration::from_secs(25 * 3600));
    let (count, _bytes) = discarded_stale_in(&dir, Duration::from_secs(24 * 3600));
    assert_eq!(count, 1);
    assert!(!old_keys.exists(), "the key-overlay sidecar of a purged discard must not be left orphaned");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn video_folder_cleanup_preview_and_cleanup_agree_and_only_touch_stale_video_files() {
    let dir = std::env::temp_dir().join(format!("ps-video-folder-cleanup-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let stale = dir.join("rec-old-recording.mp4");
    let fresh = dir.join("rec-new-recording.mp4");
    let unrelated = dir.join("readme.txt");
    fs::write(&stale, b"old").unwrap();
    fs::write(&fresh, b"new").unwrap();
    fs::write(&unrelated, b"not a video").unwrap();
    backdate(&stale, Duration::from_secs(40 * 24 * 3600));
    backdate(&unrelated, Duration::from_secs(40 * 24 * 3600));

    let dir_s = dir.to_string_lossy().to_string();
    let preview = video_folder_cleanup_preview_impl(&dir_s, 30, &dir);
    assert_eq!(preview.len(), 1, "only the stale video file is older than 30 days");
    assert_eq!(preview[0].name, "rec-old-recording.mp4");
    assert_eq!(preview[0].size, 3);

    let deleted = video_folder_cleanup_impl(&dir_s, 30, &[preview[0].name.clone()], &dir);
    assert_eq!(deleted, 1, "cleanup must delete exactly what the preview listed");
    assert!(!stale.exists(), "the stale video must be gone");
    assert!(fresh.exists(), "a fresh video must survive");
    assert!(unrelated.exists(), "a non-video file must never be deleted, however old");
    let _ = fs::remove_dir_all(&dir);
}

// Finding 3 (security pass 348): a stale file with a matching extension but
// no "rec-" stem (some other app's video the user's chosen folder already
// had in it) must survive the cleanup that only ever meant to sweep this
// app's own recordings.
#[test]
fn video_folder_cleanup_never_touches_a_stale_file_without_the_rec_prefix() {
    let dir = std::env::temp_dir().join(format!("ps-video-folder-cleanup-noprefix-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let foreign = dir.join("someone-elses-video.mp4");
    fs::write(&foreign, b"not ours").unwrap();
    backdate(&foreign, Duration::from_secs(40 * 24 * 3600));

    let dir_s = dir.to_string_lossy().to_string();
    assert!(video_folder_cleanup_preview_impl(&dir_s, 30, &dir).is_empty(), "a non-rec- file must never be previewed for cleanup");
    assert_eq!(video_folder_cleanup_impl(&dir_s, 30, &["someone-elses-video.mp4".to_string()], &dir), 0, "a non-rec- file must never be deleted by cleanup");
    assert!(foreign.is_file(), "the foreign video must survive untouched");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn video_folder_cleanup_deletes_only_the_listed_names_that_are_still_stale() {
    let dir = std::env::temp_dir().join(format!("ps-video-folder-cleanup-listed-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let listed = dir.join("rec-listed.mp4");
    let unlisted = dir.join("rec-crossed-later.mp4");
    let fresh = dir.join("rec-fresh.mp4");
    for f in [&listed, &unlisted, &fresh] {
        fs::write(f, b"x").unwrap();
    }
    backdate(&listed, Duration::from_secs(40 * 24 * 3600));
    backdate(&unlisted, Duration::from_secs(40 * 24 * 3600));
    let dir_s = dir.to_string_lossy().to_string();
    let names = vec![
        "rec-listed.mp4".to_string(),
        "rec-fresh.mp4".to_string(),
        "..\\rec-outside.mp4".to_string(),
        "sub/rec-x.mp4".to_string(),
    ];
    assert_eq!(video_folder_cleanup_impl(&dir_s, 30, &names, &dir), 1);
    assert!(!listed.exists(), "the listed stale file goes");
    assert!(unlisted.exists(), "a stale file that was not on the confirmed list stays");
    assert!(fresh.exists(), "a listed file that is no longer stale stays");
    assert_eq!(video_folder_cleanup_impl(&dir_s, 30, &[], &dir), 0, "an empty list deletes nothing");
    assert!(unlisted.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn video_folder_cleanup_refuses_a_dir_that_is_not_the_configured_recording_folder() {
    let configured = std::env::temp_dir().join(format!("ps-video-folder-configured-{}", std::process::id()));
    let foreign = std::env::temp_dir().join(format!("ps-video-folder-foreign-{}", std::process::id()));
    fs::create_dir_all(&configured).unwrap();
    fs::create_dir_all(&foreign).unwrap();
    let victim = foreign.join("not-a-recording.mp4");
    fs::write(&victim, b"old").unwrap();
    backdate(&victim, Duration::from_secs(40 * 24 * 3600));
    let foreign_s = foreign.to_string_lossy().to_string();

    assert!(video_folder_cleanup_preview_impl(&foreign_s, 30, &configured).is_empty(), "a foreign folder must never be previewed");
    assert_eq!(video_folder_cleanup_impl(&foreign_s, 30, &["not-a-recording.mp4".to_string()], &configured), 0, "a foreign folder must never be cleaned");
    assert!(victim.is_file(), "the file in the foreign folder must survive untouched");
    assert_eq!(video_folder_stats_impl(&foreign_s, &configured), (0, 0), "stats for a foreign folder must read as empty");

    let _ = fs::remove_dir_all(&configured);
    let _ = fs::remove_dir_all(&foreign);
}

#[test]
fn discarded_recording_commands_refuse_a_dir_that_is_not_the_configured_recording_folder() {
    let configured = std::env::temp_dir().join(format!("ps-discard-configured-{}", std::process::id()));
    let foreign = std::env::temp_dir().join(format!("ps-discard-foreign-{}", std::process::id()));
    let foreign_trash = foreign.join("verworfen");
    fs::create_dir_all(&configured).unwrap();
    fs::create_dir_all(&foreign_trash).unwrap();
    fs::write(foreign_trash.join("rec-x.mp4"), b"video").unwrap();
    let foreign_s = foreign.to_string_lossy().to_string();

    assert!(list_discarded_recordings_impl(&foreign_s, &configured).is_empty(), "a foreign folder's trash must never be listed");
    assert!(!restore_discarded_recording_impl(&foreign_s, "rec-x.mp4", &configured), "a foreign folder must never be restored from");
    assert!(!delete_discarded_recording_now_impl(&foreign_s, "rec-x.mp4", &configured), "a foreign folder must never be deleted from");
    assert!(foreign_trash.join("rec-x.mp4").is_file(), "the file in the foreign folder must survive untouched");

    let _ = fs::remove_dir_all(&configured);
    let _ = fs::remove_dir_all(&foreign);
}

#[test]
fn attachments_bytes_skips_a_network_path_on_text_but_keeps_one_inside_an_own_share() {
    let dir = std::env::temp_dir().join(format!("ps-storage-attach-net-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let f = dir.join("local.pdf");
    fs::write(&f, b"123").unwrap();
    let paths = vec![r"\\host\share\spec.pdf".to_string(), f.to_string_lossy().to_string()];
    assert_eq!(attachments_bytes(&paths, &[]), (1, 3), "the share path adds nothing and is never stat-ed");
    let share = vec![PathBuf::from(r"\\nas\data")];
    let own = vec![r"\\nas\data\files\a.pdf".to_string()];
    assert_eq!(attachments_bytes(&own, &share), (0, 0), "inside the own share it is measured (missing here, so zero)");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_storage_commands_measure_off_the_async_worker_and_gate_the_folder_open() {
    let src = include_str!("../stats.rs").replace("\r\n", "\n");
    let sb = &src[src.find("pub(crate) async fn storage_breakdown").unwrap()..];
    assert!(sb[..sb.find("\n}\n").unwrap()].contains("spawn_blocking"));
    let ro = &src[src.find("pub(crate) async fn retention_overview").unwrap()..];
    assert!(ro[..ro.find("\n}\n").unwrap()].contains("spawn_blocking"));
    let of = &src[src.find("pub(crate) fn open_storage_folder").unwrap()..];
    assert!(of[..of.find("open_explorer_at").unwrap()].contains("is_foreign_network_path"));
}

// Every discard lands in the trash of the configured recording folder, whichever allowed folder
// the take sat in, and a name already in the trash is never overwritten.
#[test]
fn every_discard_goes_into_the_recording_folders_trash() {
    let root = std::env::temp_dir().join(format!("ps-discard-one-trash-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let configured = root.join("videos");
    let staging = root.join("data").join("recordings");
    fs::create_dir_all(&configured).unwrap();
    fs::create_dir_all(&staging).unwrap();
    let allowed = [staging.clone(), configured.clone()];
    let from_staging = staging.join("rec-a.mp4");
    let from_videos = configured.join("rec-a.mp4");
    fs::write(&from_staging, b"staged").unwrap();
    fs::write(&from_videos, b"saved").unwrap();
    fs::write(staging.join("rec-a.mic.wav"), b"mic").unwrap();

    let first = discard_recording_file_in(&allowed, &configured, &from_staging).expect("staged take moves");
    let second = discard_recording_file_in(&allowed, &configured, &from_videos).expect("saved take moves");
    let trash = configured.join("verworfen");
    assert_eq!(first.parent().unwrap().canonicalize().unwrap(), trash.canonicalize().unwrap());
    assert_eq!(second.parent().unwrap().canonicalize().unwrap(), trash.canonicalize().unwrap());
    assert_ne!(first, second, "the same name from two folders gets a free name");
    assert_eq!(fs::read(&first).unwrap(), b"staged");
    assert_eq!(fs::read(&second).unwrap(), b"saved");
    assert!(trash.join("rec-a.mic.wav").is_file(), "the sidecar follows the video");
    assert!(!staging.join("verworfen").exists(), "no second trash is created next to the staging folder");
    let _ = fs::remove_dir_all(&root);
}

// List, restore and delete-for-good read the one trash; a name with a path or another folder is
// refused.
#[test]
fn the_trash_is_listed_restored_and_deleted_from_the_recording_folder_only() {
    let root = std::env::temp_dir().join(format!("ps-discard-one-list-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let configured = root.join("videos");
    let trash = configured.join("verworfen");
    fs::create_dir_all(&trash).unwrap();
    fs::write(trash.join("rec-a.mp4"), b"a").unwrap();
    fs::write(trash.join("rec-b.mp4"), b"bb").unwrap();
    fs::write(trash.join("rec-b.keys.json"), b"{}").unwrap();
    let dir_s = configured.to_string_lossy().to_string();

    let mut names: Vec<String> = list_discarded_recordings_impl(&dir_s, &configured).into_iter().map(|f| f.name).collect();
    names.sort();
    assert_eq!(names, vec!["rec-a.mp4".to_string(), "rec-b.mp4".to_string()]);

    fs::write(configured.join("rec-b.mp4"), b"taken").unwrap();
    assert!(!restore_discarded_recording_impl(&dir_s, "rec-b.mp4", &configured), "an existing recording is never overwritten");
    assert!(restore_discarded_recording_impl(&dir_s, "rec-a.mp4", &configured));
    assert_eq!(fs::read(configured.join("rec-a.mp4")).unwrap(), b"a");
    assert!(!restore_discarded_recording_impl(&dir_s, "../x.mp4", &configured), "bare filenames only");
    assert!(!delete_discarded_recording_now_impl(&dir_s, "../videos/rec-b.mp4", &configured), "bare filenames only");

    assert!(delete_discarded_recording_now_impl(&dir_s, "rec-b.mp4", &configured));
    assert!(!trash.join("rec-b.mp4").exists());
    assert!(!trash.join("rec-b.keys.json").exists(), "the sidecar goes with its video");
    assert_eq!(fs::read(configured.join("rec-b.mp4")).unwrap(), b"taken", "the saved take is untouched");
    let _ = fs::remove_dir_all(&root);
}

// Startup: what an older build left in <data>/recordings/verworfen joins the one trash, keeps its
// discard time, never replaces a same-named file, and the old folder goes once empty.
#[test]
fn staging_trash_moves_into_the_recording_trash_once() {
    let root = std::env::temp_dir().join(format!("ps-discard-migrate-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let configured = root.join("videos");
    let staging = root.join("data").join("recordings");
    let old = staging.join("verworfen");
    let trash = configured.join("verworfen");
    fs::create_dir_all(&old).unwrap();
    fs::create_dir_all(&trash).unwrap();
    fs::write(trash.join("rec-a.mp4"), b"own").unwrap();
    fs::write(old.join("rec-a.mp4"), b"staged").unwrap();
    fs::write(old.join("rec-a.mic.wav"), b"mic").unwrap();
    fs::write(old.join("rec-b.mp4"), b"staged-b").unwrap();
    let when = SystemTime::now() - Duration::from_secs(10 * 3600);
    fs::OpenOptions::new().write(true).open(old.join("rec-b.mp4")).unwrap().set_modified(when).unwrap();

    assert_eq!(migrate_staging_discards(&staging, &configured), 2);
    assert_eq!(fs::read(trash.join("rec-a.mp4")).unwrap(), b"own", "a same-named file is never replaced");
    assert_eq!(fs::read(trash.join("rec-a (2).mp4")).unwrap(), b"staged");
    assert!(trash.join("rec-a (2).mic.wav").is_file(), "the sidecar follows under the new name");
    assert_eq!(fs::read(trash.join("rec-b.mp4")).unwrap(), b"staged-b");
    let kept = fs::metadata(trash.join("rec-b.mp4")).unwrap().modified().unwrap();
    let off = if kept > when { kept.duration_since(when) } else { when.duration_since(kept) }.unwrap();
    assert!(off < Duration::from_secs(5), "the discard time survives the move");
    assert!(!old.exists(), "the emptied staging trash is removed");
    assert_eq!(migrate_staging_discards(&staging, &configured), 0, "a second run has nothing to do");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn staging_trash_is_left_alone_when_it_is_the_recording_trash() {
    let root = std::env::temp_dir().join(format!("ps-discard-migrate-same-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let trash = root.join("verworfen");
    fs::create_dir_all(&trash).unwrap();
    fs::write(trash.join("rec-a.mp4"), b"x").unwrap();
    assert_eq!(migrate_staging_discards(&root, &root), 0);
    assert!(trash.join("rec-a.mp4").is_file());
    let _ = fs::remove_dir_all(&root);
}
