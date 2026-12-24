use super::*;
use super::storage_common::*;

// ---------- Confidential entries ----------

#[test]
fn secret_encrypt_then_decrypt_round_trips() {
    let key = *secret_derive_key("correct horse", b"0123456789abcdef", KDF_V1).expect("derive");
    let plain = "the real, sensitive text of this prompt";
    let ct = secret_encrypt(plain, &key);
    assert_ne!(ct, plain, "ciphertext must not equal the plain text");
    assert!(!ct.contains(plain), "ciphertext must not contain the plain text as a substring");
    assert_eq!(secret_decrypt(&ct, &key).expect("decrypt"), plain);
}

#[test]
fn secret_decrypt_with_wrong_password_fails_cleanly_without_touching_the_entry() {
    let salt = b"0123456789abcdef";
    let right_key = *secret_derive_key("right password", salt, KDF_V1).expect("derive");
    let wrong_key = *secret_derive_key("wrong password", salt, KDF_V1).expect("derive");
    let plain = "do not leak this";
    let ct = secret_encrypt(plain, &right_key);
    let err = secret_decrypt(&ct, &wrong_key).unwrap_err();
    assert_eq!(err, "wrong-password");
    // The stored ciphertext itself is untouched by the failed attempt and
    // still opens with the real key: a wrong password never destroys it.
    assert_eq!(secret_decrypt(&ct, &right_key).expect("decrypt"), plain);
}

#[test]
fn secret_derive_key_is_deterministic_and_password_sensitive() {
    let salt = b"0123456789abcdef";
    let a1 = *secret_derive_key("same password", salt, KDF_V1).expect("derive");
    let a2 = *secret_derive_key("same password", salt, KDF_V1).expect("derive");
    let b = *secret_derive_key("different password", salt, KDF_V1).expect("derive");
    assert_eq!(a1, a2, "same password + salt must derive the same key every time");
    assert_ne!(a1, b, "a different password must derive a different key");
}

#[test]
fn reveal_secret_text_passes_through_a_plain_prompt_unchanged() {
    let mut p = test_prompt("a");
    p.text = "plain text, never encrypted".into();
    let (text, variants) = reveal_secret_text(&p, None).expect("plain prompt never needs a key");
    assert_eq!(text, p.text);
    assert!(variants.is_empty());
}

#[test]
fn reveal_secret_text_refuses_a_confidential_prompt_with_no_key() {
    let key = *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let mut p = test_prompt("a");
    p.secret = true;
    p.text = secret_encrypt("the real text", &key);
    let err = reveal_secret_text(&p, None).unwrap_err();
    assert_eq!(err, "secret-locked");
}

#[test]
fn reveal_secret_text_decrypts_a_confidential_prompt_and_its_variants_when_unlocked() {
    let key = *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let mut p = test_prompt("a");
    p.secret = true;
    p.text = secret_encrypt("main entry", &key);
    p.variants = vec![secret_encrypt("entry two", &key), secret_encrypt("entry three", &key)];
    let (text, variants) = reveal_secret_text(&p, Some(&key)).expect("decrypt");
    assert_eq!(text, "main entry");
    assert_eq!(variants, vec!["entry two".to_string(), "entry three".to_string()]);
}

// A restored version goes back to the window with nothing left sealed.
#[test]
fn a_restored_confidential_prompt_comes_back_with_notes_and_caption_opened() {
    let (key, other) = ([7u8; 32], [9u8; 32]);
    let mut p = test_prompt("a");
    p.secret = true;
    p.text = secret_encrypt("main entry", &key);
    p.variants = vec![secret_encrypt("entry two", &key)];
    p.notes = secret_encrypt("private note", &key);
    p.caption = secret_encrypt("tile caption", &other);
    let copy = opened_copy(&p, Some(&key));
    assert_eq!((copy.text.as_str(), copy.variants[0].as_str(), copy.notes.as_str()), ("main entry", "entry two", "private note"));
    assert!(copy.caption.is_empty(), "a value this key cannot open is never handed out sealed");

    p.secret = false;
    assert_eq!(opened_copy(&p, Some(&key)).notes, p.notes, "a plain entry is handed back as stored");
}

#[test]
fn vault_first_setup_failed_save_leaves_no_salt_or_verifier() {
    let mut settings = Settings::default();
    let key = *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let verify = secret_encrypt(SECRET_VERIFY_MARKER, &key);
    let r = secret_vault_first_setup(&mut settings, b"0123456789abcdef", verify, KDF_V1, |_| false);
    assert_eq!(r, Err("save-failed".to_string()));
    assert!(!settings.ui_texts.contains_key(SECRET_SALT_KEY), "no salt may survive");
    assert!(!settings.ui_texts.contains_key(SECRET_VERIFY_KEY), "no verifier may survive");
}

#[test]
fn vault_first_setup_failed_save_restores_old_empty_values() {
    let mut settings = Settings::default();
    settings.ui_texts.insert(SECRET_SALT_KEY.into(), String::new());
    settings.ui_texts.insert(SECRET_VERIFY_KEY.into(), "old".into());
    let r = secret_vault_first_setup(&mut settings, b"0123456789abcdef", "new".into(), KDF_V1, |_| false);
    assert!(r.is_err());
    assert_eq!(settings.ui_texts.get(SECRET_SALT_KEY).map(String::as_str), Some(""));
    assert_eq!(settings.ui_texts.get(SECRET_VERIFY_KEY).map(String::as_str), Some("old"));
}

#[test]
fn vault_first_setup_success_persists_and_rederives_the_same_key() {
    let mut settings = Settings::default();
    let salt = b"0123456789abcdef";
    let key = *secret_derive_key("pw", salt, KDF_V1).expect("derive");
    let verify = secret_encrypt(SECRET_VERIFY_MARKER, &key);
    let mut saved_salt = None;
    let r = secret_vault_first_setup(&mut settings, salt, verify, KDF_V1, |s| {
        saved_salt = s.ui_texts.get(SECRET_SALT_KEY).cloned();
        true
    });
    assert_eq!(r, Ok(true));
    assert!(saved_salt.is_some(), "the salt was in the settings when they were saved");
    let salt_b64 = settings.ui_texts.get(SECRET_SALT_KEY).cloned().unwrap();
    let verify_b64 = settings.ui_texts.get(SECRET_VERIFY_KEY).cloned().unwrap();
    assert_eq!(secret_vault_verify("pw", &salt_b64, &verify_b64, KDF_V1).map(|k| *k), Ok(key));
    assert_eq!(secret_vault_verify("other", &salt_b64, &verify_b64, KDF_V1).map(|k| *k), Err("wrong-password".to_string()));
}

#[test]
fn vault_first_setup_never_replaces_an_existing_salt() {
    let mut settings = Settings::default();
    settings.ui_texts.insert(SECRET_SALT_KEY.into(), "existing".into());
    settings.ui_texts.insert(SECRET_VERIFY_KEY.into(), "existing-verify".into());
    let mut saves = 0;
    let r = secret_vault_first_setup(&mut settings, b"0123456789abcdef", "new".into(), KDF_V1, |_| {
        saves += 1;
        true
    });
    assert_eq!(r, Ok(false));
    assert_eq!(saves, 0);
    assert_eq!(settings.ui_texts.get(SECRET_SALT_KEY).map(String::as_str), Some("existing"));
    assert_eq!(settings.ui_texts.get(SECRET_VERIFY_KEY).map(String::as_str), Some("existing-verify"));
}

#[test]
fn set_secret_decrypt_with_a_corrupt_middle_variant_changes_nothing() {
    let key = *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let mut p = test_prompt("a");
    p.secret = true;
    p.text = secret_encrypt("main", &key);
    p.variants = vec![secret_encrypt("one", &key), "not-a-ciphertext".into(), secret_encrypt("three", &key)];
    let mut store = secret_test_store(vec![p]);
    let before = prompts_json(&store);
    let mut saved = false;
    let r = apply_prompt_secret(&mut store, "a", false, &key, |_| { saved = true; true });
    assert!(r.is_err());
    assert!(!saved, "nothing may be persisted after a failed conversion");
    assert_eq!(prompts_json(&store), before, "prompt must stay byte for byte unchanged");
    assert!(store.prompts[0].secret);
}

#[test]
fn older_versions_of_a_prompt_made_confidential_are_sealed_with_the_vault_key() {
    let key = *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let mut conn = Connection::open_in_memory().unwrap();
    assert!(db_conn_init_schema(&conn));
    db_add_version(&conn, "a", 1, "Name", "old api key", &["old variant".to_string()], 20).unwrap();
    db_add_version(&conn, "b", 2, "Other", "other prompt", &[], 20).unwrap();
    assert_eq!(db_seal_versions(&mut conn, "a", &key).unwrap(), 1);
    let raw: (String, String) = conn
        .query_row("SELECT text, variants FROM prompt_versions WHERE prompt_id = 'a'", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    let (text, variants) = (dec_str(&raw.0), dec_str(&raw.1));
    assert!(!text.contains("old api key") && !variants.contains("old variant"));
    let v = db_list_versions(&conn, "a");
    let (t, vars) = open_snapshot(&v[0].text, &v[0].variants, Some(&key)).unwrap();
    assert_eq!((t.as_str(), vars), ("old api key", vec!["old variant".to_string()]));
    assert_eq!(db_list_versions(&conn, "b")[0].text, "other prompt", "other prompts stay as they were");
    // Running it again must not seal twice.
    db_seal_versions(&mut conn, "a", &key).unwrap();
    let v = db_list_versions(&conn, "a");
    assert_eq!(open_snapshot(&v[0].text, &v[0].variants, Some(&key)).unwrap().0, "old api key");
}

#[test]
fn set_secret_save_failure_restores_the_prompt_in_both_directions() {
    let key = *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let mut plain = test_prompt("a");
    plain.text = "plain main".into();
    plain.variants = vec!["v1".into(), "v2".into()];
    let mut store = secret_test_store(vec![plain]);
    let before = prompts_json(&store);
    let r = apply_prompt_secret(&mut store, "a", true, &key, |_| false);
    assert_eq!(r, Err("save-failed".to_string()));
    assert_eq!(prompts_json(&store), before);

    let mut sealed = test_prompt("b");
    sealed.secret = true;
    sealed.text = secret_encrypt("main", &key);
    sealed.variants = vec![secret_encrypt("v1", &key)];
    let mut store = secret_test_store(vec![sealed]);
    let before = prompts_json(&store);
    let r = apply_prompt_secret(&mut store, "b", false, &key, |_| false);
    assert_eq!(r, Err("save-failed".to_string()));
    assert_eq!(prompts_json(&store), before);
}

#[test]
fn set_secret_success_changes_text_variants_and_flag_together() {
    let key = *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let mut plain = test_prompt("a");
    plain.text = "plain main".into();
    plain.variants = vec!["v1".into(), "v2".into()];
    let mut store = secret_test_store(vec![plain]);
    apply_prompt_secret(&mut store, "a", true, &key, |_| true).expect("encrypt");
    assert!(store.prompts[0].secret);
    assert_ne!(store.prompts[0].text, "plain main");
    assert_eq!(secret_decrypt(&store.prompts[0].variants[1], &key).unwrap(), "v2");
    apply_prompt_secret(&mut store, "a", false, &key, |_| true).expect("decrypt");
    assert!(!store.prompts[0].secret);
    assert_eq!(store.prompts[0].text, "plain main");
    assert_eq!(store.prompts[0].variants, vec!["v1".to_string(), "v2".to_string()]);
}

#[test]
fn secret_encrypt_if_plain_never_double_encrypts_an_already_sealed_value() {
    let key = *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let plain = "a version-history snapshot from before this entry was confidential";
    // A snapshot taken while NOT yet confidential: plain text, must be encrypted.
    let sealed_once = secret_encrypt_if_plain(plain, &key);
    assert_ne!(sealed_once, plain);
    assert_eq!(secret_decrypt(&sealed_once, &key).expect("decrypt"), plain);
    // A snapshot taken while ALREADY confidential: already ciphertext, must be
    // kept exactly as-is rather than encrypted a second time (which would make
    // it decrypt back to the ciphertext string, not the original text).
    let already_sealed = secret_encrypt("already confidential text", &key);
    let kept = secret_encrypt_if_plain(&already_sealed, &key);
    assert_eq!(kept, already_sealed, "must not double-encrypt");
    assert_eq!(secret_decrypt(&kept, &key).expect("decrypt"), "already confidential text");
}

#[test]
fn a_confidential_prompt_never_serializes_its_plain_text_to_disk() {
    // save_prompts ultimately serializes the same Prompt struct this builds --
    // this proves the plain text is nowhere in that serialized form once the
    // entry is confidential, only the ciphertext (and the unrelated name).
    let key = *secret_derive_key("vault password", b"0123456789abcdef", KDF_V1).expect("derive");
    let secret_value = "the confidential text nobody but the vault password should reveal";
    let mut p = test_prompt("a");
    p.name = "Ordinary visible name".into();
    p.secret = true;
    p.text = secret_encrypt(secret_value, &key);
    let json = serde_json::to_string(&p).expect("serialize");
    assert!(!json.contains(secret_value), "plain text must never appear in the serialized prompt");
    assert!(json.contains(&p.name), "the name stays plain on purpose");
    assert!(json.contains("\"secret\":true"));
}

#[test]
fn export_filter_keeps_or_drops_confidential_prompts_on_request() {
    let mut open = test_prompt("open");
    open.secret = false;
    let mut locked = test_prompt("locked");
    locked.secret = true;
    let prompts = vec![open.clone(), locked.clone()];

    let excluded = filter_export_secrets(prompts.clone(), false);
    assert_eq!(excluded.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["open"]);

    let included = filter_export_secrets(prompts, true);
    assert_eq!(included.len(), 2, "both choices must be honoured, including keeping it");
}

#[test]
fn markdown_sync_never_picks_up_a_confidential_prompt() {
    let mut p = test_prompt("a");
    assert!(sync_eligible(&p), "a plain prompt with a safe id is eligible");
    p.secret = true;
    assert!(!sync_eligible(&p), "a confidential prompt must never be synced as plain text");
}
