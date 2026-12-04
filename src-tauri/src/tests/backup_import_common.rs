use super::*;

// ---- Selective backup restore ----

// restore_selective opens real files via Connection::open (ATTACH DATABASE
// needs a path, an in-memory DB can't be attached across connections), so these
// tests write actual throwaway .db files under the OS temp dir and remove them
// when done. `tag` keeps parallel test runs from colliding on the same names.
pub(super) fn full_schema_db(path: &std::path::Path, tag: &str) -> Connection {
    let _ = std::fs::remove_file(path);
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
             CREATE TABLE trash(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
             CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);
             CREATE TABLE prompt_versions(id INTEGER PRIMARY KEY AUTOINCREMENT, prompt_id TEXT NOT NULL, ts INTEGER NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL, variants TEXT NOT NULL DEFAULT '');
             CREATE TABLE clip_inbox(id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, text TEXT NOT NULL);",
    )
    .unwrap();
    let _ = tag; // only distinguishes the caller's temp filename, not the schema
    conn
}

// ---- import_all scope ----

pub(super) fn test_prompt(id: &str) -> Prompt {
    serde_json::from_str(&format!(r#"{{"id":"{id}","name":"N","text":"T"}}"#)).unwrap()
}

pub(super) const OLD_REMOTE_SECRETS: [&str; 4] = ["remotePasswordHash", "remoteTlsKey", "remoteTlsCert", "remoteTlsCa"];

// A hostile file plants every key that could open a listener, register
// with the OS or swap a secret. A full import keeps this machine's own
// value for each of them (or the absence of one).
pub(super) fn hostile_settings() -> Settings {
    let mut s = Settings { autostart: true, ..Settings::default() };
    for k in ["remoteApi", "remoteNetworkFilter", "remoteTlsShortLived", "urlScheme", "urlSchemeOpenAllowed", "urlSchemeCopyAllowed", "demoMode", "allowMultipleInstances", "promptSync"] {
        s.ui_flags.insert(k.into(), true);
    }
    s.ui_flags.insert("copyFlash".into(), false);
    s.ui_values.insert("remotePort".into(), 4444.0);
    s.ui_values.insert("remoteRateLimit".into(), 0.0);
    s.ui_values.insert("tileGap".into(), 7.0);
    for k in ["remotePasswordHash", "remoteAllowedRanges", BACKUP_PW_KEY, "screenshotDir"] {
        s.ui_texts.insert(k.into(), "planted".into());
    }
    for k in ["remoteTlsKey", "remoteTlsCert", "remoteTlsCa"] {
        s.ui_texts.insert(k.to_string(), "planted".into());
    }
    s.ui_texts.insert("copyFont".into(), "Consolas".into());
    s
}

// The switch that grants consent: a file, backup or snapshot says whatever it likes, this
// machine keeps its own.
pub(super) const CONSENT_KEYS: [&str; 1] = ["voiceOnlineOk"];

pub(super) fn local_consent_settings() -> Settings {
    let mut s = Settings::default();
    s.ui_flags.insert("voiceOnlineOk".into(), false);
    s
}

pub(super) fn hostile_consent_settings() -> Settings {
    let mut s = Settings::default();
    s.ui_flags.insert("voiceOnlineOk".into(), true);
    s.ui_flags.insert("copyFlash".into(), false);
    s
}

pub(super) fn assert_consent_kept(s: &Settings, what: &str) {
    assert_eq!(s.ui_flags.get("voiceOnlineOk"), Some(&false), "{what}: voiceOnlineOk");
}

pub(super) fn consent_restore_pair(tag: &str, local: &Settings, incoming: Option<&Settings>) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-consent-{tag}-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-consent-{tag}-staged-{}.db", brand::SLUG, std::process::id()));
    let t = full_schema_db(&target, "target");
    db_write_settings(&t, local).unwrap();
    let s = full_schema_db(&staged, "staged");
    if let Some(i) = incoming {
        db_write_settings(&s, i).unwrap();
    }
    (target, staged)
}

pub(super) fn theme_file(theme_gap: f64) -> SettingsOnlyExport {
    let mut f = SettingsOnlyExport::default();
    f.ui_values.insert("tileGap".into(), theme_gap);
    f.ui_flags.insert("trayRecent".into(), true);
    f.ui_texts.insert("copyFont".into(), "Consolas".into());
    f
}

// ---- a full import commits both halves together or neither ----

// Serializes the tests that set or read the corrupt-row lock flag.
pub(super) static SETTINGS_LOCK_TEST: Mutex<()> = Mutex::new(());

pub(super) fn import_test_db() -> Connection {
    let conn = row_test_db();
    conn.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
    conn
}

// A store whose disk holds exactly its prompts "old1", "old2" and a settings
// row marked "OLD".
pub(super) fn import_test_store(conn: &mut Connection) -> Store {
    let mut settings = Settings::default();
    settings.ui_texts.insert("marker".into(), "OLD".into());
    let store = Store {
        prompts: vec![test_prompt("old1"), test_prompt("old2")],
        trash: Vec::new(),
        settings,
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    };
    db_write_prompts(conn, &store.prompts, &mut store.written.borrow_mut()).unwrap();
    db_write_settings(conn, &store.settings).unwrap();
    store
}

pub(super) fn import_test_backup() -> Backup {
    let mut settings = Settings::default();
    settings.ui_texts.insert("marker".into(), "NEW".into());
    Backup { prompts: vec![test_prompt("new1")], settings }
}

pub(super) fn disk_state(conn: &Connection) -> (Vec<String>, String) {
    let (prompts, settings, _, _, _) = db_load(conn, &mut WrittenRows::new());
    let marker = settings.and_then(|s| s.ui_texts.get("marker").cloned()).unwrap_or_default();
    (prompts.iter().map(|p| p.id.clone()).collect(), marker)
}

pub(super) fn import_with(conn: &mut Connection, store: &mut Store, want_data: bool, want_settings: bool) -> Result<(usize, usize, bool, bool), String> {
    run_import(store, import_test_backup(), want_data, want_settings, &[], |st, prompts, settings| {
        db_write_import(conn, st, &st.prompts, &st.trash, prompts, settings, false).is_ok()
    })
}

pub(super) fn fn_body<'a>(src: &'a str, signature: &str) -> &'a str {
    let at = src.find(signature).unwrap_or_else(|| panic!("{signature} not found"));
    let rest = &src[at..];
    &rest[..rest.find("\n}\n").unwrap_or(rest.len())]
}

pub(super) fn vault_rows_settings(rows: &[(&str, &str)]) -> Settings {
    let mut s = Settings::default();
    for (k, v) in rows {
        s.ui_texts.insert(k.to_string(), v.to_string());
    }
    s
}

// Puts the disk back to old1, old2 plus a settings row marked OLD.
pub(super) fn import_test_store_again(conn: &mut Connection) -> Store {
    conn.execute_batch("DELETE FROM prompts; DELETE FROM meta;").unwrap();
    import_test_store(conn)
}

// ---- the confidential vault keys survive every path that keeps the prompts ----

// A settings block with a vault set up for password "pw", plus one prompt
// sealed with its key.
pub(super) fn vault_fixture() -> (Settings, Prompt, [u8; 32]) {
    let mut settings = Settings::default();
    let salt = b"0123456789abcdef";
    let key = *secret_derive_key("pw", salt, KDF_V1).expect("derive");
    let verify = secret_encrypt(SECRET_VERIFY_MARKER, &key);
    assert_eq!(secret_vault_first_setup(&mut settings, salt, verify, KDF_V1, |_| true), Ok(true));
    let mut p = test_prompt("secret");
    p.secret = true;
    p.text = secret_encrypt("the hidden text", &key);
    (settings, p, key)
}

// The same password must still open the prompt with what the settings hold.
pub(super) fn still_opens(settings: &Settings, p: &Prompt) -> bool {
    let salt = settings.ui_texts.get(SECRET_SALT_KEY).cloned().unwrap_or_default();
    let verify = settings.ui_texts.get(SECRET_VERIFY_KEY).cloned().unwrap_or_default();
    match secret_vault_verify("pw", &salt, &verify, KDF_V1) {
        Ok(key) => reveal_secret_text(p, Some(&key)).map(|(t, _)| t == "the hidden text").unwrap_or(false),
        Err(_) => false,
    }
}

pub(super) fn vault_store(settings: Settings, p: Prompt) -> Store {
    Store { prompts: vec![p], trash: Vec::new(), settings, prompts_locked: false, search_index: Default::default(), written: Default::default() }
}

pub(super) fn foreign_backup(with_salt: bool) -> Backup {
    let mut settings = Settings::default();
    settings.ui_texts.insert("marker".into(), "THEIRS".into());
    if with_salt {
        settings.ui_texts.insert(SECRET_SALT_KEY.into(), "Zm9yZWlnbi1zYWx0".into());
        settings.ui_texts.insert(SECRET_VERIFY_KEY.into(), "Zm9yZWlnbi12ZXJpZnk=".into());
    }
    Backup { prompts: vec![test_prompt("theirs")], settings }
}

// An old snapshot must not bring back an old receiver password, switch or
// allowed ranges, whichever scope restores its settings.
pub(super) fn old_snapshot_settings() -> Settings {
    let mut old = Settings { auto_update: false, ..Settings::default() };
    old.ui_flags.insert("remoteApi".into(), true);
    old.ui_flags.insert("clipWatcher".into(), true);
    old.ui_texts.insert("remotePasswordHash".into(), "old-hash".into());
    old.ui_texts.insert("remoteAllowedRanges".into(), "10.0.0.0/8".into());
    old.ui_texts.insert("marker".into(), "SNAPSHOT".into());
    old.skipped_versions = vec!["9.9.9".into()];
    old
}

pub(super) fn local_machine_settings() -> Settings {
    let mut live = Settings { auto_update: true, ..Settings::default() };
    live.ui_flags.insert("remoteApi".into(), false);
    live.ui_texts.insert("remotePasswordHash".into(), "new-hash".into());
    live
}

pub(super) fn assert_machine_values_are_local(s: &Settings) {
    assert_eq!(s.ui_flags.get("remoteApi"), Some(&false));
    assert_eq!(s.ui_texts.get("remotePasswordHash").map(String::as_str), Some("new-hash"));
    assert!(!s.ui_texts.contains_key("remoteAllowedRanges"));
    assert!(!s.ui_flags.contains_key("clipWatcher"));
    assert!(s.auto_update, "the update choice stays");
    assert!(s.skipped_versions.is_empty());
    assert_eq!(s.ui_texts.get("marker").map(String::as_str), Some("SNAPSHOT"), "ordinary settings do come back");
}

pub(super) fn sample_prompts() -> Vec<Prompt> {
    vec![
        Prompt {
            id: "p1".into(),
            trashed_at: 0,
            name: "Mail".into(),
            text: "Hello\nWorld".into(),
            color: "#ef4444".into(),
            image: "data:image/png;base64,QUJD".into(),
            show_image: true,
            copy_image: true,
            file_path: String::new(),
            pdf_page: 0,
            icon_path: String::new(),
            caption: String::new(),
            caption_size: 0,
            font: "mono".into(),
            font_size: 24,
            favorite: false,
            tags: vec!["Work".into(), "E-Mail".into()],
            notes: "Ask Anna first.\nDeadline: Friday".into(),
            hotkey: "CommandOrControl+Shift+1".into(),
            hotkey_paste: "paste".into(),
            variants: Vec::new(),
            rotate_mode: String::new(),
            rotate_auto: false,
            media_duration_ms: 0,
            media_width: 0,
            media_height: 0,
            media_size_bytes: 0,
            image_text: String::new(),
            secret: false,
        },
        Prompt {
            id: "p2".into(),
            trashed_at: 0,
            name: "Doc".into(),
            text: "Doc".into(),
            color: String::new(),
            image: String::new(),
            show_image: true,
            copy_image: false,
            file_path: "C:\\tmp\\report.pdf".into(),
            pdf_page: 3,
            icon_path: "C:\\tmp\\clip.mp4".into(),
            caption: "Mein Untertitel".into(),
            caption_size: 18,
            font: String::new(),
            font_size: 1,
            favorite: false,
            tags: Vec::new(),
            notes: String::new(),
            hotkey: String::new(),
            hotkey_paste: String::new(),
            variants: Vec::new(),
            rotate_mode: String::new(),
            rotate_auto: false,
            media_duration_ms: 0,
            media_width: 0,
            media_height: 0,
            media_size_bytes: 0,
            image_text: String::new(),
            secret: false,
        },
    ]
}

pub(super) fn bare_import_store() -> Store {
    Store { prompts: Vec::new(), trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() }
}
