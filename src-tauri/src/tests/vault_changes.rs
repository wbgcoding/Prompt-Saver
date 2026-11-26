use super::*;

const SALT_A: &[u8] = b"0123456789abcdef";
const SALT_B: &[u8] = b"fedcba9876543210";

fn vault(pw: &str, salt: &[u8]) -> (Settings, SecretKey) {
    let mut settings = Settings::default();
    let key = secret_derive_key(pw, salt, KDF_V1).expect("derive");
    let verify = secret_encrypt(SECRET_VERIFY_MARKER, &key);
    assert_eq!(secret_vault_first_setup(&mut settings, salt, verify, KDF_V1, |_| true), Ok(true));
    (settings, key)
}

fn recovery(byte: u8) -> SecretKey {
    SecretKey::new([byte; 32])
}

fn rows(settings: &Settings) -> Vec<(String, String)> {
    let mut all: Vec<_> = settings.ui_texts.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    all.sort();
    all
}

#[test]
fn the_fingerprint_follows_the_rows_that_make_the_vault_and_nothing_else() {
    let (mut a, key) = vault("pw-a", SALT_A);
    let before = vault_fingerprint(&a);
    // Flags and dates around the vault do not make it another vault.
    a.ui_texts.insert(SECRET_RECOVERY_ASKED_KEY.into(), "1".into());
    a.ui_texts.insert(SECRET_RECOVERY_AT_KEY.into(), "123".into());
    a.ui_texts.insert("theme".into(), "x".into());
    assert_eq!(ensure_vault_unchanged(&a, &before), Ok(()));
    // Every one of the five rows does.
    for (name, change) in [
        ("salt", SECRET_SALT_KEY),
        ("verify", SECRET_VERIFY_KEY),
        ("wrap", SECRET_WRAP_KEY),
        ("recovery", SECRET_RECOVERY_KEY),
        ("id", SECRET_ID_KEY),
    ] {
        let mut b = a.clone();
        b.ui_texts.insert(change.into(), "changed".into());
        assert_eq!(ensure_vault_unchanged(&b, &before), Err("vault-changed".to_string()), "{name}");
    }
    let _ = key;
}

#[test]
fn a_recovery_wrap_is_stored_only_for_the_vault_and_session_it_started_with() {
    let (mut a, key) = vault("pw-a", SALT_A);
    let expected = vault_fingerprint(&a);
    let r = recovery(7);

    // Another vault was installed while the dialog was open: nothing is written into it.
    let (mut b, _) = vault("pw-b", SALT_B);
    b.ui_texts.insert(SECRET_ID_KEY.into(), "another-vault".into());
    let b_before = rows(&b);
    let mut saved = false;
    let r1 = secret_recovery_store_checked(&mut b, &expected, Some(&key), &key, &r, |_| { saved = true; true });
    assert_eq!(r1, Err("vault-changed".to_string()));
    assert!(!saved, "no save was attempted");
    assert_eq!(rows(&b), b_before, "the other vault's rows are untouched");

    // The session ended, or holds another key.
    assert_eq!(secret_recovery_store_checked(&mut a, &expected, None, &key, &r, |_| true), Err("vault-changed".to_string()));
    let other = recovery(9);
    assert_eq!(secret_recovery_store_checked(&mut a, &expected, Some(&other), &key, &r, |_| true), Err("vault-changed".to_string()));
    assert!(!a.ui_texts.contains_key(SECRET_RECOVERY_KEY));

    // Same vault, same session: stored, and the recovery key opens the data key.
    assert_eq!(secret_recovery_store_checked(&mut a, &expected, Some(&key), &key, &r, |_| true), Ok(()));
    assert_eq!(secret_recovery_data_key(&a, &r).map(|k| *k), Ok(*key));
}

#[test]
fn a_recovery_reset_is_refused_when_the_vault_changed_after_the_file_was_checked() {
    let (mut a, key) = vault("pw-a", SALT_A);
    let r = recovery(5);
    secret_recovery_store(&mut a, &key, &r, |_| true).unwrap();
    let expected = vault_fingerprint(&a);
    let kek = secret_derive_key("a-new-vault-password", SALT_B, KDF_V1).unwrap();
    let reset = PasswordReset { data_key: &key, recovery: &r, salt: SALT_B, kek: &kek, kdf: KDF_V1 };

    // The recovery wrap was replaced in between (a second window saved a new file).
    let mut moved = a.clone();
    secret_recovery_store(&mut moved, &key, &recovery(6), |_| true).unwrap();
    let moved_before = rows(&moved);
    assert_eq!(secret_recovery_reset(&mut moved, &expected, &reset, |_| true), Err("vault-changed".to_string()));
    assert_eq!(rows(&moved), moved_before);

    // A different vault in the same place.
    let (mut b, _) = vault("pw-b", SALT_B);
    let b_before = rows(&b);
    assert_eq!(secret_recovery_reset(&mut b, &expected, &reset, |_| true), Err("vault-changed".to_string()));
    assert_eq!(rows(&b), b_before);

    // Unchanged: the new password opens the vault, the old one no longer does, the file still works.
    assert_eq!(secret_recovery_reset(&mut a, &expected, &reset, |_| true), Ok(()));
    let open = |s: &Settings, pw: &str| secret_vault_open(pw, &VaultMeta::from_settings(s)).map(|o| o.key);
    assert_eq!(open(&a, "a-new-vault-password").map(|k| *k), Ok(*key));
    assert!(open(&a, "pw-a").is_err());
    assert_eq!(secret_recovery_data_key(&a, &r).map(|k| *k), Ok(*key));
    assert!(base64_decode(a.ui_texts.get(SECRET_RECOVERY_KEY).unwrap()).starts_with(b"PSW2"));
}
