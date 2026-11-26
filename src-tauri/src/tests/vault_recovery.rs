use super::*;

const SALT_A: &[u8] = b"0123456789abcdef";
const SALT_B: &[u8] = b"fedcba9876543210";

// A vault set up the way the first unlock does it: salt and verifier from "pw".
fn vault_with_password(pw: &str, salt: &[u8]) -> (Settings, SecretKey) {
    let mut settings = Settings::default();
    let key = secret_derive_key(pw, salt).expect("derive");
    let verify = secret_try_encrypt(SECRET_VERIFY_MARKER, &key).unwrap();
    assert_eq!(secret_vault_first_setup(&mut settings, salt, verify, |_| true), Ok(true));
    (settings, key)
}

fn open_with(settings: &Settings, pw: &str) -> Result<SecretKey, String> {
    let text = |k: &str| settings.ui_texts.get(k).cloned().unwrap_or_default();
    secret_vault_open(pw, &text(SECRET_SALT_KEY), &text(SECRET_VERIFY_KEY), &text(SECRET_WRAP_KEY))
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
    let file = recovery_file_bytes(&r);
    assert_eq!(recovery_from_file(&file).map(|k| *k), Ok(*r));
    let text = String::from_utf8(file.to_vec()).unwrap();
    assert!(text.lines().count() >= 2, "a header line explains what the file is");
    // An editor that adds a byte-order mark and Windows line ends leaves it usable.
    let edited = format!("\u{feff}{}", text.replace('\n', "\r\n"));
    assert_eq!(recovery_from_file(edited.as_bytes()).map(|k| *k), Ok(*r));
}

#[test]
fn a_file_that_is_not_a_recovery_file_is_rejected() {
    for raw in [&b""[..], b"hello", b"{\"ui_flags\":{}}", &[0xff, 0xfe, 0x00][..]] {
        assert_eq!(recovery_from_file(raw).map(|k| *k), Err("bad-recovery-file".to_string()), "{raw:?}");
    }
    let file = recovery_file_bytes(&recovery_key(1));
    let text = String::from_utf8(file.to_vec()).unwrap();
    let cut = &text[..text.len() - 12];
    assert_eq!(recovery_from_file(cut.as_bytes()).map(|k| *k), Err("bad-recovery-file".to_string()), "truncated key");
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
    let kek = secret_derive_key("new-pw", SALT_B).unwrap();
    secret_vault_set_password(&mut settings, &data_key, SALT_B, &kek, |_| true).unwrap();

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
    let kek = secret_derive_key("new-pw", SALT_B).unwrap();
    assert_eq!(secret_vault_set_password(&mut settings, &key, SALT_B, &kek, |_| false), Err("save-failed".to_string()));
    assert_eq!(open_with(&settings, "old-pw").map(|k| *k), Ok(*key));
    assert!(open_with(&settings, "new-pw").is_err());
    assert!(!settings.ui_texts.contains_key(SECRET_WRAP_KEY));
}

#[test]
fn a_changed_password_wrap_is_reported_as_a_corrupt_vault() {
    let (mut settings, key) = vault_with_password("pw", SALT_A);
    let kek = secret_derive_key("pw2", SALT_B).unwrap();
    secret_vault_set_password(&mut settings, &key, SALT_B, &kek, |_| true).unwrap();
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
    let kek = secret_derive_key("pw2", SALT_B).unwrap();
    secret_vault_set_password(&mut from, &key, SALT_B, &kek, |_| true).unwrap();
    from.ui_texts.insert(SECRET_RECOVERY_ASKED_KEY.to_string(), "1".to_string());
    for k in [SECRET_SALT_KEY, SECRET_VERIFY_KEY, SECRET_WRAP_KEY, SECRET_RECOVERY_KEY, SECRET_RECOVERY_ASKED_KEY] {
        assert!(is_vault_key(k), "{k}");
        assert!(from.ui_texts.contains_key(k), "{k}");
    }

    // A target with an older vault (own wrap, own salt) takes the whole set, not a mix.
    let (mut to, to_key) = vault_with_password("other", SALT_B);
    let to_kek = secret_derive_key("other2", SALT_A).unwrap();
    secret_vault_set_password(&mut to, &to_key, SALT_A, &to_kek, |_| true).unwrap();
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
    assert_eq!(check_backup_password(&"x".repeat(129), &"x".repeat(129)), Err("password too long".to_string()));
    // Characters count, not bytes: 15 two-byte letters pass, 8 do not.
    assert_eq!(check_backup_password(&"ü".repeat(15), &"ü".repeat(15)), Ok(()));
    assert_eq!(check_backup_password(&"ü".repeat(8), &"ü".repeat(8)), Err("password-too-short".to_string()));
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
    let bytes = recovery_file_bytes(&recovery_key(9));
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
    let r = commit_recovery_file(&target, b"new file", || Err("save-failed".to_string()), || undone = true);
    assert_eq!(r, Err("save-failed".to_string()));
    assert!(!undone, "nothing was stored, so nothing to take back");
    assert_eq!(fs::read(&target).unwrap(), b"the file the user keeps");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "the temporary file is gone");
    // A store that works replaces the target and leaves no temporary file.
    let mut stored = false;
    assert_eq!(commit_recovery_file(&target, b"new file", || { stored = true; Ok(()) }, || {}), Ok(()));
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
    let r = commit_recovery_file(&target, b"new file", || Ok(()), || undone = true);
    assert!(r.is_err());
    assert!(undone, "the wrap stored for a file that never arrived is taken back");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "the temporary file is gone");
    let _ = fs::remove_dir_all(&dir);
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
