use super::*;
use super::prompts_voice_common::*;
use super::prompts_voice_common::fn_body;

// The checks below compare multi-line source text; a checkout with Windows line endings
// must read the same as one with Unix endings.
macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

#[test]
fn resolved_image_text_only_recognizes_a_non_empty_picture_with_the_switch_on() {
    let calls = std::cell::Cell::new(0);
    let recognize = |img: &str| { calls.set(calls.get() + 1); format!("seen:{img}") };
    // Switch off: never even calls the recognizer, whatever the picture.
    assert_eq!(resolved_image_text("data:image/png;base64,AAA", false, recognize), "");
    assert_eq!(calls.get(), 0);
    // Picture removed: empties the field and never calls the recognizer either.
    assert_eq!(resolved_image_text("", true, recognize), "");
    assert_eq!(calls.get(), 0);
    // Switch on, a real picture: calls the recognizer exactly once and keeps
    // whatever it returns.
    assert_eq!(resolved_image_text("data:image/png;base64,AAA", true, recognize), "seen:data:image/png;base64,AAA");
    assert_eq!(calls.get(), 1);
}

// Recognition is a WinRT call that can take seconds and cannot run in a unit test, so this pins
// the structure: the section of add_prompt and update_prompt that holds the store lock never
// recognises a picture (that would freeze every command needing the store). A staged result
// that no longer fits is replaced by empty text, which the picture-text backfill fills later.
#[test]
fn picture_recognition_never_runs_while_the_store_lock_is_held() {
    let src = prompts_source();
    for (name, locked_from) in [
        ("pub(crate) async fn add_prompt(", "    let prompt = {\n        let mut store = lock(&state);"),
        ("pub(crate) async fn update_prompt(", "    let updated = {\n        let mut store = lock(&state);"),
    ] {
        let start = src.find(name).unwrap_or_else(|| panic!("{name} exists"));
        let body = &src[start..];
        let body = &body[..body.find("\n}\n").expect("function end")];
        let locked = &body[body.find(locked_from).unwrap_or_else(|| panic!("{name} has its locked section"))..];
        for call in ["ocr_index_text(", "resolved_image_text("] {
            assert!(!locked.contains(call), "{name} must not call {call} while the store lock is held");
        }
    }
}

#[test]
fn an_auto_picked_fallback_engine_is_not_cached_under_the_requested_tag() {
    ocr::ensure_winrt();
    let tag = "xx-NoSuchPack";
    // Whatever the machine has installed (or an error when nothing is), the unavailable tag
    // must stay uncached, or a pack installed later outside the app would never be picked up.
    let _ = ocr::resolve_engine(tag, true);
    assert!(!ocr::engine_cached(tag));
}

#[test]
fn a_fallback_engine_is_not_cached_under_auto() {
    ocr::ensure_winrt();
    let Ok((engine, _)) = ocr::create_auto_engine() else {
        println!("skipped: no recognition language is installed");
        return;
    };
    let mut cache = std::collections::HashMap::new();
    assert!(ocr::resolve_in(&mut cache, "auto", true, || Ok((engine.clone(), true))).is_ok());
    assert!(!cache.contains_key("auto"), "a pack installed later would never be picked up");
    assert!(ocr::resolve_in(&mut cache, "auto", true, || Ok((engine.clone(), false))).is_ok());
    assert!(cache.contains_key("auto"));
}

#[test]
fn the_ocr_file_picker_offers_only_the_types_the_check_accepts() {
    let src = include_str!("../images.rs");
    let cmd = src.split("pub(crate) async fn pick_file_path").nth(1).unwrap().split("pub(crate) async fn pick_media_file_path").next().unwrap();
    assert!(
        cmd.contains("images_only == Some(true)") && cmd.contains("&OCR_IMAGE_EXTS)"),
        "the filter must be built from the extensions ocr_validate_path accepts"
    );
    // A missing file fails on the file check, not on the type check, for every offered type.
    for ext in OCR_IMAGE_EXTS {
        assert_ne!(ocr_validate_path(&format!("no-such-dir/file.{ext}")), Err("unsupported image type".to_string()), "{ext}");
    }
}

#[test]
fn index_text_reports_a_missing_recognition_language_instead_of_an_empty_text() {
    let url = real_png_data_url();
    // The one systemic failure ends a whole pass; the pass must not count it as pictures read.
    assert_eq!(index_text_via(&url, 100, |_| Err("ocr-no-language".to_string())), Err("ocr-no-language".to_string()));
    // Any other per-picture failure is just "nothing to index".
    assert_eq!(index_text_via(&url, 100, |_| Err("boom".to_string())), Ok(String::new()));
    // A read text is capped; a picture that does not decode never reaches the engine.
    assert_eq!(index_text_via(&url, 3, |_| Ok("invoice".to_string())), Ok("inv".to_string()));
    assert_eq!(index_text_via("data:image/png;base64,AAA", 100, |_| panic!("not decodable")), Ok(String::new()));
}

#[test]
fn the_backfill_pass_ends_with_the_checked_error_not_a_done_state() {
    let src = include_str!("../ocr_cmds.rs");
    let cmd = src.split("pub(crate) async fn ocr_index_backfill").nth(1).unwrap().split("pub(crate) async fn ocr_capabilities(").next().unwrap();
    assert!(cmd.contains("ocr_index_text_checked("), "the pass must use the checked read");
    assert!(!cmd.contains("ocr_index_text("), "the unchecked read would count an unreadable picture as done");
}

#[test]
fn clear_image_text_empties_every_index_and_reports_whether_it_changed() {
    let mut prompts = vec![image_text_prompt("a", "invoice total"), image_text_prompt("b", ""), image_text_prompt("c", "receipt")];
    assert!(clear_image_text(&mut prompts));
    assert!(prompts.iter().all(|p| p.image_text.is_empty()));
    assert!(!clear_image_text(&mut prompts), "nothing left to clear the second time");
}

#[test]
fn image_text_matches_is_empty_with_the_switch_off_even_for_a_real_hit() {
    let prompts = vec![image_text_prompt("a", "invoice total due friday")];
    assert!(image_text_matches(&prompts, false, "invoice", None).is_empty());
}

#[test]
fn image_text_matches_finds_a_case_insensitive_substring_and_skips_empty_queries() {
    let prompts = vec![
        image_text_prompt("a", "Invoice Total Due Friday"),
        image_text_prompt("b", "just a landscape photo, no text"),
        image_text_prompt("c", ""),
    ];
    assert_eq!(image_text_matches(&prompts, true, "invoice", None), vec!["a".to_string()]);
    assert!(image_text_matches(&prompts, true, "   ", None).is_empty(), "a blank query must match nothing, not everything");
    assert!(image_text_matches(&prompts, true, "zzz-no-such-word", None).is_empty());
}

#[test]
fn window_prompt_drops_only_the_picture_text() {
    let mut p = image_text_prompt("a", "invoice total due friday");
    p.name = "Invoice".into();
    p.text = "body".into();
    let shown = window_prompt(p.clone());
    assert!(shown.image_text.is_empty());
    p.image_text.clear();
    assert_eq!(serde_json::to_value(&shown).unwrap(), serde_json::to_value(&p).unwrap());
}

// The picture text never reaches a window: every command that hands a whole Prompt to the
// caller, and every prompt-updated emit, passes it through window_prompt. These commands need
// a running app, so the check reads their source.
#[test]
fn every_whole_prompt_sent_to_a_window_goes_through_window_prompt() {
    let crud = source!("../prompts_crud.rs");
    let versions = source!("../prompts_versions.rs");
    let get = fn_body(&crud, "pub(crate) async fn get_prompt(");
    assert!(get.contains("window_prompt(p.clone())"), "get_prompt returns the stored prompt");
    let add = fn_body(&crud, "pub(crate) async fn add_prompt(");
    assert!(add.contains("Ok(window_prompt(fresh.clone()))") && add.contains("Ok(window_prompt(prompt))"), "add_prompt returns the new prompt");
    let update = fn_body(&crud, "pub(crate) async fn update_prompt(");
    assert!(update.contains("app.emit(\"prompt-updated\", update_payload(p.clone()))"), "update_prompt emits the stored prompt");
    let restore = fn_body(&versions, "pub(crate) async fn restore_version(");
    assert!(restore.contains("app.emit(\"prompt-updated\", update_payload(stored.clone()))"), "restore_version emits the stored prompt");
    assert!(restore.contains("window_prompt(opened)"), "restore_version returns the opened copy");
    // Turning an entry confidential, or back, reaches the open windows once the store is free.
    let vault = source!("../vault_unlock.rs");
    let secret = fn_body(&vault, "pub(crate) async fn set_prompt_secret(");
    let freed = secret.find("drop(store);").expect("set_prompt_secret releases the store before it emits");
    assert!(
        secret[freed..].contains("app.emit(\"prompt-updated\", update_payload(p))"),
        "set_prompt_secret tells the open windows"
    );
    // A colour change of many prompts has to reach the open pills and folder windows too.
    let batch = source!("../prompts_batch.rs");
    let views = source!("../views.rs");
    for (name, body) in [
        ("batch_prompts", fn_body(&batch, "pub(crate) async fn batch_prompts(")),
        ("remap_colors", fn_body(&views, "pub(crate) fn remap_colors(")),
    ] {
        assert!(body.contains("app.emit(\"prompt-updated\", update_payload(p))"), "{name} recolours prompts silently");
    }
    for (name, src) in [("prompts_crud.rs", &crud), ("prompts_versions.rs", &versions), ("vault_unlock.rs", &vault), ("prompts_batch.rs", &batch), ("views.rs", &views)] {
        for line in src.lines().filter(|l| l.contains("\"prompt-updated\"")) {
            assert!(line.contains("update_payload("), "{name} emits a prompt without update_payload: {line}");
        }
    }
}

// import_prompts refuses a file that changed since preview_import hashed
// it (the real gate is a one-line `!=` compare in import_prompts itself,
// which needs a live AppHandle to exercise directly: this proves the
// hash it compares against actually distinguishes an edited file from
// the original and is stable for an unchanged one).
#[test]
fn import_file_hash_changes_with_the_file_content() {
    let original = import_file_hash(b"name,text\r\nA,B\r\n");
    let edited = import_file_hash(b"name,text\r\nA,C\r\n");
    assert_ne!(original, edited);
    assert_eq!(original, import_file_hash(b"name,text\r\nA,B\r\n"));
}

// Structural fix, no red unit test: a write that fails half-way cannot be provoked on demand.
#[test]
fn the_ocr_temp_guard_exists_before_the_png_is_written() {
    let src = source!("../ocr.rs");
    for save in ["im.save(&out)", "crop.save(&path)"] {
        let at = src.find(save).expect(save);
        let guard = src[..at].rfind("TempFileGuard(Some(").expect("guard");
        assert!(at - guard < 400, "the guard sits right before {save}");
    }
}

// The crop view needs the command in the handler list and the main window's permission.
#[test]
fn the_ocr_data_command_is_registered_and_allowed() {
    assert!(source!("../lib.rs").contains("ocr_cmds::ocr_image_data,"));
    assert!(include_str!("../../capabilities/default.json").contains("\"allow-ocr-image-data\""));
    assert!(include_str!("../../../tests/ui/tauri_stub.js").contains("ocr_image_data"));
}

// Structural fix, no red unit test: a panicking decoder inside the blocking pool cannot be
// provoked without the real engine.
#[test]
fn a_failed_ocr_index_worker_marks_the_job_as_error() {
    let src = source!("../ocr_cmds.rs");
    let body = src.split("pub(crate) async fn ocr_index_backfill").nth(1).unwrap().split("pub(crate) async fn ocr_capabilities(").next().unwrap();
    let at = body.find("Err(e) => {").expect("join error arm");
    let arm = &body[at..at + 200];
    assert!(arm.contains("push_bg_op(&app, \"ocr-index\", \"ocr-index\", \"error\""), "{arm}");
}

#[test]
fn ocr_reads_only_a_file_picked_this_session() {
    let p = std::env::temp_dir().join(format!("ocr_picked_gate_{}.png", std::process::id()));
    std::fs::write(&p, b"not really a png").unwrap();
    let raw = p.to_str().unwrap();
    assert_eq!(ocr_picked_path(raw).unwrap_err(), "not a picked file");
    crate::asset_scope::grant_picked_file(raw);
    assert_eq!(ocr_picked_path(raw).unwrap(), p);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn adding_a_prompt_runs_copy_probe_and_ocr_off_the_runtime() {
    let src = prompts_source();
    for signature in ["async fn add_prompt(", "async fn update_prompt("] {
        let body = fn_body(&src, signature);
        let spawn = body.find("spawn_blocking").unwrap_or_else(|| panic!("{signature} spawns a blocking worker"));
        for call in [".stage(", "probe_media_meta(", "resolved_image_text("] {
            let at = body.find(call).unwrap_or_else(|| panic!("{signature} calls {call}"));
            assert!(spawn < at, "{signature}: {call} must run on a blocking worker");
        }
    }
}

// Windows unloads the recognition library once no thread keeps the multithreaded apartment open,
// and a stored engine then points into nothing. A pool thread that sat idle ends that way.
#[test]
fn a_stored_engine_outlives_the_thread_that_made_it() {
    let made = std::thread::spawn(|| {
        ocr::ensure_winrt();
        ocr::create_auto_engine().ok().map(|(engine, _)| engine)
    })
    .join()
    .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(200));
    let apartment = std::thread::spawn(|| {
        let mut kind = Default::default();
        let mut qualifier = Default::default();
        unsafe { windows::Win32::System::Com::CoGetApartmentType(&mut kind, &mut qualifier) }.map_err(|e| e.to_string())
    })
    .join()
    .unwrap();
    assert!(apartment.is_ok(), "the apartment closed with its last thread: {apartment:?}");
    let Some(engine) = made else {
        println!("skipped: no recognition language is installed");
        return;
    };
    assert!(engine.RecognizerLanguage().is_ok(), "the stored engine still answers");
}
