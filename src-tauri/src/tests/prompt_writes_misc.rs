use super::*;
use super::md_sync_common::*;

// Structural check (no timing-based red exists for "the lock is not held
// during the copy"): in add_prompt the copy, the probe and the OCR pass all
// sit before the lock that inserts, and update_prompt stages the same three
// before its locked section.
#[test]
fn add_and_update_prompt_do_the_slow_work_before_the_insert_lock() {
    let src = production_sources();
    let body = |from: &str, to: &str| {
        assert_eq!(src.matches(from).count(), 1, "{from} must occur exactly once in the crate sources");
        let a = src.find(from).expect("start marker");
        let b = a + src[a..].find(to).expect("end marker");
        src[a..b].to_string()
    };
    let add = body("async fn add_prompt(", "pub(crate) fn add_placed_prompt_core(");
    let insert_lock = add.rfind(concat!("let mut store = lock(&", "state);")).expect("insert lock");
    for call in ["staged_copies.stage(", "probe_media_meta(", "ocr_index_text(img"] {
        let at = add.find(call).unwrap_or_else(|| panic!("{call} missing"));
        assert!(at < insert_lock, "add_prompt must run {call} before taking the insert lock");
        assert!(!add[insert_lock..].contains(call), "add_prompt must not run {call} under the insert lock");
    }
    let upd = body("async fn update_prompt(", "// One example prompt as the frontend supplies it");
    let staged_end = upd.find("let updated = {").expect("locked section");
    for call in ["staged_copies.stage(", "probe_media_meta(", "ocr_index_text(img"] {
        assert!(upd[..staged_end].contains(call), "update_prompt must stage {call} before its locked section");
    }
}

// A read-only instance must refuse before a copy lands in the folder another machine owns.
#[test]
fn add_and_update_prompt_refuse_a_read_only_folder_before_staging() {
    let src = production_sources();
    let body = |from: &str, to: &str| {
        let a = src.find(from).expect("start marker");
        let b = a + src[a..].find(to).expect("end marker");
        src[a..b].to_string()
    };
    for (from, to) in [("async fn add_prompt(", "pub(crate) fn add_placed_prompt_core("), ("async fn update_prompt(", "// One example prompt as the frontend supplies it")] {
        let text = body(from, to);
        let gate = text.find("data_dir_write_blocked(&app)").unwrap_or_else(|| panic!("{from} has no read-only gate"));
        let stage = text.find("staged_copies.stage(").expect("staging call");
        assert!(gate < stage, "{from} must check the read-only gate before staging a copy");
    }
}

// A stale id from the player must not leave an orphan entry in the settings.
#[test]
fn set_video_prefs_ignores_an_id_no_prompt_has() {
    let src = production_sources();
    let a = src.find("async fn set_video_prefs(").expect("command");
    let body = &src[a..a + src[a..].find("
}
").expect("end")];
    let check = body.find("store.prompts.iter().any(|p| p.id == id)").expect("existence check");
    assert!(check < body.find(".video_prefs").expect("insert"), "the id is checked before the insert");
}

#[test]
fn the_vault_reports_how_long_until_the_idle_timeout_locks_it() {
    assert_eq!(secret_relock_in_secs(15, 0), Some(900));
    assert_eq!(secret_relock_in_secs(15, 899), Some(1));
    assert_eq!(secret_relock_in_secs(15, 5000), Some(0));
    assert_eq!(secret_relock_in_secs(0, 5000), None, "a timeout of 0 means until quit");
}

#[test]
fn a_running_vault_session_follows_a_changed_timeout() {
    let mine = std::time::Instant::now();
    let newer = mine + std::time::Duration::from_secs(1);
    assert_eq!(expiry_step(mine, Some(mine), 0, 5000), ExpiryStep::Sleep(30), "without a timeout it keeps looking");
    assert_eq!(expiry_step(mine, Some(mine), 15, 5000), ExpiryStep::Drop, "a timeout switched on later applies");
    assert_eq!(expiry_step(mine, Some(mine), 15, 0), ExpiryStep::Sleep(30));
    assert_eq!(expiry_step(mine, Some(mine), 15, 890), ExpiryStep::Sleep(10));
    assert_eq!(expiry_step(mine, None, 15, 5000), ExpiryStep::End);
    assert_eq!(expiry_step(mine, Some(newer), 15, 5000), ExpiryStep::End, "a newer session has its own watcher");
}

// A delete that fails to save rolls the prompt back, so its pill must still be
// open: the window may only be closed once the trash move is on disk.
#[test]
fn delete_prompt_closes_the_pill_only_after_the_trash_move_saved() {
    let src = production_sources();
    let a = src.find("async fn delete_prompt(").expect("delete_prompt");
    let body = &src[a..a + src[a..].find("// The in-memory half of a batch delete").expect("end marker")];
    let saved = body.find("RowChange::Trashed(").expect("the trash save");
    let closed = body.find("close_floating_window(&app, &id)").expect("the pill close");
    assert!(closed > saved, "the pill must be closed after the save, not before it");
}

#[test]
fn only_one_picture_text_pass_runs_at_a_time() {
    let first = OcrIndexPass::claim().expect("nothing is running");
    assert!(OcrIndexPass::claim().is_none(), "a second pass must not start while one runs");
    drop(first);
    assert!(OcrIndexPass::claim().is_some(), "the claim is released when the pass ends");
}

// A write that sends no text and no entries (a hotkey or the auto-rotate switch
// set straight from the tile menu) keeps what is stored, whatever the entry is.
// For a confidential entry that means the ciphertext, with the vault locked too.
#[test]
fn an_edit_without_text_keeps_a_confidential_prompts_ciphertext() {
    let key = [7u8; 32];
    let mut p = image_text_prompt("s", "");
    p.secret = true;
    p.text = secret_encrypt("the real secret", &key);
    p.variants = vec![secret_encrypt("second", &key)];

    let (text, variants) = edited_text_and_variants(&p, None, None, None).unwrap();
    assert_eq!((text.as_str(), variants.as_slice()), (p.text.as_str(), p.variants.as_slice()));
    let (text, variants) = edited_text_and_variants(&p, None, None, Some(&key)).unwrap();
    assert_eq!(secret_decrypt(&text, &key).unwrap(), "the real secret");
    assert_eq!(secret_decrypt(&variants[0], &key).unwrap(), "second");

    // New plain text is sealed, and refused while there is no key.
    let (text, _) = edited_text_and_variants(&p, Some("changed".into()), Some(vec![]), Some(&key)).unwrap();
    assert_eq!(secret_decrypt(&text, &key).unwrap(), "changed");
    assert_eq!(edited_text_and_variants(&p, Some("changed".into()), None, None), Err("secret-locked".to_string()));

    // A plain prompt takes new content as it is and keeps what is not sent.
    let mut plain = image_text_prompt("p", "");
    plain.text = "old".into();
    plain.variants = vec!["v".into()];
    let (text, variants) = edited_text_and_variants(&plain, Some("new".into()), None, None).unwrap();
    assert_eq!((text.as_str(), variants.as_slice()), ("new", &["v".to_string()][..]));
}

// A save names the content the editor started from. Stored content that differs from it and from
// the saved one is a conflict; the same change on both sides, or none, is not.
#[test]
fn a_text_changed_on_both_sides_is_a_conflict() {
    let mut p = image_text_prompt("p", "");
    p.text = "theirs".into();
    let none: &[String] = &[];
    assert!(edit_conflicts(&p, Some("old"), Some(none), Some("mine"), Some(none), None));
    assert!(!edit_conflicts(&p, Some("theirs"), Some(none), Some("mine"), Some(none), None));
    assert!(!edit_conflicts(&p, Some("old"), Some(none), Some("theirs"), Some(none), None));
    assert!(!edit_conflicts(&p, Some("old"), Some(none), None, None, None));
    assert!(!edit_conflicts(&p, None, None, Some("mine"), None, None));
    p.text = "old".into();
    p.variants = vec!["their entry".into()];
    let mine = vec!["my entry".to_string()];
    assert!(edit_conflicts(&p, Some("old"), Some(none), Some("old"), Some(&mine), None));

    let key = [7u8; 32];
    p.secret = true;
    p.text = secret_encrypt("theirs", &key);
    p.variants = vec![];
    assert!(edit_conflicts(&p, Some("old"), Some(none), Some("mine"), None, Some(&key)));
    assert!(!edit_conflicts(&p, Some("theirs"), Some(none), Some("mine"), None, Some(&key)));
    // Locked: the write itself refuses, so no question is raised here.
    assert!(!edit_conflicts(&p, Some("old"), Some(none), Some("mine"), None, None));
}

// Text and entries that come back unchanged keep their stored
// ciphertext, so a save that only touched colour or tags adds no version row.
#[test]
fn an_unchanged_confidential_text_keeps_its_stored_ciphertext() {
    let key = [7u8; 32];
    let mut p = image_text_prompt("s", "");
    p.secret = true;
    p.text = secret_encrypt("the real secret", &key);
    p.variants = vec![secret_encrypt("second", &key), secret_encrypt("third", &key)];

    let same = Some(vec!["second".to_string(), "third".to_string()]);
    let (text, variants) = edited_text_and_variants(&p, Some("the real secret".into()), same, Some(&key)).unwrap();
    assert_eq!((&text, &variants), (&p.text, &p.variants));

    let edited = Some(vec!["second".to_string(), "new".to_string()]);
    let (text, variants) = edited_text_and_variants(&p, Some("the real secret".into()), edited, Some(&key)).unwrap();
    assert_eq!(text, p.text);
    assert_eq!(variants[0], p.variants[0]);
    assert_eq!(secret_decrypt(&variants[1], &key).unwrap(), "new");
}

// An entry sealed under another vault's key shows as locked and refuses a save,
// so its original ciphertext survives until the right password opens it.
#[test]
fn a_theme_name_becomes_a_usable_export_file_name() {
    assert_eq!(export_file_name_from("Blue/Grey", "theme"), "Blue-Grey");
    assert_eq!(export_file_name_from("a:b*c?", "theme"), "a-b-c-");
    assert_eq!(export_file_name_from("Plain name", "theme"), "Plain name");
    assert_eq!(export_file_name_from("..", "theme"), "theme");
    assert_eq!(export_file_name_from("CON", "theme"), "theme");
    assert_eq!(export_file_name_from("Dots...", "theme"), "Dots");
    assert!(export_file_name_is_valid(&export_file_name_from("x\\y|z\"", "theme")));
}

#[test]
fn an_entry_sealed_with_another_key_stays_locked_and_refuses_an_edit() {
    let (mine, theirs) = ([7u8; 32], [9u8; 32]);
    let mut p = image_text_prompt("s", "");
    p.secret = true;
    p.text = secret_encrypt("their secret", &theirs);
    let slim = slim_prompts(std::slice::from_ref(&p), Some(&mine));
    assert!(slim[0].locked && slim[0].text.is_empty() && slim[0].variants.is_empty());
    assert_eq!(edited_text_and_variants(&p, Some("typed".into()), None, Some(&mine)), Err("secret-wrong-key".to_string()));
    assert_eq!(secret_decrypt(&p.text, &theirs).unwrap(), "their secret");
    let slim = slim_prompts(std::slice::from_ref(&p), Some(&theirs));
    assert!(!slim[0].locked && slim[0].text == "their secret");
    // The stored picture follows the same lock.
    p.image = "data:image/png;base64,AA==".into();
    assert!(viewable_image(&p, None).is_err() && viewable_image(&p, Some(&mine)).is_err());
    assert_eq!(viewable_image(&p, Some(&theirs)), Ok(p.image.clone()));
}

// The direct hotkey and auto-rotate writes must not carry the cached text.
#[test]
fn the_direct_prompt_writes_never_send_the_cached_text() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/hotkeys.js"))
        .unwrap()
        .replace("\r\n", "\n");
    for name in ["export async function commitPromptHotkeyDirect", "export async function toggleRotateAutoDirect"] {
        let a = src.find(name).expect(name);
        let body = &src[a..a + src[a..].find("\n}\n").unwrap()];
        let call = &body[body.find("invoke(\"update_prompt\"").unwrap()..];
        assert!(!call.contains("text: p.text") && !call.contains("variants:"), "{name} must send neither text nor entries");
    }
}

// A call with only an id and a hotkey keeps everything else: no other argument is required,
// and an absent one resolves to what is stored.
#[test]
fn a_write_with_only_an_id_and_a_hotkey_keeps_everything_else() {
    let src = production_sources();
    let from = src.find("pub(crate) async fn update_prompt(").unwrap();
    let signature = &src[from..from + src[from..].find(") -> Result<").unwrap()];
    for line in signature.lines().skip(1).map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//")) {
        let (name, ty) = line.split_once(": ").unwrap();
        assert!(matches!(name, "app" | "state" | "id") || ty.starts_with("Option<"), "update_prompt requires {name}");
    }
    let mut p = test_prompt("p");
    p.text = "text".into();
    p.variants = vec!["two".into()];
    p.notes = "note".into();
    assert_eq!(edited_text_and_variants(&p, None, None, None), Ok(("text".to_string(), vec!["two".to_string()])));
    assert_eq!(edited_aux_field(&p, &p.notes, None, None), Ok("note".to_string()));
    // Removing the shortcut alone leaves no paste action behind.
    p.hotkey = "Ctrl+5".into();
    p.hotkey_paste = "paste".into();
    assert!(apply_hotkey_fields(&mut p, Some(String::new()), None));
    assert_eq!((p.hotkey.as_str(), p.hotkey_paste.as_str()), ("", ""));
}

#[test]
fn trash_rows_carry_what_the_trash_list_draws_and_no_picture() {
    let mut p = test_prompt("t1");
    p.name = "Report".into();
    p.text = "x".repeat(TRASH_PREVIEW_CHARS + 50);
    p.image = "data:image/png;base64,AAAA".into();
    p.file_path = "C:/files/a.pdf".into();
    p.trashed_at = 1234;
    let mut s = test_prompt("t2");
    s.secret = true;
    s.text = "ciphertext-that-must-not-show".into();
    let rows = trash_rows(&[p, s]);
    let json = serde_json::to_string(&rows).unwrap();
    assert!(!json.contains("base64,AAAA") && !json.contains("\"image\""), "no picture in the trash payload: {json}");
    assert_eq!(rows[0].id, "t1");
    assert_eq!(rows[0].name, "Report");
    assert_eq!(rows[0].text.chars().count(), TRASH_PREVIEW_CHARS);
    assert_eq!(rows[0].file_path, "C:/files/a.pdf");
    assert_eq!(rows[0].trashed_at, 1234);
    assert!(rows[0].has_image);
    assert_eq!(rows[1].text, "", "a confidential entry shows no stored text");
}

#[test]
#[cfg(windows)]
fn read_key_sidecar_at_refuses_a_file_past_the_size_cap() {
    let dir = std::env::temp_dir().join(format!("ps-keyread-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let small = dir.join("small.keys.json");
    fs::write(&small, br#"{"events":[],"gaps":[],"hold_ms":450}"#).unwrap();
    assert_eq!(read_key_sidecar_at(&small).map(|s| s.hold_ms), Some(450));
    let big = dir.join("big.keys.json");
    // Valid JSON padded with spaces past the cap, so only the size cap can refuse it.
    let mut body = br#"{"events":[],"gaps":[],"hold_ms":450}"#.to_vec();
    body.resize((KEY_SIDECAR_MAX_COPY_BYTES + 1) as usize, b' ');
    fs::write(&big, body).unwrap();
    assert!(read_key_sidecar_at(&big).is_none(), "an oversized sidecar is never read whole");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dup_sources_keep_only_what_the_scan_reads_and_skip_confidential_entries() {
    let mut a = test_prompt("a");
    a.name = "Alpha".into();
    a.text = "some body".into();
    a.image = "data:image/png;base64,BBBB".into();
    a.tags = vec!["t".into()];
    a.variants = vec!["v".into()];
    let mut s = test_prompt("s");
    s.secret = true;
    let got = dup_sources(&[a, s]);
    assert_eq!(got.len(), 1, "the confidential entry is not scanned");
    assert_eq!((got[0].id.as_str(), got[0].name.as_str(), got[0].text.as_str()), ("a", "Alpha", "some body"));
}
