use super::*;

// ---------- security pass: picker-capability grants (set_*_dir gate) ----------

#[test]
fn folder_picker_title_rejects_an_unknown_purpose() {
    assert_eq!(folder_picker_title("exportVideoTypo", "en"), None);
    assert_eq!(folder_picker_title("", "en"), None);
    assert_eq!(folder_picker_title("data", "en"), Some("Choose the data folder"));
}

#[test]
fn folder_picker_title_maps_every_known_purpose_by_language() {
    assert_eq!(folder_picker_title("screenshot", "en"), Some("Choose the screenshot folder"));
    assert_eq!(folder_picker_title("screenshot", "de"), Some("Screenshot-Ordner wählen"));
    assert_eq!(folder_picker_title("videoExport", "en"), Some("Choose the video export folder"));
    assert_eq!(folder_picker_title("videoExport", "de"), Some("Exportordner für Videos wählen"));
    assert_eq!(folder_picker_title("recording", "en"), Some("Choose the recording folder"));
    assert_eq!(folder_picker_title("recording", "de"), Some("Aufnahmeordner wählen"));
    assert_eq!(folder_picker_title("sync", "en"), Some("Choose the sync folder"));
    assert_eq!(folder_picker_title("sync", "de"), Some("Sync-Ordner wählen"));
    assert_eq!(folder_picker_title("data", "en"), Some("Choose the data folder"));
    assert_eq!(folder_picker_title("data", "de"), Some("Datenordner wählen"));
    // Any other UI language falls back to English, same as the rest of
    // the app's backend-side strings.
    assert_eq!(folder_picker_title("sync", "ko"), Some("Choose the sync folder"));
    assert_eq!(folder_picker_title("sync", "fr"), Some("Choisir le dossier de synchronisation"));
}

#[test]
fn accept_dir_setting_rejects_a_path_that_was_never_picked() {
    let dir = std::env::temp_dir().join(format!("ps-grant-unpicked-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let dir_s = dir.to_string_lossy().to_string();
    let default = std::env::temp_dir().join(format!("ps-grant-unpicked-default-{}", std::process::id()));
    let err = accept_dir_setting(&dir_s, &default, "screenshot").expect_err("a dir the picker never returned must be refused");
    assert_eq!(err, "dir-not-picked");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn accept_dir_setting_accepts_a_granted_dir_exactly_once() {
    let dir = std::env::temp_dir().join(format!("ps-grant-once-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let dir_s = dir.to_string_lossy().to_string();
    let default = std::env::temp_dir().join(format!("ps-grant-once-default-{}", std::process::id()));
    grant_picked_dir(&dir, "screenshot");
    assert_eq!(accept_dir_setting(&dir_s, &default, "screenshot").unwrap(), dir_s, "the just-picked dir must be accepted");
    let err = accept_dir_setting(&dir_s, &default, "screenshot").expect_err("the same grant must not be usable twice");
    assert_eq!(err, "dir-not-picked");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn accept_dir_setting_rejects_a_grant_picked_for_a_different_purpose() {
    let dir = std::env::temp_dir().join(format!("ps-grant-wrong-purpose-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let dir_s = dir.to_string_lossy().to_string();
    let default = std::env::temp_dir().join(format!("ps-grant-wrong-purpose-default-{}", std::process::id()));
    grant_picked_dir(&dir, "sync");
    let err = accept_dir_setting(&dir_s, &default, "recording")
        .expect_err("a grant picked for one setting must not authorize a different one");
    assert_eq!(err, "dir-not-picked");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn accept_dir_setting_treats_empty_and_the_built_in_default_as_a_reset() {
    let default = std::env::temp_dir().join(format!("ps-grant-default-{}", std::process::id()));
    assert_eq!(accept_dir_setting("", &default, "screenshot").unwrap(), "", "empty must reset without needing a grant");
    assert_eq!(
        accept_dir_setting(&default.to_string_lossy(), &default, "screenshot").unwrap(),
        "",
        "the feature's own built-in default must reset without needing a grant"
    );
}

// ---------- security pass: recording-source ownership (convert/save/copy) ----------

#[test]
fn is_own_recording_source_accepts_a_rec_file_inside_an_allowed_folder() {
    let dir = std::env::temp_dir().join(format!("ps-recsrc-own-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("rec-2026-01-01-00-00-00.mp4");
    fs::write(&src, b"video").unwrap();
    assert!(is_own_recording_source(std::slice::from_ref(&dir), &src));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn is_own_recording_source_refuses_a_foreign_file_outside_the_allowed_folders() {
    let dir = std::env::temp_dir().join(format!("ps-recsrc-in-{}", std::process::id()));
    let other = std::env::temp_dir().join(format!("ps-recsrc-out-{}", std::process::id()));
    fs::create_dir_all(&other).unwrap();
    let src = other.join("rec-elsewhere.mp4");
    fs::write(&src, b"video").unwrap();
    assert!(!is_own_recording_source(&[dir], &src), "the folder is not one this app writes recordings into");
    let _ = fs::remove_dir_all(&other);
}

#[test]
fn is_own_recording_source_refuses_a_file_without_the_rec_prefix_even_inside_an_allowed_folder() {
    let dir = std::env::temp_dir().join(format!("ps-recsrc-noprefix-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("not-a-recording.mp4");
    fs::write(&src, b"video").unwrap();
    assert!(!is_own_recording_source(std::slice::from_ref(&dir), &src), "a made-up name must not pass as proof");
    let _ = fs::remove_dir_all(&dir);
}

// ---------- security pass: bounded export-output set (save_recording_as) ----------

#[test]
fn is_known_export_output_accepts_only_a_path_export_video_actually_wrote() {
    let dir = std::env::temp_dir().join(format!("ps-exportout-known-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let exported = dir.join("clip-edit.mp4");
    fs::write(&exported, b"video").unwrap();
    let untouched = dir.join("clip-not-exported.mp4");
    fs::write(&untouched, b"video").unwrap();
    assert!(!is_known_export_output(&exported), "not remembered yet, must not pass");
    remember_export_output(&exported);
    assert!(is_known_export_output(&exported), "a file export_video actually produced must be recognized");
    assert!(!is_known_export_output(&untouched), "a neighbour file never exported must stay refused");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_moved_export_output_stays_known_at_its_new_place() {
    let dir = std::env::temp_dir().join(format!("ps-exportout-move-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let x = dir.join("clip-edit.mp4");
    let y = dir.join("moved.mp4");
    let z = dir.join("moved-again.mp4");
    let other = dir.join("other.mp4");
    fs::write(&x, b"video").unwrap();
    fs::write(&other, b"video").unwrap();
    remember_export_output(&x);
    move_tracked_export_output(&x, &y).unwrap();
    assert!(is_known_export_output(&y), "the moved file must still count as an export output");
    move_tracked_export_output(&y, &z).unwrap();
    assert!(is_known_export_output(&z), "a second move must keep the proof too");
    move_tracked_export_output(&other, &dir.join("other-moved.mp4")).unwrap();
    assert!(!is_known_export_output(&dir.join("other-moved.mp4")), "a file that was never an export stays unknown");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_output_to_remember_records_the_written_sibling_not_the_requested_dst() {
    let dir = std::env::temp_dir().join(format!("ps-exportout-sibling-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let requested = dir.join("clip-edit.mp4");
    fs::write(&requested, b"pre-existing file the export must not overwrite").unwrap();
    // The same reservation export_video_blocking makes once it finds the
    // requested name already taken, standing in for the file ffmpeg
    // actually wrote for this test.
    let sibling = reserve_unique_dest_path(&dir, "clip-edit", "mp4").unwrap();
    fs::write(&sibling, b"the file ffmpeg actually produced").unwrap();
    let result: Result<String, String> = Ok(sibling.to_string_lossy().to_string());
    if let Some(actual) = export_output_to_remember(&result) {
        remember_export_output(&actual);
    }
    assert!(!is_known_export_output(&requested), "the pre-existing requested path was never written by this export");
    assert!(is_known_export_output(&sibling), "the sibling ffmpeg actually wrote must be recognized");
    let _ = fs::remove_dir_all(&dir);
}

// ---------- export finalization: atomic name reservation ----------

#[test]
fn reserve_unique_dest_path_skips_to_the_next_free_name_and_claims_it() {
    let dir = std::env::temp_dir().join(format!("ps-reserve-basic-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let taken = dir.join("clip-edit.mp4");
    fs::write(&taken, b"already exported once").unwrap();
    let reserved = reserve_unique_dest_path(&dir, "clip-edit", "mp4").unwrap();
    assert_eq!(reserved, dir.join("clip-edit (2).mp4"));
    // The name is claimed, not just picked: it exists the instant the
    // call returns, before any caller has written or renamed into it.
    assert!(reserved.is_file());
    assert_eq!(fs::read(&taken).unwrap(), b"already exported once", "the original file must be untouched");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn reserve_unique_dest_path_never_replaces_a_file_that_wins_the_race() {
    let dir = std::env::temp_dir().join(format!("ps-reserve-race-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    // Stands in for another export (or another app) claiming the first
    // candidate name in the gap a plain exists() check
    // could not see: reserve_unique_dest_path must fail that name
    // outright and move on rather than overwrite it later.
    let rival = dir.join("clip-edit.mp4");
    fs::write(&rival, b"a different export wrote this first").unwrap();
    let reserved = reserve_unique_dest_path(&dir, "clip-edit", "mp4").unwrap();
    assert_ne!(reserved, rival, "the name already taken by another writer must never be reused");
    assert_eq!(fs::read(&rival).unwrap(), b"a different export wrote this first", "the rival's file must survive untouched");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn place_in_dir_keeps_both_files_and_leaves_no_placeholder_on_failure() {
    let root = std::env::temp_dir().join(format!("ps-place-in-dir-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let dest_dir = root.join("dest");
    let (a_dir, b_dir) = (root.join("a"), root.join("b"));
    fs::create_dir_all(&a_dir).unwrap();
    fs::create_dir_all(&b_dir).unwrap();
    let (a, b) = (a_dir.join("rec.mp4"), b_dir.join("rec.mp4"));
    fs::write(&a, b"first").unwrap();
    fs::write(&b, b"second").unwrap();
    let first = place_in_dir(&a, &dest_dir).unwrap();
    let second = place_in_dir(&b, &dest_dir).unwrap();
    assert_ne!(first, second);
    assert_eq!(fs::read(&first).unwrap(), b"first");
    assert_eq!(fs::read(&second).unwrap(), b"second");
    // A source that is gone: the move fails and no empty placeholder stays behind.
    let before = fs::read_dir(&dest_dir).unwrap().count();
    assert!(place_in_dir(&a_dir.join("missing.mp4"), &dest_dir).is_err());
    assert_eq!(fs::read_dir(&dest_dir).unwrap().count(), before);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn is_own_mic_sidecar_accepts_only_the_matching_videos_own_sidecar() {
    let video = PathBuf::from("C:/recs/rec-2026-01-01-00-00-00.mp4");
    let own_sidecar = PathBuf::from("C:/recs/rec-2026-01-01-00-00-00.mic.wav");
    assert!(is_own_mic_sidecar(&video, &own_sidecar));
}

#[test]
fn is_own_mic_sidecar_refuses_an_unrelated_sidecar_in_the_same_folder() {
    let video = PathBuf::from("C:/recs/rec-2026-01-01-00-00-00.mp4");
    let foreign_sidecar = PathBuf::from("C:/recs/rec-someone-elses-take.mic.wav");
    assert!(!is_own_mic_sidecar(&video, &foreign_sidecar), "a sidecar for a different recording must not pass");
}

#[test]
#[cfg(windows)]
fn copy_keys_sidecar_alongside_brings_the_sidecar_to_the_open_editor_copy() {
    let dir = std::env::temp_dir().join(format!("ps-openedit-keys-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("rec-x.mp4");
    let dest = dir.join("rec-x-copy.mp4");
    fs::write(&src, b"video").unwrap();
    fs::write(sidecar_path(&src, KEYS_SIDECAR_EXT), br#"{"events":[],"gaps":[]}"#).unwrap();
    copy_keys_sidecar_alongside(&src, &dest);
    assert!(sidecar_path(&dest, KEYS_SIDECAR_EXT).is_file(), "open_file_in_editor's copy must bring the key-overlay sidecar with it");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
#[cfg(windows)]
fn copy_keys_sidecar_alongside_skips_a_sidecar_that_does_not_parse() {
    let dir = std::env::temp_dir().join(format!("ps-openedit-keys-bad-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("rec-x.mp4");
    let dest = dir.join("rec-x-copy.mp4");
    fs::write(&src, b"video").unwrap();
    fs::write(sidecar_path(&src, KEYS_SIDECAR_EXT), b"not json at all").unwrap();
    copy_keys_sidecar_alongside(&src, &dest);
    assert!(!sidecar_path(&dest, KEYS_SIDECAR_EXT).exists(), "a sidecar that is not the expected shape must never be carried along");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
#[cfg(windows)]
fn copy_keys_sidecar_alongside_skips_a_sidecar_past_the_size_ceiling() {
    let dir = std::env::temp_dir().join(format!("ps-openedit-keys-huge-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("rec-x.mp4");
    let dest = dir.join("rec-x-copy.mp4");
    fs::write(&src, b"video").unwrap();
    // Well past KEY_SIDECAR_MAX_COPY_BYTES, and never actually parsed --
    // the size check must turn it away before the file is even read.
    let oversized = vec![b' '; (KEY_SIDECAR_MAX_COPY_BYTES + 1) as usize];
    fs::write(sidecar_path(&src, KEYS_SIDECAR_EXT), &oversized).unwrap();
    copy_keys_sidecar_alongside(&src, &dest);
    assert!(!sidecar_path(&dest, KEYS_SIDECAR_EXT).exists(), "an oversized sidecar must never be carried along");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
#[cfg(windows)]
fn copy_keys_sidecar_alongside_is_a_no_op_when_the_source_never_captured_keys() {
    let dir = std::env::temp_dir().join(format!("ps-openedit-nokeys-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("rec-x.mp4");
    let dest = dir.join("rec-x-copy.mp4");
    fs::write(&src, b"video").unwrap();
    copy_keys_sidecar_alongside(&src, &dest);
    assert!(!sidecar_path(&dest, KEYS_SIDECAR_EXT).exists(), "no sidecar to begin with must not conjure one for the copy");
    let _ = fs::remove_dir_all(&dir);
}
