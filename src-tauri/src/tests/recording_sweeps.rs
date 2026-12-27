use super::*;

// Reusing a zoomed-in filmstrip's cache for a zoomed-out request served
// thumbnails spaced for the WRONG count, silently covering only part of the
// clip: count must be part of the cache key, same as path and mtime.
#[test]
fn filmstrip_cache_dir_keys_on_requested_count_too() {
    let dir = std::env::temp_dir();
    let src = dir.join(format!("ps-filmstrip-key-test-{}.mp4", std::process::id()));
    fs::write(&src, b"x").unwrap();
    let a = filmstrip_cache_dir(&src, 12).unwrap();
    let b = filmstrip_cache_dir(&src, 40).unwrap();
    assert_ne!(a, b, "different requested counts must not collide on the same cache dir");
    assert_eq!(filmstrip_cache_dir(&src, 12).unwrap(), a, "the same (path, mtime, count) must be stable");
    let _ = fs::remove_file(&src);
}

// filmstrip_cache_dir's own comment used to claim an existing sweep
// already covered this folder: it never actually recursed into it, so a
// cache entry for a since-deleted/renamed/re-encoded recording sat forever.
#[test]
fn sweep_stale_temp_files_also_reclaims_stale_filmstrip_cache_dirs() {
    let dir = scratch_dir("sweeptest", "filmstrip");
    let pid = std::process::id();
    let thumb_root = dir.join(brand::TEMP_DIR).join("video-thumbs");
    let stale_entry = thumb_root.join(format!("stale-{pid}"));
    let fresh_entry = thumb_root.join(format!("fresh-{pid}"));
    fs::create_dir_all(&stale_entry).unwrap();
    fs::write(stale_entry.join("thumb-0000.jpg"), b"jpeg").unwrap();
    fs::create_dir_all(&fresh_entry).unwrap();
    fs::write(fresh_entry.join("thumb-0000.jpg"), b"jpeg").unwrap();
    backdate(&stale_entry, STALE_TEMP_FILE_AGE + Duration::from_secs(60));

    sweep_stale_temp_files_in(&dir);

    assert!(!stale_entry.exists(), "an old, unrevisited filmstrip cache dir must be swept");
    assert!(fresh_entry.exists(), "a recently-touched filmstrip cache dir must survive");
    let _ = fs::remove_dir_all(&dir);
}

// A recording nobody decided on (attach/save/discard) yet, old enough that
// it can only be a crash/abnormal-exit leftover, is swept; one still fresh
// (the post-capture menu could genuinely still be open) and one a prompt
// already references (storeFiles off, so file_path points straight into
// this folder) both survive.
#[test]
fn sweep_stale_recordings_removes_only_old_unreferenced_files() {
    let dir = std::env::temp_dir().join(format!("ps-test-rec-sweep-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let abandoned = dir.join("rec-2026-09-04_09-00-00.mp4");
    let fresh = dir.join("rec-2026-09-04_09-30-00.mp4");
    let referenced = dir.join("rec-2026-09-04_08-00-00.mp4");
    fs::write(&abandoned, b"video").unwrap();
    fs::write(&fresh, b"video").unwrap();
    fs::write(&referenced, b"video").unwrap();
    backdate(&abandoned, STALE_TEMP_FILE_AGE + Duration::from_secs(60));
    backdate(&referenced, STALE_TEMP_FILE_AGE + Duration::from_secs(60));

    let mut wanted = std::collections::HashSet::new();
    wanted.insert(referenced.to_string_lossy().replace('/', "\\").to_lowercase());
    sweep_stale_recordings_in(&dir, &wanted, &[], Duration::from_secs(300), None);

    assert!(!abandoned.exists(), "an old, unreferenced recording must be swept");
    assert!(fresh.exists(), "a fresh recording (menu possibly still open) must survive");
    assert!(referenced.exists(), "a recording a prompt still references must survive however old");

    let _ = fs::remove_dir_all(&dir);
}

// recordingRetentionDays at 0 (None, keep forever) lets a kept but
// unreferenced recording age well past STALE_TEMP_FILE_AGE untouched --
// once a caller passes a retention window, an unreferenced file past it is
// swept even though it is nowhere near that fixed constant, and a
// REFERENCED file survives regardless of how far past the window it is.
#[test]
fn sweep_stale_recordings_in_retention_age_only_removes_unreferenced_files_past_it() {
    let dir = std::env::temp_dir().join(format!("ps-test-rec-retention-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let old_unreferenced = dir.join("rec-2026-09-04_07-00-00.mp4");
    let old_referenced = dir.join("rec-2026-09-04_07-30-00.mp4");
    let young_unreferenced = dir.join("rec-2026-09-04_07-45-00.mp4");
    fs::write(&old_unreferenced, b"video").unwrap();
    fs::write(&old_referenced, b"video").unwrap();
    fs::write(&young_unreferenced, b"video").unwrap();
    // Both ages stay well under STALE_TEMP_FILE_AGE (one hour), and the
    // broken-file grace below is a day: none of these three plain (not a
    // real mp4) files can be swept for any reason other than retention,
    // which is exactly what this test means to isolate.
    backdate(&old_unreferenced, Duration::from_secs(45 * 60));
    backdate(&old_referenced, Duration::from_secs(45 * 60));
    backdate(&young_unreferenced, Duration::from_secs(10 * 60));

    let mut referenced = std::collections::HashSet::new();
    referenced.insert(old_referenced.to_string_lossy().replace('/', "\\").to_lowercase());

    // Off (None): nothing here is anywhere near STALE_TEMP_FILE_AGE or the
    // broken-file grace, so all three survive.
    let (count_off, _) = sweep_stale_recordings_in(&dir, &referenced, &[], Duration::from_secs(86_400), None);
    assert_eq!(count_off, 0, "retention off must not remove anything by age alone");
    assert!(old_unreferenced.exists());

    // On, at thirty minutes: only the old, unreferenced file is past it.
    let (count_on, bytes_on) =
        sweep_stale_recordings_in(&dir, &referenced, &[], Duration::from_secs(86_400), Some(Duration::from_secs(30 * 60)));
    assert_eq!(count_on, 1);
    assert!(bytes_on > 0);
    assert!(!old_unreferenced.exists(), "an old, unreferenced recording past the retention window must be swept");
    assert!(old_referenced.exists(), "a recording a prompt still references must survive however old");
    assert!(young_unreferenced.exists(), "a recording under the retention window must survive");

    let _ = fs::remove_dir_all(&dir);
}

// The box parser against a valid file, a truncated (crash) one, and a
// non-mp4: exactly the three cases that matter for detection.
#[test]
fn mp4_has_moov_detects_present_and_missing_atom() {
    let dir = std::env::temp_dir().join(format!("ps-test-moov-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let mut valid = Vec::new();
    valid.extend_from_slice(&16u32.to_be_bytes());
    valid.extend_from_slice(b"ftyp");
    valid.extend_from_slice(&[0u8; 8]);
    valid.extend_from_slice(&8u32.to_be_bytes());
    valid.extend_from_slice(b"moov");
    let valid_path = dir.join("valid.mp4");
    fs::write(&valid_path, &valid).unwrap();
    assert!(mp4_has_moov(&valid_path), "a moov box present at the top level must be found");

    let mut truncated = Vec::new();
    truncated.extend_from_slice(&16u32.to_be_bytes());
    truncated.extend_from_slice(b"ftyp");
    truncated.extend_from_slice(&[0u8; 8]);
    truncated.extend_from_slice(&8u32.to_be_bytes());
    truncated.extend_from_slice(b"mdat");
    let truncated_path = dir.join("truncated.mp4");
    fs::write(&truncated_path, &truncated).unwrap();
    assert!(!mp4_has_moov(&truncated_path), "a crash leftover with no moov must be reported as such");

    let garbage_path = dir.join("not-a-video.txt");
    fs::write(&garbage_path, b"just plain text, no box structure at all here").unwrap();
    assert!(!mp4_has_moov(&garbage_path), "non-box-shaped bytes must not be mistaken for a moov box");

    // The header claims a large moov box, but the file ends right
    // after the header itself: a crash mid-write, not a healthy file.
    let mut cut_short = Vec::new();
    cut_short.extend_from_slice(&16u32.to_be_bytes());
    cut_short.extend_from_slice(b"ftyp");
    cut_short.extend_from_slice(&[0u8; 8]);
    cut_short.extend_from_slice(&5000u32.to_be_bytes());
    cut_short.extend_from_slice(b"moov");
    let cut_short_path = dir.join("cut-short.mp4");
    fs::write(&cut_short_path, &cut_short).unwrap();
    assert!(!mp4_has_moov(&cut_short_path), "a moov header whose declared size overruns the file must be reported as broken");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn recording_is_broken_only_flags_moov_less_mp4() {
    let dir = std::env::temp_dir().join(format!("ps-test-broken-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let mut valid = Vec::new();
    valid.extend_from_slice(&8u32.to_be_bytes());
    valid.extend_from_slice(b"moov");
    let mp4_ok = dir.join("ok.mp4");
    fs::write(&mp4_ok, &valid).unwrap();
    assert!(!recording_is_broken(&mp4_ok), "an mp4 with a moov box is not broken");

    let mp4_broken = dir.join("broken.mp4");
    fs::write(&mp4_broken, b"not a real box structure").unwrap();
    assert!(recording_is_broken(&mp4_broken), "an mp4 with no moov box is broken");

    let other = dir.join("clip.webm");
    fs::write(&other, b"not a real box structure").unwrap();
    assert!(!recording_is_broken(&other), "only mp4 is judged by the moov check");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rec_wav_writer_roundtrips_a_valid_header_and_sample_data() {
    let dir = std::env::temp_dir().join(format!("ps-test-wav-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("mic.wav");

    let mut w = RecWavWriter::create(&path, 48_000, 2).expect("create");
    let samples: Vec<i16> = vec![1, -1, 100, -100];
    w.write_samples(&samples).expect("write");
    w.write_samples(&[42]).expect("write more");
    w.finish().expect("finish");

    let bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[12..16], b"JUNK", "room for the 64-bit size table");
    assert_eq!(u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]), 28);
    assert_eq!(&bytes[48..52], b"fmt ");
    assert_eq!(u16::from_le_bytes([bytes[56], bytes[57]]), 1, "PCM format tag");
    assert_eq!(u16::from_le_bytes([bytes[58], bytes[59]]), 2, "channel count");
    assert_eq!(u32::from_le_bytes([bytes[60], bytes[61], bytes[62], bytes[63]]), 48_000, "sample rate");
    assert_eq!(&bytes[72..76], b"data");
    let data_size = u32::from_le_bytes([bytes[76], bytes[77], bytes[78], bytes[79]]);
    assert_eq!(data_size, (samples.len() as u32 + 1) * 2, "data chunk size must cover every written sample");
    let riff_size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    assert_eq!(riff_size, 72 + data_size, "RIFF size is the fixed 72-byte remainder of the header plus the data chunk");
    assert_eq!(bytes.len() as u32, 80 + data_size, "file length must match header + data exactly");

    let _ = fs::remove_dir_all(&dir);
}

// Past 4 GiB the header turns into RF64: the ds64 table carries the 64-bit sizes and
// the 32-bit size fields hold the all-ones marker.
#[test]
fn rec_wav_writer_writes_an_rf64_header_past_four_gib() {
    let dir = std::env::temp_dir().join(format!("ps-test-wav-rf64-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("mic.wav");

    let mut w = RecWavWriter::create(&path, 48_000, 2).expect("create");
    w.write_samples(&[1, 2]).expect("write");
    let data: u64 = u32::MAX as u64 + 1_000;
    w.data_bytes = data;
    w.finish().expect("finish");

    let bytes = fs::read(&path).unwrap();
    let u64_at = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    assert_eq!(&bytes[0..4], b"RF64");
    assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), u32::MAX);
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[12..16], b"ds64");
    assert_eq!(u32::from_le_bytes(bytes[16..20].try_into().unwrap()), 28);
    assert_eq!(u64_at(20), 72 + data, "riff size");
    assert_eq!(u64_at(28), data, "data size");
    assert_eq!(u64_at(36), data / 4, "sample count (4 bytes per stereo frame)");
    assert_eq!(u32::from_le_bytes(bytes[44..48].try_into().unwrap()), 0, "no table entries");
    assert_eq!(&bytes[48..52], b"fmt ");
    assert_eq!(&bytes[72..76], b"data");
    assert_eq!(u32::from_le_bytes(bytes[76..80].try_into().unwrap()), u32::MAX);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn mic_sidecar_video_path_only_matches_the_mic_wav_suffix() {
    assert_eq!(
        mic_sidecar_video_path(Path::new("C:/rec/2026-09-04_10-00-00.mic.wav")),
        Some(PathBuf::from("C:/rec/2026-09-04_10-00-00.mp4"))
    );
    assert_eq!(mic_sidecar_video_path(Path::new("C:/rec/2026-09-04_10-00-00.mp4")), None);
    assert_eq!(mic_sidecar_video_path(Path::new("C:/rec/other.wav")), None);
}

#[test]
fn keys_sidecar_video_path_only_matches_the_keys_json_suffix() {
    assert_eq!(
        keys_sidecar_video_path(Path::new("C:/rec/2026-09-04_10-00-00.keys.json")),
        Some(PathBuf::from("C:/rec/2026-09-04_10-00-00.mp4"))
    );
    assert_eq!(keys_sidecar_video_path(Path::new("C:/rec/2026-09-04_10-00-00.mp4")), None);
    assert_eq!(keys_sidecar_video_path(Path::new("C:/rec/other.json")), None);
}

// A sidecar (key overlay or microphone) must never be swept away while its own recording is
// still referenced (e.g. already attached to a prompt), even though the sidecar itself is never
// directly referenced by anything.
#[test]
fn sweep_stale_recordings_in_keeps_the_sidecar_of_a_referenced_recording() {
    for (tag, ext, body) in [("keys", "keys.json", &b"{}"[..]), ("mic", "mic.wav", &b"RIFF....WAVE"[..])] {
        let dir = scratch_dir("rec-sweep", &format!("{tag}-sidecar"));
        let video = dir.join("rec-2026-09-04_12-00-00.mp4");
        let sidecar = dir.join(format!("2026-09-04_12-00-00.{ext}"));
        fs::write(&video, b"not a real box structure").unwrap();
        fs::write(&sidecar, body).unwrap();
        backdate(&video, Duration::from_secs(3600));
        backdate(&sidecar, Duration::from_secs(3600));

        let mut referenced = std::collections::HashSet::new();
        referenced.insert(video.to_string_lossy().replace('/', "\\").to_lowercase());
        let (count, _bytes) = sweep_stale_recordings_in(&dir, &referenced, &[], Duration::from_secs(60), None);

        assert_eq!(count, 0, "{tag}: neither the referenced mp4 nor its sidecar may be swept");
        assert!(video.exists());
        assert!(sidecar.exists(), "{tag}: the sidecar rides along with its referenced recording");

        let _ = fs::remove_dir_all(&dir);
    }
}

// The running session's own output (excluded unconditionally, not by age or by moov presence: a
// recording in progress has no moov either), a recording open in the video editor, and the mic
// sidecar of any protected recording, muxed in or not, must all survive the sweep. None of them
// carries a db reference and all are well past every threshold.
#[test]
fn sweep_stale_recordings_in_never_touches_protected_paths() {
    let cases: [(&str, &[&str]); 2] = [
        ("active", &["2026-09-04_10-00-00.mp4"]),
        ("editor", &["2026-09-04_09-00-00.mp4", "2026-09-04_09-00-00.mic.wav", "2026-09-04_08-00-00.mp4", "2026-09-04_08-00-00.mic.wav"]),
    ];
    for (tag, names) in cases {
        let dir = scratch_dir("rec-sweep", &format!("protected-{tag}"));
        let protected: Vec<PathBuf> = names.iter().map(|n| dir.join(n)).collect();
        for p in &protected {
            fs::write(p, b"not a real box structure").unwrap();
            backdate(p, Duration::from_secs(3600));
        }

        let empty = std::collections::HashSet::new();
        let (count, bytes) = sweep_stale_recordings_in(&dir, &empty, &protected, Duration::from_secs(60), None);

        assert_eq!(count, 0, "{tag}");
        assert_eq!(bytes, 0, "{tag}");
        for p in &protected {
            assert!(p.exists(), "{tag}: protected path must survive the sweep: {p:?}");
        }

        let _ = fs::remove_dir_all(&dir);
    }
}

// A camera take abandoned after a failed chunk write keeps its partial
// file (and its marker) through every sweep, however old; an ordinary
// stale file next to it is still removed.
#[test]
fn sweep_stale_recordings_in_keeps_an_abandoned_camera_take() {
    let dir = std::env::temp_dir().join(format!("ps-test-abandoned-sweep-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let kept = dir.join("rec-cam-2026-09-29_100000.webm");
    let marker = camera::abandoned_marker_path(&kept);
    let stale = dir.join("rec-cam-2026-09-29_090000.webm");
    for p in [&kept, &marker, &stale] {
        fs::write(p, b"partial").unwrap();
        backdate(p, Duration::from_secs(3 * 24 * 3600));
    }

    let empty = std::collections::HashSet::new();
    let (count, _) = sweep_stale_recordings_in(&dir, &empty, &[], Duration::from_secs(60), Some(Duration::from_secs(3600)));

    assert_eq!(count, 1);
    assert!(kept.exists(), "the abandoned take must survive the sweep");
    assert!(marker.exists(), "its marker must survive too");
    assert!(!stale.exists(), "an ordinary stale file is still swept");

    let _ = fs::remove_dir_all(&dir);
}

// The alignment sidecar of a kept (marked) camera take is kept with it; the sidecar of an
// unmarked take still ages out.
#[test]
fn sweep_stale_recordings_in_keeps_the_sidecar_of_an_abandoned_camera_take() {
    let dir = std::env::temp_dir().join(format!("ps-test-abandoned-sidecar-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let kept = dir.join("rec-cam-2026-09-29_100000.webm");
    let kept_sidecar = sidecar_path(&kept, CAM_SIDECAR_EXT);
    let plain = dir.join("rec-cam-2026-09-29_090000.webm");
    let plain_sidecar = sidecar_path(&plain, CAM_SIDECAR_EXT);
    for p in [&kept, &kept_sidecar, &camera::abandoned_marker_path(&kept), &plain_sidecar] {
        fs::write(p, b"x").unwrap();
        backdate(p, Duration::from_secs(3 * 24 * 3600));
    }
    fs::write(&plain, b"x").unwrap();
    backdate(&plain, Duration::from_secs(3 * 24 * 3600));

    let empty = std::collections::HashSet::new();
    sweep_stale_recordings_in(&dir, &empty, &[], Duration::from_secs(60), Some(Duration::from_secs(3600)));

    assert!(kept_sidecar.exists(), "the sidecar of a kept take must survive");
    assert!(!plain_sidecar.exists() && !plain.exists(), "an unmarked take is still swept");

    let _ = fs::remove_dir_all(&dir);
}

// A broken (moov-less) mp4 past the short grace period is removed even
// though it is nowhere near STALE_TEMP_FILE_AGE: the whole point of 281.
#[test]
fn sweep_stale_recordings_in_removes_broken_past_grace_period() {
    let dir = std::env::temp_dir().join(format!("ps-test-broken-sweep-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let broken = dir.join("rec-2026-09-04_11-00-00.mp4");
    fs::write(&broken, b"not a real box structure").unwrap();
    backdate(&broken, Duration::from_secs(10 * 60));
    let healthy_young = dir.join("rec-2026-09-04_11-05-00.mp4");
    let mut moov = Vec::new();
    moov.extend_from_slice(&8u32.to_be_bytes());
    moov.extend_from_slice(b"moov");
    fs::write(&healthy_young, &moov).unwrap();
    backdate(&healthy_young, Duration::from_secs(10 * 60));

    let empty = std::collections::HashSet::new();
    let (count, bytes) = sweep_stale_recordings_in(&dir, &empty, &[], Duration::from_secs(5 * 60), None);

    assert_eq!(count, 1);
    assert!(bytes > 0);
    assert!(!broken.exists(), "a broken mp4 past the grace period must be swept");
    assert!(healthy_young.exists(), "a healthy mp4 well under STALE_TEMP_FILE_AGE must survive");

    let _ = fs::remove_dir_all(&dir);
}

// A store that could not be read completely does not know which recordings are attached, so it
// deletes nothing, neither from the staging folder nor from the discard trash.
#[test]
fn a_locked_store_sweeps_no_recording() {
    let dir = scratch_dir("rec-sweep", "locked-store");
    let staging = dir.join("recordings");
    let videos = dir.join("videos");
    let discarded = discard_trash_dir(&videos);
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(&discarded).unwrap();
    let attached = staging.join("rec-2026-09-04_09-00-00.mp4");
    let thrown_away = discarded.join("rec-2026-09-04-08-00-00.mp4");
    for file in [&attached, &thrown_away] {
        fs::write(file, b"video").unwrap();
        backdate(file, Duration::from_secs(200 * 86_400));
    }

    let mut store = unavailable_store();
    store.settings.ui_texts.insert("recordingDir".into(), videos.to_string_lossy().into_owned());
    store.settings.ui_texts.insert("screenshotDir".into(), dir.join("shots").to_string_lossy().into_owned());
    store.settings.ui_values.insert("recordingRetentionDays".into(), 90.0);
    store.settings.ui_values.insert("recDiscardKeepH".into(), 1.0);

    assert_eq!(RecordingSweepPlan::of(&store).run(&dir, &[]), (0, 0));
    assert!(attached.exists() && thrown_away.exists(), "nothing is deleted while the store is locked");

    store.prompts_locked = false;
    assert_eq!(RecordingSweepPlan::of(&store).run(&dir, &[]).0, 2);
    assert!(!attached.exists() && !thrown_away.exists(), "a readable store still sweeps");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_staging_sweep_removes_only_names_the_app_writes() {
    let dir = scratch_dir("rec-sweep", "own-names");
    let own = [
        "rec-2026-01-01_100000.mp4", "rec-2026-01-01_100000-2.mp4", "rec-2026-01-01_100000_part2.mp4",
        "rec-2026-01-01_100000.mic.wav", "rec-2026-01-01_100000.keys.json", "rec-2026-01-01_100000.cam.json",
        "rec-2026-01-01_100000.keys.json.tmp-p123_4", "rec-2026-01-01_100000.gif", "rec-cam-2026-01-01_100000.webm",
        ".export-123-456.mp4", ".export-123-456.ffgraph", ".rec-2026-01-01_100000.mp4.moving",
    ];
    let mine = ["holiday.mp4", "notes.txt", "record.mp4", ".export-settings.json", ".holiday.mp4.moving"];
    for name in own.iter().chain(&mine) {
        let file = dir.join(name);
        fs::write(&file, b"x").unwrap();
        backdate(&file, STALE_TEMP_FILE_AGE + Duration::from_secs(60));
    }
    let empty = std::collections::HashSet::new();
    let (count, _) = sweep_stale_recordings_in(&dir, &empty, &[], Duration::from_secs(60), Some(Duration::from_secs(60)));
    for name in mine {
        assert!(dir.join(name).exists(), "{name} is the user's and stays");
    }
    for name in own {
        assert!(!dir.join(name).exists(), "{name} is the app's and ages out");
    }
    assert_eq!(count as usize, own.len());
    let _ = fs::remove_dir_all(&dir);
}

// Saved recordings are kept for good, also when the user saves them into the staging folder.
#[test]
fn the_staging_folder_chosen_as_save_folder_is_not_swept() {
    let dir = scratch_dir("rec-sweep", "staging-is-save-dir");
    let staging = dir.join("recordings");
    fs::create_dir_all(&staging).unwrap();
    let saved = staging.join("rec-2026-01-01_100000.mp4");
    fs::write(&saved, b"video").unwrap();
    backdate(&saved, Duration::from_secs(200 * 86_400));
    let mut store = unavailable_store();
    store.prompts_locked = false;
    store.settings.ui_texts.insert("recordingDir".into(), staging.to_string_lossy().into_owned());
    store.settings.ui_texts.insert("screenshotDir".into(), dir.join("shots").to_string_lossy().into_owned());
    store.settings.ui_values.insert("recordingRetentionDays".into(), 90.0);
    assert_eq!(RecordingSweepPlan::of(&store).run(&dir, &[]), (0, 0));
    assert!(saved.exists());
    let _ = fs::remove_dir_all(&dir);
}

fn capture_folder_store(dir: &Path, recording_dir: &Path) -> Store {
    let mut store = unavailable_store();
    store.prompts_locked = false;
    store.settings.ui_texts.insert("recordingDir".into(), recording_dir.to_string_lossy().into_owned());
    store.settings.ui_texts.insert("screenshotDir".into(), dir.join("shots").to_string_lossy().into_owned());
    store.settings.ui_values.insert("recordingRetentionDays".into(), 90.0);
    store
}

fn old_take(path: &Path) {
    fs::write(path, b"video").unwrap();
    backdate(path, Duration::from_secs(200 * 86_400));
}

#[test]
fn the_capture_folder_is_refused_as_recording_folder_in_any_spelling() {
    use std::os::windows::process::CommandExt;
    let dir = scratch_dir("rec-sweep", "refuse-capture");
    let staging = dir.join("recordings");
    let refused = |p: &str| refuse_capture_folder(&DirKind::Recording, p, &dir) == Err("recording-dir-is-capture-folder".to_string());
    let text = staging.to_string_lossy().into_owned();
    assert!(refused(&text), "before the folder exists");
    fs::create_dir_all(&staging).unwrap();
    let link = dir.join("link");
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"]).arg(&link).arg(&staging)
        .creation_flags(0x0800_0000)
        .output()
        .unwrap();
    assert!(made.status.success(), "the test junction could not be made");
    for spelling in [text.clone(), format!("{text}\\"), text.to_uppercase(), link.to_string_lossy().into_owned()] {
        assert!(refused(&spelling), "{spelling}");
    }
    assert_eq!(refuse_capture_folder(&DirKind::Recording, "", &dir), Ok(()));
    assert_eq!(refuse_capture_folder(&DirKind::Recording, &dir.join("videos").to_string_lossy(), &dir), Ok(()));
    let _ = fs::remove_dir(&link);
    let _ = fs::remove_dir_all(&dir);
}

// A store that already has the capture folder as recording folder: what lies there was saved.
#[test]
fn takes_saved_into_the_capture_folder_stay_after_the_setting_leaves_it() {
    let dir = scratch_dir("rec-sweep", "leave-capture");
    let staging = dir.join("recordings");
    fs::create_dir_all(&staging).unwrap();
    let saved = staging.join("rec-2026-01-01_100000.mp4");
    let sidecar = staging.join("rec-2026-01-01_100000.mic.wav");
    old_take(&saved);
    old_take(&sidecar);
    let mut store = capture_folder_store(&dir, &staging);
    assert_eq!(RecordingSweepPlan::of(&store).run(&dir, &[]), (0, 0));

    // Set to another folder, and reset to the default.
    for next in [dir.join("videos").to_string_lossy().into_owned(), String::new()] {
        store.settings.ui_texts.insert("recordingDir".into(), next);
        keep_saved_takes(&dir, &store.settings);
        let later = staging.join("rec-2026-02-02_100000.mp4");
        old_take(&later);
        assert_eq!(RecordingSweepPlan::of(&store).run(&dir, &[]).0, 1, "an undecided take still goes");
        assert!(saved.exists() && sidecar.exists(), "the saved take stays");
        assert!(!later.exists());
    }
    // Once the take itself is gone, its mark goes too and is not counted.
    fs::remove_file(&saved).unwrap();
    fs::remove_file(&sidecar).unwrap();
    assert_eq!(RecordingSweepPlan::of(&store).run(&dir, &[]), (0, 0));
    assert_eq!(fs::read_dir(&staging).unwrap().count(), 0);
    let _ = fs::remove_dir_all(&dir);
}

// A take that came after the last sweep is marked by the settings write that leaves the folder.
#[test]
fn a_take_saved_after_the_last_sweep_is_marked_when_the_setting_is_written() {
    let dir = scratch_dir("rec-sweep", "leave-capture-write");
    let staging = dir.join("recordings");
    fs::create_dir_all(&staging).unwrap();
    let mut store = capture_folder_store(&dir, &staging);
    keep_saved_takes(&dir, &store.settings);
    let saved = staging.join("rec-2026-01-01_100000.gif");
    old_take(&saved);
    store.settings.ui_texts.remove("recordingDir");
    keep_saved_takes(&dir, &store.settings);
    assert_eq!(RecordingSweepPlan::of(&store).run(&dir, &[]), (0, 0));
    assert!(saved.exists());
    let write = include_str!("../store_save.rs").split("pub(crate) fn save_settings(").nth(1).unwrap();
    assert!(write.split("write_settings_outcome").next().unwrap().contains("keep_saved_takes("), "every settings write");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_capture_folder_is_no_export_folder() {
    let dir = scratch_dir("rec-sweep", "refuse-export");
    let staging = dir.join("recordings").to_string_lossy().into_owned();
    assert!(refuse_capture_folder(&DirKind::VideoExport, &staging, &dir).is_err());
    assert!(refuse_capture_folder(&DirKind::VideoExport, "", &dir).is_ok(), "beside the source");
    // Screenshot files carry names the recording sweep never takes.
    assert!(refuse_capture_folder(&DirKind::Screenshot, &staging, &dir).is_ok());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_library_takeover_marks_the_saved_takes_before_the_settings_are_replaced() {
    let takeover = include_str!("../data_cmds.rs").split("let media = copy_media_subdirs(&src").next().unwrap();
    assert!(takeover.contains("keep_saved_takes("), "the takeover swaps the settings without a write");
}

// The editor puts an export beside its source, which for a fresh take is the capture folder.
#[test]
fn a_finished_export_in_the_capture_folder_is_never_swept() {
    let dir = scratch_dir("rec-sweep", "export-in-capture");
    let staging = dir.join("recordings");
    fs::create_dir_all(&staging).unwrap();
    let store = capture_folder_store(&dir, &dir.join("videos"));
    let take = staging.join("rec-2026-01-01_100000.mp4");
    let export = staging.join("rec-2026-01-01_100000-edit.mp4");
    old_take(&take);
    old_take(&export);
    mark_saved_export(&dir, &export);
    let elsewhere = dir.join("rec-2026-01-01_100000-edit.mp4");
    old_take(&elsewhere);
    mark_saved_export(&dir, &elsewhere);
    assert!(!saved_mark_path(&elsewhere).exists(), "only the capture folder is swept");
    assert_eq!(RecordingSweepPlan::of(&store).run(&dir, &[]).0, 1, "the undecided take goes");
    assert!(export.exists() && !take.exists());
    for (file, start) in [
        (include_str!("../video_editor_export.rs"), "async fn export_video("),
        (include_str!("../video_editor_batch.rs"), "async fn await_batch_export("),
    ] {
        let body = file.split(start).nth(1).unwrap().split("\n}").next().unwrap();
        assert!(body.contains("mark_saved_export("), "{start}");
    }
    let _ = fs::remove_dir_all(&dir);
}

// A snapshot holds the database only, so the recording it names has to stay on disk.
#[test]
fn the_recording_sweep_spares_what_a_kept_backup_names() {
    let data = scratch_dir("fmt2", "sweep-backup");
    Connection::open(data.join("data.db"))
        .unwrap()
        .execute_batch("CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);")
        .unwrap();
    let root = data.join("backups");
    let staging = data.join("recordings");
    fs::create_dir_all(&staging).unwrap();
    let take = staging.join("rec-kept.mp4");
    let mic = staging.join("rec-kept.mic.wav");
    let loose = staging.join("rec-loose.mp4");
    let old = SystemTime::now() - STALE_TEMP_FILE_AGE - Duration::from_secs(60);
    for f in [&take, &mic, &loose] {
        fs::write(f, b"x").unwrap();
        fs::File::options().write(true).open(f).unwrap().set_modified(old).unwrap();
    }
    let p = Prompt { id: "p".into(), file_path: take.to_string_lossy().to_string(), ..Default::default() };
    Connection::open(data.join("data.db"))
        .unwrap()
        .execute("INSERT INTO prompts VALUES (?1, 0, ?2)", rusqlite::params![p.id, serde_json::to_string(&p).unwrap()])
        .unwrap();
    let pending = backup_snapshot(&data, &root).unwrap();
    backup_pack(pending, &root, 5, None, true).unwrap();
    let mut store = super::data_lock_common::blank_store();
    store.settings.ui_texts.insert("backupDir".into(), root.to_string_lossy().to_string());
    RecordingSweepPlan::of(&store).run(&data, &[]);
    assert!(!loose.exists(), "a take nothing names is still swept");
    assert!(take.exists() && mic.exists(), "the backup names the take, and its microphone track goes with it");
    let _ = fs::remove_dir_all(&data);
}

#[test]
fn the_scheduled_discard_cleanup_stands_still_after_a_clock_jump() {
    let src = include_str!("../prompts_rec_sweep.rs").replace("\r\n", "\n");
    let rest = &src[src.find("pub(crate) fn run(&self, dir: &Path").expect("the combined sweep")..];
    let body = &rest[..rest.find("\n    }\n").unwrap()];
    assert!(body.contains("self.held_back || age_purges_paused()"));
    assert!(include_str!("../prompts_rec_sweep.rs").contains("plan.held_back || age_purges_paused()"));
}
