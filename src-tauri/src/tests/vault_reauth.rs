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

#[test]
fn the_password_must_open_the_key_the_session_holds() {
    let (a, key_a) = vault("correct horse battery", SALT_A);
    let meta = VaultMeta::from_settings(&a);
    assert_eq!(secret_reauth("correct horse battery", &meta, &key_a), Ok(()));
    assert_eq!(secret_reauth("wrong horse battery", &meta, &key_a), Err("wrong-password".to_string()));
    assert_eq!(secret_reauth("", &meta, &key_a), Err("wrong-password".to_string()));

    // A session that holds another vault's key is not the vault this password opens.
    let (_, key_b) = vault("correct horse battery", SALT_B);
    assert_eq!(secret_reauth("correct horse battery", &meta, &key_b), Err("wrong-password".to_string()));

    // A wrapped vault (every new vault and every password reset): the session holds the data key,
    // which is not the key the password derives.
    let pw = "correct horse battery";
    let kek = secret_derive_key(pw, SALT_A, KDF_V1).expect("derive");
    let data_key = SecretKey::new([5u8; 32]);
    let mut wrapped = Settings::default();
    assert_eq!(secret_vault_setup_random(&mut wrapped, SALT_A, &data_key, &kek, KDF_V1, |_| true), Ok(true));
    let meta = VaultMeta::from_settings(&wrapped);
    assert_eq!(secret_reauth(pw, &meta, &data_key), Ok(()));
    assert_eq!(secret_reauth(pw, &meta, &kek), Err("wrong-password".to_string()));
    assert_eq!(secret_reauth("wrong horse battery", &meta, &data_key), Err("wrong-password".to_string()));
}

#[test]
fn the_save_date_is_recorded_with_the_wrap_and_rolled_back_with_it() {
    let (mut a, key) = vault("pw-a", SALT_A);
    let r = SecretKey::new([3u8; 32]);
    assert!(!a.ui_texts.contains_key(SECRET_RECOVERY_AT_KEY));

    let before = now_secs();
    assert_eq!(secret_recovery_store(&mut a, &key, &r, |_| false), Err("save-failed".to_string()));
    assert!(!a.ui_texts.contains_key(SECRET_RECOVERY_AT_KEY), "a failed save leaves no date");

    assert_eq!(secret_recovery_store(&mut a, &key, &r, |_| true), Ok(()));
    let at: u64 = a.ui_texts.get(SECRET_RECOVERY_AT_KEY).expect("date row").parse().expect("seconds");
    assert!(at >= before && at <= now_secs());

    // A snapshot taken before restores the date row too.
    let (mut c, key_c) = vault("pw-c", SALT_A);
    let snap = vault_row_snapshot(&c);
    secret_recovery_store(&mut c, &key_c, &r, |_| true).unwrap();
    assert!(restore_vault_rows(&mut c, snap, |_| true));
    assert!(!c.ui_texts.contains_key(SECRET_RECOVERY_AT_KEY));
}

#[test]
fn the_recovery_save_command_asks_for_the_password_before_the_file_dialog() {
    let src = vault_source();
    let start = src.find("pub(crate) async fn secret_recovery_save").expect("command");
    let body = &src[start..];
    let reauth = body.find("secret_reauth(").expect("re-auth step");
    let dialog = body.find("file_dialog(").expect("save dialog");
    assert!(reauth < dialog, "the password check comes first");
    assert!(body[..dialog].contains("password: String"), "the command takes the password");
}
