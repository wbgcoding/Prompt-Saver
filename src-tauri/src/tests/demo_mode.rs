use super::*;
use super::data_lock_common::*;

// Demo mode: switching on builds the sample store in its own subfolder and
// redirects the canonical folder at it, switching off puts the redirect back
// exactly as it was, and the real database, sitting right next to the
// redirect file the whole time, is never opened by either direction.
#[test]
fn demo_mode_round_trip_never_touches_the_real_store() {
    let canonical = std::env::temp_dir().join(format!("{}-test-demo-roundtrip-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&canonical);
    std::fs::create_dir_all(&canonical).unwrap();
    let real_db = canonical.join("data.db");
    std::fs::write(&real_db, b"the real store, byte for byte").unwrap();
    let real_bytes_before = std::fs::read(&real_db).unwrap();

    // No redirect exists yet: enabling must create one.
    assert!(!canonical.join("datapath").exists());
    let demo = enter_demo_mode(&canonical, None).unwrap();
    assert_eq!(demo, canonical.join(DEMO_SUBFOLDER));
    assert!(demo.join("data.db").exists(), "enabling must create the sample store");
    assert_eq!(
        std::fs::read_to_string(canonical.join("datapath")).unwrap(),
        demo.to_string_lossy(),
        "the canonical folder must now redirect to the demo subfolder"
    );
    assert_eq!(
        std::fs::read(&real_db).unwrap(),
        real_bytes_before,
        "the real database must be untouched by enabling demo mode"
    );

    exit_demo_mode(&canonical).unwrap();
    assert!(
        !canonical.join("datapath").exists(),
        "disabling must remove the redirect there was none of before"
    );
    assert!(
        !canonical.join(DEMO_POINTER_BACKUP).exists(),
        "the backup marker must be cleaned up once restored"
    );
    assert_eq!(
        std::fs::read(&real_db).unwrap(),
        real_bytes_before,
        "the real database must still be untouched after disabling demo mode"
    );

    let _ = std::fs::remove_dir_all(&canonical);
}

// A user who had already redirected their data elsewhere (the "move data
// folder" expert action) must get that exact redirect back, not an empty one,
// when demo mode is switched off again.
#[test]
fn demo_mode_restores_a_pre_existing_custom_redirect() {
    let canonical = std::env::temp_dir().join(format!("{}-test-demo-custom-redirect-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&canonical);
    std::fs::create_dir_all(&canonical).unwrap();
    let custom = canonical.join("elsewhere");
    std::fs::create_dir_all(&custom).unwrap();
    std::fs::write(canonical.join("datapath"), custom.to_string_lossy().as_bytes()).unwrap();

    enter_demo_mode(&canonical, None).unwrap();
    assert_ne!(
        std::fs::read_to_string(canonical.join("datapath")).unwrap(),
        custom.to_string_lossy(),
        "entering demo mode must point away from the custom folder"
    );

    exit_demo_mode(&canonical).unwrap();
    assert_eq!(
        std::fs::read_to_string(canonical.join("datapath")).unwrap(),
        custom.to_string_lossy(),
        "the original custom redirect must come back exactly"
    );

    let _ = std::fs::remove_dir_all(&canonical);
}

// Re-entering demo mode (switch off, then back on in the same session)
// rebuilds the sample store from nothing rather than keeping whatever a
// previous demo session left behind.
#[test]
fn demo_mode_rebuilds_fresh_on_every_enable() {
    let canonical = std::env::temp_dir().join(format!("{}-test-demo-rebuild-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&canonical);
    std::fs::create_dir_all(&canonical).unwrap();

    let demo = enter_demo_mode(&canonical, None).unwrap();
    std::fs::write(demo.join("left-over.txt"), b"a change made during the demo session").unwrap();
    exit_demo_mode(&canonical).unwrap();

    enter_demo_mode(&canonical, None).unwrap();
    assert!(
        !demo.join("left-over.txt").exists(),
        "a fresh enable must wipe whatever a previous demo session left behind"
    );

    let _ = std::fs::remove_dir_all(&canonical);
}

#[test]
fn demo_content_has_the_same_structure_in_every_language() {
    let base = demo_structure("en", "base");
    for lang in demo_text::DEMO_LANGS {
        assert_eq!(demo_structure(lang, lang), base, "{lang}: ids and structure must not change with the language");
    }
}

#[test]
fn demo_text_is_complete_dash_free_and_keeps_the_placeholder_in_every_language() {
    let en = demo_text::demo_text("en");
    for lang in demo_text::DEMO_LANGS {
        let d = demo_text::demo_text(lang);
        let all = [
            d.tag_demo, d.tag_favorite, d.welcome_name, d.welcome_text, d.image_name, d.image_text,
            d.placeholder_name, d.placeholder_text, d.favorite_name,
            d.favorite_text, d.chain_a_name, d.chain_a_text, d.chain_b_name, d.chain_b_text, d.attach_name,
            d.attach_file, d.attach_body, d.folder_a_name, d.folder_a_text, d.folder_b_name, d.folder_b_text,
            d.video_name, d.video_file, d.view_home, d.view_team, d.folder,
        ];
        for t in all {
            assert!(!t.trim().is_empty(), "{lang}: empty text");
            assert!(!t.contains('\u{2014}') && !t.contains('\u{2013}'), "{lang}: dash in {t:?}");
            assert!(!t.contains("_name") && !t.contains("_text") && !t.starts_with("demo."), "{lang}: raw key in {t:?}");
        }
        assert!(d.placeholder_text.contains("{?") && d.placeholder_text.contains("}"), "{lang}: placeholder syntax");
        for f in [d.attach_file, d.video_file] {
            assert!(!f.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']), "{lang}: {f:?} is not a file name");
        }
        assert!(d.attach_file.ends_with(".txt") && d.video_file.ends_with(".mp4"), "{lang}: file extensions");
        if lang != "en" {
            assert_ne!(d.welcome_text, en.welcome_text, "{lang} is still the English text");
        }
    }
}

#[test]
fn demo_text_calls_the_screen_recording_by_the_name_the_app_uses() {
    let de = demo_text::demo_text("de");
    assert_eq!(de.video_name, "Bildschirmaufnahme");
    assert_eq!(de.video_file, "Bildschirmaufnahme.mp4");
}

#[test]
fn demo_text_falls_back_to_english_and_ignores_a_region() {
    let en = demo_text::demo_text("en");
    for odd in ["", "xx", "klingon", "ko-KR"] {
        assert_eq!(demo_text::demo_text(odd).welcome_name, en.welcome_name, "{odd:?} must fall back to EN");
    }
    assert_eq!(demo_text::demo_text("pt-BR").welcome_name, demo_text::demo_text("pt").welcome_name);
    assert_eq!(demo_text::demo_text("zh_CN").welcome_name, demo_text::demo_text("zh").welcome_name);
    assert_eq!(demo_text::demo_text("fr-FR").welcome_name, demo_text::demo_text("fr").welcome_name);
    assert_eq!(demo_text::demo_text("DE").welcome_name, "Willkommen");
}

#[test]
fn demo_settings_keep_the_interface_language() {
    assert_eq!(demo_settings(false, "en").language, "en");
    assert_eq!(demo_settings(false, "fr").language, "fr");
}

#[test]
fn demo_german_content_is_what_it_was_before_the_table() {
    let dir = std::env::temp_dir().join(format!("{}-test-demo-de-same-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let prompts = demo_prompts(&dir, None, "de");
    let by = |id: &str| prompts.iter().find(|p| p.id == id).unwrap();
    assert_eq!(by("demo-welcome").name, "Willkommen");
    assert_eq!(by("demo-welcome").text, "Das hier ist ein Beispieleintrag im Demo-Modus. Ein Klick kopiert ihn wie jeden anderen.");
    assert_eq!(by("demo-image").name, "Bild-Kachel");
    assert_eq!(by("demo-placeholder").text, "Hallo {?Name}, vielen Dank für deine Nachricht.");
    assert_eq!(by("demo-favorite").tags, vec!["Demo".to_string(), "Favorit".to_string()]);
    assert_eq!(by("demo-attachment").file_path, "Anhang.txt");
    assert_eq!(std::fs::read_to_string(dir.join("Anhang.txt")).unwrap(), "Eine harmlose Beispieldatei für den Demo-Modus.\n");
    assert_eq!(demo_settings(false, "de").tile_folders[0].name, "Beispielordner");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn demo_store_rebuilt_in_another_language_holds_only_that_language() {
    let dir = std::env::temp_dir().join(format!("{}-test-demo-switch-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    build_demo_store(&dir, None, "de").unwrap();
    assert!(dir.join("Anhang.txt").is_file());
    build_demo_store(&dir, None, "en").unwrap();
    assert!(!dir.join("Anhang.txt").exists(), "the German attachment must be gone after a rebuild");
    assert!(dir.join("Attachment.txt").is_file());
    let conn = db_conn_at(&dir).unwrap();
    let mut written = WrittenRows::new();
    let (prompts, settings, _p, _f, _l) = db_load(&conn, &mut written);
    assert_eq!(prompts.iter().find(|p| p.id == "demo-welcome").unwrap().name, "Welcome");
    assert_eq!(settings.unwrap().tile_folders[0].name, "Sample folder");
    drop(conn);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn demo_store_contains_every_sample_kind() {
    let dir = std::env::temp_dir().join(format!("{}-test-demo-contents-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    build_demo_store(&dir, None, "de").unwrap();

    let conn = db_conn_at(&dir).unwrap();
    let mut written = WrittenRows::new();
    let (prompts, settings, _plain, _fails, _locked) = db_load(&conn, &mut written);
    let settings = settings.expect("the sample settings row must load back");
    let by_id: HashMap<&str, &Prompt> = prompts.iter().map(|p| (p.id.as_str(), p)).collect();

    assert!(by_id.get("demo-image").is_some_and(|p| !p.image.is_empty()), "an image tile");
    assert!(by_id.get("demo-welcome").unwrap().image.is_empty(), "a tile without an image");
    assert!(!by_id.contains_key("demo-rotating"), "no rotating sample");
    assert!(by_id.get("demo-placeholder").unwrap().text.contains("{?"), "a self-fill placeholder");
    assert!(by_id.get("demo-favorite").unwrap().favorite, "a favorite");
    assert!(!by_id.get("demo-attachment").unwrap().file_path.is_empty(), "an attachment");
    assert!(!by_id.get("demo-welcome").unwrap().tags.is_empty(), "a tagged prompt");

    assert_eq!(settings.views.len(), 2, "two views");
    assert_eq!(settings.tile_folders.len(), 1, "one grid folder");
    assert_eq!(settings.tile_folders[0].members.len(), 2);
    assert_eq!(settings.ui_flags.get("demoMode"), Some(&true));

    let _ = std::fs::remove_dir_all(&dir);
}

// A settings write made while the redirect still points at the demo dir lands there, never
// in the real store sitting right next to it, even when the redirect is flipped back after.
#[test]
fn demo_settings_written_before_the_flip_land_in_the_demo_dir_not_the_real_one() {
    let canonical = std::env::temp_dir().join(format!("{}-test-demo-exit-flush-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&canonical);
    std::fs::create_dir_all(&canonical).unwrap();
    let real_db = canonical.join("data.db");
    std::fs::write(&real_db, b"the real store, byte for byte").unwrap();
    let real_bytes_before = std::fs::read(&real_db).unwrap();

    let demo = enter_demo_mode(&canonical, None).unwrap();

    // At this point the redirect still points at `demo`.
    let conn = db_conn_at(&demo).unwrap();
    let changed = Settings { theme: "changed-during-demo".into(), ..Default::default() };
    db_write_settings(&conn, &changed).unwrap();

    exit_demo_mode(&canonical).unwrap();

    assert_eq!(
        std::fs::read(&real_db).unwrap(),
        real_bytes_before,
        "a settings write made before the redirect flip must never reach the real data.db"
    );
    let demo_conn = db_conn_at(&demo).unwrap();
    let mut written = WrittenRows::new();
    let (_p, settings, ..) = db_load(&demo_conn, &mut written);
    assert_eq!(
        settings.map(|s| s.theme),
        Some("changed-during-demo".to_string()),
        "the flush must have actually landed in the demo store"
    );

    let _ = std::fs::remove_dir_all(&canonical);
}

// The other half of finding 1: DEMO_TRANSITION_LOCKED is the flag
// data_dir_write_blocked() AND db_conn() both check first (the second
// review's own point: db_conn() is the actual single choke point, not
// just the four functions that also call data_dir_write_blocked()) --
// this reads it back exactly like settings_locked_command_reports_the_flag
// does for its own flag (db_conn/data_dir_write_blocked themselves need a real AppHandle,
// which no unit test in this file constructs).
#[test]
fn demo_transition_locked_flag_round_trips() {
    let before = DEMO_TRANSITION_LOCKED.load(Ordering::Relaxed);
    DEMO_TRANSITION_LOCKED.store(true, Ordering::Relaxed);
    assert!(DEMO_TRANSITION_LOCKED.load(Ordering::Relaxed));
    DEMO_TRANSITION_LOCKED.store(false, Ordering::Relaxed);
    assert!(!DEMO_TRANSITION_LOCKED.load(Ordering::Relaxed));
    DEMO_TRANSITION_LOCKED.store(before, Ordering::Relaxed);
}

// Finding 2 (HIGH, portable mode): build_demo_store must never delete a
// pre-existing folder at the demo subfolder's path unless it carries the
// marker this function itself writes: portable installs put the demo
// subfolder beside the exe, where a user could already have an unrelated
// folder there (named "demo" under the old, generic subfolder name; the
// marker check protects the new app-specific name just as well against
// any other collision).
#[test]
fn build_demo_store_refuses_to_wipe_an_unmarked_existing_folder() {
    let dir = std::env::temp_dir().join(format!("{}-test-demo-unmarked-folder-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let sentinel = dir.join("not-mine.txt");
    std::fs::write(&sentinel, b"a user's own file, nothing to do with demo mode").unwrap();

    let result = build_demo_store(&dir, None, "de");
    assert_eq!(result, Err("demo-folder-foreign".to_string()), "an existing, unmarked folder must never be wiped");
    assert!(sentinel.exists(), "the user's own file must survive");

    let _ = std::fs::remove_dir_all(&dir);
}

// A folder build_demo_store itself created (carries the marker) must still
// be rebuildable, or every enable after the very first would fail outright.
#[test]
fn build_demo_store_rebuilds_its_own_marked_folder() {
    let dir = std::env::temp_dir().join(format!("{}-test-demo-marked-folder-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    build_demo_store(&dir, None, "de").unwrap();
    std::fs::write(dir.join("left-over.txt"), b"session leftover").unwrap();

    build_demo_store(&dir, None, "de").unwrap();
    assert!(!dir.join("left-over.txt").exists(), "a marked folder must still be wiped and rebuilt");
    assert!(dir.join(DEMO_MARKER_FILE).is_file(), "the rebuild must leave the marker in place");

    let _ = std::fs::remove_dir_all(&dir);
}

// Finding 3 (N3, second review): a locked file elsewhere in the folder
// (data.db held open by something else) must never cost the marker its
// life: the old order (remove_dir_all the whole folder, including the
// marker, THEN fail on the locked file) could leave a folder that still
// exists but no longer carries proof this app made it, refusing every
// later enable forever.
#[test]
#[cfg(windows)]
fn build_demo_store_keeps_its_marker_when_a_file_is_locked() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = std::env::temp_dir().join(format!("{}-test-demo-locked-file-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    build_demo_store(&dir, None, "de").unwrap();

    // share_mode(0) denies every other handle: including this same
    // process's own attempt to remove or reopen it: any access at all.
    let locked = std::fs::OpenOptions::new().read(true).share_mode(0).open(dir.join("data.db")).unwrap();

    // The rebuild's own data.db step will fail while this handle is open;
    // what matters here is only that the marker survives it regardless.
    let _ = build_demo_store(&dir, None, "de");
    assert!(
        dir.join(DEMO_MARKER_FILE).is_file(),
        "the marker must survive a locked file elsewhere in the folder"
    );

    drop(locked);
    // Once unlocked, a later enable must not be refused forever either.
    assert!(build_demo_store(&dir, None, "de").is_ok(), "a retry once the lock clears must succeed");

    let _ = std::fs::remove_dir_all(&dir);
}

// Finding 3 (MEDIUM): entering demo mode a second time without an exit in
// between (a crash mid-session, or a relaunch that never reached
// exit_demo_mode) must never overwrite an already-recorded backup with the
// demo path itself: once that happens there is nothing left to restore
// the real custom redirect from.
#[test]
fn demo_pointer_backup_survives_a_second_enable_without_an_exit() {
    let canonical = std::env::temp_dir().join(format!("{}-test-demo-backup-vanish-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&canonical);
    std::fs::create_dir_all(&canonical).unwrap();
    let custom = canonical.join("elsewhere");
    std::fs::create_dir_all(&custom).unwrap();
    std::fs::write(canonical.join("datapath"), custom.to_string_lossy().as_bytes()).unwrap();

    enter_demo_mode(&canonical, None).unwrap();
    assert_eq!(
        std::fs::read_to_string(canonical.join(DEMO_POINTER_BACKUP)).unwrap(),
        custom.to_string_lossy(),
        "the first enable must save the real custom redirect as the backup"
    );

    // Re-enter without exiting first: the pointer already points at the
    // demo folder itself.
    enter_demo_mode(&canonical, None).unwrap();
    assert_eq!(
        std::fs::read_to_string(canonical.join(DEMO_POINTER_BACKUP)).unwrap(),
        custom.to_string_lossy(),
        "a second enable must never overwrite the backup with the demo path itself"
    );

    exit_demo_mode(&canonical).unwrap();
    assert_eq!(
        std::fs::read_to_string(canonical.join("datapath")).unwrap(),
        custom.to_string_lossy(),
        "switching off must restore the real custom redirect, not the canonical (empty) store"
    );

    let _ = std::fs::remove_dir_all(&canonical);
}

// The other half of finding 3: if the backup is missing (an exit already
// ran, or nothing ever wrote one) and the redirect points somewhere that is
// NOT the demo folder, exit_demo_mode must leave it alone rather than
// deleting it and falling back to the canonical (empty) store.
#[test]
fn exit_demo_mode_leaves_an_unrelated_redirect_alone_when_the_backup_is_missing() {
    let canonical = std::env::temp_dir().join(format!("{}-test-demo-no-backup-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&canonical);
    std::fs::create_dir_all(&canonical).unwrap();
    let custom = canonical.join("elsewhere");
    std::fs::create_dir_all(&custom).unwrap();
    std::fs::write(canonical.join("datapath"), custom.to_string_lossy().as_bytes()).unwrap();
    assert!(!canonical.join(DEMO_POINTER_BACKUP).exists());

    exit_demo_mode(&canonical).unwrap();

    assert_eq!(
        std::fs::read_to_string(canonical.join("datapath")).unwrap(),
        custom.to_string_lossy(),
        "an unrelated redirect must survive when there is no demo backup to restore"
    );

    let _ = std::fs::remove_dir_all(&canonical);
}

// Finding 5 (LOW): the sample attachment row must never store an absolute
// path: an installed build's data dir sits under
// %APPDATA%\<Windows account name>, and demo mode's whole point is to be
// shown to other people (screenshots, exports).
#[test]
fn demo_attachment_path_is_relative_not_absolute() {
    let dir = std::env::temp_dir().join(format!("{}-test-demo-relative-path-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    build_demo_store(&dir, None, "de").unwrap();

    let conn = db_conn_at(&dir).unwrap();
    let mut written = WrittenRows::new();
    let (prompts, ..) = db_load(&conn, &mut written);
    let attachment = prompts.iter().find(|p| p.id == "demo-attachment").unwrap();
    assert!(!attachment.file_path.is_empty());
    assert!(
        Path::new(&attachment.file_path).is_relative(),
        "the stored file_path must be relative, not an absolute path containing the user's own account name: {}",
        attachment.file_path
    );

    let _ = std::fs::remove_dir_all(&dir);
}

// The other half of finding 5 (second review): load_store() resolves the
// demo attachment's relative file_path to a real absolute path in memory
// so the UI can actually use it: but the very next unrelated save must
// never bake that absolute path back into the database. strip_data_dir_prefix
// is what save_prompts (and save_trash/save_prompts_and_trash) run every
// prompt through first for exactly this reason: a full round trip
// (relative on disk -> absolute in memory, simulating load_store's own
// resolution loop -> stripped again before persisting) must land back on
// the same relative value it started from, not the resolved one.
#[test]
fn strip_data_dir_prefix_reverses_load_stores_own_resolution() {
    let dir = std::env::temp_dir().join(format!("{}-test-demo-strip-prefix-{}", brand::SLUG, std::process::id())).join(DEMO_SUBFOLDER);
    let _ = std::fs::remove_dir_all(&dir);
    build_demo_store(&dir, None, "de").unwrap();

    let conn = db_conn_at(&dir).unwrap();
    let mut written = WrittenRows::new();
    let (mut prompts, ..) = db_load(&conn, &mut written);
    let original = prompts.iter().find(|p| p.id == "demo-attachment").unwrap().file_path.clone();
    assert!(Path::new(&original).is_relative(), "sanity: db_load must still hand back the relative row");

    // Mirror load_store()'s own resolution loop.
    for p in prompts.iter_mut() {
        if !p.file_path.is_empty() && Path::new(&p.file_path).is_relative() {
            p.file_path = dir.join(&p.file_path).to_string_lossy().to_string();
        }
    }
    let resolved = prompts.iter().find(|p| p.id == "demo-attachment").unwrap().file_path.clone();
    assert!(Path::new(&resolved).is_absolute(), "sanity: the in-memory copy must now be absolute");

    // What save_prompts runs the resolved prompts through right before
    // db_write_prompts/write_sealed_json ever see them.
    let stripped = strip_data_dir_prefix(&dir, true, &prompts);
    let round_tripped = stripped.iter().find(|p| p.id == "demo-attachment").unwrap().file_path.clone();
    assert_eq!(
        round_tripped, original,
        "a save made after load_store()'s own resolution must never persist the absolute path"
    );
    assert!(
        Path::new(&round_tripped).is_relative(),
        "the persisted value must be relative again: {round_tripped}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

// A full backup leaves the machine: a demo attachment goes into it without the folder it sits in,
// which names the Windows account.
#[test]
fn a_full_backup_of_the_demo_library_holds_no_demo_folder_path() {
    let dir = std::env::temp_dir().join(format!("demo-backup-{}", std::process::id())).join(DEMO_SUBFOLDER);
    let demo = Prompt { file_path: dir.join("Anhang.txt").to_string_lossy().to_string(), ..test_prompt("demo") };
    assert_eq!(backup_prompts(&dir, true, std::slice::from_ref(&demo))[0].file_path, "Anhang.txt");
    assert_eq!(backup_prompts(&dir, false, std::slice::from_ref(&demo))[0].file_path, demo.file_path);
    assert!(
        include_str!("../vault_export.rs").contains("prompts: backup_prompts("),
        "export_all builds the backup from the stripped prompts"
    );
}

// A real (non-demo) attachment's absolute path, whose parent is NOT the
// data dir, must never be touched by strip_data_dir_prefix: it is
// already exactly what the file picker produced.
#[test]
fn strip_data_dir_prefix_leaves_an_unrelated_absolute_path_alone() {
    let dir = std::env::temp_dir().join(format!("{}-test-strip-prefix-unrelated-{}", brand::SLUG, std::process::id()));
    let real = Prompt { file_path: "C:\\Users\\Public\\example\\Documents\\report.pdf".to_string(), ..test_prompt("real") };
    let out = strip_data_dir_prefix(&dir, true, std::slice::from_ref(&real));
    assert_eq!(out[0].file_path, real.file_path);
}

// A trashed demo attachment must resolve to an absolute path exactly like
// a live one; load_store used to only run this
// loop over `prompts`, so a demo attachment deleted during the session
// restored from trash with the bare, unresolvable filename db_load_trash
// handed back, instead of a path under the live data dir.
#[test]
fn resolve_relative_file_paths_covers_trash_rows_too() {
    let dir = std::env::temp_dir().join(format!("{}-test-resolve-relative-trash-{}", brand::SLUG, std::process::id()));
    let mut trash = vec![Prompt { file_path: "Anhang.txt".to_string(), ..test_prompt("trashed-attachment") }];
    resolve_relative_file_paths(&dir, &mut trash);
    assert_eq!(trash[0].file_path, dir.join("Anhang.txt").to_string_lossy().to_string());
    assert!(Path::new(&trash[0].file_path).is_absolute());
}

// A relative path that climbs out of the data folder (or enters a sub folder)
// must not be joined onto it: the row keeps its other fields and loses the path.
#[test]
fn resolve_relative_file_paths_refuses_a_path_that_leaves_the_data_dir() {
    let dir = std::env::temp_dir().join(format!("{}-test-resolve-relative-escape-{}", brand::SLUG, std::process::id()));
    let mut rows = vec![
        Prompt { file_path: "..\\..\\Windows\\win.ini".to_string(), ..test_prompt("up") },
        Prompt { file_path: "sub/inner.txt".to_string(), ..test_prompt("sub") },
        Prompt { file_path: "ok.txt".to_string(), ..test_prompt("bare") },
    ];
    resolve_relative_file_paths(&dir, &mut rows);
    assert_eq!(rows[0].file_path, "");
    assert_eq!(rows[1].file_path, "");
    assert_eq!(rows[2].file_path, dir.join("ok.txt").to_string_lossy().to_string());
}

// The demo start arguments: the last of --demo / --demo-off wins, anything else is ignored.
#[test]
fn the_demo_start_arguments_are_read_from_the_launch_line() {
    use std::ffi::OsString;
    let req = |a: &[&str]| demo_launch_request(a.iter().map(OsString::from));
    assert_eq!(req(&[]), None);
    assert_eq!(req(&["app.exe"]), None);
    assert_eq!(req(&["app.exe", "--minimized"]), None);
    assert_eq!(req(&["app.exe", "--demo"]), Some(DemoLaunch::On));
    assert_eq!(req(&["app.exe", "--demo-off"]), Some(DemoLaunch::Off));
    assert_eq!(req(&["app.exe", "--demo", "--demo-off"]), Some(DemoLaunch::Off));
    assert_eq!(req(&["app.exe", "--demo-off", "--demo"]), Some(DemoLaunch::On));
    assert_eq!(req(&["app.exe", "--Demo"]), None, "the argument is exact");
    assert_eq!(req(&["app.exe", "--demo=1"]), None);
}

// Both arguments are idempotent: the same request twice changes nothing, and a request that
// already holds leaves the sample store untouched (no rebuild that would wipe the user's edits).
#[test]
fn demo_start_arguments_switch_once_and_never_rebuild_a_running_demo() {
    let canonical = std::env::temp_dir().join(format!("{}-test-demo-args-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&canonical);
    std::fs::create_dir_all(&canonical).unwrap();
    let real_db = canonical.join("data.db");
    std::fs::write(&real_db, b"the real store").unwrap();
    let demo = canonical.join(DEMO_SUBFOLDER);

    assert!(!demo_active(&canonical));
    apply_demo_launch(&canonical, DemoLaunch::Off, None, "en").unwrap();
    assert!(!canonical.join("datapath").exists(), "off while off changes nothing");

    apply_demo_launch(&canonical, DemoLaunch::On, None, "en").unwrap();
    assert!(demo_active(&canonical));
    assert!(demo.join("data.db").exists());
    std::fs::write(demo.join("edit.txt"), b"a change made in the demo").unwrap();

    apply_demo_launch(&canonical, DemoLaunch::On, None, "en").unwrap();
    assert!(demo.join("edit.txt").exists(), "on while on must not rebuild the sample store");

    apply_demo_launch(&canonical, DemoLaunch::Off, None, "en").unwrap();
    assert!(!demo_active(&canonical));
    assert!(!canonical.join("datapath").exists(), "the redirect is back to none");
    assert_eq!(std::fs::read(&real_db).unwrap(), b"the real store");

    let _ = std::fs::remove_dir_all(&canonical);
}

// A second copy holding the data folder blocks a real switch; a request that already holds
// still passes.
#[test]
fn demo_start_arguments_are_refused_while_another_copy_runs() {
    let canonical = std::env::temp_dir().join(format!("{}-test-demo-args-busy-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&canonical);
    std::fs::create_dir_all(&canonical).unwrap();
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
    cmd.args(["tests::instance_detection::__sleep_helper_for_instance_test", "--exact", "--ignored", "--test-threads=1"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().unwrap();
    std::fs::create_dir_all(instances_dir(&canonical)).unwrap();
    std::fs::write(instances_dir(&canonical).join(child.id().to_string()), b"").unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !other_instance_running(&canonical) && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    let r = apply_demo_launch(&canonical, DemoLaunch::On, None, "en");
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(r, Err("demo-mode-multiple-instances".to_string()));
    assert!(!demo_active(&canonical), "a refused request must leave the redirect alone");
    assert!(!canonical.join(DEMO_SUBFOLDER).exists());
    assert!(apply_demo_launch(&canonical, DemoLaunch::Off, None, "en").is_ok(), "already off passes");

    let _ = std::fs::remove_dir_all(&canonical);
}

#[test]
fn refused_start_maps_to_a_direction_and_a_known_reason() {
    let known = |d, e| demo_refusal_notice(d, e);
    assert_eq!(known(DemoLaunch::On, "demo-mode-multiple-instances"), ("on".to_string(), "demo-mode-multiple-instances".to_string()));
    assert_eq!(known(DemoLaunch::Off, "demo-mode-multiple-instances"), ("off".to_string(), "demo-mode-multiple-instances".to_string()));
    assert_eq!(known(DemoLaunch::On, "demo-folder-foreign"), ("on".to_string(), "demo-folder-foreign".to_string()));
    // A disk error with a path in it never reaches the window.
    assert_eq!(known(DemoLaunch::Off, "Access is denied. (os error 5) C:\\x"), ("off".to_string(), "demo-switch-failed".to_string()));
}

#[test]
fn refused_start_notice_is_taken_once() {
    *PENDING_DEMO_NOTICE.lock().unwrap_or_else(|e| e.into_inner()) = Some(demo_refusal_notice(DemoLaunch::On, "demo-folder-foreign"));
    assert_eq!(take_demo_launch_notice(), Some(("on".to_string(), "demo-folder-foreign".to_string())));
    assert_eq!(take_demo_launch_notice(), None);
}

#[test]
fn forwarded_start_request_becomes_a_notice_only_when_it_differs_from_the_running_mode() {
    let notice = |request, demo| forwarded_demo_notice(request, demo);
    let refused = |dir: &str| Some((dir.to_string(), "demo-mode-multiple-instances".to_string()));
    // Normal mode running: asking for demo is refused, asking for normal changes nothing.
    assert_eq!(notice(Some(DemoLaunch::On), false), refused("on"));
    assert_eq!(notice(Some(DemoLaunch::Off), false), None);
    // Demo mode running: the mirror image.
    assert_eq!(notice(Some(DemoLaunch::Off), true), refused("off"));
    assert_eq!(notice(Some(DemoLaunch::On), true), None);
    // A plain second launch carries no request.
    assert_eq!(notice(None, false), None);
    assert_eq!(notice(None, true), None);
}

#[test]
fn forwarded_start_arguments_pick_the_notice_and_survive_the_pipe_form() {
    use std::ffi::OsString;
    let args = |a: &[&str]| a.iter().map(OsString::from).collect::<Vec<_>>();
    let from_args = |a: &[&str], demo| forwarded_demo_notice(demo_launch_request(args(a)), demo);
    assert_eq!(from_args(&["prompt-saver.exe", "--demo"], false).map(|n| n.0), Some("on".to_string()));
    assert_eq!(from_args(&["prompt-saver.exe", "--demo-off"], true).map(|n| n.0), Some("off".to_string()));
    assert_eq!(from_args(&["prompt-saver.exe"], false), None);
    // The flag a launch forwards parses back to the same request on the receiving side.
    for request in [DemoLaunch::On, DemoLaunch::Off] {
        let flag = cli::demo_request_flag(Some(request)).unwrap();
        assert_eq!(demo_launch_request([OsString::from(flag)]), Some(request));
    }
    assert_eq!(cli::demo_request_flag(None), None);
}

// A pointer write that fails must not leave the backup this call made behind: a stale backup is
// never refreshed, and leaving demo mode would restore a folder the user has long since moved on from.
#[test]
#[cfg(windows)]
fn a_failed_pointer_write_leaves_no_new_backup_behind() {
    use std::os::windows::fs::OpenOptionsExt;
    let canonical = std::env::temp_dir().join(format!("{}-test-demo-flip-fails-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&canonical);
    std::fs::create_dir_all(&canonical).unwrap();
    let custom = canonical.join("elsewhere");
    std::fs::write(canonical.join("datapath"), custom.to_string_lossy().as_bytes()).unwrap();
    let demo = canonical.join(DEMO_SUBFOLDER);

    // Readable (the backup copy works) but neither replaceable nor writable.
    let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(canonical.join("datapath")).unwrap();
    assert!(flip_pointer_to_demo(&canonical, &demo).is_err());
    assert!(!canonical.join(DEMO_POINTER_BACKUP).exists(), "a backup made by a failed flip must not stay");

    drop(held);
    flip_pointer_to_demo(&canonical, &demo).unwrap();
    assert_eq!(std::fs::read_to_string(canonical.join(DEMO_POINTER_BACKUP)).unwrap(), custom.to_string_lossy());
    let _ = std::fs::remove_dir_all(&canonical);
}

// Leaving demo mode with a redirect that cannot be removed is a refusal, not a silent stay in demo
// mode that also throws away the record of what came before.
#[test]
#[cfg(windows)]
fn leaving_demo_mode_reports_a_redirect_that_cannot_be_removed() {
    use std::os::windows::fs::OpenOptionsExt;
    let canonical = std::env::temp_dir().join(format!("{}-test-demo-exit-fails-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&canonical);
    std::fs::create_dir_all(&canonical).unwrap();
    enter_demo_mode(&canonical, None).unwrap();

    // Readable but not deletable.
    let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(canonical.join("datapath")).unwrap();
    assert!(exit_demo_mode(&canonical).is_err());
    assert!(canonical.join(DEMO_POINTER_BACKUP).exists(), "the record of the earlier state stays until the redirect is gone");

    // The same refusal when the backup is gone and the redirect still names the demo folder.
    std::fs::remove_file(canonical.join(DEMO_POINTER_BACKUP)).unwrap();
    assert!(exit_demo_mode(&canonical).is_err());

    drop(held);
    exit_demo_mode(&canonical).unwrap();
    assert!(!canonical.join("datapath").exists());
    let _ = std::fs::remove_dir_all(&canonical);
}

// The redirect text and the folder it is compared with can differ in nothing but spelling (the
// portable exe launched from a shortcut in another case): that is still the demo folder.
#[test]
fn the_demo_state_check_ignores_the_case_and_trailing_separator_of_the_redirect() {
    let canonical = std::env::temp_dir().join(format!("{}-test-demo-case-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&canonical);
    std::fs::create_dir_all(&canonical).unwrap();
    let demo = canonical.join(DEMO_SUBFOLDER);
    let pointer = canonical.join("datapath");
    let upper = demo.to_string_lossy().to_uppercase();
    std::fs::write(&pointer, upper.as_bytes()).unwrap();
    assert!(demo_active(&canonical), "an upper-case spelling of the demo folder is the demo folder");
    std::fs::write(&pointer, format!("{}\\", demo.to_string_lossy().to_lowercase())).unwrap();
    assert!(demo_active(&canonical), "a trailing separator changes nothing");
    std::fs::write(&pointer, canonical.join("elsewhere").to_string_lossy().as_bytes()).unwrap();
    assert!(!demo_active(&canonical), "another folder is not the demo folder");
    assert!(same_dir(Path::new("E:\\Tools\\PS\\demo"), Path::new("e:\\tools\\ps\\DEMO")));
    assert!(!same_dir(Path::new("E:\\Tools\\PS\\demo"), Path::new("E:\\Tools\\PS\\demo2")));
    let _ = std::fs::remove_dir_all(&canonical);
}

// Leaving the demo puts the recorded folder back also when the redirect was moved on while it ran.
#[test]
fn demo_off_restores_the_recorded_folder_after_the_redirect_moved_on() {
    let canonical = std::env::temp_dir().join(format!("{}-test-demo-moved-on-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&canonical);
    std::fs::create_dir_all(&canonical).unwrap();
    let real = canonical.join("real-library").to_string_lossy().into_owned();
    let other = canonical.join("picked-in-the-demo").to_string_lossy().into_owned();
    std::fs::write(canonical.join("datapath"), &real).unwrap();
    apply_demo_launch(&canonical, DemoLaunch::On, None, "en").unwrap();
    std::fs::write(canonical.join("datapath"), &other).unwrap();

    apply_demo_launch(&canonical, DemoLaunch::Off, None, "en").unwrap();
    assert_eq!(std::fs::read_to_string(canonical.join("datapath")).unwrap(), real);
    assert!(!canonical.join(DEMO_POINTER_BACKUP).exists(), "a used record must not restore a second time");
    let _ = std::fs::remove_dir_all(&canonical);
}

#[test]
fn a_change_of_the_data_folder_is_refused_while_the_demo_runs() {
    let canonical = std::env::temp_dir().join(format!("{}-test-demo-no-move-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&canonical);
    std::fs::create_dir_all(&canonical).unwrap();
    assert_eq!(refuse_during_demo(&canonical), Ok(()));
    flip_pointer_to_demo(&canonical, &canonical.join(DEMO_SUBFOLDER)).unwrap();
    assert_eq!(refuse_during_demo(&canonical), Err("data-move-demo".to_string()));
    exit_demo_mode(&canonical).unwrap();
    assert_eq!(refuse_during_demo(&canonical), Ok(()));
    let _ = std::fs::remove_dir_all(&canonical);
}

#[test]
fn every_way_to_another_data_folder_asks_about_the_demo() {
    let body = |src: &str, head: &str| -> String {
        let src = src.replace("\r\n", "\n");
        let rest = &src[src.find(head).expect("function")..];
        rest[..rest.find("\n}\n").unwrap()].to_string()
    };
    let guard = "refuse_during_demo(&default_data_dir(&app))?";
    let data = include_str!("../data_cmds.rs");
    assert!(body(include_str!("../snip_data_move.rs"), "fn set_data_dir(").contains(guard), "the move");
    assert!(body(data, "fn takeover_apply(").contains(guard), "the takeover");
    assert!(body(data, "fn takeover_offer(").contains("demo_active(&default_data_dir(&app))"), "no offer in the demo");
    assert!(include_str!("../../../ui/errors.js").contains("\"data-move-demo\": \"errDataMoveDemo\""), "the refusal has its text");
}

#[test]
fn a_data_folder_move_drops_a_leftover_demo_record() {
    // The move sets the remembered old folder, one global for all tests.
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = scratch_dir("demo", "leftover-record");
    let (current, new, canonical) = (root.join("current"), root.join("new"), root.join("canonical"));
    for dir in [&current, &new, &canonical] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(canonical.join(DEMO_POINTER_BACKUP), "an old folder").unwrap();
    move_store_dir(&current, &new, &canonical, &mut || Ok(()), &mut || {}, &mut || Ok(())).unwrap();
    assert!(!canonical.join(DEMO_POINTER_BACKUP).exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn leaving_the_demo_reports_a_record_it_cannot_remove() {
    use std::os::windows::fs::OpenOptionsExt;
    let canonical = scratch_dir("demo", "stuck-record");
    let record = canonical.join(DEMO_POINTER_BACKUP);
    fs::write(&record, "").unwrap();
    // Shared for reading only, so it can be read but not deleted.
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&record).unwrap();
    assert!(exit_demo_mode(&canonical).is_err());
    drop(held);
    exit_demo_mode(&canonical).unwrap();
    let _ = fs::remove_dir_all(&canonical);
}
