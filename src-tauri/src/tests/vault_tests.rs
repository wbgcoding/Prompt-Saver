use super::*;

fn raw_version_text(conn: &Connection, id: &str) -> String {
    let raw: String = conn
        .query_row("SELECT text FROM prompt_versions WHERE prompt_id = ?1", [id], |r| r.get(0))
        .unwrap();
    dec_str(&raw)
}

#[test]
fn unlocking_the_vault_seals_every_confidential_prompts_plain_version_rows() {
    let key = *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let mut conn = Connection::open_in_memory().unwrap();
    assert!(db_conn_init_schema(&conn));
    db_add_version(&conn, "sec", 1, "N", "plain secret body", &[], 20).unwrap();
    db_add_version(&conn, "open", 2, "N", "plain open body", &[], 20).unwrap();
    let mut sec = test_prompt("sec");
    sec.secret = true;
    let open = test_prompt("open");
    assert_eq!(seal_confidential_versions(&mut conn, &[sec.clone(), open.clone()], &key), 1);
    assert!(!raw_version_text(&conn, "sec").contains("plain secret body"));
    assert_eq!(raw_version_text(&conn, "open"), "plain open body", "a plain prompt keeps its history");
    // Idempotent: a second pass leaves the sealed text readable and untouched.
    seal_confidential_versions(&mut conn, &[sec], &key);
    let v = db_list_versions(&conn, "sec");
    assert_eq!(open_snapshot(&v[0].text, &v[0].variants, Some(&key)).unwrap().0, "plain secret body");
}

#[test]
fn sealing_version_rows_overwrites_the_freed_pages() {
    let key = *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let mut conn = Connection::open_in_memory().unwrap();
    assert!(db_conn_init_schema(&conn));
    db_add_version(&conn, "a", 1, "N", "old body", &[], 20).unwrap();
    let before: i64 = conn.query_row("PRAGMA secure_delete", [], |r| r.get(0)).unwrap();
    assert_eq!(before, 0);
    db_seal_versions(&mut conn, "a", &key).unwrap();
    let after: i64 = conn.query_row("PRAGMA secure_delete", [], |r| r.get(0)).unwrap();
    assert_eq!(after, 1, "the plain pages are zeroed when the rows are rewritten");
}

#[test]
fn a_failed_seal_keeps_the_history_and_a_sealed_row_is_not_rewritten() {
    let key = *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let mut conn = Connection::open_in_memory().unwrap();
    assert!(db_conn_init_schema(&conn));
    db_add_version(&conn, "sec", 1, "N", "plain secret body", &[], 20).unwrap();
    let mut sec = test_prompt("sec");
    sec.secret = true;

    // A write that fails (busy in the field, a trigger here) must not wipe the history.
    conn.execute_batch(
        "CREATE TRIGGER no_update BEFORE UPDATE ON prompt_versions BEGIN SELECT RAISE(ABORT, 'busy'); END;",
    )
    .unwrap();
    seal_confidential_versions(&mut conn, &[sec.clone()], &key);
    let kept: i64 = conn.query_row("SELECT COUNT(*) FROM prompt_versions", [], |r| r.get(0)).unwrap();
    assert_eq!(kept, 1, "a failed seal leaves the rows for the next unlock");
    conn.execute_batch("DROP TRIGGER no_update;").unwrap();

    // Once sealed, a later unlock writes nothing.
    seal_confidential_versions(&mut conn, &[sec.clone()], &key);
    conn.execute_batch(
        "CREATE TABLE upd_log (n INTEGER);
         CREATE TRIGGER log_update AFTER UPDATE ON prompt_versions BEGIN INSERT INTO upd_log VALUES (1); END;",
    )
    .unwrap();
    seal_confidential_versions(&mut conn, &[sec], &key);
    let writes: i64 = conn.query_row("SELECT COUNT(*) FROM upd_log", [], |r| r.get(0)).unwrap();
    assert_eq!(writes, 0, "an already sealed row is left alone");
}

#[test]
fn a_confidential_prompt_reaches_the_window_in_the_new_spelling() {
    let key = *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let mut p = test_prompt("a");
    p.secret = true;
    p.text = secret_encrypt("Hallo {#{Kunde}#} am {#{/date\\}#}", &key);
    p.variants = vec![secret_encrypt("Hi {#{Kunde}#}", &key)];
    let slim = slim_prompts(&[p], Some(&key));
    assert_eq!(slim[0].text, "Hallo {?Kunde} am {?@date}");
    assert_eq!(slim[0].variants, vec!["Hi {?Kunde}".to_string()]);
    assert!(!find_var_tokens(&slim[0].text).is_empty(), "the window must see a placeholder it can resolve");
}

#[test]
fn a_damaged_fixed_key_backup_is_corrupt_not_password_protected() {
    let mut fixed = backup_encrypt(b"some backup body", None).expect("encrypt");
    let last = fixed.len() - 1;
    fixed[last] ^= 0xff;
    assert_eq!(backup_decrypt(&fixed, None).unwrap_err(), "corrupt backup");
    assert_eq!(backup_decrypt(&fixed, Some("pw")).unwrap_err(), "corrupt backup");
    let mut locked = backup_encrypt(b"some backup body", Some("pw")).expect("encrypt");
    let last = locked.len() - 1;
    locked[last] ^= 0xff;
    assert!(backup_decrypt(&locked, Some("pw")).unwrap_err().to_lowercase().contains("password"));
}

#[test]
fn a_data_only_import_writes_the_vault_keys_it_carried_in() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let (settings, p, _) = vault_fixture();
    for (foreign, expect_settings_written) in [(true, true), (false, false)] {
        let mut store = vault_store(settings.clone(), p.clone());
        let mut seen = None;
        run_import(&mut store, foreign_backup(foreign), true, false, &[], |_, prompts, settings| {
            seen = Some((prompts, settings));
            true
        })
        .unwrap();
        assert_eq!(seen, Some((true, expect_settings_written)), "foreign vault keys: {foreign}");
    }
}

#[test]
fn a_locked_confidential_rotation_has_no_plain_prompt() {
    let key = *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let mut p = test_prompt("a");
    p.secret = true;
    p.text = secret_encrypt("entry one", &key);
    p.variants = vec![secret_encrypt("entry two", &key)];
    assert!(revealed_prompt(&p, None).is_none(), "a locked entry must not yield ciphertext");
    let plain = revealed_prompt(&p, Some(&key)).expect("unlocked");
    let settings = Settings::default();
    assert_eq!(rotation_next(&plain, &settings).2, "entry one");
}

#[test]
fn an_import_over_the_decrypt_lock_replaces_rows_this_process_never_read() {
    let mut conn = import_test_db();
    let store = import_test_store(&mut conn);
    // A row sealed under another account: on disk, never loaded, never in the map.
    conn.execute("INSERT INTO prompts VALUES('foreign', 9, 'sealed')", []).unwrap();
    let incoming = vec![test_prompt("new1")];
    // A plain write spares it (another instance's unseen work) ...
    db_write_import(&mut conn, &store, &incoming, &[], true, false, false).unwrap();
    let still: i64 = conn.query_row("SELECT COUNT(*) FROM prompts WHERE id = 'foreign'", [], |r| r.get(0)).unwrap();
    assert_eq!(still, 1);
    // ... a replacing write does not.
    db_write_import(&mut conn, &store, &incoming, &[], true, false, true).unwrap();
    let ids: Vec<String> = conn.prepare("SELECT id FROM prompts ORDER BY ord").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
    assert_eq!(ids, vec!["new1".to_string()]);
}

#[test]
fn a_failed_replacing_import_does_not_teach_the_map_about_unread_rows() {
    let mut conn = import_test_db();
    let store = import_test_store(&mut conn);
    conn.execute("INSERT INTO prompts VALUES('foreign', 9, 'sealed')", []).unwrap();
    conn.execute_batch("CREATE TRIGGER fail_prompts BEFORE INSERT ON prompts BEGIN SELECT RAISE(ABORT, 'injected'); END;").unwrap();
    assert!(db_write_import(&mut conn, &store, &[test_prompt("new1")], &[], true, false, true).is_err());
    assert!(!store.written.borrow().contains_key(&row_key("prompts", "foreign")));
}

#[test]
fn history_snapshots_of_a_confidential_entry_open_with_the_key_and_plain_ones_pass_through() {
    let key = [7u8; 32];
    let sealed = secret_encrypt("the real text", &key);
    assert_eq!(reveal_if_sealed(&sealed, &key), Ok("the real text".to_string()));
    assert_eq!(reveal_if_sealed("written before it was confidential", &key), Ok("written before it was confidential".to_string()));
    // A different key opens nothing: an error, never the ciphertext presented as text.
    assert_eq!(reveal_if_sealed(&sealed, &[9u8; 32]), Err("secret-wrong-key".to_string()));
}

#[test]
fn a_snapshot_sealed_under_another_key_is_refused_and_never_sealed_again() {
    let (mine, other) = ([7u8; 32], [9u8; 32]);
    let foreign = secret_encrypt("their text", &other);
    assert_eq!(open_snapshot(&foreign, &[], Some(&mine)), Err("secret-wrong-key".to_string()));
    assert_eq!(open_snapshot("plain", std::slice::from_ref(&foreign), Some(&mine)), Err("secret-wrong-key".to_string()));
    assert_eq!(secret_encrypt_if_plain(&foreign, &mine), foreign, "left exactly as stored");
}

#[test]
fn an_old_sealed_snapshot_is_opened_or_refused_never_shown_as_ciphertext() {
    let key = [7u8; 32];
    let sealed = secret_encrypt("the real text", &key);
    let variants = vec![secret_encrypt("variant", &key), "plain variant".to_string()];
    assert!(looks_sealed(&sealed));
    assert!(!looks_sealed("just some words"));
    // Entry made plain again: the key still opens its older sealed snapshots.
    let (t, v) = open_snapshot(&sealed, &variants, Some(&key)).unwrap();
    assert_eq!(t, "the real text");
    assert_eq!(v, vec!["variant".to_string(), "plain variant".to_string()]);
    // No key: a sealed text or variant is refused, plain content passes.
    assert_eq!(open_snapshot(&sealed, &[], None), Err("secret-locked".to_string()));
    assert_eq!(open_snapshot("plain", &variants, None), Err("secret-locked".to_string()));
    assert_eq!(open_snapshot("plain", &["x".to_string()], None), Ok(("plain".to_string(), vec!["x".to_string()])));
}

#[test]
fn json_round_trip_keeps_a_confidential_entry_sealed() {
    let key = [7u8; 32];
    let mut p = test_prompt("s1");
    p.name = "Vault".into();
    p.secret = true;
    p.text = secret_encrypt("hidden text", &key);
    p.variants = vec![secret_encrypt("hidden variant", &key)];
    let mut plain = test_prompt("s2");
    plain.name = "Plain".into();
    plain.text = "visible".into();
    let json = to_json(&[p.clone(), plain]);
    assert_eq!(json.matches("secret").count(), 1, "the flag is written for the confidential entry only");
    let data = parse_json_data(&json).unwrap();
    let mut store = bare_import_store();
    assert_eq!(append_imported_prompts(&mut store, data.prompts, &[]), 2);
    let back = store.prompts.iter().find(|x| x.name == "Vault").unwrap();
    assert!(back.secret, "the entry arrives confidential");
    assert_eq!(back.text, p.text, "its text stays sealed");
    assert_eq!(secret_decrypt(&back.text, &key).unwrap(), "hidden text");
    assert!(!store.prompts.iter().find(|x| x.name == "Plain").unwrap().secret);
}

#[test]
fn a_dropped_secret_session_leaves_no_key_bytes() {
    let mut sess = std::mem::ManuallyDrop::new(SecretSession {
        key: SecretKey::new([0xA5; 32]),
        unlocked_at: std::time::Instant::now(),
    });
    unsafe { std::mem::ManuallyDrop::drop(&mut sess) };
    assert_eq!(*sess.key, [0u8; 32], "the key must be zeroed on drop");
}

// The shuffle behind the random rotation order: each of the 24 orders of four items comes up
// about equally often, so no entry is favoured. 10 000 shuffles give about 417 per order with a
// spread near 20; the bounds sit far outside that.
#[test]
fn the_secure_shuffle_is_roughly_uniform_over_four_items() {
    let mut counts = std::collections::HashMap::new();
    for _ in 0..10_000 {
        let mut v = [0u8, 1, 2, 3];
        shuffle_random(&mut v);
        *counts.entry(v).or_insert(0u32) += 1;
    }
    assert_eq!(counts.len(), 24, "every order must be reachable");
    for (order, n) in &counts {
        assert!((280..=560).contains(n), "order {order:?} came up {n} times of 10000");
    }
    let mut empty: [u8; 0] = [];
    shuffle_random(&mut empty);
    let mut one = [7u8];
    shuffle_random(&mut one);
    assert_eq!(one, [7]);
}

#[test]
fn random_below_stays_in_range_and_covers_it() {
    assert_eq!(random_below(0), 0);
    assert_eq!(random_below(1), 0);
    let mut seen = [false; 36];
    for _ in 0..2_000 {
        let v = random_below(36);
        assert!(v < 36);
        seen[v] = true;
    }
    assert!(seen.iter().all(|&s| s), "all 36 values show up in 2000 draws");
    let mut a = [0u8; 32];
    let mut b = [0u8; 32];
    os_random(&mut a);
    os_random(&mut b);
    assert_ne!(a, b, "two draws of 32 bytes differ");
}

#[test]
fn json_imports_accept_a_file_with_a_byte_order_mark() {
    let bom = "\u{feff}";
    let theme = format!("{bom}{{\"name\":\"Mine\",\"base\":\"dark\",\"vars\":{{}}}}");
    assert_eq!(parse_theme_import(theme.into_bytes()).unwrap().name, "Mine");
    let settings = format!("{bom}{{\"ui_flags\":{{}}}}");
    assert!(parse_settings_only(settings.as_bytes()).is_ok());
    let backup = legacy_backup_text(format!("{bom}{{}}").into_bytes()).unwrap();
    assert_eq!(backup, "{}");
}

#[test]
fn the_settings_only_export_leaves_the_vault_salt_and_verifier_out() {
    let (mut settings, _, _) = vault_fixture();
    settings.ui_texts.insert("copyFont".into(), "Consolas".into());
    let payload = settings_only_payload(&settings);
    assert!(!payload.ui_texts.contains_key(SECRET_SALT_KEY));
    assert!(!payload.ui_texts.contains_key(SECRET_VERIFY_KEY));
    assert!(payload.ui_texts.contains_key("copyFont"));
}

#[test]
fn a_failed_seal_is_an_error_not_an_empty_ciphertext() {
    let key = [7u8; 32];
    assert!(secret_encrypt_with("text", &key, |_, _, _| None).is_err());
    let sealed = secret_try_encrypt("text", &key).expect("seals");
    assert_eq!(secret_decrypt(&sealed, &key).as_deref(), Ok("text"));
}

#[test]
fn a_settings_import_path_needs_the_picker_grant() {
    let dir = std::env::temp_dir().join(format!("ps-settings-grant-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("s.json");
    std::fs::write(&file, "{}").unwrap();
    assert!(take_settings_import_grant(&file, false).is_err(), "never picked");
    grant_picked_dir(&file, "importFile");
    assert!(take_settings_import_grant(&file, false).is_err(), "another purpose does not count");
    grant_picked_dir(&file, SETTINGS_IMPORT_GRANT);
    assert!(take_settings_import_grant(&file, true).is_ok());
    assert!(take_settings_import_grant(&file, false).is_ok(), "the preview keeps it for the apply");
    assert!(take_settings_import_grant(&file, false).is_err(), "spent once");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_backup_import_path_needs_the_picker_grant_and_a_password_retry_keeps_it() {
    let file = std::env::temp_dir().join(format!("ps-backup-grant-{}.psb", std::process::id()));
    assert!(!consume_granted_dir(&file, BACKUP_IMPORT_GRANT), "never picked");
    grant_picked_dir(&file, SETTINGS_IMPORT_GRANT);
    assert!(!consume_granted_dir(&file, BACKUP_IMPORT_GRANT), "another purpose does not count");
    grant_picked_dir(&file, BACKUP_IMPORT_GRANT);
    assert!(consume_granted_dir(&file, BACKUP_IMPORT_GRANT));
    assert!(!consume_granted_dir(&file, BACKUP_IMPORT_GRANT), "spent once");
    // The page re-asks only on a password error, so only that error hands the grant back.
    assert!(keeps_backup_grant("password-required"));
    assert!(keeps_backup_grant("wrong password or corrupt backup"));
    assert!(!keeps_backup_grant("corrupt backup"));
    assert!(!keeps_backup_grant("unknown backup format"));
    // The same text the page tests: a mapped error key must exist for the refusal itself.
    assert!(include_str!("../../../ui/errors.js").contains("\"backup-not-picked\":"));
}

fn trash_ids_on_disk(conn: &Connection) -> Vec<String> {
    conn.prepare("SELECT id FROM trash ORDER BY ord").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect()
}

#[test]
fn an_import_writes_the_trash_it_changed_in_the_same_transaction() {
    let mut conn = import_test_db();
    let mut store = import_test_store(&mut conn);
    store.trash = vec![test_prompt("new1"), test_prompt("stays")];
    db_write_trash(&mut conn, &store.trash, &mut store.written.borrow_mut()).unwrap();
    // The backup brings "new1" back as a live prompt, so it leaves the trash in memory.
    run_import(&mut store, import_test_backup(), true, false, &[], |st, prompts, settings| {
        db_write_import(&mut conn, st, &st.prompts, &st.trash, prompts, settings, false).is_ok()
    })
    .unwrap();
    assert_eq!(trash_ids_on_disk(&conn), vec!["stays".to_string()]);
    let live: Vec<String> = conn.prepare("SELECT id FROM prompts").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
    assert!(live.contains(&"new1".to_string()));
}

#[test]
fn a_failed_import_write_leaves_the_trash_rows_and_the_trash_list_as_they_were() {
    let mut conn = import_test_db();
    let mut store = import_test_store(&mut conn);
    store.trash = vec![test_prompt("new1"), test_prompt("stays")];
    db_write_trash(&mut conn, &store.trash, &mut store.written.borrow_mut()).unwrap();
    conn.execute_batch("CREATE TRIGGER fail_trash BEFORE DELETE ON trash BEGIN SELECT RAISE(ABORT, 'injected'); END;").unwrap();
    let r = run_import(&mut store, import_test_backup(), true, false, &[], |st, prompts, settings| {
        db_write_import(&mut conn, st, &st.prompts, &st.trash, prompts, settings, false).is_ok()
    });
    assert!(r.is_err());
    let ids: Vec<&str> = store.trash.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, vec!["new1", "stays"]);
    assert_eq!(trash_ids_on_disk(&conn), vec!["new1".to_string(), "stays".to_string()]);
    // The prompt rows rolled back with it: the id is not live on disk next to a trash row.
    let live: i64 = conn.query_row("SELECT COUNT(*) FROM prompts WHERE id = 'new1'", [], |r| r.get(0)).unwrap();
    assert_eq!(live, 0);
}

#[test]
fn a_backup_password_sealed_for_another_user_does_not_count_as_set() {
    let mut store = Store { prompts: Vec::new(), trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    assert_eq!(stored_backup_password(&store), None);
    // A DPAPI row from another PC or Windows user: present, but not readable here.
    store.settings.ui_texts.insert(BACKUP_PW_KEY.into(), format!("{ENC_PREFIX}AAAAAAAAAAAAAAAA"));
    assert_eq!(stored_backup_password(&store), None);
    store.settings.ui_texts.insert(BACKUP_PW_KEY.into(), enc_str("hunter2"));
    assert_eq!(stored_backup_password(&store).as_deref(), Some("hunter2"));
    let src = vault_source();
    let cmd = &src[src.find("fn has_backup_password").unwrap()..];
    let cmd = &cmd[..cmd.find("\n}").unwrap()];
    assert!(cmd.contains("stored_backup_password(&store).is_some()"), "the command must use the readable check");
}

fn fn_body<'a>(src: &'a str, signature: &str) -> &'a str {
    let at = src.find(signature).unwrap_or_else(|| panic!("{signature} not found"));
    let rest = &src[at..];
    &rest[..rest.find("\n}\n").unwrap_or(rest.len())]
}

#[test]
fn password_backups_run_the_kdf_off_the_runtime() {
    let src = vault_source();
    let export = fn_body(&src, "async fn export_all(");
    let spawn = export.find("spawn_blocking").expect("export_all spawns a blocking worker");
    let encrypt = export.find("backup_encrypt(").expect("export_all encrypts");
    assert!(spawn < encrypt, "the backup KDF and compression must run on a blocking worker");

    let import = fn_body(&src, "async fn import_all(");
    let grant = import.find("consume_granted_dir(").expect("import_all spends the grant");
    let spawn = import.find("spawn_blocking").expect("import_all spawns a blocking worker");
    assert!(grant < spawn, "the grant is spent before the file is touched");
    for call in ["read_file_capped(", "backup_decrypt("] {
        let at = import.find(call).unwrap_or_else(|| panic!("import_all calls {call}"));
        assert!(spawn < at, "{call} must run on a blocking worker");
    }
    let lock_at = import.find("lock(&state)").expect("the stored password lookup");
    assert!(lock_at < spawn, "the store lock is taken before the worker, never inside it");
}

// ---------- notes, caption and picture text of a confidential entry ----------

fn sealed_prompt(id: &str, key: &[u8; 32]) -> Prompt {
    let mut p = test_prompt(id);
    p.secret = true;
    p.text = secret_encrypt("hidden text", key);
    p.notes = secret_encrypt("hidden note", key);
    p.caption = secret_encrypt("hidden caption", key);
    p.image_text = secret_encrypt("hidden invoice words", key);
    p
}

#[test]
fn turning_an_entry_confidential_seals_notes_caption_and_picture_text_and_back() {
    let key = [3u8; 32];
    let mut p = test_prompt("a");
    p.notes = "private note".into();
    p.caption = "tile caption".into();
    p.image_text = "words in the picture".into();
    let sealed = secret_convert_prompt(&p, true, &key).unwrap().unwrap();
    for stored in [&sealed.notes, &sealed.caption, &sealed.image_text] {
        assert!(looks_sealed(stored), "a confidential entry stores the field sealed: {stored}");
    }
    assert!(!sealed.notes.contains("private"));
    let plain = secret_convert_prompt(&sealed, false, &key).unwrap().unwrap();
    assert_eq!((plain.notes.as_str(), plain.caption.as_str(), plain.image_text.as_str()), ("private note", "tile caption", "words in the picture"));
    // Empty fields stay empty: no ciphertext for a note nobody wrote.
    let empty = secret_convert_prompt(&test_prompt("b"), true, &key).unwrap().unwrap();
    assert!(empty.notes.is_empty() && empty.caption.is_empty() && empty.image_text.is_empty());
}

#[test]
fn both_stored_forms_of_a_confidential_note_read_back_and_a_wrong_key_never_shows_text() {
    let key = [3u8; 32];
    let other = [4u8; 32];
    assert_eq!(open_aux("legacy plain note", &key).unwrap(), "legacy plain note", "an entry stored before sealing still loads");
    assert_eq!(open_aux(&secret_encrypt("sealed note", &key), &key).unwrap(), "sealed note");
    assert_eq!(open_aux(&secret_encrypt("sealed note", &key), &other), Err("secret-wrong-key".to_string()));
    assert_eq!(open_aux("", &key).unwrap(), "");
    let p = sealed_prompt("a", &key);
    assert_eq!(reveal_secret_notes_caption(&p, None), Err("secret-locked".to_string()));
    assert_eq!(reveal_secret_notes_caption(&p, Some(&key)).unwrap(), ("hidden note".to_string(), "hidden caption".to_string()));
}

#[test]
fn the_window_gets_notes_and_caption_opened_while_unlocked_and_blank_while_locked() {
    let key = [3u8; 32];
    let p = sealed_prompt("a", &key);
    let open = slim_prompts(std::slice::from_ref(&p), Some(&key));
    assert_eq!((open[0].notes.as_str(), open[0].caption.as_str()), ("hidden note", "hidden caption"));
    let locked = slim_prompts(std::slice::from_ref(&p), None);
    assert!(locked[0].locked);
    assert!(locked[0].notes.is_empty() && locked[0].caption.is_empty(), "ciphertext never reaches a locked window");
}

#[test]
fn unlock_migration_seals_plain_aux_fields_once_and_leaves_sealed_ones_alone() {
    let key = [3u8; 32];
    let mut legacy = test_prompt("old");
    legacy.secret = true;
    legacy.text = secret_encrypt("t", &key);
    legacy.notes = "plain old note".into();
    legacy.image_text = "plain words".into();
    let sealed = sealed_prompt("new", &key);
    let mut plain_entry = test_prompt("open");
    plain_entry.notes = "visible".into();
    let mut prompts = vec![legacy, sealed.clone(), plain_entry];
    assert!(seal_confidential_aux(&mut prompts, &key));
    assert!(looks_sealed(&prompts[0].notes) && looks_sealed(&prompts[0].image_text));
    assert_eq!(open_aux(&prompts[0].notes, &key).unwrap(), "plain old note");
    assert_eq!(prompts[1].notes, sealed.notes, "a sealed value is not rewritten");
    assert_eq!(prompts[2].notes, "visible", "a plain entry keeps plain notes");
    assert!(!seal_confidential_aux(&mut prompts, &key), "the second pass has nothing left to do");
}

#[test]
fn a_changed_note_that_cannot_be_sealed_is_refused_and_never_dropped_in_silence() {
    let key = [3u8; 32];
    let p = sealed_prompt("a", &key);
    let stored = p.notes.clone();
    let locked = Err("secret-locked".to_string());
    assert_eq!(edited_aux_field(&p, &stored, Some("new note".into()), None), locked, "a typed note is not lost");
    assert_eq!(edited_aux_field(&p, &stored, Some(String::new()), None), locked, "nor is an emptied one");
    assert_eq!(edited_aux_field(&p, &stored, Some(stored.clone()), None), Ok(stored.clone()), "nothing changed");
    assert_eq!(edited_aux_field(&p, &stored, None, None), Ok(stored.clone()), "absent keeps what is stored");
    let new = edited_aux_field(&p, &stored, Some("new note".into()), Some(&key)).unwrap();
    assert!(looks_sealed(&new) && new != stored);
    assert_eq!(open_aux(&new, &key).unwrap(), "new note");
    assert_eq!(edited_aux_field(&p, &stored, Some(String::new()), Some(&key)), Ok(String::new()), "an emptied note stays empty");
    assert_eq!(edited_aux_field(&p, &stored, Some("x".into()), Some(&[9u8; 32])), Err("secret-wrong-key".to_string()), "another vault's value is never replaced");
    assert_eq!(edited_aux_field(&p, &stored, Some(stored.clone()), Some(&key)), Ok(stored.clone()), "sealed text sent back is not sealed twice");
    let mut plain = test_prompt("p");
    plain.notes = "n".into();
    assert_eq!(edited_aux_field(&plain, "n", Some("m".into()), None), Ok("m".to_string()), "a plain entry is stored as typed");
}

#[test]
fn a_new_picture_text_is_stored_sealed_for_a_confidential_entry_and_dropped_while_locked() {
    let key = [3u8; 32];
    let p = sealed_prompt("a", &key);
    assert!(looks_sealed(&stored_image_text(&p, "fresh words".into(), Some(&key))));
    assert_eq!(stored_image_text(&p, "fresh words".into(), None), "");
    assert_eq!(stored_image_text(&test_prompt("b"), "fresh words".into(), None), "fresh words");
}

#[test]
fn picture_text_search_opens_sealed_text_with_the_key_and_skips_it_while_locked() {
    let key = [3u8; 32];
    let prompts = vec![sealed_prompt("s", &key)];
    assert_eq!(image_text_matches(&prompts, true, "invoice", Some(&key)), vec!["s".to_string()]);
    assert!(image_text_matches(&prompts, true, "invoice", None).is_empty(), "locked: no match");
    assert!(image_text_matches(&prompts, true, "zzz", Some(&key)).is_empty());
    let mut p = sealed_prompt("t", &key);
    p.image_text = String::new();
    assert!(!apply_backfill_text(&mut p, "", "words".into()), "a background pass never writes plain text into a confidential entry");
}

#[test]
fn a_confidential_json_export_never_carries_plain_notes_or_caption() {
    let key = [3u8; 32];
    let sealed = sealed_prompt("s", &key);
    let mut legacy = test_prompt("l");
    legacy.secret = true;
    legacy.text = secret_encrypt("t", &key);
    legacy.notes = "plain legacy note".into();
    legacy.caption = "plain legacy caption".into();
    let json = to_json(&[sealed.clone(), legacy]);
    assert!(!json.contains("plain legacy"), "an unmigrated plain value is left out: {json}");
    assert!(!json.contains("hidden note") && !json.contains("hidden caption"));
    let data = parse_json_data(&json).unwrap();
    assert_eq!(data.prompts[0].notes, sealed.notes, "a sealed note leaves as it is");
    assert_eq!(data.prompts[0].caption, sealed.caption);
    assert!(data.prompts[1].notes.is_empty() && data.prompts[1].caption.is_empty());
    let mut plain = test_prompt("p");
    plain.notes = "visible note".into();
    assert!(to_json(&[plain]).contains("visible note"), "a plain entry exports its notes");
}

#[test]
fn importing_a_sealed_note_keeps_it_byte_for_byte_even_when_longer_than_the_note_limit() {
    let key = [3u8; 32];
    let mut p = sealed_prompt("s", &key);
    p.notes = secret_encrypt(&"n".repeat(MAX_NOTES_LEN), &key);
    assert!(p.notes.chars().count() > MAX_NOTES_LEN, "the sealed form is longer than the limit");
    let data = parse_json_data(&to_json(std::slice::from_ref(&p))).unwrap();
    let mut store = bare_import_store();
    append_imported_prompts(&mut store, data.prompts, &[]);
    assert_eq!(store.prompts[0].notes, p.notes);
    assert_eq!(secret_decrypt(&store.prompts[0].notes, &key).unwrap(), "n".repeat(MAX_NOTES_LEN));
}

// Every derive and lookup hands the key out in a buffer that wipes itself when it drops, so no
// plain stack copy of the vault key is left behind. A bare [u8; 32] return no longer compiles here.
#[test]
fn derived_and_session_keys_are_held_in_wiping_buffers() {
    let derived: SecretKey = secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let backup: SecretKey = backup_derive_key("pw", b"0123456789abcdef").expect("derive");
    assert_ne!(*derived, *backup, "the two features derive under their own pepper");
    let _: fn(u32) -> Option<SecretKey> = secret_session_key;
    let _: fn(&str, &str, &str, u32) -> Result<SecretKey, String> = secret_vault_verify;
}

#[test]
fn an_export_never_holds_a_confidential_picture() {
    let key = [7u8; 32];
    let mut p = Prompt { name: "n".into(), image: "data:image/png;base64,AAAA".into(), ..Prompt::default() };
    p.text = secret_encrypt_if_plain("hidden", &key);
    p.secret = true;
    assert!(!to_json(std::slice::from_ref(&p)).contains("base64,AAAA"));
    p.secret = false;
    assert!(to_json(&[p]).contains("base64,AAAA"), "a plain entry keeps its picture");
}

#[test]
fn the_rotation_event_carries_no_confidential_text() {
    let mut p = Prompt { id: "r".into(), text: "one".into(), variants: vec!["two".into()], ..Prompt::default() };
    let settings = Settings::default();
    assert!(!rotation_payload(&p, &settings).text.is_empty());
    p.secret = true;
    assert_eq!(rotation_payload(&p, &settings).text, "");
}

#[test]
fn a_busy_database_costs_no_version_of_a_prompt_that_turns_confidential() {
    let source = include_str!("../vault_unlock.rs");
    assert!(!source.contains("db_delete_versions("), "a failed seal keeps the history");
    assert!(source.contains("if versions_owed {"), "the seal is tried again before the repack");
}
