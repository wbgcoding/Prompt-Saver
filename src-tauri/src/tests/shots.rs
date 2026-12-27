use super::*;

// ---- the backfill never writes text for a picture that is gone ----

#[test]
fn backfill_text_is_dropped_when_the_picture_changed_meanwhile() {
    let mut p = test_prompt("a");
    p.image = "data:image/png;base64,NEW".to_string();
    p.image_text = String::new();
    assert!(!apply_backfill_text(&mut p, "data:image/png;base64,OLD", "old words".to_string()));
    assert!(p.image_text.is_empty());
    p.image = String::new();
    assert!(!apply_backfill_text(&mut p, "data:image/png;base64,OLD", "old words".to_string()));
    assert!(p.image_text.is_empty());
    p.image = "data:image/png;base64,SAME".to_string();
    assert!(apply_backfill_text(&mut p, "data:image/png;base64,SAME", "words".to_string()));
    assert_eq!(p.image_text, "words");
    assert!(!apply_backfill_text(&mut p, "data:image/png;base64,SAME", "other".to_string()));
    assert_eq!(p.image_text, "words");
}

// ---- text recognition sees a photo upright ----

// A 2x1 JPEG carrying an EXIF Orientation tag of 6 (rotate 90 degrees clockwise).
pub(super) fn jpeg_with_orientation(orientation: u8) -> Vec<u8> {
    let mut plain = Vec::new();
    image::DynamicImage::new_rgb8(2, 1)
        .write_to(&mut std::io::Cursor::new(&mut plain), image::ImageFormat::Jpeg)
        .unwrap();
    let mut exif: Vec<u8> = b"Exif\0\0MM\0*\0\0\0\x08".to_vec();
    exif.extend_from_slice(&[0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, orientation, 0, 0, 0, 0, 0, 0]);
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
    out.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(&exif);
    out.extend_from_slice(&plain[2..]);
    out
}

#[test]
fn decode_image_oriented_applies_the_exif_rotation() {
    let bytes = jpeg_with_orientation(6);
    let raw = decode_image_mem(&bytes).expect("decodes");
    assert_eq!((raw.width(), raw.height()), (2, 1));
    let up = decode_image_oriented(image::ImageReader::new(std::io::Cursor::new(&bytes))).expect("decodes");
    assert_eq!((up.width(), up.height()), (1, 2));
    let flat = jpeg_with_orientation(1);
    let same = decode_image_oriented(image::ImageReader::new(std::io::Cursor::new(&flat))).expect("decodes");
    assert_eq!((same.width(), same.height()), (2, 1));
}

#[test]
fn decode_image_oriented_handles_every_orientation_tag() {
    // (tag, expected size of the 2x1 source after the transform)
    for (tag, size) in [(1u8, (2, 1)), (2, (2, 1)), (3, (2, 1)), (4, (2, 1)), (5, (1, 2)), (6, (1, 2)), (7, (1, 2)), (8, (1, 2)), (0, (2, 1)), (9, (2, 1))] {
        let bytes = jpeg_with_orientation(tag);
        let img = decode_image_oriented(image::ImageReader::new(std::io::Cursor::new(&bytes))).expect("decodes");
        assert_eq!((img.width(), img.height()), size, "orientation tag {tag}");
    }
}

#[test]
fn save_screenshot_skips_a_name_taken_by_a_directory() {
    let dir = std::env::temp_dir().join(format!("{}-shotdir-{}", brand::TEMP_PREFIX, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("Shot.png")).unwrap();
    let p = save_screenshot(b"x", &dir, "Shot", "png");
    assert!(p.ends_with("Shot (2).png"), "{p}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn decode_image_oriented_enforces_the_alloc_cap() {
    let mut png = Vec::new();
    image::DynamicImage::new_rgba8(100, 100)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let mut tight = image::Limits::default();
    tight.max_alloc = Some(1000);
    let r = decode_image_with_orientation_limits(image::ImageReader::new(std::io::Cursor::new(&png)), tight);
    assert!(r.is_none(), "40000 decoded bytes must exceed a 1000 byte cap");
    assert!(decode_image_mem_oriented(&png).is_some());
}

#[test]
fn a_cancelled_capture_leaves_no_folder_file() {
    let dir = std::env::temp_dir().join(format!("{}-cancel-{}", brand::TEMP_PREFIX, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let path = save_screenshot(b"x", &dir, "Screenshot-cancel", "png");
    assert!(Path::new(&path).exists());
    discard_cancelled_file(&path);
    assert!(!Path::new(&path).exists());
    discard_cancelled_file("");
    let _ = fs::remove_dir_all(&dir);
}

// ---- two shots with the same stem never overwrite each other ----

#[test]
fn save_screenshot_keeps_both_files_for_the_same_stem() {
    let dir = std::env::temp_dir().join(format!("{}-shot-{}", brand::TEMP_PREFIX, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let first = save_screenshot(b"one", &dir, "Screenshot-2026-01-01_00-00-00", "png");
    let second = save_screenshot(b"two", &dir, "Screenshot-2026-01-01_00-00-00", "png");
    assert!(!first.is_empty() && !second.is_empty());
    assert_ne!(first, second);
    assert_eq!(fs::read(&first).unwrap(), b"one");
    assert_eq!(fs::read(&second).unwrap(), b"two");
    let _ = fs::remove_dir_all(&dir);
}

// ---- an edited shot takes the place of the auto-saved file ----

#[test]
fn replace_screenshot_keeps_the_name_and_swaps_the_bytes() {
    let dir = std::env::temp_dir().join(format!("{}-replace-{}", brand::TEMP_PREFIX, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let old = save_screenshot(b"before", &dir, "Screenshot-2026-01-01_00-00-00", "png");
    let got = replace_screenshot(b"after", Path::new(&old), "png").expect("replaced");
    assert_eq!(got, old, "same name, no (2) suffix");
    assert_eq!(fs::read(&old).unwrap(), b"after");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "no stray temp or second file");
    // another format: the name stays, the extension follows, the old file is gone
    let got = replace_screenshot(b"jpeg", Path::new(&old), "jpg").expect("replaced");
    assert!(got.ends_with("Screenshot-2026-01-01_00-00-00.jpg"), "{got}");
    assert_eq!(fs::read(&got).unwrap(), b"jpeg");
    assert!(!Path::new(&old).exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn replace_screenshot_leaves_the_old_file_when_the_write_fails() {
    let dir = std::env::temp_dir().join(format!("{}-replace-fail-{}", brand::TEMP_PREFIX, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let old = save_screenshot(b"before", &dir, "Screenshot-2026-01-01_00-00-01", "png");
    // the target name of the new format is taken by a directory: the write cannot succeed
    fs::create_dir_all(dir.join("Screenshot-2026-01-01_00-00-01.jpg")).unwrap();
    assert!(replace_screenshot(b"after", Path::new(&old), "jpg").is_none());
    assert_eq!(fs::read(&old).unwrap(), b"before");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn replace_screenshot_never_overwrites_a_file_of_the_other_format() {
    let dir = std::env::temp_dir().join(format!("{}-replace-keep-{}", brand::TEMP_PREFIX, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let old = save_screenshot(b"png shot", &dir, "Screenshot-2026-01-01_00-00-02", "png");
    let other = save_screenshot(b"jpg shot", &dir, "Screenshot-2026-01-01_00-00-02", "jpg");
    assert!(replace_screenshot(b"edited", Path::new(&old), "jpg").is_none());
    assert_eq!(fs::read(&other).unwrap(), b"jpg shot", "the existing file keeps its bytes");
    assert_eq!(fs::read(&old).unwrap(), b"png shot", "the old file stays for the caller's fallback save");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn own_screenshot_gate_only_passes_our_files_in_a_save_folder() {
    let name = format!("Screenshot-gate-{}.png", std::process::id());
    let ours = std::env::temp_dir().join(&name);
    fs::write(&ours, b"x").unwrap();
    assert!(own_screenshot_in_save_dir(&ours, ""));
    let foreign = std::env::temp_dir().join(format!("notes-gate-{}.png", std::process::id()));
    fs::write(&foreign, b"x").unwrap();
    assert!(!own_screenshot_in_save_dir(&foreign, ""), "not a screenshot name");
    assert!(!own_screenshot_in_save_dir(&std::env::temp_dir().join("Screenshot-missing-file.png"), ""), "missing file");
    let nested = std::env::temp_dir().join(format!("{}-gate-{}", brand::TEMP_PREFIX, std::process::id()));
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join(&name), b"x").unwrap();
    assert!(!own_screenshot_in_save_dir(&nested.join(&name), ""), "a folder we never save to");
    let _ = fs::remove_file(&ours);
    let _ = fs::remove_file(&foreign);
    let _ = fs::remove_dir_all(&nested);
}

#[test]
fn a_refusing_folder_ends_the_name_search() {
    use std::io::ErrorKind::{AlreadyExists, NotFound, PermissionDenied};
    assert!(try_next_shot_name(AlreadyExists, false));
    assert!(try_next_shot_name(PermissionDenied, true), "a directory of that name");
    assert!(!try_next_shot_name(PermissionDenied, false), "no file may be created here");
    assert!(!try_next_shot_name(NotFound, false));
}

// ---- the default folders follow the folder Windows names ----

#[test]
fn default_folders_follow_the_known_folder_unless_the_old_one_holds_files() {
    let root = scratch_dir("shots", "media-home");
    let profile = root.join("user");
    let moved = root.join("moved");
    let pick = |known: Option<&Path>| default_media_dir_from(known.map(Path::to_path_buf), Some(profile.clone()), MediaHome::Pictures, "Screenshots");
    let old = profile.join("Pictures").join("Screenshots");

    assert_eq!(pick(Some(&moved)), moved.join("Screenshots"));
    assert_eq!(pick(None), old, "no answer from Windows");
    fs::create_dir_all(old.join("empty")).unwrap();
    fs::write(old.join("desktop.ini"), b"x").unwrap();
    assert_eq!(pick(Some(&moved)), moved.join("Screenshots"), "nothing of the user's in the old folder");
    fs::write(old.join("empty").join("Screenshot-1.png"), b"x").unwrap();
    assert_eq!(pick(Some(&moved)), old, "a file one folder down counts");
    fs::write(old.join("Screenshot-2.png"), b"x").unwrap();
    assert_eq!(pick(Some(&moved)), old);
    assert_eq!(media_home_from(Some(moved.clone()), Some(profile.clone()), MediaHome::Videos), moved);
    assert_eq!(media_home_from(None, Some(profile.clone()), MediaHome::Videos), profile.join("Videos"));
    let _ = fs::remove_dir_all(&root);
}

// ---- a saved file's bytes match the extension it was saved under ----

#[test]
fn format_for_extension_reads_the_supported_names() {
    assert_eq!(format_for_extension(Path::new("a/shot.PNG")), Some("png"));
    assert_eq!(format_for_extension(Path::new("shot.jpg")), Some("jpeg"));
    assert_eq!(format_for_extension(Path::new("shot.JPEG")), Some("jpeg"));
    assert_eq!(format_for_extension(Path::new("shot.webp")), Some("webp"));
    assert_eq!(format_for_extension(Path::new("shot.bmp")), Some("bmp"));
    assert_eq!(format_for_extension(Path::new("shot.txt")), None);
    assert_eq!(format_for_extension(Path::new("shot")), None);
    // every named format round-trips through the extension the encoder writes
    for f in ["png", "jpeg", "webp", "bmp"] {
        let name = format!("x.{}", screenshot_format_ext(f));
        assert_eq!(format_for_extension(Path::new(&name)), Some(f));
    }
}

#[test]
fn a_picked_file_name_decides_the_format_written() {
    let mut png = Vec::new();
    image::DynamicImage::new_rgba8(8, 8)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let jpeg = reencode_screenshot_bytes(&png, "jpeg", 90).unwrap();
    assert!(jpeg.starts_with(&[0xFF, 0xD8]));
    // the editor said JPEG, the name says .png: PNG bytes
    let got = bytes_for_picked_path(Path::new("shot.png"), "jpg", jpeg.clone(), &png, 90).unwrap();
    assert!(got.starts_with(&[0x89, b'P', b'N', b'G']), "a .png name must hold PNG bytes");
    // name and format agree, or the name says nothing: the encoded bytes go as they are
    assert_eq!(bytes_for_picked_path(Path::new("shot.jpg"), "jpg", jpeg.clone(), &png, 90).unwrap(), jpeg);
    assert_eq!(bytes_for_picked_path(Path::new("shot.JPEG"), "jpg", jpeg.clone(), &png, 90).unwrap(), jpeg);
    assert_eq!(bytes_for_picked_path(Path::new("shot"), "jpg", jpeg.clone(), &png, 90).unwrap(), jpeg);
    assert_eq!(bytes_for_picked_path(Path::new("shot.dat"), "jpg", jpeg.clone(), &png, 90).unwrap(), jpeg);
    // a picture ending that cannot be written is refused, never filled with another format
    for name in ["shot.gif", "shot.TIFF"] {
        assert!(bytes_for_picked_path(Path::new(name), "png", png.clone(), &png, 90).is_err(), "{name}");
    }
}

// ---- a stale preview encode never lands in the slot ----

#[test]
fn a_stale_preview_encode_leaves_the_slot_alone() {
    let mut slot: Option<(u64, i32)> = None;
    assert!(!preview_slot_store(&mut slot, 2, 1, 7));
    assert!(slot.is_none());
    assert!(preview_slot_store(&mut slot, 2, 2, 9));
    assert_eq!(slot, Some((2, 9)));
}

// ---- a capture of a cancelled session finishes without side effects ----

#[test]
fn finalize_is_refused_for_a_session_that_ended_or_was_replaced() {
    assert!(finalize_allowed(2, 2, true));
    assert!(!finalize_allowed(1, 2, true));
    assert!(!finalize_allowed(1, 1, false));
}

// ---- the overlay hit-tests a window by its frame, not its client area ----

#[test]
fn snip_window_rect_prefers_the_frame() {
    let client = (0, 30, 100, 70);
    assert_eq!(snip_window_rect(Some((0, 0, 100, 100)), client), (0, 0, 100, 100));
    assert_eq!(snip_window_rect(None, client), client);
}

// ---- the install result file is read with its byte-order mark ----

#[test]
fn install_result_parses_past_a_byte_order_mark() {
    let ok = ocr::parse_install_result("\u{feff}{\r\n  \"ok\": true\r\n}\r\n").expect("parsed");
    assert!(ok.ok && ok.error.is_none());
    let bad = ocr::parse_install_result("\u{feff}{\"ok\":false,\"error\":\"x\"}").expect("parsed");
    assert!(!bad.ok);
    assert_eq!(bad.error.as_deref(), Some("x"));
    assert!(ocr::parse_install_result("{\"ok\":").is_none());
}

// ---- a start always brings up a window ----

#[test]
fn show_main_rebuilds_the_main_window_when_it_is_gone() {
    let mut builds = 0;
    let win = show_main_seam(None::<()>, || {
        builds += 1;
        Ok(())
    });
    assert_eq!(builds, 1, "a missing window must trigger exactly one rebuild");
    assert!(win.is_some());
}

#[test]
fn show_main_never_rebuilds_a_window_that_is_already_there() {
    let mut builds = 0;
    let win = show_main_seam(Some(()), || {
        builds += 1;
        Ok(())
    });
    assert_eq!(builds, 0, "an existing window must never be rebuilt");
    assert!(win.is_some());
}

#[test]
fn show_main_seam_gives_up_quietly_when_the_rebuild_itself_fails() {
    let win = show_main_seam(None::<()>, || {
        Err(tauri::Error::AssetNotFound("test".into()))
    });
    assert!(win.is_none());
}

#[test]
fn a_destroyed_main_window_ends_the_process() {
    let deadline = UNIX_EPOCH + Duration::from_secs(100);
    assert!(!watchdog_deadline_reached(UNIX_EPOCH + Duration::from_secs(99), deadline), "must not fire before the grace period is up");
    assert!(watchdog_deadline_reached(UNIX_EPOCH + Duration::from_secs(100), deadline), "must fire right at the deadline");
    assert!(watchdog_deadline_reached(UNIX_EPOCH + Duration::from_secs(200), deadline), "must fire well past the deadline too");
}

#[test]
fn the_screenshot_delete_recognises_only_current_names() {
    use crate::snip::is_own_screenshot_name as own;
    for ext in ["jpg", "png", "webp", "bmp", "tiff"] {
        assert!(own(&format!("Screenshot-2026-01-01.{ext}"), ext));
    }
    assert!(!own("Screenshot-2026-01-01.gif", "gif"));
    assert!(!own("holiday.png", "png"));
    assert!(!own("PromptSaver-2024-05-05.png", "png"), "the old brand-named shots are not ours any more");
}

#[test]
fn the_editor_save_accepts_only_a_plain_capture_stem() {
    use crate::snip::is_shot_stem as ok;
    assert!(ok("Screenshot-Explorer-2026-10-24_17-23-41"));
    assert!(ok("Screenshot-2026-10-24_17-23-41"));
    for bad in ["holiday", r"Screenshot-..\..\evil", "Screenshot-a/b", "Screenshot-C:x", "Screenshot-a.", "Screenshot-a ", "Screenshot-a\nb"] {
        assert!(!ok(bad), "{bad:?}");
    }
    assert!(!ok(&format!("Screenshot-{}", "a".repeat(200))));
}

// The checks below compare multi-line source text; a checkout with Windows line endings
// must read the same as one with Unix endings.
macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

#[test]
fn a_minimized_occluder_comes_back_maximized_only_when_it_was() {
    assert_eq!(restore_show_cmd(3), 3);
    assert_eq!(restore_show_cmd(1), 4);
    assert_eq!(restore_show_cmd(2), 4);
}

// Structural fix (the overlay window cannot be built without a running app), so the check
// reads the source: a failed overlay build must end the whole session, not just clear a flag.
#[test]
fn a_failed_overlay_build_ends_the_whole_snip_session() {
    let src = source!("../snip_window.rs");
    let arm = src.split("match build_snip_window(&app) {").nth(1).unwrap().split("Ok(w) => w,").nth(1).unwrap();
    let arm = arm.split("return Err(e);").next().unwrap();
    assert!(arm.contains("close_all_snip(&app)"));
    assert!(!arm.contains("SNIP_ACTIVE.store(false"), "clearing one flag leaves the rest of the session behind");
}

// Structural fix, no red unit test: the rect comes from a live window enumeration, which a unit
// test cannot fake. The pure choice (frame over client) is covered by snip_window_rect_prefers_the_frame.
#[test]
fn the_window_fallback_crops_the_frame_the_overlay_showed() {
    let src = source!("../capture.rs");
    // The rect comes from the one window probe, which crops the visible frame the overlay showed.
    let at = src.find("pub(crate) fn probe_window(").expect("probe");
    assert!(src[at..at + 600].contains("snip_window_rect(window_frame_rect(id)"));
    assert!(src.contains("match probe.rect"));
}

#[test]
fn an_attached_photo_previews_upright() {
    let dir = std::env::temp_dir().join(format!("ps-photo-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("sideways.jpg");
    // 2x1 pixels with an orientation flag of 6: shown upright it is 1x2.
    std::fs::write(&file, shots::jpeg_with_orientation(6)).unwrap();
    let url = image_file_preview(&file.to_string_lossy()).expect("previews");
    let img = decode_image_mem(&data_url_bytes(&url)).expect("the preview decodes");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!((img.width(), img.height()), (1, 2));
}

#[test]
fn the_camera_page_asks_for_the_permission_state_and_has_no_timer_fallback() {
    let js = source!("../../../ui/camera.js");
    assert!(js.contains("invoke(\"camera_permission_ready\")"), "the page must query the flag after listening");
    assert!(!js.contains("}, 1500)"), "no timer may count the permission as given");
    let lib = source!("../lib.rs");
    assert!(lib.contains("camera::camera_permission_ready"));
    camera::camera_permission_ready();
}

#[test]
fn pdf_preview_renders_the_first_page_as_png() {
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/src/tests/fixtures/preview.pdf");
    let path = winrt_file_path(fixture);
    let png = render_pdf_page(&path, Some(0))
        .expect("Windows PDF rendering succeeds")
        .expect("the fixture has a renderable first page");
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    let image = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
    assert!((995..=1000).contains(&image.width()), "width: {}", image.width());
    assert!((745..=755).contains(&image.height()), "height: {}", image.height());
}

// Structural fix, no red unit test: a z-order cycle cannot be provoked from a test.
#[test]
fn the_z_order_walk_is_bounded() {
    let src = source!("../capture.rs");
    let walk = &src[src.find("GetTopWindow(0)").unwrap()..];
    let walk = &walk[..walk.find("GetWindow(h, GW_HWNDNEXT)").unwrap()];
    assert!(walk.contains("for _ in 0..4096"), "the walk over windows needs an iteration cap");
    assert!(!walk.contains("while h != 0"));
}

// Structural fix, no red unit test: install_permission_handler cannot be made to fail in a test.
#[test]
fn a_camera_window_without_its_permission_handler_is_destroyed() {
    let src = source!("../camera.rs");
    let at = src.find("if let Err(e) = install_permission_handler(&app, &win) {").expect("error arm");
    let arm = &src[at..at + 120];
    assert!(arm.contains("win.destroy()"), "{arm}");
    assert!(!src.contains("install_permission_handler(&app, &win)?;"));
}

#[test]
fn a_camera_chunk_decodes_and_garbage_is_an_error() {
    assert_eq!(crate::camera::decode_camera_chunk("AQID").unwrap(), vec![1u8, 2, 3]);
    assert_eq!(crate::camera::decode_camera_chunk("").unwrap(), Vec::<u8>::new(), "an empty chunk is a no-op");
    assert!(crate::camera::decode_camera_chunk("not base64!").is_err());
    assert!(crate::camera::decode_camera_chunk("AQ#D").is_err());
}

#[test]
fn a_failed_camera_sidecar_write_is_reported() {
    let root = std::env::temp_dir().join(format!("ps-camside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let session = |dir: &std::path::Path| crate::camera::CamSession {
        output_path: dir.join("cam-1.webm"),
        companion_path: None,
        finishing: None,
    };
    // The folder does not exist, so the sidecar cannot be written.
    assert!(crate::camera::finalize_session(&session(&root.join("missing")), 5, None).is_err());
    std::fs::create_dir_all(&root).unwrap();
    assert!(crate::camera::finalize_session(&session(&root), 5, Some(7)).is_ok());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_failed_camera_finish_leaves_the_take_protected_from_the_sweep() {
    let root = std::env::temp_dir().join(format!("ps-camside-keep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let video = root.join("cam-1.webm");
    std::fs::write(&video, b"take").unwrap();
    // A folder where the sidecar belongs makes the sidecar write fail with the folder writable.
    std::fs::create_dir_all(crate::media_files::sidecar_path(&video, crate::media_files::CAM_SIDECAR_EXT)).unwrap();
    let session = crate::camera::CamSession { output_path: video.clone(), companion_path: None, finishing: None };
    assert!(crate::camera::finalize_session(&session, 5, None).is_err());
    assert!(crate::camera::is_kept_abandoned(&video), "the unreferenced take must not age out");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_desktop_freeze_runs_on_a_blocking_worker() {
    let src = source!("../snip_window.rs");
    let body = &src[src.find("let frozen = ").unwrap()..];
    let line = &body[..body.find(";\n").unwrap()];
    assert!(line.contains("spawn_blocking(freeze_desktop)"), "{line}");
    assert!(!src.contains("match freeze_desktop()"));
}

#[test]
fn a_camera_chunk_is_written_after_the_session_lock_is_released() {
    let src = source!("../camera.rs");
    let body = &src[src.find("pub async fn camera_append_chunk").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let write_at = body.find("write_all").unwrap();
    let open_at = body.find("OpenOptions::new()").unwrap();
    let lock_end = body.find("session.output_path.clone()").unwrap();
    assert!(lock_end < open_at && open_at < write_at, "the lock scope ends before the file is opened");
}

#[test]
fn an_overlapping_snip_session_adds_to_the_restore_set_instead_of_replacing_it() {
    let mut set = vec!["main".to_string()];
    crate::snip::merge_hidden_labels(&mut set, Vec::new());
    assert_eq!(set, ["main"], "a second hide pass that found nothing visible keeps the first session's windows");
    crate::snip::merge_hidden_labels(&mut set, vec!["main".to_string(), "float".to_string()]);
    assert_eq!(set, ["main", "float"], "no duplicates, new labels appended");
    let src = source!("../snip_window.rs");
    let body = &src[src.find("pub(crate) async fn begin_capture").unwrap()..];
    let body = &body[..body.find("
}
").unwrap()];
    assert!(body.contains("merge_hidden_labels(&mut SNIP_HID_APP"));
    assert!(!body.contains("*SNIP_HID_APP.lock().unwrap_or_else(|e| e.into_inner()) = hid"));
}

#[test]
fn a_destroyed_overlay_resets_the_whole_session_state() {
    let src = [source!("../snip.rs"), source!("../snip_window.rs")].join("\n");
    let at = src.find("WindowEvent::Destroyed").unwrap();
    let handler = &src[at..at + src[at..].find("});").unwrap()];
    assert!(handler.contains("reset_snip_session_state(&app_evt)"), "{handler}");
    let a = src.find("fn reset_snip_session_state").unwrap();
    let reset = &src[a..a + src[a..].find("
}
").unwrap()];
    for needle in ["SNIP_GEN.fetch_add", "remove_snip_preview()", "SNIP_ACTIVE.store(false", "SNIP_PRESENTED.store(false", "PICK_ACTIVE.store(false", ".clear()", "SnipMode::Capture"] {
        assert!(reset.contains(needle), "the shared reset must cover {needle}");
    }
    let c = src.find("pub(crate) fn close_all_snip").unwrap();
    let close = &src[c..c + src[c..].find("
}
").unwrap()];
    assert!(close.contains("reset_snip_session_state(app)"));
}

#[test]
fn a_clipboard_copy_that_cannot_happen_is_an_error_not_a_silent_false() {
    let undecodable = Err("could not decode image");
    assert_eq!(crate::images::copy_image_bytes_to_clipboard(b"not an image".to_vec(), true), undecodable);
    assert_eq!(crate::images::copy_image_bytes_to_clipboard(Vec::new(), false), undecodable);
}

#[test]
fn a_running_snip_session_keeps_its_mode_when_another_is_requested() {
    use crate::snip::{snip_mode_after_request, SnipMode};
    // Idle: the request arms the next session.
    assert!(snip_mode_after_request(false, SnipMode::Capture, SnipMode::Ocr) == SnipMode::Ocr);
    assert!(snip_mode_after_request(false, SnipMode::Ocr, SnipMode::Capture) == SnipMode::Capture);
    // A session is on its way: a normal screenshot must not turn into a text read, or back.
    assert!(snip_mode_after_request(true, SnipMode::Capture, SnipMode::Ocr) == SnipMode::Capture);
    assert!(snip_mode_after_request(true, SnipMode::Ocr, SnipMode::Capture) == SnipMode::Ocr);
    let src = include_str!("../snip.rs");
    let cmd = src.split("pub(crate) fn set_snip_mode").nth(1).unwrap().split("pub(crate) fn snip_mode_after_request").next().unwrap();
    assert!(cmd.contains("SNIP_ACTIVE.load"), "the command must consult the running session");
}

#[test]
fn save_screenshot_gives_up_when_the_folder_cannot_exist() {
    let blocker = std::env::temp_dir().join(format!("{}-shotblock-{}", brand::TEMP_PREFIX, std::process::id()));
    let _ = fs::remove_file(&blocker);
    fs::write(&blocker, b"a file where the folder would have to be").unwrap();
    assert_eq!(save_screenshot(b"x", &blocker.join("sub"), "Screenshot-x", "png"), "");
    let _ = fs::remove_file(&blocker);
}

#[test]
fn an_old_working_copy_is_swept_even_when_its_process_id_is_alive() {
    let name = format!("{}-openedit-abc-{}", brand::TEMP_PREFIX, std::process::id());
    assert!(openedit_dir_in_use(&name, None));
    assert!(openedit_dir_in_use(&name, Some(Duration::from_secs(3600))));
    assert!(!openedit_dir_in_use(&name, Some(OPENEDIT_HARD_CAP)));
}

// ---- a window shot's transparent corners keep the captured colour for JPEG and BMP ----

// A transparent pixel whose colour is the captured corner, as the window capture leaves it.
fn corner_pixel_rgba() -> Vec<u8> {
    vec![200, 120, 40, 0, 200, 120, 40, 255, 200, 120, 40, 255, 200, 120, 40, 255]
}

#[test]
fn bmp_drops_alpha_and_keeps_the_captured_colour() {
    let bytes = encode_screenshot(&corner_pixel_rgba(), 2, 2, "bmp", 90).unwrap();
    let px = image::load_from_memory(&bytes).unwrap().to_rgba8();
    assert_eq!(px.get_pixel(0, 0).0, [200, 120, 40, 255], "flattened onto black would read 0,0,0");
}

#[test]
fn jpeg_drops_alpha_and_keeps_the_captured_colour() {
    let mut rgba = Vec::new();
    for _ in 0..16 * 16 {
        rgba.extend_from_slice(&[200, 120, 40, 0]);
    }
    let bytes = encode_screenshot(&rgba, 16, 16, "jpeg", 95).unwrap();
    let px = image::load_from_memory(&bytes).unwrap().to_rgba8();
    let p = px.get_pixel(8, 8).0;
    assert!(p[0].abs_diff(200) < 12 && p[1].abs_diff(120) < 12 && p[2].abs_diff(40) < 12, "got {p:?}");
}

#[test]
fn png_and_webp_keep_the_transparent_corner() {
    for format in ["png", "webp"] {
        let bytes = encode_screenshot(&corner_pixel_rgba(), 2, 2, format, 90).unwrap();
        let px = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(px.get_pixel(0, 0).0[3], 0, "{format}");
        assert_eq!(px.get_pixel(1, 0).0[3], 255, "{format}");
    }
}

#[test]
fn capture_tools_guard_allows_default_and_explicit_on_and_refuses_off() {
    let mut flags = std::collections::HashMap::new();
    assert!(crate::require_capture_tools(&flags).is_ok());
    flags.insert(crate::CAPTURE_TOOLS_KEY.to_string(), false);
    assert_eq!(crate::require_capture_tools(&flags), Err(crate::CAPTURE_TOOLS_OFF.to_string()));
    flags.insert(crate::CAPTURE_TOOLS_KEY.to_string(), true);
    assert!(crate::require_capture_tools(&flags).is_ok());
}

#[test]
fn every_capture_command_keeps_its_capture_tools_guard() {
    // Direct guard: the body names require_capture_tools (also matches the `_for` variant).
    // open_snip is guarded indirectly through begin_capture, which carries the guard itself.
    const GUARDED: &[&str] = &[
        "open_picker", "open_recorder", "open_recorder_switch", "recorder_target_picked", "set_snip_mode",
        "pick_tile", "pick_color", "copy_pick_history_entry", "capture_region", "capture_window",
        "save_screenshot_now", "save_screenshot_as", "open_file_in_editor", "take_pending_edit_image",
        "ocr_image", "ocr_image_data", "ocr_index_backfill", "start_recording", "switch_recording_target",
        "finish_and_continue_recording", "pause_recording", "resume_recording", "stop_recording",
        "cancel_recording", "set_audio_muted", "show_rec_bar", "convert_recording",
        "crop_recording_to_used_area", "mux_mic_track", "open_video_editor",
        "extract_still_frame", "export_video", "export_recordings_batch", "open_camera_window",
        "camera_begin_recording", "open_media_manager", "media_open_in_main", "media_export_in_main",
        "begin_capture",
    ];
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let sources: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        .map(|p| std::fs::read_to_string(p).unwrap().replace("\r\n", "\n"))
        .collect();
    // Bodies of every `fn <name>` definition across the crate, up to the next closing brace at column 0.
    let bodies = |name: &str| -> Vec<String> {
        let needle = format!("fn {name}(");
        let mut out = Vec::new();
        for s in &sources {
            for (at, _) in s.match_indices(&needle) {
                let end = s[at..].find("\n}\n").map_or(s.len(), |e| at + e);
                out.push(s[at..end].to_string());
            }
        }
        out
    };
    for name in GUARDED {
        let found = bodies(name);
        assert!(!found.is_empty(), "no `fn {name}` found: update the capture guard list");
        assert!(
            found.iter().any(|b| b.contains("require_capture_tools")),
            "capture command `{name}` lost its require_capture_tools guard"
        );
    }
    let snip = bodies("open_snip");
    assert!(
        !snip.is_empty() && snip.iter().any(|b| b.contains("begin_capture")),
        "open_snip must go through begin_capture"
    );
}

// ---- the screenshot editor hands its image over as a raw request body ----

fn png_bytes(w: u32, h: u32) -> Vec<u8> {
    let mut png = Vec::new();
    image::DynamicImage::new_rgba8(w, h)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    png
}

#[test]
fn a_raw_body_is_the_image_and_a_json_body_is_refused() {
    use tauri::ipc::InvokeBody;
    let raw = InvokeBody::Raw(vec![1, 2, 3]);
    assert_eq!(&*raw_image_bytes(&raw).unwrap(), &[1u8, 2, 3][..]);
    let json = InvokeBody::Json(serde_json::json!({ "dataUrl": "data:image/png;base64,AA==" }));
    assert!(raw_image_bytes(&json).is_err(), "the old string argument is not accepted as bytes");
}

#[test]
fn a_json_number_array_body_is_read_as_bytes_after_the_postmessage_fallback() {
    use tauri::ipc::InvokeBody;
    // After a failed fetch-based call the page's Uint8Array arrives as a JSON array of numbers.
    let ok = InvokeBody::Json(serde_json::json!([0, 1, 254, 255]));
    assert_eq!(&*raw_image_bytes(&ok).unwrap(), &[0u8, 1, 254, 255][..]);
    for bad in [
        serde_json::json!([1, 256]),
        serde_json::json!([1, -1]),
        serde_json::json!([1, 2.5]),
        serde_json::json!([1, "2"]),
        serde_json::json!("abc"),
    ] {
        assert!(raw_image_bytes(&InvokeBody::Json(bad.clone())).is_err(), "{bad}");
    }
}

#[test]
fn an_oversize_json_number_array_is_refused_by_its_length() {
    // A real array at the ceiling would need gigabytes of JSON values, so the limit is a parameter.
    let items = vec![serde_json::Value::from(7u8); 4];
    assert_eq!(json_array_bytes(&items, 4).unwrap(), vec![7u8; 4]);
    let err = json_array_bytes(&items, 3).unwrap_err();
    assert!(err.contains("too large"), "{err}");
    // The oversize array is refused on its length even when an item is not a byte.
    let mut bad = items.clone();
    bad[3] = serde_json::Value::from("x");
    assert!(json_array_bytes(&bad, 3).unwrap_err().contains("too large"));
}

#[test]
fn an_oversize_raw_body_is_refused_and_the_ceiling_matches_the_old_data_url_limit() {
    use tauri::ipc::InvokeBody;
    // The base64 text of an image at the ceiling is the old data URL limit.
    assert_eq!(MAX_IMAGE_BODY_BYTES / 3 * 4, MAX_IMAGE_DATA_URL_BYTES / 4 * 3 / 3 * 4);
    const { assert!(MAX_IMAGE_BODY_BYTES / 3 * 4 <= MAX_IMAGE_DATA_URL_BYTES) };
    let at = InvokeBody::Raw(vec![0u8; MAX_IMAGE_BODY_BYTES as usize]);
    assert!(raw_image_bytes(&at).is_ok());
    let over = InvokeBody::Raw(vec![0u8; MAX_IMAGE_BODY_BYTES as usize + 1]);
    let err = raw_image_bytes(&over).unwrap_err();
    assert!(err.contains("too large"), "{err}");
}

#[test]
fn header_text_decodes_percent_encoded_utf8_and_skips_empty_values() {
    let mut h = tauri::http::HeaderMap::new();
    h.insert("x-stem", "Screenshot-Caf%C3%A9%20%2F%25".parse().unwrap());
    h.insert("x-empty", "".parse().unwrap());
    h.insert("x-broken", "100%".parse().unwrap());
    assert_eq!(header_text(&h, "x-stem").as_deref(), Some("Screenshot-Caf\u{e9} /%"));
    assert_eq!(header_text(&h, "x-empty"), None);
    assert_eq!(header_text(&h, "x-missing"), None);
    assert_eq!(header_text(&h, "x-broken").as_deref(), Some("100%"));
}

#[test]
fn the_raw_save_writes_the_bytes_under_the_capture_stem_in_the_chosen_format() {
    let dir = std::env::temp_dir().join(format!("{}-rawsave-{}", brand::TEMP_PREFIX, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let png = png_bytes(8, 4);
    let custom = dir.to_string_lossy().to_string();
    let path = store_screenshot_now(&png, "png", 90, &custom, Some("Screenshot-Edge-2026-01-01_00-00-00".to_string()), None)
        .unwrap()
        .expect("saved");
    assert!(path.ends_with("Screenshot-Edge-2026-01-01_00-00-00.png"), "{path}");
    let back = decode_image_mem(&fs::read(&path).unwrap()).expect("the file decodes");
    assert_eq!((back.width(), back.height()), (8, 4));
    // A stem that is not ours gets a fresh stamp; another format changes the extension.
    let other = store_screenshot_now(&png, "jpeg", 90, &custom, Some("..\\evil".to_string()), None).unwrap().expect("saved");
    assert!(other.contains("Screenshot-") && other.ends_with(".jpg"), "{other}");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    // Undecodable bytes are an error, not an empty file.
    assert!(store_screenshot_now(b"nope", "png", 90, &custom, None, None).is_err());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_raw_save_replaces_the_auto_saved_file_under_its_own_name() {
    let dir = std::env::temp_dir().join(format!("{}-rawreplace-{}", brand::TEMP_PREFIX, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let custom = dir.to_string_lossy().to_string();
    let old = save_screenshot(b"before", &dir, "Screenshot-2026-01-01_00-00-02", "png");
    let png = png_bytes(3, 3);
    let got = store_screenshot_now(&png, "png", 90, &custom, None, Some(old.clone())).unwrap().expect("replaced");
    assert_eq!(got, old);
    assert!(decode_image_mem(&fs::read(&old).unwrap()).is_some(), "the edited image took the file");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_screenshot_commands_read_the_image_from_the_raw_body() {
    let src = source!("../snip_save.rs");
    for name in ["fn save_screenshot_now", "fn save_screenshot_as", "fn copy_image_data"] {
        let at = src.find(name).unwrap_or_else(|| panic!("{name}"));
        let head = &src[at..at + 400];
        assert!(head.contains("tauri::ipc::Request") && !head.contains("data_url"), "{name} takes the raw request, not a data URL string");
    }
}
