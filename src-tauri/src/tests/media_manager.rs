use super::*;

#[test]
fn media_kind_parses_only_its_two_names() {
    assert_eq!(MediaKind::parse("recordings"), Ok(MediaKind::Recordings));
    assert_eq!(MediaKind::parse("screenshots"), Ok(MediaKind::Screenshots));
    assert!(MediaKind::parse("").is_err());
    assert!(MediaKind::parse("Recordings").is_err());
    assert!(MediaKind::parse("..").is_err());
    assert_eq!(MediaKind::Recordings.as_str(), "recordings");
}

#[test]
fn only_a_switch_to_the_other_kind_ends_the_waiting_posters() {
    use MediaKind::{Recordings, Screenshots};
    assert!(!poster_gen_bumps(Some(Recordings), Recordings));
    assert!(!poster_gen_bumps(Some(Screenshots), Screenshots));
    assert!(poster_gen_bumps(Some(Recordings), Screenshots));
    assert!(poster_gen_bumps(Some(Screenshots), Recordings));
    assert!(poster_gen_bumps(None, Recordings));
}

#[test]
fn recording_names_must_be_bare_own_names() {
    let k = MediaKind::Recordings;
    assert!(is_media_name(k, "rec-2026-01-01_10-00-00.mp4"));
    assert!(is_media_name(k, "rec-x.GIF"));
    for bad in [
        "", "..", ".", "../rec-a.mp4", "..\\rec-a.mp4", "sub/rec-a.mp4", "sub\\rec-a.mp4", "C:rec-a.mp4", "C:\\rec-a.mp4",
        "rec-a.mp4:stream", "rec-a?.mp4", "rec-a*.mp4", "rec-\"a\".mp4", "rec-a\n.mp4", "holiday.mp4", "rec-a.txt", "rec-a.mic.wav",
    ] {
        assert!(!is_media_name(k, bad), "{bad:?} must be refused");
    }
}

#[test]
fn screenshot_names_must_be_bare_own_names() {
    let k = MediaKind::Screenshots;
    assert!(is_media_name(k, "Screenshot-2026-01-01_10-00-00.png"));
    assert!(is_media_name(k, "Screenshot-Code-2026-01-01_10-00-00.JPG"));
    for bad in [
        "", "..", "../Screenshot-a.png", "..\\Screenshot-a.png", "x/Screenshot-a.png", "C:\\Screenshot-a.png", "Screenshot-a.png:x",
        "Screenshot 2026-01-01 at 10.00.00.png", "Screenshot-a.gif", "Screenshot-a.txt", "photo.png", "rec-a.mp4", "Screenshot-a|b.png",
    ] {
        assert!(!is_media_name(k, bad), "{bad:?} must be refused");
    }
    assert!(!is_media_name(MediaKind::Recordings, "Screenshot-a.png"));
    assert!(!is_media_name(MediaKind::Screenshots, "rec-a.mp4"));
}

#[test]
fn list_media_in_lists_only_own_files_of_the_kind() {
    let dir = scratch_dir("mm", "list");
    for n in ["rec-a.mp4", "rec-b.webm", "other.mp4", "rec-c.txt", "Screenshot-1.png"] {
        fs::write(dir.join(n), b"data").unwrap();
    }
    fs::create_dir_all(dir.join("rec-folder.mp4")).unwrap();
    fs::create_dir_all(dir.join("verworfen")).unwrap();
    fs::write(dir.join("verworfen").join("rec-old.mp4"), b"x").unwrap();
    let mut names: Vec<String> = list_media_in(MediaKind::Recordings, &dir).unwrap().into_iter().map(|f| f.name).collect();
    names.sort();
    assert_eq!(names, ["rec-a.mp4", "rec-b.webm"], "foreign files, folders and the holding folder stay out");
    let shots: Vec<String> = list_media_in(MediaKind::Screenshots, &dir).unwrap().into_iter().map(|f| f.name).collect();
    assert_eq!(shots, ["Screenshot-1.png"]);
    let a = list_media_in(MediaKind::Recordings, &dir).unwrap().into_iter().find(|f| f.name == "rec-a.mp4").unwrap();
    assert_eq!((a.size, a.ext.as_str()), (4, "mp4"));
    assert!(a.modified_ms > 0);
    assert!(list_media_in(MediaKind::Recordings, &dir.join("missing")).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn poster_cache_key_follows_path_and_modification_time() {
    let a = poster_cache_key("C:\\v\\rec-a.mp4", 1000);
    assert_eq!(a, poster_cache_key("C:\\v\\rec-a.mp4", 1000), "stable for the same file state");
    assert_ne!(a, poster_cache_key("C:\\v\\rec-a.mp4", 1001), "an edited file gets a new poster");
    assert_ne!(a, poster_cache_key("C:\\v\\rec-b.mp4", 1000));
    assert!(a.chars().all(|c| c.is_ascii_hexdigit()), "a file-name-safe key");
}

#[test]
fn poster_seek_stays_inside_short_clips() {
    assert_eq!(poster_seek_secs(0), 0.0);
    assert!((poster_seek_secs(2000) - 0.2).abs() < 1e-9);
    assert_eq!(poster_seek_secs(600_000), 1.0);
}

#[test]
fn a_screenshot_preview_is_its_own_picture_and_refuses_foreign_names() {
    let dir = scratch_dir("mm", "preview");
    let name = "Screenshot-preview-test.png";
    image::RgbaImage::from_pixel(64, 32, image::Rgba([10, 200, 10, 255])).save(dir.join(name)).unwrap();
    let url = preview_image_in(&dir, name).expect("a preview");
    assert!(url.starts_with("data:image/png;base64,"), "a small png travels as itself: {}", &url[..30]);
    fs::write(dir.join("notes.png"), b"x").unwrap();
    assert_eq!(preview_image_in(&dir, "notes.png"), Err("not-a-media-file".to_string()));
    assert_eq!(preview_image_in(&dir, "..\\Screenshot-preview-test.png"), Err("not-a-media-file".to_string()));
    assert_eq!(preview_image_in(&dir, "Screenshot-gone.png"), Err("media-file-not-found".to_string()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_image_poster_is_a_320_px_wide_jpg_and_is_reused() {
    let dir = scratch_dir("mm", "poster");
    let name = "Screenshot-poster-test.png";
    image::RgbaImage::from_pixel(800, 400, image::Rgba([200, 30, 30, 255])).save(dir.join(name)).unwrap();
    let first = media_poster_blocking(MediaKind::Screenshots, None, &dir, name, || false).expect("a poster");
    let (w, h) = image::image_dimensions(&first).unwrap();
    assert_eq!((w, h), (320, 160));
    let again = media_poster_blocking(MediaKind::Screenshots, None, &dir, name, || false).unwrap();
    assert_eq!(first, again, "the cached file is reused");
    assert!(media_poster_blocking(MediaKind::Screenshots, None, &dir, "../x.png", || false).is_none());
    assert!(media_poster_blocking(MediaKind::Screenshots, None, &dir, "Screenshot-missing.png", || false).is_none());
    assert!(media_poster_blocking(MediaKind::Recordings, None, &dir, "rec-a.mp4", || false).is_none(), "no ffmpeg, no video poster");
    let _ = fs::remove_file(&first);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_stale_poster_request_gives_up_without_working() {
    let dir = scratch_dir("mm", "poster-stale");
    let name = "Screenshot-poster-stale.png";
    image::RgbaImage::from_pixel(640, 480, image::Rgba([10, 90, 200, 255])).save(dir.join(name)).unwrap();
    // All slots taken: a request that is stale answers None instead of waiting for one.
    let held: Vec<_> = (0..POSTER_PARALLEL).map(|_| acquire_poster_slot(|| false).expect("free slot")).collect();
    assert!(media_poster_blocking(MediaKind::Screenshots, None, &dir, name, || true).is_none());
    drop(held);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn media_probe_reads_image_sizes_and_refuses_foreign_names() {
    let dir = scratch_dir("mm", "probe");
    image::RgbaImage::from_pixel(30, 20, image::Rgba([0, 0, 0, 255])).save(dir.join("Screenshot-p.png")).unwrap();
    fs::write(dir.join("notes.png"), b"x").unwrap();
    let names = vec!["Screenshot-p.png".to_string(), "notes.png".to_string(), "../Screenshot-p.png".to_string()];
    let out = media_probe_in(MediaKind::Screenshots, None, &dir, &names);
    assert_eq!(out.len(), 3);
    assert_eq!((out[0].width, out[0].height), (30, 20));
    assert_eq!((out[1].width, out[1].height, out[1].duration_ms), (0, 0, 0));
    assert_eq!((out[2].width, out[2].height), (0, 0));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn discarding_skips_a_take_that_is_still_recording() {
    let dir = scratch_dir("mm", "discard-live");
    fs::write(dir.join("rec-cam-live.webm"), b"growing").unwrap();
    fs::write(dir.join("rec-cam-live.mic.wav"), b"mic").unwrap();
    fs::write(dir.join("rec-done.mp4"), b"done").unwrap();
    let protected = vec![dir.join("rec-cam-live.webm"), dir.join("rec-cam-live.mic.wav")];
    let names = vec!["rec-cam-live.webm".to_string(), "rec-done.mp4".to_string()];
    assert_eq!(media_discard_in(MediaKind::Recordings, &dir, &names, &protected).len(), 1, "only the finished take moves");
    assert!(dir.join("rec-cam-live.webm").is_file(), "the live take stays where the next chunk is appended");
    assert!(dir.join("rec-cam-live.mic.wav").is_file());
    assert!(!dir.join("rec-done.mp4").exists());
    assert!(dir.join("verworfen").join("rec-done.mp4").is_file());
    assert!(!dir.join("verworfen").join("rec-cam-live.webm").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn discarding_recordings_goes_through_the_holding_folder_and_can_be_undone() {
    let dir = scratch_dir("mm", "discard-rec");
    fs::write(dir.join("rec-a.mp4"), b"aaaa").unwrap();
    fs::write(dir.join("rec-a.mic.wav"), b"mic").unwrap();
    fs::write(dir.join("holiday.mp4"), b"keep").unwrap();
    let names = vec!["rec-a.mp4".to_string(), "holiday.mp4".to_string(), "../rec-a.mp4".to_string(), "rec-missing.mp4".to_string()];
    assert_eq!(media_discard_in(MediaKind::Recordings, &dir, &names, &[]).len(), 1, "only the own, existing recording moves");
    assert!(!dir.join("rec-a.mp4").exists());
    assert!(dir.join("holiday.mp4").exists(), "a foreign video is never touched");
    assert!(dir.join("verworfen").join("rec-a.mp4").is_file());
    assert!(dir.join("verworfen").join("rec-a.mic.wav").is_file(), "the sidecar goes along");
    let listed = list_discarded_in(MediaKind::Recordings, &dir).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].name.as_str(), listed[0].size), ("rec-a.mp4", 4));
    assert!(!media_restore_in(MediaKind::Recordings, &dir, "../rec-a.mp4", "../rec-a.mp4"));
    assert!(media_restore_in(MediaKind::Recordings, &dir, "rec-a.mp4", "rec-a.mp4"));
    assert!(dir.join("rec-a.mp4").is_file());
    assert!(dir.join("rec-a.mic.wav").is_file());
    assert_eq!(media_discard_in(MediaKind::Recordings, &dir, &["rec-a.mp4".to_string()], &[]).len(), 1);
    assert!(media_delete_now_in(MediaKind::Recordings, &dir, "rec-a.mp4"));
    assert!(!dir.join("verworfen").join("rec-a.mp4").exists());
    assert!(!media_delete_now_in(MediaKind::Recordings, &dir, "rec-a.mp4"), "already gone");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn discarding_screenshots_goes_through_their_own_holding_folder() {
    let dir = scratch_dir("mm", "discard-shot");
    fs::write(dir.join("Screenshot-a.png"), b"1234").unwrap();
    fs::write(dir.join("Screenshot 2026-01-01 at 10.00.png"), b"win").unwrap();
    fs::write(dir.join("rec-a.mp4"), b"vid").unwrap();
    let names: Vec<String> = ["Screenshot-a.png", "Screenshot 2026-01-01 at 10.00.png", "rec-a.mp4", "..\\Screenshot-a.png"].map(String::from).to_vec();
    assert_eq!(media_discard_in(MediaKind::Screenshots, &dir, &names, &[]).len(), 1, "a Windows-style name and a recording stay put");
    assert!(dir.join("Screenshot 2026-01-01 at 10.00.png").is_file());
    assert!(dir.join("rec-a.mp4").is_file());
    let held = dir.join("verworfen").join("Screenshot-a.png");
    assert!(held.is_file());
    let listed = list_discarded_in(MediaKind::Screenshots, &dir).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].name.as_str(), listed[0].size), ("Screenshot-a.png", 4));
    // The holding folder is not part of the normal listing.
    assert!(list_media_in(MediaKind::Screenshots, &dir).unwrap().iter().all(|f| f.name != "Screenshot-a.png"));
    // A same-named file at the old spot blocks the restore: nothing is overwritten.
    fs::write(dir.join("Screenshot-a.png"), b"new").unwrap();
    assert!(!media_restore_in(MediaKind::Screenshots, &dir, "Screenshot-a.png", "Screenshot-a.png"));
    assert_eq!(fs::read(dir.join("Screenshot-a.png")).unwrap(), b"new");
    fs::remove_file(dir.join("Screenshot-a.png")).unwrap();
    assert!(media_restore_in(MediaKind::Screenshots, &dir, "Screenshot-a.png", "Screenshot-a.png"));
    assert_eq!(fs::read(dir.join("Screenshot-a.png")).unwrap(), b"1234");
    assert_eq!(media_discard_in(MediaKind::Screenshots, &dir, &["Screenshot-a.png".to_string()], &[]).len(), 1);
    assert!(!media_delete_now_in(MediaKind::Screenshots, &dir, "../Screenshot-a.png"));
    assert!(media_delete_now_in(MediaKind::Screenshots, &dir, "Screenshot-a.png"));
    assert!(list_discarded_in(MediaKind::Screenshots, &dir).unwrap().is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_discarded_screenshot_starts_its_keep_window_at_the_discard() {
    let dir = scratch_dir("mm", "shot-clock");
    let src = dir.join("Screenshot-old.png");
    fs::write(&src, b"x").unwrap();
    let f = fs::OpenOptions::new().write(true).open(&src).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(30 * 24 * 3600)).unwrap();
    drop(f);
    assert_eq!(media_discard_in(MediaKind::Screenshots, &dir, &["Screenshot-old.png".to_string()], &[]).len(), 1);
    let trash = discard_trash_dir(&dir);
    assert_eq!(discarded_screenshots_stale_in(&trash, Duration::from_secs(24 * 3600)), (0, 0), "just discarded: not stale");
    let held = trash.join("Screenshot-old.png");
    let f = fs::OpenOptions::new().write(true).open(&held).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(3 * 24 * 3600)).unwrap();
    drop(f);
    fs::write(trash.join("notes.txt"), b"foreign").unwrap();
    assert_eq!(discarded_screenshots_stale_in(&trash, Duration::from_secs(24 * 3600)), (1, 1));
    assert!(!held.exists());
    assert!(trash.join("notes.txt").exists(), "only own screenshot names are swept");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_manager_window_size_keeps_to_the_screen_and_its_minimum() {
    assert_eq!(manager_default_size((1920, 1080)), (1100, 720));
    assert_eq!(manager_default_size((1024, 600)), (1024, 600));
    assert_eq!(manager_clamped_size(300, 200, (1920, 1080)), (640, 420), "never below the minimum");
    assert_eq!(manager_clamped_size(5000, 5000, (1920, 1080)), (1920, 1080), "never above the screen");
    assert_eq!(manager_clamped_size(900, 600, (1920, 1080)), (900, 600));
}

#[test]
fn every_manager_command_is_registered_and_reaches_only_validated_names() {
    let lib = include_str!("../lib.rs");
    let src = include_str!("../media_manager.rs");
    for cmd in [
        "open_media_manager", "list_media", "media_probe", "media_poster", "media_reveal", "media_play", "media_copy_file",
        "media_copy_image", "media_used_by", "media_discard", "media_list_discarded", "media_restore", "media_delete_now", "media_open_in_main",
        "media_export_in_main", "media_open_setting",
    ] {
        assert!(lib.contains(&format!("media_manager::{cmd},")), "{cmd} is not in the handler list");
    }
    // The page never names a folder or a path: no command takes a `dir` or `path` argument.
    for line in src.lines().filter(|l| l.contains("pub(crate) fn media_") || l.contains("pub(crate) async fn media_")) {
        assert!(!line.contains("dir:") && !line.contains("path:"), "path-taking command: {line}");
    }
}

#[test]
fn the_source_app_of_a_screenshot_comes_from_its_stem() {
    assert_eq!(screenshot_source_app("Screenshot-Code-2026-01-31_10-00-59").as_deref(), Some("Code"));
    assert_eq!(screenshot_source_app("Screenshot-My-Editor-2026-01-31_10-00-59").as_deref(), Some("My-Editor"), "a hyphenated app name stays whole");
    assert_eq!(screenshot_source_app("Screenshot-Übersicht-2026-01-31_10-00-59").as_deref(), Some("Übersicht"));
    assert_eq!(screenshot_source_app("Screenshot-2026-01-31_10-00-59"), None, "no app: only the stamp");
    assert_eq!(screenshot_source_app("Screenshot--2026-01-31_10-00-59"), None, "an empty app is no app");
    for foreign in [
        "Screenshot-holiday", "Screenshot-Code", "Screenshot-Code-2026-01-31", "Screenshot-Code-2026-01-31_10-00",
        "Screenshot-Code-2026-01-31_10-00-5x", "photo", "Screenshot", "Screenshot-é",
    ] {
        assert_eq!(screenshot_source_app(foreign), None, "{foreign:?}");
    }
}

#[test]
fn only_screenshot_rows_carry_a_source_app() {
    let dir = scratch_dir("mm", "app-field");
    fs::write(dir.join("Screenshot-Code-2026-01-31_10-00-59.png"), b"x").unwrap();
    fs::write(dir.join("Screenshot-2026-01-31_10-00-59.png"), b"x").unwrap();
    fs::write(dir.join("rec-a.mp4"), b"x").unwrap();
    let mut shots = list_media_in(MediaKind::Screenshots, &dir).unwrap();
    shots.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(shots.iter().map(|f| f.app.as_deref()).collect::<Vec<_>>(), [None, Some("Code")]);
    assert!(list_media_in(MediaKind::Recordings, &dir).unwrap().iter().all(|f| f.app.is_none()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_discarded_screenshots_row_counts_only_the_holding_folder() {
    let dir = scratch_dir("mm", "shot-row");
    fs::write(dir.join("Screenshot-live.png"), b"123").unwrap();
    assert_eq!(media_discard_in(MediaKind::Screenshots, &dir, &["Screenshot-live.png".to_string()], &[]).len(), 1);
    fs::write(dir.join("Screenshot-kept.png"), b"12345").unwrap();
    let row = discarded_screenshots_row(&dir);
    assert_eq!(row.key, "discarded_screenshots");
    assert_eq!((row.count, row.bytes), (1, 3));
    assert!(row.path.ends_with("verworfen"), "{}", row.path);
    assert_eq!(discarded_screenshots_row(&dir.join("nothing-here")).count, 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn manager_handoff_returns_only_what_the_manager_stored_and_only_once() {
    let h = ManagerHandoff::default();
    assert_eq!(h.take_open(), None);
    assert_eq!(h.take_export(), None);

    h.put_open("C:\\Rec\\rec-a.mp4".to_string());
    // The export slot is a different door: an open request never shows up there.
    assert_eq!(h.take_export(), None);
    assert_eq!(h.take_open(), Some("C:\\Rec\\rec-a.mp4".to_string()));
    assert_eq!(h.take_open(), None, "a pulled handoff is gone");

    h.put_export("C:\\Rec".to_string(), vec!["rec-a.mp4".to_string()]);
    assert_eq!(h.take_open(), None);
    let export = h.take_export().expect("stored export");
    assert_eq!(export, ManagerExport { dir: "C:\\Rec".to_string(), names: vec!["rec-a.mp4".to_string()] });
    assert_eq!(h.take_export(), None);

    // A later request replaces an earlier one that was never pulled.
    h.put_open("a".to_string());
    h.put_open("b".to_string());
    assert_eq!(h.take_open(), Some("b".to_string()));
}

#[test]
fn every_poster_write_gets_its_own_temp_file() {
    let dest = std::path::Path::new("C:/posters/abc.jpg");
    let a = crate::media_manager::poster_part_path(dest);
    let b = crate::media_manager::poster_part_path(dest);
    assert_ne!(a, b);
    for p in [&a, &b] {
        assert_eq!(p.parent(), dest.parent());
        assert!(p.to_string_lossy().ends_with(".part"), "{}", p.display());
    }
}

#[test]
fn every_video_poster_run_gets_its_own_temp_file() {
    let dest = std::path::Path::new("C:/posters/abc.jpg");
    let a = crate::media_manager::video_poster_part_path(dest);
    let b = crate::media_manager::video_poster_part_path(dest);
    assert_ne!(a, b);
    for p in [&a, &b] {
        assert_eq!(p.parent(), dest.parent());
        assert!(p.to_string_lossy().ends_with(".part.jpg"), "{}", p.display());
    }
    let src = include_str!("../media_manager.rs");
    let body = src.split("fn make_video_poster(").nth(1).unwrap().split("\n}").next().unwrap();
    assert!(!body.contains("with_extension(\"part.jpg\")"), "the video poster must not use a shared temp name");
}

#[test]
fn the_poster_cache_drops_old_posters_and_stale_temp_files_only() {
    let dir = std::env::temp_dir().join(format!("{}-test-poster-prune-{}", brand::SLUG, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let day = Duration::from_secs(24 * 3600);
    let now = SystemTime::now();
    let make = |name: &str, age: Duration| {
        let f = fs::File::create(dir.join(name)).unwrap();
        f.set_modified(now - age).unwrap();
    };
    make("old.jpg", day * 31);
    make("recent.jpg", day * 29);
    make("stale.1-1.part", day * 2);
    make("stale-video.1-2.part.jpg", day * 2);
    make("busy.1-3.part", Duration::from_secs(60));
    make("other.txt", day * 90);

    assert_eq!(prune_poster_cache_in(&dir, now), 3);
    let mut left: Vec<String> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    left.sort();
    assert_eq!(left, ["busy.1-3.part", "other.txt", "recent.jpg"]);
    assert_eq!(prune_poster_cache_in(&dir.join("missing"), now), 0);

    let _ = fs::remove_dir_all(&dir);
}

// Two overlapping open calls must not both build the window: the second would fail on the
// taken label (and, for the camera, reset a permission answer already given). The claim is
// taken before anything is built or reset, and the window is looked up again once it is held.
#[test]
fn the_manager_and_camera_windows_are_built_under_a_one_at_a_time_claim() {
    let manager = include_str!("../media_manager.rs").replace("\r\n", "\n");
    let body = manager.split("pub(crate) async fn open_media_manager").nth(1).unwrap();
    let claim = body.find("FlagClaim::take(&OPENING)").expect("manager claim");
    assert!(body[claim..].contains("get_webview_window(MANAGER_WIN_LABEL)"), "re-check after the claim");
    assert!(claim < body.find("WebviewWindowBuilder::new").unwrap(), "claim before the build");

    let camera = include_str!("../camera.rs").replace("\r\n", "\n");
    let body = camera.split("pub async fn open_camera_window").nth(1).unwrap();
    let claim = body.find("FlagClaim::take(&OPENING)").expect("camera claim");
    assert!(body[claim..].contains("get_webview_window(CAMERA_WIN_LABEL)"), "re-check after the claim");
    assert!(claim < body.find("CAM_PERMISSION_READY.store(false").unwrap(), "claim before the permission reset");
    assert!(claim < body.find("WebviewWindowBuilder::new").unwrap(), "claim before the build");
}

#[cfg(windows)]
#[test]
fn delete_for_good_leaves_the_sidecars_of_a_take_it_cannot_remove() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = scratch_dir("mm", "held");
    let trash = dir.join("verworfen");
    fs::create_dir_all(&trash).unwrap();
    let video = trash.join("rec-a.mp4");
    let sides = [video.with_extension("mic.wav"), sidecar_path(&video, KEYS_SIDECAR_EXT), sidecar_path(&video, CAM_SIDECAR_EXT)];
    for p in sides.iter().chain([&video]) {
        fs::write(p, b"x").unwrap();
    }
    // Shared for reading and writing, not for deleting: what a player does with an open file.
    let held = fs::OpenOptions::new().read(true).share_mode(1 | 2).open(&video).unwrap();
    assert!(!delete_discarded_recording_now_impl(&dir.to_string_lossy(), "rec-a.mp4", &dir));
    assert!(sides.iter().all(|p| p.is_file()), "the sidecars stay with the video that stayed");
    discard_or_remove_take(&video, &dir.join("no-such-root").join("x"));
    assert!(video.is_file() && sides.iter().all(|p| p.is_file()), "a cancelled take that cannot be removed keeps them too");
    drop(held);
    assert!(delete_discarded_recording_now_impl(&dir.to_string_lossy(), "rec-a.mp4", &dir));
    assert!(sides.iter().all(|p| !p.exists()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_chosen_folder_that_cannot_be_read_is_an_error_not_an_empty_list() {
    let dir = scratch_dir("mm", "gone");
    let gone = dir.join("not-there");
    for kind in [MediaKind::Recordings, MediaKind::Screenshots] {
        let listed = format!("{:?}", list_media_in(kind, &gone));
        assert!(listed.starts_with("Err(\"folder-unreachable:"), "{listed}");
        let discarded = format!("{:?}", list_discarded_in(kind, &gone));
        assert!(discarded.starts_with("Err(\"folder-unreachable:"), "{discarded}");
        // The folder is there, only nothing was ever discarded.
        let none = format!("{:?}", list_discarded_in(kind, &dir));
        assert_eq!(none, "Ok([])");
    }
    let stats = format!("{:?}", video_folder_stats_impl(&gone.to_string_lossy(), &gone));
    assert!(stats.starts_with("Err(\"folder-unreachable:"), "{stats}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn only_the_default_folder_that_was_never_made_counts_as_empty() {
    let dir = scratch_dir("mm", "default");
    let missing = dir.join("never-made");
    let not_found = std::io::Error::from(std::io::ErrorKind::NotFound);
    assert_eq!(unread_folder(&not_found, &missing, &missing), Ok(()));
    assert!(unread_folder(&not_found, &missing, &dir.join("default")).is_err());
    let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
    assert!(unread_folder(&denied, &missing, &missing).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_poster_asked_for_twice_is_made_once() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let dir = scratch_dir("mm", "poster-twice");
    let dest = dir.join("poster.jpg");
    let runs = AtomicUsize::new(0);
    // All slots but one are taken, so the two requests run one after the other.
    let mut taken: Vec<PosterSlot> = (0..POSTER_PARALLEL).map(|_| acquire_poster_slot(|| false).unwrap()).collect();
    std::thread::scope(|s| {
        let ask = || {
            poster_in_slot(&dest, || false, || {
                runs.fetch_add(1, Ordering::SeqCst);
                fs::write(&dest, b"jpg").is_ok()
            })
        };
        let (a, b) = (s.spawn(ask), s.spawn(ask));
        std::thread::sleep(Duration::from_millis(100));
        taken.pop();
        assert!(a.join().unwrap().is_some() && b.join().unwrap().is_some());
    });
    assert_eq!(runs.load(Ordering::SeqCst), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_undo_restores_the_file_just_discarded_not_an_older_one_of_the_same_name() {
    let dir = scratch_dir("mm", "same-name");
    let names = ["Screenshot-a.png".to_string()];
    for content in ["older", "newer"] {
        fs::write(dir.join(&names[0]), content).unwrap();
        let moved = media_discard_in(MediaKind::Screenshots, &dir, &names, &[]);
        if content == "newer" {
            assert_ne!(moved[0].held, names[0], "the holding folder already has the name");
            assert!(media_restore_in(MediaKind::Screenshots, &dir, &moved[0].held, &moved[0].name));
        }
    }
    assert_eq!(fs::read(dir.join(&names[0])).unwrap(), b"newer");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_restored_file_has_the_write_time_it_had_before_the_discard() {
    for (kind, name) in [(MediaKind::Screenshots, "Screenshot-a.png"), (MediaKind::Recordings, "rec-a.mp4")] {
        let dir = scratch_dir("mm", "old-time");
        let src = dir.join(name);
        fs::write(&src, b"x").unwrap();
        // Whole seconds: the marker holds milliseconds.
        let then = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        fs::OpenOptions::new().write(true).open(&src).unwrap().set_modified(then).unwrap();
        let moved = media_discard_in(kind, &dir, &[name.to_string()], &[]);
        assert!(media_restore_in(kind, &dir, &moved[0].held, name));
        assert_eq!(fs::metadata(&src).unwrap().modified().unwrap(), then);
        assert!(!time_marker_path(&discard_trash_dir(&dir).join(&moved[0].held)).exists(), "the marker leaves with its file");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn the_manager_knows_which_prompts_use_a_file() {
    let root = Path::new(r"C:\Clips");
    let prompt = |name: &str, file: &str, icon: &str| Prompt { name: name.into(), file_path: file.into(), icon_path: icon.into(), ..Default::default() };
    let prompts = [
        prompt("attached", r"c:\clips\REC-a.mp4", ""),
        prompt("picture", "", "C:/Clips/rec-a.mp4"),
        prompt("both", r"C:\Clips\rec-a.mp4", r"C:\Clips\rec-b.mp4"),
        prompt("elsewhere", r"C:\Other\rec-a.mp4", ""),
        prompt("plain", "", ""),
    ];
    let names = ["rec-a.mp4".to_string(), "rec-b.mp4".to_string()];
    assert_eq!(prompts_using(&prompts, root, &names), ["attached", "picture", "both"]);
    assert!(prompts_using(&prompts, root, &["rec-c.mp4".to_string()]).is_empty());
}
