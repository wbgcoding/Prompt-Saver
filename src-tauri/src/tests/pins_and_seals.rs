use super::*;

// Every identifier that may NOT quietly change. These literals are a
// deliberate second copy of brand.rs: an installation finds its data, its
// autostart entry and its update source through them, so a refactor that moves
// one has to fail here instead of in someone's %APPDATA%.
#[test]
fn brand_values_are_pinned() {
    assert_eq!(brand::DISPLAY_NAME, "Prompt Saver");
    assert_eq!(brand::SLUG, "prompt-saver");
    assert_eq!(brand::IDENTIFIER, "com.bgcoding.promptsaver");
    assert_eq!(brand::DATA_FOLDER, "Prompt-Saver");
    assert_eq!(brand::AUTOSTART_KEY, "PromptSaver");
    assert_eq!(brand::TEMP_DIR, "prompt-saver");
    assert_eq!(brand::TEMP_PREFIX, "promptsaver");
    assert_eq!(brand::WINDOW_CLASS, "PromptSaverClipWatch");
    assert_eq!(brand::USER_AGENT, "PromptSaver");
    assert_eq!(brand::REPO, "wbgcoding/Prompt-Saver");
    assert_eq!(env!("CARGO_PKG_NAME"), "prompt-saver");
    let conf = include_str!("../../tauri.conf.json");
    assert!(conf.contains("\"productName\": \"Prompt Saver\""));
    assert!(conf.contains("\"identifier\": \"com.bgcoding.promptsaver\""));
    let js = include_str!("../../../ui/brand.js");
    assert!(js.contains("APP_NAME = \"Prompt Saver\";"));
    // The consts the app actually reads must be the ones pinned above.
    assert_eq!(AUTOSTART_KEY, brand::AUTOSTART_KEY);
    assert_eq!(DATA_FOLDER, brand::DATA_FOLDER);
    // Backup crypto is NOT brand-derived: these two are frozen for every build
    // of every brand, or existing .psb files stop opening.
    assert_eq!(BACKUP_PEPPER, &b"prompt-saver::backup::pepper::v1"[..]);
    assert_eq!(BACKUP_FIXED_KEY[0], 0x8f);
    assert_eq!(BACKUP_FIXED_KEY[31], 0x84);
}

#[test]
fn update_url_pin_rejects_escapes() {
    let base = format!("https://github.com/{}/releases/download", brand::REPO);
    // The one legit shape is accepted.
    assert!(valid_update_url(&format!("{base}/v2.5.0/App_2.5.0_x64-setup.exe")));
    // Path-traversal to another repo, still github.com and still prefix-matching.
    assert!(!valid_update_url(&format!(
        "{base}/../../attacker/repo/releases/download/v1/x-setup.exe"
    )));
    // Encoded dot-segment, backslash, extra scheme/authority, query, non-exe.
    assert!(!valid_update_url(&format!("{base}/%2e%2e/x/y-setup.exe")));
    assert!(!valid_update_url(&format!("{base}/v1\\x/y-setup.exe")));
    assert!(!valid_update_url(&format!("{base}/v1/y-setup.exe?x=1")));
    assert!(!valid_update_url(&format!("{base}/v1/y.txt")));
    assert!(!valid_update_url(&format!("http://github.com/{}/releases/download/v1/y-setup.exe", brand::REPO)));
    // Extra path segments beyond tag/asset.
    assert!(!valid_update_url(&format!("{base}/v1/sub/y-setup.exe")));
    // A different repo under the same host is not ours.
    assert!(!valid_update_url("https://github.com/someone/else/releases/download/v1/y-setup.exe"));
}

#[test]
fn install_update_rejects_a_release_older_than_the_installed_version() {
    let base = format!("https://github.com/{}/releases/download", brand::REPO);
    // An older or equal tag than APP_VERSION must never pass, even at an
    // otherwise perfectly pinned, valid-shaped URL.
    assert!(!update_url_is_newer_release(&format!("{base}/v0.0.1/App_0.0.1_x64-setup.exe")));
    assert!(!update_url_is_newer_release(&format!(
        "{base}/v{APP_VERSION}/App_{APP_VERSION}_x64-setup.exe"
    )));
    // A genuinely newer tag still passes.
    assert!(update_url_is_newer_release(&format!(
        "{base}/v99.0.0/App_99.0.0_x64-setup.exe"
    )));
    // A malformed/missing tag is rejected rather than treated as newer.
    assert!(!update_url_is_newer_release(&format!("{base}//App-setup.exe")));
}

// The asset protocol allows paths added at run time (the data folder and the files
// the user picked). Everything that holds the store itself is still denied by name,
// so a crafted attachment path inside an allowed folder cannot hand the page the
// whole database. Backups count: a snapshot folder holds a
// gzipped copy of data.db, and a .psb is the same store in one file.
#[test]
fn asset_scope_denies_every_store_file() {
    // A narrow glob match good enough for this fixed pattern shape: "**/name",
    // "**/prefix*" and "**/dir/**": not a general glob engine.
    fn wild(pat: &str, name: &str) -> bool {
        match pat.split_once('*') {
            None => pat == name,
            Some((head, tail)) => {
                name.strip_prefix(head).is_some_and(|rest| (0..=rest.len()).any(|i| rest.is_char_boundary(i) && wild(tail, &rest[i..])))
            }
        }
    }
    fn covers(pattern: &str, path: &str) -> bool {
        let Some(rest) = pattern.strip_prefix("**/") else { return false };
        if let Some(dir) = rest.strip_suffix("/**") {
            path.split('/').any(|seg| seg == dir)
        } else {
            path.rsplit('/').next().is_some_and(|name| wild(rest, name))
        }
    }

    let conf: serde_json::Value =
        serde_json::from_str(include_str!("../../tauri.conf.json")).expect("tauri.conf.json parses");
    let deny = conf["app"]["security"]["assetProtocol"]["scope"]["deny"]
        .as_array()
        .expect("a deny list");
    let patterns: Vec<&str> = deny.iter().filter_map(|v| v.as_str()).collect();
    for path in [
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/data.db",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/data.db-wal",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/data.db-shm",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/data.db.locked.bak",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/data.db.tmp",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/settings.json",
        // The atomic-write fallback: write_sealed_json's `path.with_extension("tmp")`
        // replaces the extension, so this is "settings.tmp", never "settings.json.tmp".
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/settings.tmp",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/prompts.json",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/prompts.tmp",
        // The atomic writer names its temp file "<file>.tmp-<id>" next to the target.
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/settings.json.tmp-1f3a9c",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/prompts.json.tmp-1f3a9c",
        // An export_all leftover beside a user-picked backup file.
        "D:/Backups/mine.psb.tmp-p1760000000000000000_3",
        "D:/Backups/mine.psb",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/backups/2026-08-19.psb",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/backups/subdir/2026-08-19.psb",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/error.log",
    ] {
        assert!(
            patterns.iter().any(|p| covers(p, path)),
            "asset scope must deny {path}"
        );
    }
}

#[test]
fn store_crypt_roundtrip() {
    let secret = "prompt with sécret 🔐 {?x}";
    assert_eq!(dec_str(&enc_str(secret)), secret);
    // Legacy plaintext (no prefix) passes through unchanged for migration.
    assert_eq!(dec_str("legacy plaintext"), "legacy plaintext");
}

// The legacy JSON files hold full prompt bodies and private notes, so they were sealed on
// disk, and the import still has to read them back that way.
#[test]
fn store_json_files_are_written_sealed() {
    let _guard = SEAL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("ps-sealed-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("prompts.json");
    let secret = vec!["confidential prompt title".to_string()];

    assert!(write_sealed_json(&path, &secret));
    let raw = fs::read_to_string(&path).expect("written");
    assert!(raw.starts_with(ENC_PREFIX), "fallback must be sealed, got: {raw}");
    assert!(!raw.contains("confidential"), "plaintext leaked into the sealed file");
    match read_sealed_json::<Vec<String>>(&path) {
        SealedRead::Loaded(back) => assert_eq!(back, secret),
        _ => panic!("expected a loaded value"),
    }

    // A genuinely old plaintext install still migrates in.
    fs::write(&path, r#"["legacy entry"]"#).expect("write legacy");
    match read_sealed_json::<Vec<String>>(&path) {
        SealedRead::Loaded(legacy) => assert_eq!(legacy, vec!["legacy entry".to_string()]),
        _ => panic!("expected legacy plaintext to load"),
    }

    let _ = fs::remove_dir_all(&dir);
}

// A sync file write must never be an in-place truncate: a reader (this
// machine's own next poll, or a cloud-sync client) must only ever see either the
// old content or the new content, never a partial body.
#[test]
fn write_bytes_atomic_replaces_without_leaving_a_truncated_body() {
    let dir = std::env::temp_dir().join(format!("ps-atomic-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("p1.md");
    fs::write(&path, "---\nname: Old\n---\n\nold body").unwrap();

    let new_content = "---\nname: New\n---\n\n".to_string() + &"x".repeat(5000);
    assert!(write_bytes_atomic(&path, new_content.as_bytes()).is_ok());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        new_content,
        "must be fully replaced, never a partial write"
    );

    // The temp name must not collide with sync_sweep_orphans' ".md" filter: a
    // leftover temp file from an interrupted rename must never be treated as a
    // real synced document.
    let left: Vec<String> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert_eq!(left, vec!["p1.md".to_string()], "the temp file must be gone after a successful rename");

    let _ = fs::remove_dir_all(&dir);
}

// A data-dir move must bring backups/ along, nested subfolders included --
// otherwise the Backup panel shows 0 snapshots right after moving.
#[test]
fn copy_dir_all_copies_nested_files() {
    let base = std::env::temp_dir().join(format!("ps-copydir-{}", std::process::id()));
    let src = base.join("src");
    let dst = base.join("dst");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(src.join("2026-01-01_00-00-00")).unwrap();
    fs::write(src.join("2026-01-01_00-00-00").join("data.db.gz"), b"snapshot").unwrap();
    fs::write(src.join("prompts.names.json"), b"[]").unwrap();

    copy_dir_all(&src, &dst).unwrap();

    assert_eq!(
        fs::read(dst.join("2026-01-01_00-00-00").join("data.db.gz")).unwrap(),
        b"snapshot"
    );
    assert_eq!(fs::read(dst.join("prompts.names.json")).unwrap(), b"[]");

    let _ = fs::remove_dir_all(&base);
}
