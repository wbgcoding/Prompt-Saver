use super::*;

const SALT: &[u8] = b"0123456789abcdef";
const LONG_PW: &str = "a-long-enough-pass";

fn vault(pw: &str, kdf: u32) -> (Settings, SecretKey) {
    let mut settings = Settings::default();
    let key = secret_derive_key(pw, SALT, kdf).expect("derive");
    let verify = secret_encrypt(SECRET_VERIFY_MARKER, &key);
    assert_eq!(secret_vault_first_setup(&mut settings, SALT, verify, kdf, |_| true), Ok(true));
    (settings, key)
}

#[test]
fn the_settings_version_row_is_read_strictly() {
    assert_eq!(kdf_from_row(""), Ok(KDF_V1), "a vault from before versions has no row");
    assert_eq!(kdf_from_row("1"), Ok(KDF_V1));
    assert_eq!(kdf_from_row("2"), Ok(KDF_V2));
    for bad in ["0", "3", "x", "2.0", "-1"] {
        assert_eq!(kdf_from_row(bad), Err("corrupt-vault".to_string()), "{bad}");
    }
    assert_eq!(KDF_CURRENT, KDF_V2);
    assert!(secret_derive_key("pw", SALT, 9).is_err());
}

#[test]
fn a_new_vault_password_needs_the_minimum_length() {
    assert_eq!(check_new_vault_password(""), Err("password-too-short".to_string()));
    assert_eq!(check_new_vault_password(&"x".repeat(14)), Err("password-too-short".to_string()));
    assert_eq!(check_new_vault_password(&"x".repeat(15)), Ok(()));
    assert_eq!(check_new_vault_password(&"\u{fc}".repeat(15)), Ok(()), "counted in characters, not bytes");
    assert_eq!(check_new_vault_password(&"\u{fc}".repeat(14)), Err("password-too-short".to_string()));
    // Setup and the recovery reset both ask for it; an unlock of an existing vault does not.
    let src = vault_source();
    assert!(src.contains("check_new_vault_password(&password)?;"), "setup");
    assert!(src.contains("check_new_vault_password(&new_password)?;"), "recovery reset");
    assert!(src.contains("KDF_CURRENT, |s| save_settings"), "new vault and reset use the current settings");
}

#[test]
fn an_older_vault_keeps_its_settings_and_a_reset_moves_it_to_the_current_ones() {
    // Made before versions existed: no row, the first settings.
    let (mut settings, key) = vault("short-old-pw", KDF_V1);
    settings.ui_texts.remove(SECRET_KDF_KEY);
    let open = |settings: &Settings, pw: &str| secret_vault_open(pw, &VaultMeta::from_settings(settings)).map(|o| o.key);
    assert_eq!(open(&settings, "short-old-pw").map(|k| *k), Ok(*key));
    // A reset derives the new password with the current settings and records them.
    let salt = b"fedcba9876543210";
    let kek = secret_derive_key(LONG_PW, salt, KDF_CURRENT).unwrap();
    secret_vault_set_password(&mut settings, &key, salt, &kek, KDF_CURRENT, |_| true).unwrap();
    assert_eq!(settings.ui_texts.get(SECRET_KDF_KEY).map(String::as_str), Some("2"));
    assert_eq!(open(&settings, LONG_PW).map(|k| *k), Ok(*key));
    assert!(open(&settings, "short-old-pw").is_err());
    // The stronger settings give another key for the same password and salt.
    let weak = secret_derive_key(LONG_PW, salt, KDF_V1).unwrap();
    assert_ne!(*weak, *kek);
}

// Frozen like the version 1 fixtures: every vault made or reset since version 2 shipped opens
// only if this derivation stays exactly as it is (Argon2id, 64 MiB, 3 passes, 1 lane). The
// value was cross-checked with an independent Argon2id over password + pepper.
#[test]
fn the_version_two_key_derivation_is_frozen() {
    let key = secret_derive_key("fixture-pw", b"0123456789abcdef", KDF_V2).expect("derive");
    let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, "867037c45ff1275b863413e8a66a15bf3331def0ada14427d3d63ba5a935897e");
}

#[test]
fn a_new_vault_records_the_version_and_a_failed_save_takes_it_back() {
    let mut settings = Settings::default();
    assert!(secret_vault_first_setup(&mut settings, SALT, "v".into(), KDF_CURRENT, |_| false).is_err());
    assert!(!settings.ui_texts.contains_key(SECRET_KDF_KEY));
    assert!(!settings.ui_texts.contains_key(SECRET_ID_KEY));
    assert_eq!(secret_vault_first_setup(&mut settings, SALT, "v".into(), KDF_CURRENT, |_| true), Ok(true));
    assert_eq!(settings.ui_texts.get(SECRET_KDF_KEY).map(String::as_str), Some("2"));
    let meta = VaultMeta::from_settings(&settings);
    assert_eq!(kdf_from_row(&meta.kdf), Ok(KDF_CURRENT));
    // A row naming an unknown version is a damaged vault, never an unlock with other settings.
    settings.ui_texts.insert(SECRET_KDF_KEY.into(), "7".into());
    assert!(secret_vault_open("pw", &VaultMeta::from_settings(&settings)).is_err());
}
