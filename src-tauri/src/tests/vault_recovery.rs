use super::*;
use super::prompts_voice_common::PICK_HISTORY_LOCK;

const SALT_A: &[u8] = b"0123456789abcdef";
const SALT_B: &[u8] = b"fedcba9876543210";

// A vault set up the way the first unlock does it: salt and verifier from "pw".
fn vault_with_password(pw: &str, salt: &[u8]) -> (Settings, SecretKey) {
    let mut settings = Settings::default();
    let key = secret_derive_key(pw, salt, KDF_V1).expect("derive");
    let verify = secret_try_encrypt(SECRET_VERIFY_MARKER, &key).unwrap();
    assert_eq!(secret_vault_first_setup(&mut settings, salt, verify, KDF_V1, |_| true), Ok(true));
    (settings, key)
}

fn open_with(settings: &Settings, pw: &str) -> Result<SecretKey, String> {
    secret_vault_open(pw, &VaultMeta::from_settings(settings)).map(|o| o.key)
}

fn recovery_key(byte: u8) -> SecretKey {
    SecretKey::new([byte; 32])
}

fn sealed_prompt(key: &[u8; 32]) -> Prompt {
    let mut p = test_prompt("rec");
    p.text = "top secret body".into();
    p.variants = vec!["variant one".into()];
    p.notes = "private note".into();
    p.caption = "private caption".into();
    p.image_text = "text read from a picture".into();
    secret_convert_prompt(&p, true, key).unwrap().expect("converted")
}

#[test]
fn a_vault_without_a_wrap_opens_with_its_password_as_before() {
    let (settings, key) = vault_with_password("pw", SALT_A);
    assert_eq!(open_with(&settings, "pw").map(|k| *k), Ok(*key));
    assert_eq!(open_with(&settings, "nope").map(|k| *k), Err("wrong-password".to_string()));
}

#[test]
fn the_recovery_file_round_trips_and_is_not_the_bare_key() {
    let r = recovery_key(7);
    let file = recovery_file_bytes(&r, "abc123");
    assert_eq!(recovery_from_file(&file).map(|f| *f.key), Ok(*r));
    let text = String::from_utf8(file.to_vec()).unwrap();
    assert!(text.lines().count() >= 2, "a header line explains what the file is");
    // An editor that adds a byte-order mark and Windows line ends leaves it usable.
    let edited = format!("\u{feff}{}", text.replace('\n', "\r\n"));
    assert_eq!(recovery_from_file(edited.as_bytes()).map(|f| *f.key), Ok(*r));
}

#[test]
fn a_file_that_is_not_a_recovery_file_is_rejected() {
    for raw in [&b""[..], b"hello", b"{\"ui_flags\":{}}", &[0xff, 0xfe, 0x00][..]] {
        assert_eq!(recovery_from_file(raw).map(|f| *f.key), Err("bad-recovery-file".to_string()), "{raw:?}");
    }
    let file = recovery_file_bytes(&recovery_key(1), "abc123");
    let text = String::from_utf8(file.to_vec()).unwrap();
    let key_line = text.find("PSRK1:").unwrap();
    let cut = &text[..key_line + 6 + 20];
    assert_eq!(recovery_from_file(cut.as_bytes()).map(|f| *f.key), Err("bad-recovery-file".to_string()), "truncated key");
}

#[test]
fn the_recovery_key_unlocks_the_data_key_and_a_wrong_one_is_rejected() {
    let (mut settings, key) = vault_with_password("pw", SALT_A);
    assert_eq!(secret_recovery_data_key(&settings, &recovery_key(9)).map(|k| *k), Err("no-recovery".to_string()));
    secret_recovery_store(&mut settings, &key, &recovery_key(9), |_| true).unwrap();
    assert_eq!(secret_recovery_data_key(&settings, &recovery_key(9)).map(|k| *k), Ok(*key));
    assert_eq!(secret_recovery_data_key(&settings, &recovery_key(8)).map(|k| *k), Err("wrong-recovery".to_string()));
}

#[test]
fn storing_a_new_recovery_key_retires_the_old_one_and_rolls_back_on_a_failed_save() {
    let (mut settings, key) = vault_with_password("pw", SALT_A);
    secret_recovery_store(&mut settings, &key, &recovery_key(1), |_| true).unwrap();
    secret_recovery_store(&mut settings, &key, &recovery_key(2), |_| true).unwrap();
    assert!(secret_recovery_data_key(&settings, &recovery_key(1)).is_err(), "the earlier file no longer works");
    assert!(secret_recovery_data_key(&settings, &recovery_key(2)).is_ok());
    let before = settings.ui_texts.get(SECRET_RECOVERY_KEY).cloned();
    assert_eq!(secret_recovery_store(&mut settings, &key, &recovery_key(3), |_| false), Err("save-failed".to_string()));
    assert_eq!(settings.ui_texts.get(SECRET_RECOVERY_KEY).cloned(), before, "a failed save keeps the working key");
}

#[test]
fn a_password_reset_keeps_every_sealed_field_readable_and_retires_the_old_password() {
    let (mut settings, key) = vault_with_password("old-pw", SALT_A);
    let sealed = sealed_prompt(&key);
    secret_recovery_store(&mut settings, &key, &recovery_key(5), |_| true).unwrap();

    // Recovery: the file gives the data key back, then the new password replaces the old one.
    let data_key = secret_recovery_data_key(&settings, &recovery_key(5)).unwrap();
    let kek = secret_derive_key("new-pw", SALT_B, KDF_V1).unwrap();
    secret_vault_set_password(&mut settings, &data_key, SALT_B, &kek, KDF_V1, |_| true).unwrap();

    assert_eq!(open_with(&settings, "new-pw").map(|k| *k), Ok(*key), "same data key under the new password");
    assert_eq!(open_with(&settings, "old-pw").map(|k| *k), Err("wrong-password".to_string()));
    let reopened = open_with(&settings, "new-pw").unwrap();
    let plain = secret_convert_prompt(&sealed, false, &reopened).unwrap().expect("opened");
    assert_eq!(plain.text, "top secret body");
    assert_eq!(plain.variants, vec!["variant one".to_string()]);
    assert_eq!(plain.notes, "private note");
    assert_eq!(plain.caption, "private caption");
    assert_eq!(plain.image_text, "text read from a picture");
    // The same recovery file still works after the reset.
    assert_eq!(secret_recovery_data_key(&settings, &recovery_key(5)).map(|k| *k), Ok(*key));
}

#[test]
fn a_failed_save_during_a_password_reset_leaves_the_old_password_working() {
    let (mut settings, key) = vault_with_password("old-pw", SALT_A);
    let kek = secret_derive_key("new-pw", SALT_B, KDF_V1).unwrap();
    assert_eq!(secret_vault_set_password(&mut settings, &key, SALT_B, &kek, KDF_V1, |_| false), Err("save-failed".to_string()));
    assert_eq!(open_with(&settings, "old-pw").map(|k| *k), Ok(*key));
    assert!(open_with(&settings, "new-pw").is_err());
    assert!(!settings.ui_texts.contains_key(SECRET_WRAP_KEY));
}

#[test]
fn a_changed_password_wrap_is_reported_as_a_corrupt_vault() {
    let (mut settings, key) = vault_with_password("pw", SALT_A);
    let kek = secret_derive_key("pw2", SALT_B, KDF_V1).unwrap();
    secret_vault_set_password(&mut settings, &key, SALT_B, &kek, KDF_V1, |_| true).unwrap();
    let wrap = settings.ui_texts.get(SECRET_WRAP_KEY).cloned().unwrap();
    let mut raw = base64_decode(&wrap);
    let last = raw.len() - 1;
    raw[last] ^= 1;
    settings.ui_texts.insert(SECRET_WRAP_KEY.to_string(), base64_encode(&raw));
    assert_eq!(open_with(&settings, "pw2").map(|k| *k), Err("corrupt-vault".to_string()));
}

#[test]
fn all_vault_rows_travel_and_clear_together() {
    let (mut from, key) = vault_with_password("pw", SALT_A);
    secret_recovery_store(&mut from, &key, &recovery_key(4), |_| true).unwrap();
    let kek = secret_derive_key("pw2", SALT_B, KDF_V1).unwrap();
    secret_vault_set_password(&mut from, &key, SALT_B, &kek, KDF_V1, |_| true).unwrap();
    from.ui_texts.insert(SECRET_RECOVERY_ASKED_KEY.to_string(), "1".to_string());
    for k in [SECRET_SALT_KEY, SECRET_VERIFY_KEY, SECRET_WRAP_KEY, SECRET_RECOVERY_KEY, SECRET_RECOVERY_ASKED_KEY] {
        assert!(is_vault_key(k), "{k}");
        assert!(from.ui_texts.contains_key(k), "{k}");
    }

    // A target with an older vault (own wrap, own salt) takes the whole set, not a mix.
    let (mut to, to_key) = vault_with_password("other", SALT_B);
    let to_kek = secret_derive_key("other2", SALT_A, KDF_V1).unwrap();
    secret_vault_set_password(&mut to, &to_key, SALT_A, &to_kek, KDF_V1, |_| true).unwrap();
    carry_vault_keys(&from, &mut to);
    assert!(!vault_keys_differ(&from, &to));
    assert_eq!(open_with(&to, "pw2").map(|k| *k), Ok(*key));

    // A source vault without a wrap drops the target's stale one.
    let (plain_from, plain_key) = vault_with_password("pw", SALT_A);
    carry_vault_keys(&plain_from, &mut to);
    assert!(!to.ui_texts.contains_key(SECRET_WRAP_KEY));
    assert!(!to.ui_texts.contains_key(SECRET_RECOVERY_KEY));
    assert_eq!(open_with(&to, "pw").map(|k| *k), Ok(*plain_key));

    let mut gone = from.clone();
    clear_vault_keys(&mut gone);
    assert!(!has_vault_keys(&gone));
    assert!(gone.ui_texts.is_empty());
}

#[test]
fn a_changed_wrap_or_recovery_row_counts_as_a_vault_change() {
    let (a, key) = vault_with_password("pw", SALT_A);
    let mut b = a.clone();
    assert!(!vault_keys_differ(&a, &b));
    secret_recovery_store(&mut b, &key, &recovery_key(6), |_| true).unwrap();
    assert!(vault_keys_differ(&a, &b));
    let mut c = a.clone();
    c.ui_texts.insert(SECRET_WRAP_KEY.to_string(), "x".to_string());
    assert!(vault_keys_differ(&a, &c));
}

#[test]
fn the_recovery_text_never_holds_the_data_key_or_the_password_key() {
    let (mut settings, key) = vault_with_password("pw", SALT_A);
    secret_recovery_store(&mut settings, &key, &recovery_key(3), |_| true).unwrap();
    let stored = settings.ui_texts.get(SECRET_RECOVERY_KEY).cloned().unwrap();
    assert!(!stored.contains(&base64_encode(&*key)));
    assert!(!base64_decode(&stored).windows(32).any(|w| w == &key[..]));
}

#[test]
fn a_backup_password_needs_the_minimum_length_and_a_matching_repeat() {
    let long = "a-long-enough-pw";
    assert_eq!(check_backup_password(long, long), Ok(()));
    assert_eq!(check_backup_password("", ""), Ok(()), "an empty value clears the password");
    assert_eq!(check_backup_password("short", "short"), Err("password-too-short".to_string()));
    assert_eq!(check_backup_password(&"x".repeat(14), &"x".repeat(14)), Err("password-too-short".to_string()));
    assert_eq!(check_backup_password(&"x".repeat(15), &"x".repeat(15)), Ok(()));
    assert_eq!(check_backup_password(long, "a-long-enough-pX"), Err("password-mismatch".to_string()));
    assert_eq!(check_backup_password(long, ""), Err("password-mismatch".to_string()));
    assert_eq!(check_backup_password(&"x".repeat(129), &"x".repeat(129)), Err("password too long (limit 128 bytes)".to_string()));
    // Characters count, not bytes: 15 two-byte letters pass, 8 do not.
    assert_eq!(check_backup_password(&"ü".repeat(15), &"ü".repeat(15)), Ok(()));
    assert_eq!(check_backup_password(&"ü".repeat(8), &"ü".repeat(8)), Err("password-too-short".to_string()));
}

// The limit is counted in bytes, as the key derivation reads them, and the refusal names it.
#[test]
fn an_over_long_password_is_refused_with_the_limit_in_the_message() {
    let too_long = Err("password too long (limit 128 bytes)".to_string());
    let umlauts = "ü".repeat(65);
    assert_eq!(check_backup_password(&umlauts, &umlauts), too_long);
    assert_eq!(check_backup_password(&"ü".repeat(64), &"ü".repeat(64)), Ok(()));
    assert_eq!(check_backup_password(&"x".repeat(128), &"x".repeat(128)), Ok(()));
}

#[test]
fn every_command_that_takes_a_password_checks_the_one_limit() {
    let src = vault_source() + &include_str!("../vault_renew.rs").replace("\r\n", "\n");
    for (function, value) in [
        ("secret_vault_unlock", "&password"),
        ("secret_recovery_save", "&password"),
        ("secret_recovery_unlock", "&new_password"),
        ("secret_vault_renew", "&password"),
        ("secret_vault_renew", "chosen"),
        ("check_backup_password", "password"),
        ("import_all", "restore_password"),
    ] {
        let body = src.split(&format!("fn {function}(")).nth(1).and_then(|s| s.split("\n}\n").next()).expect(function);
        assert!(body.contains(&format!("check_password_length({value})?")), "{function} takes {value} without the length check");
    }
    assert!(!src.contains("PW_MAX"), "one limit constant");
}

#[test]
fn a_recovery_key_text_round_trips_through_the_fixed_size_codec() {
    for byte in [0u8, 1, 0x7f, 0xff] {
        let key = [byte; 32];
        let text = key_to_b64(&key);
        assert_eq!(&text[..], base64_encode(&key).as_bytes(), "same text as the general encoder");
        assert_eq!(key_from_b64(&*text).map(|k| *k), Some(key));
    }
    let mut ramp = [0u8; 32];
    for (i, b) in ramp.iter_mut().enumerate() {
        *b = (i * 7 + 3) as u8;
    }
    assert_eq!(key_from_b64(&*key_to_b64(&ramp)).map(|k| *k), Some(ramp));
    let good = base64_encode(&ramp);
    assert!(key_from_b64(good.trim_end_matches('=').as_bytes()).is_some(), "the pad is optional");
    let longer = format!("{good}A");
    let starred = format!("*{}", &good[1..]);
    for bad in ["", "AAAA", &good[..40], longer.as_str(), starred.as_str()] {
        assert!(key_from_b64(bad.as_bytes()).is_none(), "{bad:?}");
    }
}

#[test]
fn a_recovery_file_is_read_into_an_exact_buffer_and_oversized_files_are_refused() {
    let dir = std::env::temp_dir().join(format!("ps-rf-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let ok = dir.join("ok.txt");
    let bytes = recovery_file_bytes(&recovery_key(9), "abc123");
    fs::write(&ok, &*bytes).unwrap();
    let read = read_recovery_file(&ok).unwrap();
    assert_eq!(&read[..], &bytes[..]);
    assert_eq!(read.capacity(), read.len(), "no spare capacity that could hold a stale copy");
    let big = dir.join("big.txt");
    fs::write(&big, vec![b'x'; RECOVERY_FILE_MAX as usize + 1]).unwrap();
    assert_eq!(read_recovery_file(&big).map(|_| ()), Err("bad-recovery-file".to_string()));
    let empty = dir.join("empty.txt");
    fs::write(&empty, b"").unwrap();
    assert_eq!(read_recovery_file(&empty).map(|_| ()), Err("bad-recovery-file".to_string()));
    assert_eq!(read_recovery_file(&dir.join("missing.txt")).map(|_| ()), Err("bad-recovery-file".to_string()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_store_leaves_the_existing_recovery_file_untouched() {
    let dir = std::env::temp_dir().join(format!("ps-rc-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let target = dir.join("recovery-key.txt");
    fs::write(&target, b"the file the user keeps").unwrap();
    let mut undone = false;
    let r = commit_recovery_file(&target, b"new file", || Err("save-failed".to_string()), || { undone = true; true });
    assert_eq!(r, Err("save-failed".to_string()));
    assert!(!undone, "nothing was stored, so nothing to take back");
    assert_eq!(fs::read(&target).unwrap(), b"the file the user keeps");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "the temporary file is gone");
    // A store that works replaces the target and leaves no temporary file.
    let mut stored = false;
    assert_eq!(commit_recovery_file(&target, b"new file", || { stored = true; Ok(()) }, || true), Ok(()));
    assert!(stored);
    assert_eq!(fs::read(&target).unwrap(), b"new file");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_replace_takes_the_stored_wrap_back() {
    let dir = std::env::temp_dir().join(format!("ps-rr-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    // A non-empty folder at the target makes the final replace fail.
    let target = dir.join("recovery-key.txt");
    fs::create_dir_all(target.join("inner")).unwrap();
    let mut undone = false;
    let r = commit_recovery_file(&target, b"new file", || Ok(()), || { undone = true; true });
    assert!(r.is_err());
    assert!(undone, "the wrap stored for a file that never arrived is taken back");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "the temporary file is gone");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_replace_and_a_failed_undo_keep_the_new_file() {
    let dir = std::env::temp_dir().join(format!("ps-rk-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let target = dir.join("recovery-key.txt");
    fs::create_dir_all(target.join("inner")).unwrap();
    let r = commit_recovery_file(&target, b"new file", || Ok(()), || false);
    let err = r.unwrap_err();
    let kept = err.strip_prefix(RECOVERY_FILE_KEPT).expect("the error names the kept file");
    assert_eq!(fs::read(kept).unwrap(), b"new file", "the only copy of the new key stays");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn keys_compare_over_every_byte() {
    let a = [7u8; 32];
    assert!(same_key(&a, &a));
    for i in 0..32 {
        let mut b = a;
        b[i] ^= 1;
        assert!(!same_key(&a, &b), "byte {i}");
    }
}

#[test]
fn only_two_known_and_unequal_ids_name_different_vaults() {
    assert!(vault_ids_differ(Some("a"), Some("b")));
    assert!(!vault_ids_differ(Some("a"), Some("a")));
    assert!(!vault_ids_differ(None, Some("b")));
    assert!(!vault_ids_differ(Some("a"), None));
    assert!(!vault_ids_differ(None, None));
}

#[test]
fn the_vault_rows_come_back_from_a_snapshot() {
    let (mut settings, key) = vault_with_password("pw", SALT_A);
    let before = vault_row_snapshot(&settings);
    secret_recovery_store(&mut settings, &key, &recovery_key(1), |_| true).unwrap();
    assert!(settings.ui_texts.contains_key(SECRET_RECOVERY_KEY));
    assert!(restore_vault_rows(&mut settings, before, |_| true));
    assert!(!settings.ui_texts.contains_key(SECRET_RECOVERY_KEY));
    assert!(!settings.ui_texts.contains_key(SECRET_RECOVERY_ASKED_KEY));
}

// ---- vault identity: an older state of the same vault never replaces the rows that work ----

fn plain_store(settings: Settings, prompt: Prompt) -> Store {
    Store { prompts: vec![prompt], trash: Vec::new(), settings, prompts_locked: false, search_index: Default::default(), written: Default::default() }
}

fn reset_password(settings: &mut Settings, key: &SecretKey, pw: &str, salt: &[u8]) {
    let kek = secret_derive_key(pw, salt, KDF_V1).unwrap();
    secret_vault_set_password(settings, key, salt, &kek, KDF_V1, |_| true).unwrap();
}

#[test]
fn a_new_vault_gets_a_random_identity_that_a_password_reset_keeps() {
    let (mut settings, key) = vault_with_password("pw1", SALT_A);
    let id = settings.ui_texts.get(SECRET_ID_KEY).cloned().expect("an identity is written at setup");
    assert_eq!(id.len(), 32);
    assert_ne!(vault_with_password("pw1", SALT_A).0.ui_texts.get(SECRET_ID_KEY), Some(&id), "random per vault");
    reset_password(&mut settings, &key, "pw2", SALT_B);
    assert_eq!(settings.ui_texts.get(SECRET_ID_KEY), Some(&id));
    assert_eq!(vault_identity(&settings), Some(id));
    assert_eq!(vault_identity(&Settings::default()), None);
}

#[test]
fn a_vault_from_before_identities_is_identified_by_its_salt_and_keeps_that_id_through_a_reset() {
    let (mut settings, key) = vault_with_password("pw1", SALT_A);
    settings.ui_texts.remove(SECRET_ID_KEY);
    let legacy_snapshot = settings.clone();
    let derived = vault_identity(&settings).expect("derived from the salt");
    assert_eq!(id_row_if_missing(&settings), Some((SECRET_ID_KEY, derived.clone())));
    reset_password(&mut settings, &key, "pw2", SALT_B);
    assert_eq!(settings.ui_texts.get(SECRET_ID_KEY), Some(&derived), "written from the old salt before it was replaced");
    assert_eq!(vault_identity(&settings), vault_identity(&legacy_snapshot), "the old snapshot is still the same vault");
    assert_eq!(id_row_if_missing(&settings), None);
}

#[test]
fn restoring_a_backup_from_before_a_password_reset_keeps_the_new_password_and_the_recovery_file_working() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut settings, key) = vault_with_password("pw1", SALT_A);
    let prompt = sealed_prompt(&key);
    let snapshot = settings.clone();
    reset_password(&mut settings, &key, "pw2", SALT_B);
    secret_recovery_store(&mut settings, &key, &recovery_key(5), |_| true).unwrap();
    let current = settings.clone();
    for (want_data, want_settings) in [(true, true), (true, false)] {
        let mut store = plain_store(current.clone(), prompt.clone());
        let mut trashed = sealed_prompt(&key);
        trashed.id = "trashed".into();
        store.trash.push(trashed);
        let backup = Backup { prompts: vec![prompt.clone()], settings: snapshot.clone() };
        let (_, _, _, vault_mismatch) = run_import(&mut store, backup, want_data, want_settings, &[], |_, _, _| true).unwrap();
        assert!(!vault_mismatch, "the trash is still sealed with the key that works");
        assert!(!vault_keys_differ(&current, &store.settings), "scope {want_data}/{want_settings}: the current rows stay");
        let opened = open_with(&store.settings, "pw2").expect("the new password still opens it");
        assert_eq!(*opened, *key);
        assert_eq!(open_with(&store.settings, "pw1").map(|k| *k), Err("wrong-password".to_string()));
        let from_file = secret_recovery_data_key(&store.settings, &recovery_key(5)).expect("the recovery file still works");
        assert_eq!(*from_file, *key);
        assert!(reveal_secret_text(&store.prompts[0], Some(&*opened)).is_ok());
    }
}

#[test]
fn restoring_a_backup_of_another_vault_still_takes_that_vaults_rows() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut settings, key) = vault_with_password("pw1", SALT_A);
    secret_recovery_store(&mut settings, &key, &recovery_key(5), |_| true).unwrap();
    let prompt = sealed_prompt(&key);
    let (foreign, foreign_key) = vault_with_password("other", SALT_B);
    assert_ne!(vault_identity(&settings), vault_identity(&foreign));
    for (want_data, want_settings) in [(true, true), (true, false)] {
        let mut store = plain_store(settings.clone(), prompt.clone());
        let backup = Backup { prompts: vec![test_prompt("theirs")], settings: foreign.clone() };
        run_import(&mut store, backup, want_data, want_settings, &[], |_, _, _| true).unwrap();
        for row in SECRET_VAULT_KEYS {
            assert_eq!(store.settings.ui_texts.get(row), foreign.ui_texts.get(row), "scope {want_data}/{want_settings}: {row}");
        }
        assert_eq!(open_with(&store.settings, "other").map(|k| *k), Ok(*foreign_key));
        assert!(!store.settings.ui_texts.contains_key(SECRET_RECOVERY_KEY), "the old vault's recovery row does not stay");
    }
}

#[test]
fn a_backup_without_a_vault_leaves_the_local_rows() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (settings, key) = vault_with_password("pw1", SALT_A);
    let prompt = sealed_prompt(&key);
    let mut store = plain_store(settings.clone(), prompt);
    let backup = Backup { prompts: vec![test_prompt("theirs")], settings: Settings::default() };
    run_import(&mut store, backup, true, true, &[], |_, _, _| true).unwrap();
    assert!(!vault_keys_differ(&settings, &store.settings));
}

#[test]
fn the_session_ends_only_when_the_vault_itself_changes() {
    let (settings, key) = vault_with_password("pw1", SALT_A);
    let mut later = settings.clone();
    reset_password(&mut later, &key, "pw2", SALT_B);
    let (other, _) = vault_with_password("pw1", SALT_A);
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    *SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = Some(SecretSession { key: key.clone(), unlocked_at: std::time::Instant::now() });
    end_session_if_vault_changed(&settings, &later);
    assert!(SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()).is_some(), "the same vault keeps its key");
    end_session_if_vault_changed(&settings, &other);
    assert!(SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()).is_none(), "another vault drops it");
}

// ---- wraps bound to their role and vault, recovery files that say which vault they belong to ----

fn legacy_wrap(inner: &[u8; 32], outer: &[u8; 32]) -> String {
    let nonce = [3u8; 12];
    let ct = aead_seal(outer, nonce, inner).unwrap();
    let mut raw = nonce.to_vec();
    raw.extend_from_slice(&ct);
    base64_encode(&raw)
}

#[test]
fn a_wrap_is_bound_to_its_role_and_vault() {
    let inner = [4u8; 32];
    let outer = [5u8; 32];
    let wrap = key_wrap(&inner, &outer, WRAP_ROLE_PASSWORD, "vault-a").unwrap();
    assert!(base64_decode(&wrap).starts_with(b"PSW2"), "a versioned magic in front");
    let opened = key_unwrap(&wrap, &outer, WRAP_ROLE_PASSWORD, "vault-a").expect("opens");
    assert_eq!(*opened.key, inner);
    assert!(!opened.legacy);
    assert!(key_unwrap(&wrap, &outer, WRAP_ROLE_RECOVERY, "vault-a").is_none(), "not usable in the other slot");
    assert!(key_unwrap(&wrap, &outer, WRAP_ROLE_PASSWORD, "vault-b").is_none(), "not usable in another vault");
    assert!(key_unwrap(&wrap, &[6u8; 32], WRAP_ROLE_PASSWORD, "vault-a").is_none(), "wrong outer key");
    let mut raw = base64_decode(&wrap);
    let last = raw.len() - 1;
    raw[last] ^= 1;
    assert!(key_unwrap(&base64_encode(&raw), &outer, WRAP_ROLE_PASSWORD, "vault-a").is_none(), "a changed byte");
}

#[test]
fn a_wrap_in_the_first_format_still_opens_and_is_marked() {
    let inner = [4u8; 32];
    let outer = [5u8; 32];
    let wrap = legacy_wrap(&inner, &outer);
    let opened = key_unwrap(&wrap, &outer, WRAP_ROLE_RECOVERY, "any-vault").expect("old wraps keep working");
    assert_eq!(*opened.key, inner);
    assert!(opened.legacy);
    assert!(key_unwrap(&wrap, &[6u8; 32], WRAP_ROLE_RECOVERY, "any-vault").is_none());
}

#[test]
fn an_unlock_with_a_first_format_password_wrap_writes_it_again_in_the_current_format() {
    let (mut settings, key) = vault_with_password("pw1", SALT_A);
    reset_password(&mut settings, &key, "pw2", SALT_B);
    let kek = secret_derive_key("pw2", SALT_B, KDF_V1).unwrap();
    let old = legacy_wrap(&key, &kek);
    settings.ui_texts.insert(SECRET_WRAP_KEY.into(), old.clone());
    let opened = secret_vault_open("pw2", &VaultMeta::from_settings(&settings)).unwrap();
    assert_eq!(*opened.key, *key);
    let kek = opened.upgrade.expect("the first format is reported");
    // A row changed in between is left alone.
    assert_eq!(upgrade_password_wrap(&mut settings, &key, &kek, "something else", |_| true), Ok(false));
    assert_eq!(settings.ui_texts.get(SECRET_WRAP_KEY), Some(&old));
    // A failed save leaves the old row.
    assert!(upgrade_password_wrap(&mut settings, &key, &kek, &old, |_| false).is_err());
    assert_eq!(settings.ui_texts.get(SECRET_WRAP_KEY), Some(&old));
    assert_eq!(upgrade_password_wrap(&mut settings, &key, &kek, &old, |_| true), Ok(true));
    let again = secret_vault_open("pw2", &VaultMeta::from_settings(&settings)).unwrap();
    assert_eq!(*again.key, *key);
    assert!(again.upgrade.is_none(), "now in the current format");
    assert!(base64_decode(settings.ui_texts.get(SECRET_WRAP_KEY).unwrap()).starts_with(b"PSW2"));
}

#[test]
fn a_recovery_wrap_in_the_first_format_opens_and_can_be_rewritten() {
    let (mut settings, key) = vault_with_password("pw", SALT_A);
    let recovery = recovery_key(5);
    settings.ui_texts.insert(SECRET_RECOVERY_KEY.into(), legacy_wrap(&key, &recovery));
    assert_eq!(secret_recovery_data_key(&settings, &recovery).map(|k| *k), Ok(*key));
    secret_recovery_rewrap(&mut settings, &key, &recovery, |_| true).unwrap();
    assert!(base64_decode(settings.ui_texts.get(SECRET_RECOVERY_KEY).unwrap()).starts_with(b"PSW2"));
    assert_eq!(secret_recovery_data_key(&settings, &recovery).map(|k| *k), Ok(*key), "the same file still works");
}

#[test]
fn a_recovery_file_carries_the_vault_id_and_a_checksum() {
    let r = recovery_key(8);
    let file = recovery_file_bytes(&r, "0123abcd");
    let text = String::from_utf8(file.to_vec()).unwrap();
    assert!(text.contains("Vault: 0123abcd\n") && text.contains("\nCheck: "));
    let parsed = recovery_from_file(&file).unwrap();
    assert_eq!(parsed.vault_id.as_deref(), Some("0123abcd"));
    assert_eq!(*parsed.key, *r);
    // A file from before ids and checksums is still read, with no id.
    let old = format!("title\nnote\nPSRK1:{}\n", String::from_utf8(key_to_b64(&r).to_vec()).unwrap());
    let parsed = recovery_from_file(old.as_bytes()).unwrap();
    assert!(parsed.vault_id.is_none());
    assert_eq!(*parsed.key, *r);
    // A changed key character, a changed id or a changed checksum is a damaged file.
    let key_line = text.lines().find(|l| l.starts_with("PSRK1:")).unwrap();
    let flipped = format!("PSRK1:{}{}", if &key_line[6..7] == "A" { "B" } else { "A" }, &key_line[7..]);
    for bad in [text.replace(key_line, &flipped), text.replace("Vault: 0123abcd", "Vault: 0123abce"), text.replace("Check: ", "Check: 0")] {
        assert_eq!(recovery_from_file(bad.as_bytes()).map(|f| *f.key), Err("bad-recovery-file".to_string()), "{bad}");
    }
}

#[test]
fn a_recovery_file_says_which_case_applies() {
    let (mut settings, key) = vault_with_password("pw", SALT_A);
    let id = vault_identity(&settings).unwrap();
    let file = |byte: u8, id: &str| recovery_from_file(&recovery_file_bytes(&recovery_key(byte), id)).unwrap();
    assert_eq!(secret_recovery_open(&settings, &file(1, &id)).map(|k| *k), Err("no-recovery".to_string()));
    secret_recovery_store(&mut settings, &key, &recovery_key(1), |_| true).unwrap();
    assert_eq!(secret_recovery_open(&settings, &file(1, &id)).map(|k| *k), Ok(*key));
    // A file for another vault.
    assert_eq!(secret_recovery_open(&settings, &file(1, "ffff0000")).map(|k| *k), Err("recovery-other-vault".to_string()));
    // An earlier file of this vault, after a newer one replaced it.
    secret_recovery_store(&mut settings, &key, &recovery_key(2), |_| true).unwrap();
    assert_eq!(secret_recovery_open(&settings, &file(1, &id)).map(|k| *k), Err("wrong-recovery".to_string()));
    assert_eq!(secret_recovery_open(&settings, &file(2, &id)).map(|k| *k), Ok(*key));
    // A file from before ids has none to compare: a key that does not fit is reported as an earlier file.
    let old = format!("PSRK1:{}\n", String::from_utf8(key_to_b64(&recovery_key(1)).to_vec()).unwrap());
    let parsed = recovery_from_file(old.as_bytes()).unwrap();
    assert_eq!(secret_recovery_open(&settings, &parsed).map(|k| *k), Err("wrong-recovery".to_string()));
}
