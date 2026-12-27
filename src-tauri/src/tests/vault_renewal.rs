use super::*;
use super::backup_import_common::SETTINGS_LOCK_TEST;

const SALT: &[u8] = b"0123456789abcdef";
const SALT_NEW: &[u8] = b"fedcba9876543210";
const PW: &str = "a-long-enough-password";

fn key(byte: u8) -> SecretKey {
    SecretKey::new([byte; 32])
}

fn open(settings: &Settings, pw: &str) -> Result<SecretKey, String> {
    secret_vault_open(pw, &VaultMeta::from_settings(settings)).map(|o| o.key)
}

// A vault the way setup makes it now, with a recovery file saved for it.
fn vault_with_recovery(data_key: &SecretKey, recovery: &SecretKey) -> Settings {
    let mut settings = Settings::default();
    let kek = secret_derive_key(PW, SALT, KDF_V1).unwrap();
    assert_eq!(secret_vault_setup_random(&mut settings, SALT, data_key, &kek, KDF_V1, |_| true), Ok(true));
    secret_recovery_store(&mut settings, data_key, recovery, |_| true).unwrap();
    settings
}

fn sealed_prompt(id: &str, key: &[u8; 32]) -> Prompt {
    let mut p = test_prompt(id);
    p.secret = true;
    p.text = secret_encrypt("the secret text", key);
    p.variants = vec![secret_encrypt("variant one", key), secret_encrypt("variant two", key)];
    p.notes = secret_encrypt("private notes", key);
    p.caption = secret_encrypt("a caption", key);
    p.image_text = secret_encrypt("words in a picture", key);
    p
}

fn read_all(p: &Prompt, key: &[u8; 32]) -> Vec<String> {
    let mut all = vec![secret_decrypt(&p.text, key).unwrap()];
    all.extend(p.variants.iter().map(|v| secret_decrypt(v, key).unwrap()));
    all.extend([&p.notes, &p.caption, &p.image_text].map(|f| secret_decrypt(f, key).unwrap()));
    all
}

#[test]
fn a_new_vault_gets_a_random_data_key_that_the_password_only_wraps() {
    let data_key = key(7);
    let mut settings = Settings::default();
    let kek = secret_derive_key(PW, SALT, KDF_V1).unwrap();
    assert_eq!(secret_vault_setup_random(&mut settings, SALT, &data_key, &kek, KDF_V1, |_| true), Ok(true));
    // The password opens the data key, and the data key is not the password's own key.
    let opened = open(&settings, PW).unwrap();
    assert_eq!(*opened, *data_key);
    assert_ne!(*opened, *kek);
    assert!(open(&settings, "another-long-password").is_err());
    // The wrap is in the current format and bound to the vault's identity.
    assert!(base64_decode(settings.ui_texts.get(SECRET_WRAP_KEY).unwrap()).starts_with(b"PSW2"));
    assert!(vault_identity(&settings).is_some());
    // An existing vault is never replaced.
    let before = settings.ui_texts.clone();
    assert_eq!(secret_vault_setup_random(&mut settings, SALT_NEW, &key(9), &kek, KDF_V1, |_| true), Ok(false));
    assert_eq!(settings.ui_texts, before);
}

#[test]
fn a_failed_save_of_the_new_vault_leaves_no_row_behind() {
    let mut settings = Settings::default();
    let kek = secret_derive_key(PW, SALT, KDF_V1).unwrap();
    assert_eq!(secret_vault_setup_random(&mut settings, SALT, &key(7), &kek, KDF_V1, |_| false), Err("save-failed".to_string()));
    assert!(SECRET_VAULT_KEYS.iter().all(|k| !settings.ui_texts.contains_key(*k)));
}

#[test]
fn resealing_moves_every_sealed_field_and_leaves_everything_else_alone() {
    let (old, new) = (key(1), key(2));
    let p = sealed_prompt("a", &old);
    let moved = reseal_prompt(&p, &old, &new).unwrap();
    assert_eq!(read_all(&moved, &new), read_all(&p, &old));
    assert!(moved.secret);
    assert!(secret_decrypt(&moved.text, &old).is_err(), "the old key opens nothing of it any more");

    // A plain entry with a plain note, an empty field, and a value another key sealed.
    let foreign = secret_encrypt("sealed by another key", &key(3));
    let mut plain = test_prompt("b");
    plain.notes = "plain note".into();
    plain.variants = vec![foreign.clone()];
    let same = reseal_prompt(&plain, &old, &new).unwrap();
    assert_eq!((same.text.as_str(), same.notes.as_str(), same.caption.as_str()), ("T", "plain note", ""));
    assert_eq!(same.variants, vec![foreign]);

    // A plain entry that kept a sealed snapshot of its text is moved too.
    let mut snap = test_prompt("c");
    snap.text = secret_encrypt("kept from before", &old);
    assert_eq!(secret_decrypt(&reseal_prompt(&snap, &old, &new).unwrap().text, &new).unwrap(), "kept from before");
}

#[test]
fn the_renewed_rows_open_only_with_the_new_password_and_the_new_recovery_key() {
    let (old, new) = (key(1), key(2));
    let (old_recovery, recovery) = (key(11), key(12));
    let mut store = Store {
        prompts: vec![sealed_prompt("a", &old), test_prompt("plain")],
        trash: vec![sealed_prompt("t", &old)],
        settings: vault_with_recovery(&old, &old_recovery),
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    };
    let old_id = vault_identity(&store.settings).unwrap();
    let new_pw = "the-renewed-password";
    let kek = secret_derive_key(new_pw, SALT_NEW, KDF_CURRENT).unwrap();
    let fresh = NewVault { data_key: &new, kek: &kek, salt: SALT_NEW, recovery: &recovery, kdf: KDF_CURRENT, id: "feedfacefeedface" };
    let change = KeyChange { from: old.clone(), to: new.clone(), rows: renewed_vault_rows(&fresh).unwrap() };
    let backup = apply_key_change(&mut store, &change).unwrap();

    // The prompts and the trash read with the new key only.
    assert_eq!(read_all(&store.prompts[0], &new)[0], "the secret text");
    assert_eq!(read_all(&store.trash[0], &new)[3], "private notes");
    assert!(secret_decrypt(&store.prompts[0].text, &old).is_err());
    assert_eq!(store.prompts[1].text, "T");
    // The new password and the new recovery key open the new key, the earlier ones open nothing.
    assert_eq!(*open(&store.settings, new_pw).unwrap(), *new);
    assert!(open(&store.settings, PW).is_err());
    assert_eq!(*secret_recovery_data_key(&store.settings, &recovery).unwrap(), *new);
    assert_eq!(secret_recovery_data_key(&store.settings, &old_recovery).map(|k| *k), Err("wrong-recovery".to_string()));
    assert_eq!(vault_identity(&store.settings).as_deref(), Some("feedfacefeedface"));
    assert_ne!(vault_identity(&store.settings).unwrap(), old_id);
    assert!(store.settings.ui_texts.contains_key(SECRET_RECOVERY_AT_KEY));

    // Taking it back restores both sides exactly.
    backup.restore(&mut store);
    assert_eq!(read_all(&store.prompts[0], &old)[0], "the secret text");
    assert_eq!(*open(&store.settings, PW).unwrap(), *old);
    assert_eq!(*secret_recovery_data_key(&store.settings, &old_recovery).unwrap(), *old);
    assert_eq!(vault_identity(&store.settings).as_deref(), Some(old_id.as_str()));
}

#[test]
fn the_database_side_commits_with_the_prompts_or_not_at_all() {
    let (old, new) = (key(1), key(2));
    let mut conn = Connection::open_in_memory().unwrap();
    assert!(db_conn_init_schema(&conn));
    let store = Store {
        prompts: vec![sealed_prompt("a", &old)],
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    };
    db_write_prompts(&mut conn, &store.prompts, &mut store.written.borrow_mut()).unwrap();
    // History rows: one sealed with the old key, one plain, one sealed by a key this vault never had.
    let foreign = secret_encrypt("foreign", &key(3));
    db_add_version(&conn, "a", 1, "N", &secret_encrypt("old version", &old), &[secret_encrypt("v", &old)], 20).unwrap();
    db_add_version(&conn, "a", 2, "N", "plain version", &[], 20).unwrap();
    db_add_version(&conn, "a", 3, "N", &foreign, &[], 20).unwrap();
    let version_texts = |conn: &Connection| -> Vec<String> {
        let mut v: Vec<_> = db_list_versions(conn, "a").into_iter().map(|r| r.text).collect();
        v.sort();
        v
    };
    let before = version_texts(&conn);
    let resealed: Vec<Prompt> = store.prompts.iter().map(|p| reseal_prompt(p, &old, &new).unwrap()).collect();

    // A failure after the version rows were rewritten takes them back with the prompts.
    let failed = db_write_import_with(&mut conn, &store, &resealed, &[], (true, false, false), |tx| {
        reseal_version_rows(tx, &old, &new)?;
        Err(rusqlite::Error::InvalidQuery)
    });
    assert!(failed.is_err());
    assert_eq!(version_texts(&conn), before, "the history is untouched");
    let (loaded, ..) = db_load(&conn, &mut WrittenRows::new());
    assert_eq!(secret_decrypt(&loaded[0].text, &old).unwrap(), "the secret text");

    // Success: prompts and history move together.
    db_write_import_with(&mut conn, &store, &resealed, &[], (true, false, false), |tx| reseal_version_rows(tx, &old, &new).map(|_| ())).unwrap();
    let (loaded, ..) = db_load(&conn, &mut WrittenRows::new());
    assert_eq!(secret_decrypt(&loaded[0].text, &new).unwrap(), "the secret text");
    let versions = db_list_versions(&conn, "a");
    let by_ts = |ts: u64| versions.iter().find(|v| v.ts == ts).unwrap();
    assert_eq!(secret_decrypt(&by_ts(1).text, &new).unwrap(), "old version");
    assert_eq!(secret_decrypt(&by_ts(1).variants[0], &new).unwrap(), "v");
    assert_eq!(by_ts(2).text, "plain version");
    assert_eq!(by_ts(3).text, foreign, "a value the old key never opened stays as it was");
}

// A library on disk the way a renewal finds it: a confidential prompt with a history row, one in
// the trash, and a vault with a recovery file.
fn renewal_fixture(conn: &mut Connection, old: &SecretKey) -> Store {
    let store = Store {
        prompts: vec![sealed_prompt("a", old)],
        trash: vec![sealed_prompt("t", old)],
        settings: vault_with_recovery(old, &key(11)),
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    };
    db_write_import_with(conn, &store, &store.prompts, &store.trash, (true, true, false), |_| Ok(())).unwrap();
    db_add_version(conn, "a", 1, "N", &secret_encrypt("old version", old), &[], 20).unwrap();
    store
}

fn renewal(old: &SecretKey, new: &SecretKey, recovery: &SecretKey, new_pw: &str) -> KeyChange {
    let kek = secret_derive_key(new_pw, SALT_NEW, KDF_CURRENT).unwrap();
    let fresh = NewVault { data_key: new, kek: &kek, salt: SALT_NEW, recovery, kdf: KDF_CURRENT, id: "feedfacefeedface" };
    KeyChange { from: old.clone(), to: new.clone(), rows: renewed_vault_rows(&fresh).unwrap() }
}

// Everything as a restart would read it: the confidential prompt, the trash entry and the history row.
fn disk_texts(conn: &Connection, data_key: &SecretKey) -> (Settings, Vec<String>) {
    let (prompts, settings, ..) = db_load(conn, &mut WrittenRows::new());
    let (trash, ..) = db_load_trash(conn, &mut WrittenRows::new());
    let version = db_list_versions(conn, "a").remove(0);
    let texts = [&prompts[0].text, &trash[0].text, &version.text]
        .into_iter()
        .map(|t| secret_decrypt(t, data_key).unwrap_or_else(|_| "unreadable".to_string()))
        .collect();
    (settings.unwrap(), texts)
}

const RENEWED_TEXTS: [&str; 3] = ["the secret text", "the secret text", "old version"];

fn start_session(key: &SecretKey) {
    *SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(SecretSession { key: key.clone(), unlocked_at: std::time::Instant::now() });
}

#[test]
fn a_renewal_on_disk_opens_with_the_new_password_and_ends_the_session() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let (old, new, recovery) = (key(1), key(2), key(12));
    let new_pw = "another-long-password";
    let mut conn = Connection::open_in_memory().unwrap();
    assert!(db_conn_init_schema(&conn));
    let mut store = renewal_fixture(&mut conn, &old);
    start_session(&old);
    let change = renewal(&old, &new, &recovery, new_pw);

    switch_keys_with(&mut store, &change, |store, what, step| {
        db_write_import_with(&mut conn, store, &store.prompts, &store.trash, what, step).is_ok()
    })
    .unwrap();

    assert!(secret_session_key(0).is_none(), "the replaced key must not stay unlocked");
    let (settings, texts) = disk_texts(&conn, &new);
    assert_eq!(texts, RENEWED_TEXTS);
    assert_eq!(*open(&settings, new_pw).unwrap(), *new);
    assert!(open(&settings, PW).is_err());
    assert_eq!(*secret_recovery_data_key(&settings, &recovery).unwrap(), *new);

    // Going back after a failed recovery file ends a session opened in between, too.
    start_session(&new);
    let rows = vault_row_snapshot(&vault_with_recovery(&old, &key(11)));
    let back = KeyChange { from: new.clone(), to: old.clone(), rows };
    switch_keys_with(&mut store, &back, |store, what, step| {
        db_write_import_with(&mut conn, store, &store.prompts, &store.trash, what, step).is_ok()
    })
    .unwrap();
    assert!(secret_session_key(0).is_none(), "the key of the undone renewal must not stay unlocked");
    assert_eq!(disk_texts(&conn, &old).1, RENEWED_TEXTS);
}

#[test]
fn a_renewal_that_cannot_be_written_leaves_disk_memory_and_session_as_they_were() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let (old, new) = (key(1), key(2));
    let mut conn = Connection::open_in_memory().unwrap();
    assert!(db_conn_init_schema(&conn));
    let mut store = renewal_fixture(&mut conn, &old);
    start_session(&old);
    let change = renewal(&old, &new, &key(12), "another-long-password");
    conn.execute_batch("CREATE TRIGGER fail_settings BEFORE INSERT ON meta BEGIN SELECT RAISE(ABORT, 'injected'); END;").unwrap();

    let r = switch_keys_with(&mut store, &change, |store, what, step| {
        db_write_import_with(&mut conn, store, &store.prompts, &store.trash, what, step).is_ok()
    });

    assert_eq!(r, Err("save-failed".to_string()));
    assert_eq!(read_all(&store.prompts[0], &old)[0], "the secret text");
    assert_eq!(read_all(&store.trash[0], &old)[0], "the secret text");
    assert_eq!(*open(&store.settings, PW).unwrap(), *old);
    let (settings, texts) = disk_texts(&conn, &old);
    assert_eq!(texts, RENEWED_TEXTS);
    assert_eq!(*open(&settings, PW).unwrap(), *old);
    assert!(secret_session_key(0).is_some(), "the old key is still the valid one");
    *SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[test]
fn a_renewal_goes_on_only_for_the_vault_and_key_it_started_with() {
    let (old, other) = (key(1), key(2));
    let settings = vault_with_recovery(&old, &key(11));
    let expected = vault_fingerprint(&settings);
    let changed = vault_with_recovery(&old, &key(11));
    let gone = Err("vault-changed".to_string());
    assert_eq!(ensure_renewal_still_valid(&settings, &expected, Some(&*old), &old), Ok(()));
    assert_eq!(ensure_renewal_still_valid(&changed, &expected, Some(&*old), &old), gone);
    assert_eq!(ensure_renewal_still_valid(&settings, &expected, Some(&*other), &old), gone);
    assert_eq!(ensure_renewal_still_valid(&settings, &expected, None, &old), gone);

    // The command asks before it switches anything.
    let source = include_str!("../vault_renew.rs").replace("\r\n", "\n");
    let command = source.split("fn secret_vault_renew(").nth(1).unwrap();
    let check = command.find("ensure_renewal_still_valid(").unwrap();
    assert!(check < command.find("switch_keys(&app, &mut store, &forward)").unwrap());
}
