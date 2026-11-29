use super::*;

// A legacy file that exists but cannot be decrypted/parsed (DPAPI from a
// different Windows account, truncated write) must never be silently treated as
// "nothing here": the import would then settle for an empty list.
#[test]
fn sealed_json_distinguishes_missing_from_unreadable() {
    let dir = std::env::temp_dir().join(format!("ps-sealed-missing-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);

    let missing = dir.join("nope.json");
    assert!(matches!(
        read_sealed_json::<Vec<String>>(&missing),
        SealedRead::Missing
    ));

    let garbled = dir.join("garbled.json");
    fs::write(&garbled, "not json at all {{{").expect("write garbled");
    assert!(matches!(
        read_sealed_json::<Vec<String>>(&garbled),
        SealedRead::Unreadable
    ));

    // A prefixed value that fails to decrypt yields "" from dec_str, which is
    // likewise not valid JSON: the exact path that used to silently default.
    let sealed_garbage = dir.join("sealed.json");
    fs::write(&sealed_garbage, format!("{}not-real-base64!!", ENC_PREFIX)).expect("write");
    assert!(matches!(
        read_sealed_json::<Vec<String>>(&sealed_garbage),
        SealedRead::Unreadable
    ));

    let _ = fs::remove_dir_all(&dir);
}

// A cache written by a build before BackupPrompt existed is a sealed
// Vec<String>: must read back as name-only items instead of an empty list,
// and the caller must be told to re-write it (once), not on every read.
#[test]
fn backup_names_cache_upgrades_a_legacy_string_list() {
    let dir = std::env::temp_dir().join(format!("ps-backup-names-legacy-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let cache = dir.join("prompts.names.json");

    let legacy = enc_str(&serde_json::to_string(&vec!["Draft reply", "Meeting notes"]).unwrap());
    fs::write(&cache, legacy).expect("write legacy cache");
    let (items, legacy) = read_prompt_names_cache(&cache);
    assert!(legacy);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].name, "Draft reply");
    assert_eq!(items[0].chars, 0);
    assert_eq!(items[0].kind, "text");

    // Current-shape cache round-trips without the migration flag.
    write_prompt_names(&cache, &items.iter().map(|i| BackupPrompt {
        name: i.name.clone(), chars: 42, kind: "image".into(),
    }).collect::<Vec<_>>());
    let (items2, legacy2) = read_prompt_names_cache(&cache);
    assert!(!legacy2);
    assert_eq!(items2[0].chars, 42);
    assert_eq!(items2[0].kind, "image");

    let _ = fs::remove_dir_all(&dir);
}

// A cache that cannot be read (sealed under another account, truncated) is not the old
// string list: no fallback is reported, so the caller does not overwrite it with an empty list.
#[test]
fn an_unreadable_names_cache_is_not_reported_as_the_legacy_shape() {
    let dir = std::env::temp_dir().join(format!("ps-backup-names-garbage-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let cache = dir.join("prompts.names.json");
    fs::write(&cache, b"garbage").unwrap();
    let (items, legacy) = read_prompt_names_cache(&cache);
    assert!(items.is_empty());
    assert!(!legacy, "an unparsable cache must not trigger the re-write");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn history_retention_default_and_explicit_values() {
    // A new store prunes after 30 days; stores that predate that default are
    // pinned to 0 (keep forever) by migrate(), so nobody loses history silently.
    let mut s = Settings::default();
    assert_eq!(history_max_age(&s), Some(30 * 86_400), "no historyDays set => the new-install default");
    s.ui_values.insert("historyDays".into(), 0.0);
    assert_eq!(history_max_age(&s), None, "0 => keep forever");
    s.ui_values.insert("historyDays".into(), 7.0);
    assert_eq!(history_max_age(&s), Some(7 * 86_400), "explicit days still prune");
}

#[test]
fn backup_fixed_key_roundtrip_is_portable() {
    // Default backups carry no password: any install must be able to restore them.
    let plain = br#"{"prompts":[],"settings":{}}"#;
    let blob = backup_encrypt(plain, None).expect("encrypt");
    assert_eq!(&blob[0..4], BACKUP_MAGIC, "header magic");
    assert_eq!(blob[4], 2, "mode 2 = fixed key + compressed");
    assert_ne!(&blob[5..], &plain[..], "payload is not stored in the clear");
    let out = backup_decrypt(&blob, None).expect("decrypt").expect("psb format");
    assert_eq!(out, plain);
}

#[test]
fn backup_password_roundtrip_and_wrong_password_fails() {
    let plain = b"secret prompts";
    let blob = backup_encrypt(plain, Some("correct horse")).expect("encrypt");
    assert_eq!(blob[4], 3, "mode 3 = password + compressed");
    let out = backup_decrypt(&blob, Some("correct horse")).expect("decrypt").expect("psb");
    assert_eq!(out, plain);
    assert!(backup_decrypt(&blob, Some("wrong")).is_err(), "wrong password rejected");
    assert!(backup_decrypt(&blob, None).is_err(), "missing password rejected");
    // The fixed key must NOT open a password-protected backup.
    assert!(backup_decrypt(&blob, Some("")).is_err());
}

#[test]
fn backup_is_due_fires_for_an_aged_backup_and_for_none_at_all() {
    assert!(backup_is_due(None, 24), "no backup on disk is always due");
    assert!(backup_is_due(Some(24 * 3600), 24), "exactly one interval old is due");
    assert!(backup_is_due(Some(25 * 3600), 24), "older than the interval is due");
}

#[test]
fn a_snapshot_stamped_in_the_future_does_not_hold_back_the_next_backup() {
    let now = 1_800_000_000i64;
    let day = 86_400i64;
    // Only a snapshot from a clock that ran a month ahead: nothing real, so a backup is due.
    assert!(backup_is_due(newest_stamp_age(now, &[now + 30 * day]), 24));
    // Beside a genuine old one, the old one decides the age.
    assert_eq!(newest_stamp_age(now, &[now + 30 * day, now - 2 * day]), Some(2 * day as u64));
    // Slack for local-time shifts: a stamp an hour ahead still counts as fresh.
    assert_eq!(newest_stamp_age(now, &[now + 3600]), Some(0));
    assert_eq!(newest_stamp_age(now, &[]), None);
}

#[test]
fn backup_is_due_stays_false_right_after_a_backup_just_ran() {
    // The same check that lets a due backup fire at start also keeps a
    // second app start moments later from taking a second one: it sees the
    // first start's backup as a few seconds old, nowhere near the interval.
    assert!(!backup_is_due(Some(0), 24));
    assert!(!backup_is_due(Some(30), 24), "30s old is nowhere near a 24h interval");
}

#[test]
fn backup_weeks_run_monday_to_sunday() {
    let week = |d: &str| backup_date_keys(&format!("{d}_02-00-00")).unwrap().1;
    // 2026-07-20 is a Monday, 2026-07-26 the Sunday after it.
    assert_eq!(week("2026-07-20"), week("2026-07-26"));
    assert_ne!(week("2026-07-19"), week("2026-07-20"), "Sunday ends the previous week");
    assert_ne!(week("2026-07-26"), week("2026-07-27"));
}

#[test]
fn retention_keeps_the_right_backups_and_never_all_of_them() {
    let names: Vec<String> = [
        "2024-03-01_02-00-00", // older year
        "2025-11-30_02-00-00", // older month
        "2026-07-20_02-00-00", // older week
        "2026-07-25_02-00-00",
        "2026-07-26_02-00-00", // newest
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();

    // Plain count: the oldest ones go, the newest `keep` stay.
    assert_eq!(backups_to_drop(&names, 2, None), names[..3].to_vec());
    assert!(backups_to_drop(&names, 99, None).is_empty());
    // A count of 0 must not be read as "delete everything".
    assert_eq!(backups_to_drop(&names, 0, None).len(), names.len() - 1);

    // Tiers count PERIODS, newest first: 3 years reach back to 2024, while one
    // day / week / month only ever pins the newest backup. `keep` is a floor, so
    // it has to stay at 1 here for the tiers alone to decide.
    let tiers = GfsConfig { daily: 1, weekly: 1, monthly: 1, yearly: 3 };
    let dropped = backups_to_drop(&names, 1, Some(&tiers));
    assert!(!dropped.contains(&names[4]), "the newest backup always survives");
    assert!(!dropped.contains(&names[1]), "second-newest year kept");
    assert!(!dropped.contains(&names[0]), "third-newest year kept");
    assert_eq!(dropped, vec![names[2].clone(), names[3].clone()], "no tier asks for these");

    // Every tier at zero must not wipe the lot: the newest one stays.
    let empty = GfsConfig { daily: 0, weekly: 0, monthly: 0, yearly: 0 };
    let dropped = backups_to_drop(&names, 1, Some(&empty));
    assert_eq!(dropped.len(), names.len() - 1);
    assert!(!dropped.contains(&names[4]));

    // Reserved placeholders are written with an @ after the upgrade, exactly once.
    assert_eq!(upgrade_placeholders("Hi {#{date}#} and {#{name}#}"), "Hi {?@date} and {?name}");
    assert_eq!(upgrade_placeholders("{?@date}"), "{?@date}", "already upgraded stays put");
    assert_eq!(upgrade_placeholders("plain text"), "plain text");
    // A choice variable that happens to start with a reserved word stays an ordinary variable.
    assert_eq!(upgrade_placeholders("{#{date|a,b}#}"), "{?date|a,b}");

    // The schedule reads the folder name, not a modification time.
    let a = stamp_secs("2026-07-29_08-00-00").unwrap();
    let b = stamp_secs("2026-07-29_10-30-00").unwrap();
    assert_eq!(b - a, 2 * 3600 + 30 * 60);
    assert_eq!(stamp_secs("2026-07-30_08-00-00").unwrap() - a, 86_400);
    assert!(stamp_secs("not-a-stamp").is_none());

    // `keep` survives the tiers: several backups on ONE day must not delete each
    // other just because the daily tier only pins one per date.
    let today: Vec<String> = ["2026-07-29_08-00-00", "2026-07-29_09-00-00", "2026-07-29_10-00-00"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let dropped = backups_to_drop(&today, 10, Some(&tiers));
    assert!(dropped.is_empty(), "same-day backups stay while `keep` has room");
    // With no room left, the tiers thin them out as before.
    let dropped = backups_to_drop(&today, 1, Some(&tiers));
    assert_eq!(dropped, today[..2].to_vec());
}

#[test]
fn backups_are_compressed_and_old_ones_still_open() {
    // Repetitive JSON is what a real backup looks like; it must shrink a lot.
    let plain = br#"{"prompts":[{"id":"a","name":"Review","text":"Review the code."}]}"#
        .repeat(40);
    let blob = backup_encrypt(&plain, None).expect("encrypt");
    assert_eq!(blob[4], 2, "mode 2 = fixed key + compressed");
    assert!(blob.len() * 4 < plain.len(), "compressed to well under a quarter");
    assert_eq!(backup_decrypt(&blob, None).expect("decrypt").expect("psb"), plain);

    // An uncompressed mode-0 file (written before 2.6.0) must still restore.
    let mut legacy = Vec::from(&BACKUP_MAGIC[..]);
    legacy.push(0);
    {
        let nonce = [7u8; 12];
        legacy.extend_from_slice(&nonce);
        legacy.extend_from_slice(&aead_seal(&BACKUP_FIXED_KEY, nonce, &plain[..]).unwrap());
    }
    assert_eq!(backup_decrypt(&legacy, None).expect("decrypt").expect("psb"), plain);
}

#[test]
fn password_errors_stay_recognisable_for_the_ui() {
    // The restore flow decides whether to show the password prompt by matching
    // "password" in the error text. Rewording these would silently disable it.
    let blob = backup_encrypt(b"x", Some("pw")).expect("encrypt");
    let missing = backup_decrypt(&blob, None).unwrap_err();
    let wrong = backup_decrypt(&blob, Some("nope")).unwrap_err();
    assert_eq!(missing, "password-required");
    for msg in [&missing, &wrong] {
        assert!(msg.to_lowercase().contains("password"), "must mention password: {msg}");
    }
    // A backup without a password must NOT trigger the prompt.
    let fixed = backup_encrypt(b"x", None).expect("encrypt");
    assert!(backup_decrypt(&fixed, None).is_ok(), "fixed-key backup opens silently");
}

// Known answers produced by the previous crypto crate generation: files and vault entries
// written by older versions must keep opening, so key derivation and the cipher output are
// pinned byte for byte.
#[test]
fn argon2_and_aes_gcm_output_match_older_releases() {
    let hex = |b: &[u8]| crate::ffmpeg::hex_lower(b);
    let mut key = [0u8; 32];
    argon2::Argon2::default()
        .hash_password_into(b"correct horse", &[9u8; 16], &mut key)
        .expect("derive");
    assert_eq!(hex(&key), "c5ddcc8506428944319bd9efd13cab76e4f46bd5d76e09a4aa7aa710a8002aaf");
    let ct = aead_seal(&key, [7u8; 12], &b"hello vault"[..]).expect("encrypt");
    assert_eq!(hex(&ct), "48df4ad09197b35aafb5262d4a06e31d0d7a9e9771952bcf318cb5");
    assert_eq!(aead_open(&key, &[7u8; 12], &ct).expect("decrypt"), b"hello vault");
    assert!(aead_open(&key, &[8u8; 12], &ct).is_none(), "another nonce does not open it");
    assert!(aead_open(&key, &[7u8; 11], &ct).is_none(), "a short nonce is refused");
    assert!(aead_open(&key, &[7u8; 12], &ct[..8]).is_none(), "shorter than a tag is refused");
}
