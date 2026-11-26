use super::*;

// ---------- Confidential entries (per-prompt encryption) ----------
// Same derivation and cipher as the encrypted backups above (Argon2id + AES-256-GCM), with
// its own pepper, salt and verification value: this feature is unrelated to a backup
// password and must not accept one as a substitute. Format: b"PSE1" | nonce(12) |
// AES-256-GCM ciphertext, base64. No compression: a prompt's text is too small for it to
// matter, and it would add a length side channel.
pub(crate) const SECRET_MAGIC: &[u8; 4] = b"PSE1";
pub(crate) const SECRET_PEPPER: &[u8] = b"prompt-saver::secret::pepper::v1";
pub(crate) const SECRET_PW_MAX: usize = 128;
// ui_texts slots: the vault's own salt and a ciphertext of a known marker, used to check a
// password before trusting it. Never the password itself, and never DPAPI-sealed on top, since
// neither value is a secret on its own.
pub(crate) const SECRET_SALT_KEY: &str = "secretVaultSalt";
pub(crate) const SECRET_VERIFY_KEY: &str = "secretVaultVerify";
pub(crate) const SECRET_VERIFY_MARKER: &str = "prompt-saver-secret-vault-ok";
// More vault slots, neither a secret nor DPAPI-sealed (they must survive a Windows reinstall and
// travel in backups with the salt). WRAP: the data key sealed under the password's key, present
// once the password was reset through a recovery file (a vault older than that uses the
// password's key as the data key directly). RECOVERY: the data key sealed under the random
// recovery key whose only copy is the file the user saved. ASKED: the one-time offer to save
// that file was shown.
pub(crate) const SECRET_WRAP_KEY: &str = "secretVaultWrap";
pub(crate) const SECRET_RECOVERY_KEY: &str = "secretVaultRecovery";
pub(crate) const SECRET_RECOVERY_ASKED_KEY: &str = "secretVaultRecoveryAsked";
// ID: the vault's identity, random at setup and kept through every password change, so two
// copies of the same vault are told apart from two different vaults. KDF: the version of the
// password-stretching settings the salt was used with (absent = the first version). RECOVERY_AT:
// when the recovery file was last saved (seconds since 1970).
pub(crate) const SECRET_ID_KEY: &str = "secretVaultId";
pub(crate) const SECRET_KDF_KEY: &str = "secretVaultKdf";
pub(crate) const SECRET_RECOVERY_AT_KEY: &str = "secretVaultRecoveryAt";
pub(crate) const SECRET_VAULT_KEYS: [&str; 8] = [
    SECRET_SALT_KEY,
    SECRET_VERIFY_KEY,
    SECRET_WRAP_KEY,
    SECRET_RECOVERY_KEY,
    SECRET_RECOVERY_ASKED_KEY,
    SECRET_ID_KEY,
    SECRET_KDF_KEY,
    SECRET_RECOVERY_AT_KEY,
];

// Password-stretching settings, by version. 1 is the library default (19 MiB, 2 passes) every
// vault made before versions was set up with, and is what a vault with no row uses. 2 is
// Argon2id with 64 MiB and 3 passes for new setups and every password reset: an old vault keeps
// its version until the password is reset, because the salt and verifier were made with it.
pub(crate) const KDF_V1: u32 = 1;
pub(crate) const KDF_V2: u32 = 2;
pub(crate) const KDF_CURRENT: u32 = KDF_V2;

// The version a settings row names; no row (or an empty one) is the first version, anything
// else unknown is a damaged vault rather than a guess.
pub(crate) fn kdf_from_row(row: &str) -> Result<u32, String> {
    match row.trim() {
        "" | "1" => Ok(KDF_V1),
        "2" => Ok(KDF_V2),
        _ => Err("corrupt-vault".to_string()),
    }
}

fn kdf_argon(kdf: u32) -> Result<argon2::Argon2<'static>, String> {
    use argon2::{Algorithm, Argon2, Params, Version};
    match kdf {
        KDF_V1 => Ok(Argon2::default()),
        KDF_V2 => {
            let params = Params::new(64 * 1024, 3, 1, Some(32)).map_err(|e| e.to_string())?;
            Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
        }
        _ => Err("corrupt-vault".to_string()),
    }
}

pub(crate) fn secret_derive_key(password: &str, salt: &[u8], kdf: u32) -> Result<SecretKey, String> {
    let argon = kdf_argon(kdf)?;
    let mut input = zeroize::Zeroizing::new(Vec::with_capacity(password.len() + SECRET_PEPPER.len()));
    input.extend_from_slice(password.as_bytes());
    input.extend_from_slice(SECRET_PEPPER);
    let mut key = SecretKey::new([0u8; 32]);
    argon
        .hash_password_into(&input, salt, &mut key[..])
        .map_err(|e| e.to_string())?;
    Ok(key)
}

// A new vault password needs the minimum length. Only for passwords being chosen: an existing
// vault whose password is shorter still unlocks.
pub(crate) fn check_new_vault_password(password: &str) -> Result<(), String> {
    if password.chars().count() < PASSWORD_MIN_CHARS {
        return Err("password-too-short".to_string());
    }
    Ok(())
}

// Seals `plain` with `seal`; a failed seal is an error, never an empty ciphertext that would be
// stored as an unrecoverable value.
pub(crate) fn secret_encrypt_with(
    plain: &str,
    key: &[u8; 32],
    seal: impl Fn(&[u8; 32], [u8; 12], &[u8]) -> Option<Vec<u8>>,
) -> Result<String, String> {
    let mut nonce = [0u8; 12];
    os_random(&mut nonce);
    let ct = seal(key, nonce, plain.as_bytes()).ok_or_else(|| "secret-seal-failed".to_string())?;
    let mut out = Vec::with_capacity(SECRET_MAGIC.len() + nonce.len() + ct.len());
    out.extend_from_slice(SECRET_MAGIC);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Ok(base64_encode(&out))
}

pub(crate) fn secret_try_encrypt(plain: &str, key: &[u8; 32]) -> Result<String, String> {
    secret_encrypt_with(plain, key, aead_seal)
}

// Infallible spelling for callers that cannot report an error. Sealing with a 32-byte key does
// not fail in practice; if it ever did, stopping beats storing an unrecoverable value.
pub(crate) fn secret_encrypt(plain: &str, key: &[u8; 32]) -> String {
    secret_try_encrypt(plain, key).expect("sealing with a 32-byte key")
}

// A wrong password and a corrupt ciphertext fail the same way (AEAD tag mismatch), so there
// is no separate "wrong password" path to get subtly wrong; the cipher itself is the check.
pub(crate) fn secret_decrypt(stored: &str, key: &[u8; 32]) -> Result<String, String> {
    let raw = base64_decode(stored);
    if raw.len() < SECRET_MAGIC.len() + 12 || &raw[0..4] != SECRET_MAGIC {
        return Err("corrupt-secret".to_string());
    }
    let nonce = &raw[4..16];
    let ct = &raw[16..];
    let pt = aead_open(key, nonce, ct).ok_or_else(|| "wrong-password".to_string())?;
    String::from_utf8(pt).map_err(|_| "corrupt-secret".to_string())
}

// Resolves a prompt's copyable text and variants: unchanged for a plain prompt, decrypted with
// the session key for a confidential one, or refused with "secret-locked" when the vault has
// no key. This is the one place a confidential entry's real text exists in memory again:
// every copy, peek and rotation-changed path goes through it instead of reading
// Prompt.text/variants, so none can hand ciphertext to the clipboard or an event payload.
pub(crate) fn reveal_secret_text(p: &Prompt, key: Option<&[u8; 32]>) -> Result<(String, Vec<String>), String> {
    if !p.secret {
        return Ok((p.text.clone(), p.variants.clone()));
    }
    let Some(key) = key else {
        return Err("secret-locked".to_string());
    };
    // Ciphertext cannot be rewritten at load, so the old placeholder spelling inside a
    // confidential entry is upgraded where it is read back; the next save stores it that way.
    let text = upgrade_placeholders(&secret_decrypt(&p.text, key)?);
    let mut variants = Vec::with_capacity(p.variants.len());
    for v in &p.variants {
        variants.push(upgrade_placeholders(&secret_decrypt(v, key)?));
    }
    Ok((text, variants))
}

// A stored value read back for display or editing: sealed text is opened with the key,
// anything else (a snapshot from before the entry became confidential, or plain text) is
// returned as is. The inverse of secret_encrypt_if_plain. A value that has the sealed shape
// but does not open with this key (it was sealed under another vault's key) is an error, never
// text: it would otherwise be shown, restored or sealed a second time as ciphertext.
pub(crate) fn reveal_if_sealed(value: &str, key: &[u8; 32]) -> Result<String, String> {
    match secret_decrypt(value, key) {
        Ok(plain) => Ok(upgrade_placeholders(&plain)),
        Err(_) if looks_sealed(value) => Err("secret-wrong-key".to_string()),
        Err(_) => Ok(value.to_string()),
    }
}

// True when the value has the shape of sealed text (the magic and a nonce behind the base64),
// whether or not a key is at hand to open it.
pub(crate) fn looks_sealed(value: &str) -> bool {
    let raw = base64_decode(value);
    raw.len() >= SECRET_MAGIC.len() + 12 && &raw[0..4] == SECRET_MAGIC
}

// Opens a version snapshot's text and variants for the history panel and a restore. Sealed
// values are opened whenever a session key exists, whatever the prompt's flag says now: an
// entry made plain again keeps its older sealed snapshots, which must never be shown or
// restored as ciphertext. Without a key a sealed value is refused as locked; an all-plain
// snapshot passes through.
pub(crate) fn open_snapshot(text: &str, variants: &[String], key: Option<&[u8; 32]>) -> Result<(String, Vec<String>), String> {
    match key {
        Some(k) => Ok((reveal_if_sealed(text, k)?, variants.iter().map(|v| reveal_if_sealed(v, k)).collect::<Result<_, _>>()?)),
        None if looks_sealed(text) || variants.iter().any(|v| looks_sealed(v)) => Err("secret-locked".to_string()),
        None => Ok((text.to_string(), variants.to_vec())),
    }
}

// A snapshot from before an entry became confidential holds plain text; one taken afterwards
// holds ciphertext readable with the current vault key. Used when restoring a snapshot into
// an entry that is confidential now: it keeps an already-encrypted value as is and encrypts a
// plain one, so nothing lands on disk unencrypted under a confidential entry.
pub(crate) fn secret_encrypt_if_plain(value: &str, key: &[u8; 32]) -> String {
    // Anything with the sealed shape stays as it is, also when this key cannot open it:
    // sealing it again would bury it under a second layer nobody could read back.
    if looks_sealed(value) {
        value.to_string()
    } else {
        secret_encrypt(value, key)
    }
}

// The prompt fields beside text and variants that a confidential entry keeps sealed too: the
// private notes, the tile caption and the recognized picture text. The name stays readable on
// purpose (tiles and lists show it). An empty value stays empty, so a prompt without notes holds
// no ciphertext, and a value that is sealed already is kept as it is.
pub(crate) fn seal_aux(value: &str, key: &[u8; 32]) -> Result<String, String> {
    if value.is_empty() || looks_sealed(value) {
        Ok(value.to_string())
    } else {
        secret_try_encrypt(value, key)
    }
}

// Fresh text typed or recognized now: always sealed, even when it happens to look sealed.
pub(crate) fn seal_aux_new(value: &str, key: &[u8; 32]) -> Result<String, String> {
    if value.is_empty() {
        Ok(String::new())
    } else {
        secret_try_encrypt(value, key)
    }
}

// Reads one of those fields back. Both forms load: a value stored before these fields were
// sealed is plain and is returned as it is (the next unlock seals it). A sealed value that this
// key does not open is an error, never shown as text.
pub(crate) fn open_aux(value: &str, key: &[u8; 32]) -> Result<String, String> {
    if value.is_empty() {
        return Ok(String::new());
    }
    match secret_decrypt(value, key) {
        Ok(plain) => Ok(plain),
        Err(_) if looks_sealed(value) => Err("secret-wrong-key".to_string()),
        Err(_) => Ok(value.to_string()),
    }
}

// A confidential prompt's notes and caption in the clear, or the vault's refusal while locked.
// The one read path for those two fields: anything shown in a window goes through it.
pub(crate) fn reveal_secret_notes_caption(p: &Prompt, key: Option<&[u8; 32]>) -> Result<(String, String), String> {
    if !p.secret {
        return Ok((p.notes.clone(), p.caption.clone()));
    }
    let Some(key) = key else {
        return Err("secret-locked".to_string());
    };
    Ok((open_aux(&p.notes, key)?, open_aux(&p.caption, key)?))
}

// The recognized picture text of a prompt in the clear, for searching. None while a confidential
// entry is locked or its text does not open.
pub(crate) fn reveal_image_text(p: &Prompt, key: Option<&[u8; 32]>) -> Option<String> {
    if !p.secret {
        return Some(p.image_text.clone());
    }
    open_aux(&p.image_text, key?).ok()
}

// Seals the three fields of every confidential prompt that still holds them plain (stored
// before they were sealed, or arrived from an import or a sync). Safe to repeat; returns whether
// anything changed so the caller saves only then. A value that cannot be sealed is left as it is.
pub(crate) fn seal_confidential_aux(prompts: &mut [Prompt], key: &[u8; 32]) -> bool {
    let mut changed = false;
    for p in prompts.iter_mut().filter(|p| p.secret) {
        for field in [&mut p.notes, &mut p.caption, &mut p.image_text] {
            if let Ok(sealed) = seal_aux(field, key) {
                if sealed != *field {
                    *field = sealed;
                    changed = true;
                }
            }
        }
    }
    changed
}
