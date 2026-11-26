use super::*;

// ---------- Encrypted single-file backups ----------
// Format: b"PSB1" | mode(1) | [salt(16) for a password mode] | nonce(12) | AES-256-GCM.
// Modes 0/2 = fixed key (portable: any install restores it), 1/3 = user password
// (Argon2id(password + pepper, salt)); 2/3 additionally deflate the JSON before
// encrypting. Old plaintext .json backups are still read.
pub(crate) const BACKUP_MAGIC: &[u8; 4] = b"PSB1";
// Fixed obfuscation key: must stay identical across all versions or old fixed-key backups
// become unreadable. Not a secret (open source); it only keeps backups from being plainly
// readable while staying restorable on any machine.
pub(crate) const BACKUP_FIXED_KEY: [u8; 32] = [
    0x8f, 0x2a, 0x41, 0xd7, 0x63, 0x1c, 0xb9, 0x05, 0xe4, 0x77, 0x38, 0xaa, 0x1e, 0x90, 0x6d, 0xc2,
    0x54, 0x0b, 0xf3, 0x82, 0x9c, 0x2d, 0x71, 0x48, 0xba, 0x66, 0x0f, 0xd5, 0x37, 0xe1, 0x59, 0x84,
];
// Appended to the user's password before the KDF to harden brute force ("extend by code").
pub(crate) const BACKUP_PEPPER: &[u8] = b"prompt-saver::backup::pepper::v1";
pub(crate) const BACKUP_PW_MAX: usize = 128; // password length ceiling (bounds KDF input)
// The shortest password accepted for the vault and the backup file (counted in characters).
pub(crate) const PASSWORD_MIN_CHARS: usize = 15;
pub(crate) const BACKUP_PW_KEY: &str = "backupPw"; // ui_texts slot (DPAPI-sealed via enc_str)

// A derived key lives in a buffer that is wiped when it drops, so no stray copy outlives its use.
pub(crate) type SecretKey = zeroize::Zeroizing<[u8; 32]>;

pub(crate) fn backup_derive_key(password: &str, salt: &[u8]) -> Result<SecretKey, String> {
    use argon2::Argon2;
    let mut input = zeroize::Zeroizing::new(Vec::with_capacity(password.len() + BACKUP_PEPPER.len()));
    input.extend_from_slice(password.as_bytes());
    input.extend_from_slice(BACKUP_PEPPER);
    let mut key = SecretKey::new([0u8; 32]);
    Argon2::default()
        .hash_password_into(&input, salt, &mut key[..])
        .map_err(|e| e.to_string())?;
    Ok(key)
}

// A backup is JSON, so deflating it before encryption shrinks the file to a fraction.
// Compression must happen before encryption, since ciphertext does not compress. Modes 2/3
// mark a deflated payload; 0/1 stay readable forever.
pub(crate) fn deflate(raw: &[u8]) -> Result<Vec<u8>, String> {
    use flate2::{write::DeflateEncoder, Compression};
    let mut enc = DeflateEncoder::new(Vec::new(), Compression::best());
    std::io::Write::write_all(&mut enc, raw).map_err(|e| e.to_string())?;
    enc.finish().map_err(|e| e.to_string())
}

// Ceiling for anything we decompress. The default backup key ships inside the exe, so a
// valid-looking .psb is something anyone can craft; without a cap a few KB of deflate expand
// until the process is killed. Far above any real library.
pub(crate) const MAX_INFLATED: u64 = 512 * 1024 * 1024;

// Pure predicate, kept apart from do_backup's AppHandle/filesystem side effects so the
// threshold is directly unit-testable.
pub(crate) fn too_large_to_restore(len: u64) -> bool {
    len > MAX_INFLATED
}

// Decompress at most MAX_INFLATED bytes, refusing anything larger instead of growing the
// buffer until the allocator gives up.
pub(crate) fn inflate_capped<R: std::io::Read>(reader: R) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut out = Vec::new();
    // cap + 1 byte: reaching the extra byte is what proves the stream was too big.
    reader
        .take(MAX_INFLATED + 1)
        .read_to_end(&mut out)
        .map_err(|_| "corrupt backup".to_string())?;
    if out.len() as u64 > MAX_INFLATED {
        return Err("backup expands to more than 512 MB".to_string());
    }
    Ok(out)
}

pub(crate) fn inflate(packed: &[u8]) -> Result<Vec<u8>, String> {
    use flate2::read::DeflateDecoder;
    inflate_capped(DeflateDecoder::new(packed))
}

// Fill `buf` from the operating system's random source. A machine that cannot supply
// randomness cannot encrypt safely, so this stops instead of continuing with a weak value.
pub(crate) fn os_random(buf: &mut [u8]) {
    use ring::rand::SecureRandom;
    ring::rand::SystemRandom::new().fill(buf).expect("operating system random source");
}

// A uniform value in 0..n from the operating system's random source. Values from the
// uneven tail of the 32-bit range are redrawn, so no result is favoured by a modulo bias.
pub(crate) fn random_below(n: usize) -> usize {
    if n <= 1 {
        return 0;
    }
    let n = n as u64;
    let limit = (1u64 << 32) / n * n;
    loop {
        let mut b = [0u8; 4];
        os_random(&mut b);
        let v = u32::from_le_bytes(b) as u64;
        if v < limit {
            return (v % n) as usize;
        }
    }
}

// Fisher-Yates over `random_below`: every order of `items` is equally likely.
pub(crate) fn shuffle_random<T>(items: &mut [T]) {
    for i in (1..items.len()).rev() {
        items.swap(i, random_below(i + 1));
    }
}

// AES-256-GCM with no associated data (ring). The output is ciphertext | tag(16); the 12-byte
// nonce is stored by the caller in front of it. Every call site draws a fresh random nonce.
pub(crate) fn aead_seal(key: &[u8; 32], nonce: [u8; 12], plain: &[u8]) -> Option<Vec<u8>> {
    aead_seal_aad(key, nonce, plain, &[])
}

// The same with associated data: it is authenticated but not stored, so the opener must supply
// exactly the same bytes.
pub(crate) fn aead_seal_aad(key: &[u8; 32], nonce: [u8; 12], plain: &[u8], aad: &[u8]) -> Option<Vec<u8>> {
    use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).ok()?);
    let mut buf = plain.to_vec();
    key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(aad), &mut buf).ok()?;
    Some(buf)
}

// Inverse of `aead_seal`; None for a wrong key, any changed byte or a too-short input.
pub(crate) fn aead_open(key: &[u8; 32], nonce: &[u8], ct_and_tag: &[u8]) -> Option<Vec<u8>> {
    aead_open_aad(key, nonce, ct_and_tag, &[])
}

pub(crate) fn aead_open_aad(key: &[u8; 32], nonce: &[u8], ct_and_tag: &[u8], aad: &[u8]) -> Option<Vec<u8>> {
    use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
    let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).ok()?);
    let mut buf = ct_and_tag.to_vec();
    let n = key.open_in_place(nonce, Aad::from(aad), &mut buf).ok()?.len();
    buf.truncate(n);
    Some(buf)
}

pub(crate) fn backup_encrypt(plain: &[u8], password: Option<&str>) -> Result<Vec<u8>, String> {
    let body = deflate(plain)?;
    let mut out = Vec::with_capacity(body.len() + 64);
    out.extend_from_slice(BACKUP_MAGIC);
    let mut nonce = [0u8; 12];
    os_random(&mut nonce);
    let key_bytes: SecretKey = match password {
        Some(pw) => {
            out.push(3); // password + deflate
            let mut salt = [0u8; 16];
            os_random(&mut salt);
            let k = backup_derive_key(pw, &salt)?;
            out.extend_from_slice(&salt);
            k
        }
        None => {
            out.push(2); // fixed key + deflate
            SecretKey::new(BACKUP_FIXED_KEY)
        }
    };
    out.extend_from_slice(&nonce);
    let ct = aead_seal(&key_bytes, nonce, body.as_slice()).ok_or_else(|| "backup encryption failed".to_string())?;
    out.extend_from_slice(&ct);
    Ok(out)
}

// Ok(Some(json)) = decrypted; Ok(None) = not our format (caller tries plaintext JSON);
// Err("password-required") = a password-mode backup and no/failed key.
pub(crate) fn backup_decrypt(data: &[u8], password: Option<&str>) -> Result<Option<Vec<u8>>, String> {
    if data.len() < 5 || &data[0..4] != BACKUP_MAGIC {
        return Ok(None);
    }
    // 0/1 = uncompressed (pre-2.6.0 files), 2/3 = deflated payload.
    let packed = matches!(data[4], 2 | 3);
    let (key_bytes, rest): (SecretKey, &[u8]) = match data[4] {
        0 | 2 => (SecretKey::new(BACKUP_FIXED_KEY), &data[5..]),
        1 | 3 => {
            if data.len() < 21 {
                return Err("corrupt backup".to_string());
            }
            let pw = password.ok_or_else(|| "password-required".to_string())?;
            (backup_derive_key(pw, &data[5..21])?, &data[21..])
        }
        _ => return Err("unknown backup format".to_string()),
    };
    if rest.len() < 12 {
        return Err("corrupt backup".to_string());
    }
    let (nonce, ct) = rest.split_at(12);
    let body = aead_open(&key_bytes, nonce, ct).ok_or_else(|| {
        if matches!(data[4], 0 | 2) {
            // A fixed-key backup has no password to get wrong; asking for one would send the user after
            // something that cannot help.
            "corrupt backup".to_string()
        } else {
            "wrong password or corrupt backup".to_string()
        }
    })?;
    Ok(Some(if packed { inflate(&body)? } else { body }))
}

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

// One derived key for the whole running session, forgotten on quit (never written anywhere)
// and when the session lifetime since unlock ends (secretTimeoutMin, 15 minutes by default, 0 = only on quit). Every
// confidential entry shares it; "own salt, own verification value" is per feature, not per
// prompt.
pub(crate) struct SecretSession {
    pub(crate) key: SecretKey,
    pub(crate) unlocked_at: std::time::Instant,
}
pub(crate) static SECRET_SESSION: Mutex<Option<SecretSession>> = Mutex::new(None);

pub(crate) fn secret_timeout_min(settings: &Settings) -> u32 {
    ui_value(settings, "secretTimeoutMin") as u32
}

// None means locked: no session yet, or the session lifetime elapsed. A timeout of 0 means "until
// quit" and is never checked here.
pub(crate) fn secret_session_key(timeout_min: u32) -> Option<SecretKey> {
    let mut guard = SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(sess) = guard.as_ref() {
        if timeout_min > 0 && sess.unlocked_at.elapsed().as_secs() >= (timeout_min as u64) * 60 {
            *guard = None;
            return None;
        }
        return Some(sess.key.clone());
    }
    None
}

// Seconds until the session lifetime since unlock ends and locks the session again; None = never (timeout 0). Pure, so
// the arithmetic is testable without a clock.
pub(crate) fn secret_relock_in_secs(timeout_min: u32, elapsed_secs: u64) -> Option<u64> {
    (timeout_min > 0).then(|| (timeout_min as u64 * 60).saturating_sub(elapsed_secs))
}

#[derive(Serialize)]
pub(crate) struct SecretVaultStatus {
    pub(crate) configured: bool,
    pub(crate) unlocked: bool,
    // While unlocked with a timeout: how long until the key is dropped. The window schedules a
    // refetch for then, since the backend notices the expiry only when asked.
    pub(crate) remaining_secs: Option<u64>,
    // A recovery file was saved for this vault / the offer to save one was already shown.
    pub(crate) recovery: bool,
    pub(crate) recovery_offered: bool,
    // When the recovery file was last saved (seconds since the epoch); None when never recorded.
    pub(crate) recovery_at: Option<u64>,
}

#[tauri::command(async)]
pub(crate) fn secret_vault_status(state: State<Db>) -> SecretVaultStatus {
    let store = lock(&state);
    let configured = !store
        .settings
        .ui_texts
        .get(SECRET_SALT_KEY)
        .map(|s| s.is_empty())
        .unwrap_or(true);
    let timeout = secret_timeout_min(&store.settings);
    let unlocked = secret_session_key(timeout).is_some();
    let remaining_secs = if unlocked {
        let guard = SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().and_then(|s| secret_relock_in_secs(timeout, s.unlocked_at.elapsed().as_secs()))
    } else {
        None
    };
    let has_text = |k: &str| store.settings.ui_texts.get(k).map(|v| !v.is_empty()).unwrap_or(false);
    SecretVaultStatus {
        configured,
        unlocked,
        remaining_secs,
        recovery: has_text(SECRET_RECOVERY_KEY),
        recovery_offered: has_text(SECRET_RECOVERY_ASKED_KEY),
        recovery_at: store
            .settings
            .ui_texts
            .get(SECRET_RECOVERY_AT_KEY)
            .and_then(|v| v.parse().ok())
            .filter(|_| has_text(SECRET_RECOVERY_KEY)),
    }
}

// Verifies a password against the stored salt and verifier and returns the key.
pub(crate) fn secret_vault_verify(password: &str, salt_b64: &str, verify_b64: &str, kdf: u32) -> Result<SecretKey, String> {
    let salt = base64_decode(salt_b64);
    if salt.is_empty() {
        return Err("corrupt-vault".to_string());
    }
    let key = secret_derive_key(password, &salt, kdf)?;
    secret_decrypt(verify_b64, &key).map_err(|_| "wrong-password".to_string())?;
    Ok(key)
}

// First-time vault setup: stores the salt and verifier and reports whether they reached disk.
// Ok(false) means metadata already exists and nothing was touched (never replace an existing
// salt: it would orphan every ciphertext). On a failed save both slots return to what they
// held, so no unlocked state rests on a salt that is not durable.
#[cfg(test)]
pub(crate) fn secret_vault_first_setup(
    settings: &mut Settings,
    salt: &[u8],
    verify: String,
    kdf: u32,
    mut save: impl FnMut(&Settings) -> bool,
) -> Result<bool, String> {
    if settings.ui_texts.get(SECRET_SALT_KEY).map(|s| !s.is_empty()).unwrap_or(false) {
        return Ok(false);
    }
    let old_salt = settings.ui_texts.get(SECRET_SALT_KEY).cloned();
    let old_verify = settings.ui_texts.get(SECRET_VERIFY_KEY).cloned();
    let old_id = settings.ui_texts.get(SECRET_ID_KEY).cloned();
    let old_kdf = settings.ui_texts.get(SECRET_KDF_KEY).cloned();
    settings.ui_texts.insert(SECRET_SALT_KEY.to_string(), base64_encode(salt));
    settings.ui_texts.insert(SECRET_VERIFY_KEY.to_string(), verify);
    settings.ui_texts.insert(SECRET_ID_KEY.to_string(), new_vault_id());
    settings.ui_texts.insert(SECRET_KDF_KEY.to_string(), kdf.to_string());
    if !save(settings) {
        for (k, old) in [(SECRET_SALT_KEY, old_salt), (SECRET_VERIFY_KEY, old_verify), (SECRET_ID_KEY, old_id), (SECRET_KDF_KEY, old_kdf)] {
            match old {
                Some(v) => { settings.ui_texts.insert(k.to_string(), v); }
                None => { settings.ui_texts.remove(k); }
            }
        }
        return Err("save-failed".to_string());
    }
    Ok(true)
}

// First-time setup of a vault with a random data key: the password only wraps it. The password's
// own key proves the password (verifier) and opens the wrap, so changing or renewing the password
// never touches the data key's relation to the sealed fields, and the data key is never derived
// from anything a person chose. Ok(false) and nothing written when a vault exists already.
pub(crate) fn secret_vault_setup_random(
    settings: &mut Settings,
    salt: &[u8],
    data_key: &[u8; 32],
    kek: &[u8; 32],
    kdf: u32,
    save: impl FnOnce(&Settings) -> bool,
) -> Result<bool, String> {
    if settings.ui_texts.get(SECRET_SALT_KEY).is_some_and(|s| !s.is_empty()) {
        return Ok(false);
    }
    let id = new_vault_id();
    let rows = [
        (SECRET_SALT_KEY, base64_encode(salt)),
        (SECRET_VERIFY_KEY, secret_try_encrypt(SECRET_VERIFY_MARKER, kek)?),
        (SECRET_WRAP_KEY, key_wrap(data_key, kek, WRAP_ROLE_PASSWORD, &id)?),
        (SECRET_ID_KEY, id),
        (SECRET_KDF_KEY, kdf.to_string()),
    ];
    set_vault_rows(settings, &rows, save).map(|_| true)
}

// Puts `values` into the vault slots, runs `save`, and puts every slot back to what it held when
// the save fails: no unlocked state may rest on rows that never reached disk.
pub(crate) fn set_vault_rows(settings: &mut Settings, values: &[(&str, String)], save: impl FnOnce(&Settings) -> bool) -> Result<(), String> {
    let old: Vec<(&str, Option<String>)> = values.iter().map(|(k, _)| (*k, settings.ui_texts.get(*k).cloned())).collect();
    for (k, v) in values {
        settings.ui_texts.insert((*k).to_string(), v.clone());
    }
    if save(settings) {
        return Ok(());
    }
    for (k, prev) in old {
        match prev {
            Some(v) => { settings.ui_texts.insert(k.to_string(), v); }
            None => { settings.ui_texts.remove(k); }
        }
    }
    Err("save-failed".to_string())
}

// The vault rows as they are now, to put back when a later step fails.
pub(crate) type RowSnapshot = Vec<(&'static str, Option<String>)>;

pub(crate) fn vault_row_snapshot(settings: &Settings) -> RowSnapshot {
    SECRET_VAULT_KEYS.iter().map(|k| (*k, settings.ui_texts.get(*k).cloned())).collect()
}

// Puts a snapshot back and saves it; whether the saved state is the snapshot.
pub(crate) fn restore_vault_rows(settings: &mut Settings, snapshot: RowSnapshot, save: impl FnOnce(&Settings) -> bool) -> bool {
    for (k, v) in snapshot {
        match v {
            Some(v) => { settings.ui_texts.insert(k.to_string(), v); }
            None => { settings.ui_texts.remove(k); }
        }
    }
    save(settings)
}

// Replaces the vault's password: a new salt and verifier for the new password's key (derived with
// settings version `kdf`, which is recorded), and the unchanged data key wrapped under it. Every sealed field keeps reading with the same key, and
// the recovery wrap stays valid; the old password no longer verifies.
pub(crate) fn secret_vault_set_password(
    settings: &mut Settings,
    data_key: &[u8; 32],
    salt: &[u8],
    kek: &[u8; 32],
    kdf: u32,
    save: impl FnOnce(&Settings) -> bool,
) -> Result<(), String> {
    let verify = secret_try_encrypt(SECRET_VERIFY_MARKER, kek)?;
    let wrap = key_wrap(data_key, kek, WRAP_ROLE_PASSWORD, &vault_identity(settings).unwrap_or_default())?;
    // A vault from before identities gets its one now, from the salt it is about to lose.
    let mut rows = vec![
        (SECRET_SALT_KEY, base64_encode(salt)),
        (SECRET_VERIFY_KEY, verify),
        (SECRET_WRAP_KEY, wrap),
        (SECRET_KDF_KEY, kdf.to_string()),
    ];
    rows.extend(id_row_if_missing(settings));
    set_vault_rows(settings, &rows, save)
}

// Records a new recovery key for the vault: the data key sealed under it. An earlier recovery
// file no longer matches the wrap stored here; the data key itself is the same, so a copy of the
// vault made earlier still opens with that file (renewing the vault key is what ends that).
pub(crate) fn secret_recovery_store(
    settings: &mut Settings,
    data_key: &[u8; 32],
    recovery: &[u8; 32],
    save: impl FnOnce(&Settings) -> bool,
) -> Result<(), String> {
    let wrap = key_wrap(data_key, recovery, WRAP_ROLE_RECOVERY, &vault_identity(settings).unwrap_or_default())?;
    let mut rows = vec![
        (SECRET_RECOVERY_KEY, wrap),
        (SECRET_RECOVERY_ASKED_KEY, "1".to_string()),
        (SECRET_RECOVERY_AT_KEY, now_secs().to_string()),
    ];
    rows.extend(id_row_if_missing(settings));
    set_vault_rows(settings, &rows, save)
}

// The data key a recovery key opens. no-recovery: the vault has none stored; wrong-recovery: the
// key does not open this vault's wrap, which for a file of this vault means an earlier file.
pub(crate) fn secret_recovery_data_key(settings: &Settings, recovery: &[u8; 32]) -> Result<SecretKey, String> {
    let wrap = settings.ui_texts.get(SECRET_RECOVERY_KEY).filter(|w| !w.is_empty()).ok_or_else(|| "no-recovery".to_string())?;
    let id = vault_identity(settings).unwrap_or_default();
    key_unwrap(wrap, recovery, WRAP_ROLE_RECOVERY, &id).map(|u| u.key).ok_or_else(|| "wrong-recovery".to_string())
}

// Converts a copy of one prompt to the requested confidential state, every field encrypted
// or authenticated before anything is returned. None = already in that state. The live prompt
// is never touched here.
pub(crate) fn secret_convert_prompt(p: &Prompt, secret: bool, key: &[u8; 32]) -> Result<Option<Prompt>, String> {
    if secret == p.secret {
        return Ok(None);
    }
    let mut out = p.clone();
    if secret {
        out.text = secret_try_encrypt(&p.text, key)?;
        out.variants = p.variants.iter().map(|v| secret_try_encrypt(v, key)).collect::<Result<_, _>>()?;
        out.notes = seal_aux(&p.notes, key)?;
        out.caption = seal_aux(&p.caption, key)?;
        out.image_text = seal_aux(&p.image_text, key)?;
        out.secret = true;
    } else {
        let (text, variants) = reveal_secret_text(p, Some(key))?;
        out.text = text;
        out.variants = variants;
        out.notes = open_aux(&p.notes, key)?;
        out.caption = open_aux(&p.caption, key)?;
        out.image_text = open_aux(&p.image_text, key)?;
        out.secret = false;
    }
    Ok(Some(out))
}

// Swaps the converted prompt in, persists, and puts the original back when the save fails, so
// a failed conversion cannot ride along on a later save.
pub(crate) fn apply_prompt_secret(
    store: &mut Store,
    id: &str,
    secret: bool,
    key: &[u8; 32],
    save: impl FnOnce(&Store) -> bool,
) -> Result<(), String> {
    let Some(idx) = store.prompts.iter().position(|p| p.id == id) else {
        return Err("not-found".to_string());
    };
    let converted = secret_convert_prompt(&store.prompts[idx], secret, key)?;
    let original = converted.map(|new| std::mem::replace(&mut store.prompts[idx], new));
    if !save(store) {
        if let Some(orig) = original {
            store.prompts[idx] = orig;
        }
        return Err("save-failed".to_string());
    }
    Ok(())
}

// Earlier version rows of a prompt that turns confidential still hold its plain text (only the
// per-machine seal on top). Re-seals text and variants of every row with the vault key, in one
// transaction; a row that cannot be read is deleted rather than left readable. Returns the
// number of rows touched.
// The version name stays unsealed on purpose: like the prompt's own name it is what the tiles
// and the history list show. secure_delete zeroes the pages the plain rows leave behind; the
// setting belongs to this short-lived connection.
pub(crate) fn db_seal_versions(conn: &mut Connection, prompt_id: &str, key: &[u8; 32]) -> rusqlite::Result<usize> {
    conn.pragma_update(None, "secure_delete", "ON")?;
    let tx = conn.transaction()?;
    let rows: Vec<(i64, String, String)> = {
        let mut stmt = tx.prepare("SELECT id, text, variants FROM prompt_versions WHERE prompt_id = ?1")?;
        let mapped = stmt.query_map(params![prompt_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        mapped.flatten().collect()
    };
    let mut n = 0;
    for (id, text, variants) in rows {
        let plain = dec_str_strict(&text).zip(dec_str_strict(&variants));
        let Some((t, v)) = plain else {
            // Only a row that cannot be decoded at all is dropped.
            tx.execute("DELETE FROM prompt_versions WHERE id = ?1", params![id])?;
            n += 1;
            continue;
        };
        let sealed_text = secret_encrypt_if_plain(&t, key);
        let old_items = decode_variants(&v);
        let items: Vec<String> = old_items.iter().map(|x| secret_encrypt_if_plain(x, key)).collect();
        if sealed_text == t && items == old_items {
            continue; // already sealed: no rewrite
        }
        tx.execute(
            "UPDATE prompt_versions SET text = ?1, variants = ?2 WHERE id = ?3",
            params![enc_str(&sealed_text), enc_str(&encode_variants(&items)), id],
        )?;
        n += 1;
    }
    tx.commit()?;
    Ok(n)
}

// A prompt can turn confidential while no session is open (an import, a sync folder, an older
// build), leaving plain version rows behind. Every unlock re-checks all of them; sealing a row
// that is already sealed is a no-op, so this is safe to repeat. Returns the number of prompts
// whose rows were processed.
pub(crate) fn seal_confidential_versions(conn: &mut Connection, prompts: &[Prompt], key: &[u8; 32]) -> usize {
    let mut n = 0;
    for p in prompts.iter().filter(|p| p.secret) {
        match db_seal_versions(conn, &p.id, key) {
            Ok(rows) if rows > 0 => n += 1,
            Ok(_) => {}
            // Busy or a failed write says nothing about the rows: keep them and retry at the
            // next unlock. Rows that cannot be decoded are dropped one by one inside the seal.
            Err(e) => append_crash_log(&format!("could not seal version history of a confidential prompt: {e}")),
        }
    }
    n
}

// Argon2id takes a noticeable moment: run it on the blocking pool so an unlock never ties up an
// async worker other commands are waiting for. The password copy is wiped when the job ends.
pub(crate) async fn derive_off_thread<T, F>(password: &str, derive: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&str) -> Result<T, String> + Send + 'static,
{
    let pw = zeroize::Zeroizing::new(password.to_string());
    tauri::async_runtime::spawn_blocking(move || derive(&pw))
        .await
        .map_err(|e| e.to_string())?
}

// The timeout is otherwise only noticed when something asks for the key. This wakes up when the
// session is due and drops it then, so an app left alone does not keep the key in memory for hours.
fn schedule_session_expiry(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let timeout = secret_timeout_min(&lock(&app.state::<Db>()).settings);
            let remaining = {
                let guard = SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner());
                match guard.as_ref() {
                    Some(s) => secret_relock_in_secs(timeout, s.unlocked_at.elapsed().as_secs()),
                    None => return,
                }
            };
            let Some(secs) = remaining else { return };
            if secs == 0 {
                secret_session_key(timeout);
                return;
            }
            tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
        }
    });
}

// The first call (no salt stored yet) sets the password up as the vault's password; every
// later call verifies against the stored salt and marker. It cannot be changed short of
// turning secretPrompts off, a deliberate consequence of "forgetting it means total loss".
#[tauri::command]
pub(crate) async fn secret_vault_unlock(app: AppHandle, state: State<'_, Db>, password: String) -> Result<AppState, String> {
    let password = zeroize::Zeroizing::new(password);
    if password.is_empty() || password.len() > SECRET_PW_MAX {
        return Err("invalid-password".to_string());
    }
    // The meta and the fingerprint of the vault they belong to are read in one go.
    let read_meta = || {
        let store = lock(&state);
        (VaultMeta::from_settings(&store.settings), vault_fingerprint(&store.settings))
    };
    let (mut meta, mut expected) = read_meta();
    let mut fresh_key: Option<SecretKey> = None;
    if meta.salt.is_empty() {
        check_new_vault_password(&password)?;
        let mut salt = [0u8; 16];
        os_random(&mut salt);
        let kek = derive_off_thread(&password, move |pw| secret_derive_key(pw, &salt, KDF_CURRENT)).await?;
        let mut data_key = SecretKey::new([0u8; 32]);
        os_random(&mut data_key[..]);
        let created = {
            let mut store = lock(&state);
            let made = secret_vault_setup_random(&mut store.settings, &salt, &data_key, &kek, KDF_CURRENT, |s| save_settings(&app, s))?;
            made.then(|| vault_fingerprint(&store.settings))
        };
        if let Some(fingerprint) = created {
            fresh_key = Some(data_key);
            expected = fingerprint;
        } else {
            // Another call set the vault up first: verify against what it stored instead of replacing its
            // salt.
            (meta, expected) = read_meta();
        }
    }
    let key = match fresh_key {
        Some(k) => k,
        None => {
            let old_wrap = meta.wrap.clone();
            let opened = derive_off_thread(&password, move |pw| secret_vault_open(pw, &meta)).await?;
            // A wrap in the first format is written again in the current one, so it is bound to its
            // role and vault from now on. A failed save leaves it for the next unlock.
            if let Some(kek) = &opened.upgrade {
                let mut store = lock(&state);
                ensure_vault_unchanged(&store.settings, &expected)?;
                let _ = upgrade_password_wrap(&mut store.settings, &opened.key, kek, &old_wrap, |s| save_settings(&app, s));
                // The wrap row is part of the fingerprint and may just have changed.
                expected = vault_fingerprint(&store.settings);
            }
            opened.key
        }
    };
    complete_unlock(&app, &state, key, &expected)
}

// Starts the session with the data key and does what every unlock does: seals plain rows of
// confidential prompts and returns the state the window shows.
// `expected` is the vault the key was opened for; when an import, a restore or a folder switch
// replaced it meanwhile, no session starts (vault-changed): the key would sit over another vault's data.
fn complete_unlock(app: &AppHandle, state: &State<'_, Db>, key: SecretKey, expected: &VaultFingerprint) -> Result<AppState, String> {
    let mut store = lock(state);
    ensure_vault_unchanged(&store.settings, expected)?;
    *SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = Some(SecretSession {
        key: key.clone(),
        unlocked_at: std::time::Instant::now(),
    });
    schedule_session_expiry(app.clone());
    // A vault from before identities gets its one at the first unlock, from its current salt. A
    // failed save only leaves it to the next unlock: the same value is derived until then.
    if let Some(row) = id_row_if_missing(&store.settings) {
        let _ = set_vault_rows(&mut store.settings, &[row], |s| save_settings(app, s));
    }
    // Sealing rewrites (and drops undecodable) version rows: not in a folder another machine owns.
    if let Some(mut conn) = db_conn_write(app) {
        let all: Vec<Prompt> = store.prompts.iter().chain(store.trash.iter()).filter(|p| p.secret).cloned().collect();
        seal_confidential_versions(&mut conn, &all, &key);
    }
    // Notes, caption and picture text stored plain before they were sealed are sealed now. The
    // save is skipped when the store is write-blocked; reads accept both forms, so the next
    // unlock simply tries again.
    {
        let st = &mut *store;
        let a = seal_confidential_aux(&mut st.prompts, &key);
        let b = seal_confidential_aux(&mut st.trash, &key);
        if (a || b) && !save_prompts_and_trash(app, st) {
            append_crash_log("could not save sealed notes of confidential prompts");
        }
    }
    let secret_key = secret_session_key(secret_timeout_min(&store.settings));
    Ok(AppState {
        prompts: slim_prompts(&store.prompts, secret_key.as_deref()),
        settings: webview_settings(&store.settings),
    })
}

// Writes a fresh recovery key to a file the user picks and records the wrap of the data key
// under it. The key goes to the file only: it never reaches the window, a log or the settings,
// and the buffers holding it are wiped when this returns. Saving again replaces the key stored
// here, so an earlier file no longer opens this vault (older backups keep their own wrap). The
// row is recorded only once the file is on disk.
#[tauri::command]
pub(crate) async fn secret_recovery_save(app: AppHandle, state: State<'_, Db>, password: String) -> Result<(), String> {
    let password = zeroize::Zeroizing::new(password);
    if password.is_empty() || password.len() > SECRET_PW_MAX {
        return Err("wrong-password".to_string());
    }
    // One lock for everything the password check and the store step compare against: a password
    // reset between the two would otherwise let the old password through.
    let (key, meta, expected, before) = {
        let store = lock(&state);
        let Some(key) = secret_session_key(secret_timeout_min(&store.settings)) else {
            return Err("locked".to_string());
        };
        (key, VaultMeta::from_settings(&store.settings), vault_fingerprint(&store.settings), vault_row_snapshot(&store.settings))
    };
    let vault_id = meta.id.clone();
    // An unlocked app is not enough to mint a file that opens the vault for good: the vault
    // password is asked again, and it must open the very key this session holds.
    let session = key.clone();
    derive_off_thread(&password, move |pw| secret_reauth(pw, &meta, &session)).await?;
    let mut recovery = SecretKey::new([0u8; 32]);
    os_random(&mut recovery[..]);
    let bytes = recovery_file_bytes(&recovery, &vault_id);
    let dialog_app = app.clone();
    let file = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
            file_dialog(&dialog_app)
                .set_file_name(format!("{}-recovery-key.txt", brand::SLUG))
                .add_filter("Text", &["txt"])
                .save_file()
        })
        .flatten()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = file else {
        return Err("canceled".to_string());
    };
    commit_recovery_file(
        &path,
        &bytes,
        || {
            // The dialog may have stayed open while another window swapped the vault or ended
            // the session: the wrap is only stored for the vault and key this call started with.
            let mut store = lock(&state);
            let live = secret_session_key(secret_timeout_min(&store.settings));
            secret_recovery_store_checked(&mut store.settings, &expected, live.as_deref(), &key, &recovery, |s| save_settings(&app, s))
        },
        || {
            let mut store = lock(&state);
            restore_vault_rows(&mut store.settings, before, |s| save_settings(&app, s))
        },
    )
}

// Notes that the offer to save a recovery file was shown, so an existing vault is asked once.
#[tauri::command(async)]
pub(crate) fn secret_recovery_offered(app: AppHandle, state: State<Db>) -> Result<(), String> {
    let mut store = lock(&state);
    set_vault_rows(&mut store.settings, &[(SECRET_RECOVERY_ASKED_KEY, "1".to_string())], |s| save_settings(&app, s))
}

// Opens the vault with a recovery file and sets `new_password` as its password. The file is
// picked here, so its path and content never pass through the window. The old password no longer
// opens this vault; the data key, and with it every sealed field, is unchanged, so an older
// backup still opens with the password it was made with.
#[tauri::command]
pub(crate) async fn secret_recovery_unlock(app: AppHandle, state: State<'_, Db>, new_password: String) -> Result<AppState, String> {
    let new_password = zeroize::Zeroizing::new(new_password);
    if new_password.is_empty() || new_password.len() > SECRET_PW_MAX {
        return Err("invalid-password".to_string());
    }
    check_new_vault_password(&new_password)?;
    let dialog_app = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || file_dialog(&dialog_app).add_filter("Text", &["txt"]).pick_file()).flatten()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = picked else {
        return Err("canceled".to_string());
    };
    let raw = read_recovery_file(Path::new(&path))?;
    let file = recovery_from_file(&raw)?;
    drop(raw);
    let (data_key, expected) = {
        let store = lock(&state);
        (secret_recovery_open(&store.settings, &file)?, vault_fingerprint(&store.settings))
    };
    let recovery_key = file.key;
    let mut salt = [0u8; 16];
    os_random(&mut salt);
    let kek = derive_off_thread(&new_password, move |pw| secret_derive_key(pw, &salt, KDF_CURRENT)).await?;
    let after = {
        let mut store = lock(&state);
        let reset = PasswordReset { data_key: &data_key, recovery: &recovery_key, salt: &salt, kek: &kek, kdf: KDF_CURRENT };
        secret_recovery_reset(&mut store.settings, &expected, &reset, |s| save_settings(&app, s))?;
        vault_fingerprint(&store.settings)
    };
    drop(recovery_key);
    complete_unlock(&app, &state, data_key, &after)
}

// Turns one prompt's confidential flag on or off, encrypting or decrypting its text and every
// variant with the session key. Both directions need an unlocked session (turning it off
// needs the key to recover the plain text), so the `secret` flag never lies about what the
// text field holds.
#[tauri::command]
pub(crate) async fn set_prompt_secret(app: AppHandle, state: State<'_, Db>, id: String, secret: bool) -> Result<AppState, String> {
    // The key is read under the store lock: a renewal swaps keys and ends the session inside it,
    // so a key read before the lock could seal with the key that was just replaced.
    let mut store = lock(&state);
    let timeout = secret_timeout_min(&store.settings);
    let Some(key) = secret_session_key(timeout) else {
        return Err("locked".to_string());
    };
    apply_prompt_secret(&mut store, &id, secret, &key, |st| save_prompts(&app, st))?;
    if secret {
        // A draft written before the entry turned confidential holds its plain text.
        if let Some(mut conn) = db_conn(&app) {
            discard_editor_draft_if(&conn, |t| t == id);
            // Older versions of the entry hold its plain text as well.
            if let Err(e) = db_seal_versions(&mut conn, &id, &key) {
                append_crash_log(&format!("could not seal version history of a confidential prompt: {e}"));
                db_delete_versions(&conn, &id);
            }
        }
    }
    let secret_key = secret_session_key(timeout);
    Ok(AppState {
        prompts: slim_prompts(&store.prompts, secret_key.as_deref()),
        settings: webview_settings(&store.settings),
    })
}

// A backup password guards whole exports against offline guessing and is never shown again:
// it needs the minimum length and a matching repeat. An empty value clears the password.
pub(crate) fn check_backup_password(password: &str, confirm: &str) -> Result<(), String> {
    if password.is_empty() {
        return Ok(());
    }
    if password.len() > BACKUP_PW_MAX {
        return Err("password too long".to_string());
    }
    if password.chars().count() < PASSWORD_MIN_CHARS {
        return Err("password-too-short".to_string());
    }
    if password != confirm {
        return Err("password-mismatch".to_string());
    }
    Ok(())
}

// Store (DPAPI-sealed) or clear the optional backup password. Never returned in clear.
#[tauri::command]
pub(crate) async fn set_backup_password(app: AppHandle, state: State<'_, Db>, password: String, confirm: String) -> Result<(), String> {
    let password = zeroize::Zeroizing::new(password);
    let confirm = zeroize::Zeroizing::new(confirm);
    check_backup_password(&password, &confirm)?;
    {
        let mut store = lock(&state);
        let original = store.settings.ui_texts.get(BACKUP_PW_KEY).cloned();
        if password.is_empty() {
            store.settings.ui_texts.remove(BACKUP_PW_KEY);
        } else {
            store
                .settings
                .ui_texts
                .insert(BACKUP_PW_KEY.to_string(), enc_str(&password));
        }
        // A failed save must not report the new backup password as set: the
        // very next export would otherwise silently use the OLD (or no) password
        // while the UI believes it changed.
        if !save_settings(&app, &store.settings) {
            match original {
                Some(v) => { store.settings.ui_texts.insert(BACKUP_PW_KEY.to_string(), v); }
                None => { store.settings.ui_texts.remove(BACKUP_PW_KEY); }
            }
            return Err("save-failed".into());
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn has_backup_password(state: State<'_, Db>) -> Result<bool, String> {
    // Readable here, not merely present: a row sealed under another PC or Windows user stays in
    // the settings, and an export then seals with the shared key, so the warning must show.
    let store = lock(&state);
    Ok(stored_backup_password(&store).is_some())
}

// The clear backup password for this machine (sealed → dec_str), if one is set.
pub(crate) fn stored_backup_password(store: &Store) -> Option<String> {
    store
        .settings
        .ui_texts
        .get(BACKUP_PW_KEY)
        .map(|v| dec_str(v))
        .filter(|s| !s.is_empty())
}

#[tauri::command]
pub(crate) async fn export_all(app: AppHandle, state: State<'_, Db>) -> Result<usize, String> {
    let (json, count, password) = {
        let store = lock(&state);
        // The export itself takes the live block, so it is right either way: but
        // an export is also the moment the store on disk should agree with it.
        flush_settings(&app, &store.settings);
        let mut backup_settings = store.settings.clone();
        strip_remote_secrets(&mut backup_settings.ui_texts);
        backup_settings.state.clear();
        let backup = Backup {
            prompts: store.prompts.clone(),
            settings: backup_settings,
        };
        let json = serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())?;
        (json, store.prompts.len(), stored_backup_password(&store))
    };
    // Always encrypted: fixed key by default (restorable anywhere), user password if set.
    // The key derivation and the compression of the whole library run on a blocking worker.
    let blob = tauri::async_runtime::spawn_blocking(move || backup_encrypt(json.as_bytes(), password.as_deref()))
        .await
        .map_err(|e| e.to_string())??;
    // The save dialog is modal: it waits on a blocking thread, not on an async worker.
    let dialog_app = app.clone();
    let file = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
        file_dialog(&dialog_app)
            .set_file_name(format!("{}-backup.psb", brand::SLUG))
            .add_filter(format!("{} backup", brand::DISPLAY_NAME), &["psb", "json"])
            .save_file()
        })
        .flatten()
    })
    .await
    .map_err(|e| e.to_string())?;
    match file {
        Some(path) => {
            tauri::async_runtime::spawn_blocking(move || write_bytes_atomic_strict(&path, &blob).map_err(|e| e.to_string()))
                .await
                .map_err(|e| e.to_string())??;
            Ok(count)
        }
        None => Err("canceled".to_string()),
    }
}

// What a full import restored: the UI names the file in its confirmation.
#[derive(Serialize)]
pub(crate) struct ImportSummary {
    pub(crate) name: String,
    pub(crate) count: usize,
    // Prompt hotkeys the restore had to give up (unusable or already bound).
    pub(crate) dropped_hotkeys: usize,
    // The file carried its own (foreign-machine, undecryptable-here) backup
    // password, which was discarded in favour of this machine's own.
    pub(crate) backup_pw_dropped: bool,
    // Confidential entries in the trash were sealed with a vault key that the
    // imported prompt set replaced.
    pub(crate) vault_mismatch: bool,
    // Links to files on other machines that the restore cut from the prompts.
    pub(crate) network_links_removed: usize,
}

#[tauri::command]
pub(crate) async fn pick_backup_file(app: AppHandle) -> Option<String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
        file_dialog(&app)
            .add_filter(format!("{} backup", brand::DISPLAY_NAME), &["psb", "json"])
            .pick_file()
        })
        .flatten()
    })
    .await
    .ok()
    .flatten()?;
    // The pick is the consent to read this file: import_all spends it, so a path the page
    // made up (a UNC spelling would make Windows authenticate to a foreign host) is refused.
    grant_picked_dir(&picked, BACKUP_IMPORT_GRANT);
    Some(picked.display().to_string())
}

pub(crate) const BACKUP_IMPORT_GRANT: &str = "backupImportFile";

// A password error leaves the file picked: the page asks again and calls import_all with the
// same path, so the grant is handed back only for that case.
pub(crate) fn keeps_backup_grant(err: &str) -> bool {
    err.to_lowercase().contains("password")
}

// Settings-only export/import: a plain, unencrypted JSON of just the expert-menu
// state: never prompts, never hotkey bindings, the same "settings vs data"
// split the app's own prompt-library export already draws. Deliberately a
// separate, smaller pair of commands rather than export_all/import_all's
// "settings" scope, which carries the WHOLE Settings struct (window
// geometry, the hotkey, ...).
pub(crate) const MAX_SETTINGS_IMPORT_BYTES: u64 = 2 * 1024 * 1024;

#[derive(serde::Serialize, serde::Deserialize, Default)]
pub(crate) struct SettingsOnlyExport {
    #[serde(default)]
    pub(crate) ui_flags: HashMap<String, bool>,
    #[serde(default)]
    pub(crate) ui_values: HashMap<String, f64>,
    #[serde(default)]
    pub(crate) ui_texts: HashMap<String, String>,
}

// The settings-only export copy. Everything an import would skip is left out
// of the file too: the receiver's password hash and certificate, the sealed
// backup password, network and machine switches. The vault's salt and
// verifier stay out too: the verifier is a ciphertext of a known marker, so a shared file
// would hand out an offline password-guessing oracle.
pub(crate) fn settings_only_payload(settings: &Settings) -> SettingsOnlyExport {
    let mut payload = SettingsOnlyExport {
        ui_flags: settings.ui_flags.clone(),
        ui_values: settings.ui_values.clone(),
        ui_texts: settings.ui_texts.clone(),
    };
    payload.ui_flags.retain(|k, _| !is_import_denied_flag(k));
    payload.ui_values.retain(|k, _| !is_import_denied_value(k));
    payload.ui_texts.retain(|k, _| !is_machine_text_key(k) && !is_vault_key(k));
    payload
}

#[tauri::command]
pub(crate) async fn export_settings_only(app: AppHandle, state: State<'_, Db>) -> Result<String, String> {
    let payload = settings_only_payload(&lock(&state).settings);
    let json = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    let dialog_app = app.clone();
    let file = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
        file_dialog(&dialog_app)
            .set_file_name(format!("{}-settings.json", brand::SLUG))
            .add_filter("JSON", &["json"])
            .save_file()
        })
        .flatten()
    })
    .await
    .map_err(|e| e.to_string())?;
    match file {
        Some(path) => {
            write_bytes_atomic_strict(&path, json.as_bytes()).map_err(|e| e.to_string())?;
            Ok(path.display().to_string())
        }
        None => Err("canceled".to_string()),
    }
}

#[tauri::command]
pub(crate) async fn pick_settings_import_file(app: AppHandle) -> Option<String> {
    let picked = tauri::async_runtime::spawn_blocking(move || crate::floating::on_dialog_thread(move || file_dialog(&app).add_filter("JSON", &["json"]).pick_file()).flatten())
        .await
        .ok()
        .flatten()?;
    // The pick is the consent to read this file: the preview and the apply step spend it.
    grant_picked_dir(&picked, SETTINGS_IMPORT_GRANT);
    Some(picked.display().to_string())
}

pub(crate) const SETTINGS_IMPORT_GRANT: &str = "settingsImportFile";

// Spends the pick grant for the settings file the page names, so a path the renderer made up
// never reaches the file system. `keep` records the grant again for the apply step that
// follows the preview.
pub(crate) fn take_settings_import_grant(path: &Path, keep: bool) -> Result<(), String> {
    if !consume_granted_dir(path, SETTINGS_IMPORT_GRANT) {
        return Err("bad-file".to_string());
    }
    if keep {
        grant_picked_dir(path, SETTINGS_IMPORT_GRANT);
    }
    Ok(())
}

// A plain .json backup may have been re-saved by an editor that adds a byte-order mark.
pub(crate) fn legacy_backup_text(raw: Vec<u8>) -> Result<String, String> {
    let text = String::from_utf8(raw).map_err(|_| format!("not a {} backup", brand::DISPLAY_NAME))?;
    Ok(strip_bom(&text).to_string())
}

pub(crate) fn parse_settings_only(raw: &[u8]) -> Result<SettingsOnlyExport, String> {
    let text = strip_bom(std::str::from_utf8(raw).map_err(|_| "bad-file".to_string())?);
    // A wholly empty or non-object file (no ui_flags/ui_values/ui_texts key at
    // all) is rejected too: this ONLY accepts a file this same export produced,
    // never an unrelated JSON document that would otherwise silently parse into
    // three empty maps and "successfully" change nothing.
    let value: serde_json::Value = serde_json::from_str(text).map_err(|_| "bad-file".to_string())?;
    if !value.is_object()
        || !(value.get("ui_flags").is_some() || value.get("ui_values").is_some() || value.get("ui_texts").is_some())
    {
        return Err("bad-file".to_string());
    }
    serde_json::from_value(value).map_err(|_| "bad-file".to_string())
}

// Counts how many of the file's own rows would actually change against the
// live store, without writing anything: what the import preview shows before
// the user confirms.
pub(crate) fn settings_import_diff(current: &Settings, incoming: &SettingsOnlyExport) -> (usize, usize) {
    let mut changed = 0;
    let total = incoming.ui_flags.len() + incoming.ui_values.len() + incoming.ui_texts.len();
    for (k, v) in &incoming.ui_flags {
        if current.ui_flags.get(k) != Some(v) {
            changed += 1;
        }
    }
    for (k, v) in &incoming.ui_values {
        if ui_value_stored(current, k).as_ref() != Some(v) {
            changed += 1;
        }
    }
    for (k, v) in &incoming.ui_texts {
        if current.ui_texts.get(k) != Some(v) {
            changed += 1;
        }
    }
    (changed, total)
}

// Settings no imported file may set, whether a settings-only file or a whole
// backup: network exposure, credentials and the machine's own integrations. A
// file is untrusted (it can be a hostile one the user was talked into picking),
// and each of these has its own dedicated command with its own validation, so
// the value this machine already has is the one that stays. The receiver's
// password hash and certificate values come in through the same helper the
// generic setters use; every other `remote*` row is covered by the prefix, so
// a receiver setting added later is denied without touching this list.
pub(crate) const IMPORT_DENIED_FLAGS: [&str; 10] = [
    "clipWatcher",
    "remoteApi",
    "remoteNetworkFilter",
    "urlScheme",
    "urlSchemeOpenAllowed",
    "urlSchemeCopyAllowed",
    "demoMode",
    "allowMultipleInstances",
    "promptSync",
    // Consent switch: a file never grants the online speech consent.
    "voiceOnlineOk",
];

pub(crate) fn is_import_denied_flag(key: &str) -> bool {
    key.starts_with("remote") || IMPORT_DENIED_FLAGS.contains(&key) || is_state_flag_key(key)
}

pub(crate) fn is_import_denied_value(key: &str) -> bool {
    key.starts_with("remote")
}

// Text rows that belong to this machine: the receiver's password hash,
// allowed ranges and certificate, the sealed backup password and the folder
// authority keys (see PROTECTED_FOLDER_KEYS), plus the remembered app state (STATE_TEXT_KEYS),
// which only set_state writes.
pub(crate) fn is_machine_text_key(key: &str) -> bool {
    is_remote_secret_key(key) || key.starts_with("remote") || is_protected_folder_key(key) || key == BACKUP_PW_KEY || is_state_text_key(key)
}

// The confidential-prompt vault's salt and verifier. Not secrets, but the
// prompts on this machine are sealed with a key derived from THIS salt, so a
// foreign one would make every confidential prompt unreadable.
pub(crate) fn is_vault_key(key: &str) -> bool {
    SECRET_VAULT_KEYS.contains(&key)
}

// Copies the whole vault set of `from` (salt, verifier, password wrap, recovery wrap, offer
// marker) into `to`, overwriting what `to` has: the rows only work together, so a row `from`
// lacks is removed from `to` instead of being left from another vault. A `from` without a
// salt or verifier leaves `to` untouched.
pub(crate) fn carry_vault_keys(from: &Settings, to: &mut Settings) {
    if !has_vault_keys(from) {
        return;
    }
    for key in SECRET_VAULT_KEYS {
        match from.ui_texts.get(key) {
            Some(v) => { to.ui_texts.insert(key.to_string(), v.clone()); }
            None => { to.ui_texts.remove(key); }
        }
    }
}

pub(crate) fn clear_vault_keys(settings: &mut Settings) {
    for key in SECRET_VAULT_KEYS {
        settings.ui_texts.remove(key);
    }
}

pub(crate) fn has_vault_keys(settings: &Settings) -> bool {
    settings.ui_texts.contains_key(SECRET_SALT_KEY) || settings.ui_texts.contains_key(SECRET_VERIFY_KEY)
}

pub(crate) fn vault_keys_differ(a: &Settings, b: &Settings) -> bool {
    SECRET_VAULT_KEYS.iter().any(|k| a.ui_texts.get(*k) != b.ui_texts.get(*k))
}

// The session key belongs to the vault it was derived for: whenever another store replaces the
// settings with those of a different vault, the key must not outlive the swap. Rows of the same
// vault (an older or newer password) keep it, since the data key does not change with them.
pub(crate) fn end_session_if_vault_changed(old: &Settings, new: &Settings) {
    if vault_identity(old) != vault_identity(new) {
        *SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

// Removes every denied row from a settings block that came from a file.
pub(crate) fn drop_machine_rows(incoming: &mut Settings) {
    incoming.ui_flags.retain(|k, _| !is_import_denied_flag(k));
    incoming.ui_values.retain(|k, _| !is_import_denied_value(k));
    incoming.ui_texts.retain(|k, _| !is_machine_text_key(k));
    // The remembered app state stays this machine's own.
    incoming.state.clear();
    // A settings block from another machine never carries its update consent.
    incoming.update_consent = UpdateConsent::Unasked;
}

// After a whole Settings block was replaced by an imported one: every denied
// row goes back to what `local` had (or stays absent), plus the autostart
// registration flag. Hotkeys, themes and layouts do come along.
pub(crate) fn keep_machine_settings(local: &Settings, incoming: &mut Settings) {
    drop_machine_rows(incoming);
    for (k, v) in &local.ui_flags {
        if is_import_denied_flag(k) {
            incoming.ui_flags.insert(k.clone(), *v);
        }
    }
    for (k, v) in &local.ui_values {
        if is_import_denied_value(k) {
            incoming.ui_values.insert(k.clone(), *v);
        }
    }
    for (k, v) in &local.ui_texts {
        if is_machine_text_key(k) {
            incoming.ui_texts.insert(k.clone(), v.clone());
        }
    }
    incoming.state.clone_from(&local.state);
    // Machine-level behaviour that is not an expert row: the registry autostart
    // entry and the update choices made on this computer.
    incoming.autostart = local.autostart;
    incoming.auto_update = local.auto_update;
    incoming.update_consent = local.update_consent;
    incoming.skipped_versions = local.skipped_versions.clone();
    // Which attachment paths this machine does not trust follows the machine, not the file.
    incoming.untrusted_paths.clone_from(&local.untrusted_paths);
}

// Drops every denied row from an incoming settings file and returns how many
// the user would have expected to be applied. Called on every incoming file
// before it is diffed or applied, so preview and apply always agree on what
// would change. The vault rows are dropped too but not counted: they are never
// something the user chose.
pub(crate) fn strip_denied_import_keys(incoming: &mut SettingsOnlyExport) -> usize {
    let count = |i: &SettingsOnlyExport| i.ui_flags.len() + i.ui_values.len() + i.ui_texts.len();
    incoming.ui_texts.retain(|k, _| !is_vault_key(k));
    let before = count(incoming);
    incoming.ui_flags.retain(|k, _| !is_import_denied_flag(k));
    incoming.ui_values.retain(|k, _| !is_import_denied_value(k));
    incoming.ui_texts.retain(|k, _| !is_machine_text_key(k));
    before - count(incoming)
}

#[tauri::command]
pub(crate) async fn preview_settings_import(state: State<'_, Db>, path: String) -> Result<(usize, usize, usize), String> {
    take_settings_import_grant(Path::new(&path), true)?;
    let raw = read_file_capped(&PathBuf::from(path), MAX_SETTINGS_IMPORT_BYTES)?;
    let mut incoming = parse_settings_only(&raw)?;
    let skipped = strip_denied_import_keys(&mut incoming);
    let store = lock(&state);
    let (changed, total) = settings_import_diff(&store.settings, &incoming);
    Ok((changed, total, skipped))
}

// Merges the file's rows into `settings` and persists through `persist`. A
// failed save puts the previous settings back and reports save-failed, so a
// settings block that is not on disk is never left active.
pub(crate) fn merge_settings_only(
    settings: &mut Settings,
    incoming: SettingsOnlyExport,
    persist: impl FnOnce(&Settings) -> bool,
) -> Result<usize, String> {
    let (changed, _) = settings_import_diff(settings, &incoming);
    let original = settings.clone();
    // Merge, not replace: a row this file never mentions (e.g. a newer
    // setting an older export predates) is left exactly as it is.
    for (k, v) in incoming.ui_flags {
        settings.ui_flags.insert(k, v);
    }
    for (k, v) in incoming.ui_values {
        settings.ui_values.insert(k, v);
    }
    for (k, v) in incoming.ui_texts {
        settings.ui_texts.insert(k, v);
    }
    clamp_ui_values(&mut settings.ui_values);
    // The prompts stay, so their vault keys stay.
    carry_vault_keys(&original, settings);
    if !persist(settings) {
        *settings = original;
        return Err("save-failed".to_string());
    }
    Ok(changed)
}

// What every import re-applies without a restart, for the settings that just
// landed: theme, screenshot exclusion, global hotkeys, tray, the pill windows
// and the error log's size cap.
pub(crate) fn refresh_after_import(app: &AppHandle, settings: &Settings) {
    push_theme(app, settings);
    apply_capture_exclusion_all(app, capture_excluded(settings));
    // A running key capture must not outlive an import that switched the overlay off.
    #[cfg(windows)]
    keylog::flag_changed(keylog::enabled(&settings.ui_flags));
    rearm_hotkeys(app);
    apply_tray_menu(app);
    sync_float_windows(app);
    notify_float_settings(app);
}

#[tauri::command]
pub(crate) async fn apply_settings_import(app: AppHandle, state: State<'_, Db>, path: String) -> Result<usize, String> {
    take_settings_import_grant(Path::new(&path), false)?;
    let raw = read_file_capped(&PathBuf::from(path), MAX_SETTINGS_IMPORT_BYTES)?;
    let mut incoming = parse_settings_only(&raw)?;
    strip_denied_import_keys(&mut incoming);
    let (changed, settings) = {
        let mut store = lock(&state);
        let ocr_was_on = ocr_index_flag_on(&store);
        let changed = merge_settings_only(&mut store.settings, incoming, |s| save_settings(&app, s))?;
        if clear_ocr_text_if_switched_off(ocr_was_on, &mut store) {
            write_ocr_wipe(&app, &store, "settings import");
        }
        (changed, store.settings.clone())
    };
    refresh_after_import(&app, &settings);
    Ok(changed)
}

// Pure scope-branching core of import_all: split out so it is unit-testable
// without an AppHandle/State (the async command below owns the save/rollback/
// AppHandle-dependent side of the contract). Returns (prompt count, dropped
// hotkeys, whether the backup's own backup-password was dropped in favour of
// this machine's).
pub(crate) fn apply_import(store: &mut Store, backup: Backup, want_data: bool, want_settings: bool, roots: &[PathBuf]) -> (usize, usize, bool) {
    // What this machine trusted before the file was applied: the restored attachment paths are
    // judged against it, since a backup (also one sealed with the public fixed key) can name any path.
    let pre_import = crate::asset_scope::trusted_stored_keys(store);
    if want_data {
        store.prompts = backup.prompts;
        // A backup written by hand could miss ids; keep every prompt addressable.
        for p in store.prompts.iter_mut() {
            if p.id.is_empty() {
                p.id = gen_id();
            }
            clear_network_paths(p);
        }
        migrate_prompts(&mut store.prompts);
        // A prompt the import brings back must not also sit in the trash: restoring that entry or
        // deleting the prompt again would put a second one with the same id into a list, and every
        // save after that is refused.
        let live: std::collections::HashSet<&str> = store.prompts.iter().map(|p| p.id.as_str()).collect();
        store.trash.retain(|t| !live.contains(t.id.as_str()));
        store.prompts_locked = false; // a full import supersedes any decrypt lock
        // Deliberately NOT forget_written_rows() here: write_rows matches an
        // imported row against the disk by (id, content hash), never by trusting
        // `written` alone, so a reused id with different content is still
        // rewritten correctly. But write_rows ALSO only deletes a row that has
        // disappeared from the new set when THIS process already knew about it
        // (present in `written`): clearing the map here would silently make
        // every pre-import prompt un-deletable, since a wholesale replacement
        // with a smaller set would leave every old row orphaned on disk, back
        // after the next restart. The prompts this process already loaded are
        // exactly the ones `written` must keep so their removal still lands.
    }
    // The imported backupPw is DPAPI-sealed on a DIFFERENT machine: it
    // decrypts to "" here, and a following export_all would then silently write
    // UNPROTECTED with the fixed key, with nothing telling the user their
    // password stopped applying. Keep THIS machine's own password across the
    // import instead (reset_settings already does the identical rescue for the
    // identical reason). Only meaningful once settings are actually touched.
    let backup_pw_dropped = want_settings && backup.settings.ui_texts.contains_key(BACKUP_PW_KEY);
    // Vault keys follow the prompt set: confidential prompts are sealed with a
    // key derived from the salt that was in the settings they were saved with.
    let mut backup_vault = Settings::default();
    carry_vault_keys(&backup.settings, &mut backup_vault);
    let mut local_vault = Settings::default();
    carry_vault_keys(&store.settings, &mut local_vault);
    if want_settings {
        // A full backup can come from another machine, or be a hostile file the
        // user was talked into restoring: network exposure, credentials, folder
        // authority and OS registrations (see IMPORT_DENIED_FLAGS) stay as this
        // machine has them.
        let local = std::mem::replace(&mut store.settings, backup.settings);
        // migrate() fills defaults and guarantees at least one view: without it a
        // hand-edited backup with "views": [] makes active_view_mut index [0] panic
        // on the next mutation (and poisons the Db mutex).
        store.settings.migrate();
        keep_machine_settings(&local, &mut store.settings);
        // The backup's own vault keys belong to its own prompts: they travel
        // with them, unless it is the same vault as this machine's (an older state of its
        // password: the current rows keep working), and a backup without any keeps the local
        // ones. With the current prompts staying, the local ones stay whatever the file says.
        if want_data {
            vault_rows_for_restore(&local_vault, &backup_vault, &mut store.settings);
        } else {
            clear_vault_keys(&mut store.settings);
            carry_vault_keys(&local, &mut store.settings);
        }
        load_pick_history(&store.settings); // restore brings its own history mirror
    }
    if want_data && !want_settings {
        vault_rows_for_restore(&local_vault, &backup_vault, &mut store.settings);
    }
    // A colliding or unusable accelerator must not fail the restore: drop
    // it and let the summary say so. Runs regardless of scope: an imported
    // app-level hotkey can collide with untouched prompts, and imported prompts
    // can collide with an untouched app-level hotkey.
    let app_hotkey = store.settings.hotkey.clone();
    let reserved = reserved_hotkeys(&store.settings);
    let reserved: Vec<&str> = reserved.iter().map(String::as_str).collect();
    let dropped = drop_colliding_hotkeys(&app_hotkey, &reserved, &mut store.prompts);
    // Folders index into prompts, so only re-normalize when prompts actually
    // changed: a settings-only import must not touch the current grid.
    if want_data {
        store.normalize_folders();
        let ids: Vec<String> = store.prompts.iter().map(|p| p.id.clone()).collect();
        crate::asset_scope::distrust_foreign_paths(store, &ids, &pre_import, roots);
    }
    (store.prompts.len(), dropped, backup_pw_dropped)
}

// Applies an import to the in-memory store and persists it through `persist`,
// which gets the store and whether the prompt rows and the settings row have
// to be written. A failed write puts the ENTIRE previous state back (prompts,
// settings and both lock flags), so memory never holds an import the disk does
// not, and the caller reports a failure only for an import that is not active.
pub(crate) fn run_import(
    store: &mut Store,
    backup: Backup,
    want_data: bool,
    want_settings: bool,
    roots: &[PathBuf],
    persist: impl FnOnce(&Store, bool, bool) -> bool,
) -> Result<(usize, usize, bool, bool), String> {
    let original_prompts = store.prompts.clone();
    let original_settings = store.settings.clone();
    let original_prompts_locked = store.prompts_locked;
    let original_trash = store.trash.clone();
    let original_settings_locked = SETTINGS_LOCKED.load(Ordering::Relaxed);
    let ocr_was_on = ocr_index_flag_on(store);
    let (count, dropped, backup_pw_dropped) = apply_import(store, backup, want_data, want_settings, roots);
    // Imported settings may switch the picture-text index off while the prompts
    // (and the trash) still carry its text.
    let ocr_cleared = want_settings && clear_ocr_text_if_switched_off(ocr_was_on, store);
    // The trash is not part of an import: confidential entries in it stay sealed
    // with the key that was in use, which a replaced vault no longer matches.
    let vault_mismatch = want_data && store.trash.iter().any(|p| p.secret) && vault_identity(&original_settings) != vault_identity(&store.settings);
    if want_settings {
        SETTINGS_LOCKED.store(false, Ordering::Relaxed); // a full settings import supersedes any corrupt-row lock
    }
    // Colliding accelerators are dropped from the prompts whatever the scope, so
    // a settings-only import that dropped one has changed prompt rows too.
    let write_prompts = want_data || dropped > 0 || ocr_cleared;
    // A data-only import still carries the backup's vault salt and verifier into the
    // settings (the imported confidential prompts are sealed with them): leaving them
    // out of the write would restart with the old keys against the new prompts.
    let write_settings = want_settings
        || vault_keys_differ(&original_settings, &store.settings)
        || store.settings.untrusted_paths != original_settings.untrusted_paths;
    if !persist(store, write_prompts, write_settings) {
        store.prompts = original_prompts;
        store.trash = original_trash;
        store.settings = original_settings;
        store.prompts_locked = original_prompts_locked;
        SETTINGS_LOCKED.store(original_settings_locked, Ordering::Relaxed);
        mirror_minimize_to_tray(&store.settings);
        load_pick_history(&store.settings); // the import replaced the colour-history mirror too
        // Put back a set the disk was never told about, so nothing may be
        // skipped as "already written" on the next save either.
        store.forget_written_rows();
        return Err("save-failed".into());
    }
    // An import replaces the settings without going through the settings writer,
    // so the window-close handler's copy of the tray setting is refreshed here.
    if want_settings {
        mirror_minimize_to_tray(&store.settings);
    }
    // The session key belongs to the salt it was derived from: once the import
    // installed another salt, the old key would decrypt nothing and would seal
    // new confidential prompts against a verifier that no longer matches.
    end_session_if_vault_changed(&original_settings, &store.settings);
    Ok((count, dropped, backup_pw_dropped, vault_mismatch))
}

// Writes the halves an import touched in one database transaction. No JSON
// fallback: that file pair cannot be replaced atomically, so an import that
// cannot reach the database fails and changes nothing.
// `replace_prompts` makes the prompts write a wholesale replacement: every row the
// table holds is treated as known, so rows this process could not read (the ones that
// locked the store) go too instead of surviving next to the imported set.
// The trash rows go in the same transaction as the prompt rows: an import takes back trash
// entries that return as live prompts, and the two tables must never both hold one id.
#[cfg(test)]
pub(crate) fn db_write_import(
    conn: &mut Connection, store: &Store, prompts: &[Prompt], trash: &[Prompt], write_prompts: bool, write_settings: bool, replace_prompts: bool,
) -> rusqlite::Result<()> {
    db_write_import_with(conn, store, prompts, trash, (write_prompts, write_settings, replace_prompts), |_| Ok(()))
}

// `extra` runs inside the same transaction as the prompt rows (so it commits with them or not at
// all); it only runs when the prompts are written. `what` = (write_prompts, write_settings,
// replace_prompts).
pub(crate) fn db_write_import_with(
    conn: &mut Connection,
    store: &Store,
    prompts: &[Prompt],
    trash: &[Prompt],
    what: (bool, bool, bool),
    extra: impl FnOnce(&rusqlite::Transaction<'_>) -> rusqlite::Result<()>,
) -> rusqlite::Result<()> {
    let (write_prompts, write_settings, replace_prompts) = what;
    // Worked on as a copy and adopted only after the write succeeded, so a failed
    // import never leaves the map claiming rows this process never loaded.
    let mut written = store.written.borrow().clone();
    if replace_prompts && write_prompts {
        claim_present_rows(conn, "prompts", &mut written)?;
    }
    if write_prompts {
        let tx = conn.transaction()?;
        claim_prompts_if_pending(&tx, &mut written)?;
        extra(&tx)?;
        let fresh_prompts = write_rows(&tx, "prompts", prompts, &written)?;
        let fresh_trash = write_rows(&tx, "trash", trash, &written)?;
        if write_settings {
            db_write_settings(&tx, &store.settings)?;
        }
        tx.commit()?;
        adopt_written_rows(&mut written, "prompts", fresh_prompts);
        adopt_written_rows(&mut written, "trash", fresh_trash);
        written.remove(CLAIM_PROMPTS_KEY);
    } else if write_settings {
        db_write_settings(conn, &store.settings)?;
    }
    *store.written.borrow_mut() = written;
    Ok(())
}

pub(crate) fn save_import(app: &AppHandle, store: &Store, write_prompts: bool, write_settings: bool, replace_prompts: bool) -> bool {
    save_import_with(app, store, (write_prompts, write_settings, replace_prompts), |_| Ok(()))
}

// `save_import` with a step that joins the prompt-rows transaction (see `db_write_import_with`).
pub(crate) fn save_import_with(
    app: &AppHandle,
    store: &Store,
    what: (bool, bool, bool),
    extra: impl FnOnce(&rusqlite::Transaction<'_>) -> rusqlite::Result<()>,
) -> bool {
    let (write_prompts, write_settings, _) = what;
    if data_dir_write_blocked(app) || (store.prompts_locked && write_prompts) {
        return false;
    }
    if write_settings && SETTINGS_LOCKED.load(Ordering::Relaxed) {
        return false;
    }
    let _writing = write_settings.then(settings_write_lock);
    let dir = data_dir(app);
    let demo = data_dir_is_demo(app, &dir);
    let prompts = strip_data_dir_prefix(&dir, demo, &store.prompts);
    let trash = strip_data_dir_prefix(&dir, demo, &store.trash);
    let Some(mut conn) = db_conn(app) else {
        append_crash_log("persist failed: the import could not open the database");
        return false;
    };
    if db_write_import_with(&mut conn, store, &prompts, &trash, what, extra).is_err() {
        append_crash_log("persist failed: the import could not be written to the database");
        return false;
    }
    if write_prompts {
        drop_stale_fallback(&dir, "prompts.json");
    }
    if write_settings {
        drop_stale_fallback(&dir, "settings.json");
        SETTINGS_DELAY.discard();
        if SETTINGS_WRITE_FAILED.swap(false, Ordering::Relaxed) {
            let _ = app.emit("settings-write-recovered", ());
        }
    }
    if write_prompts {
        spawn_sync_write_all(app, store); // Prompt-folders-as-Markdown, only once the rows are committed
    }
    true
}

// The file is picked separately so a wrong password can be retried on the SAME
// file instead of sending the user back through the picker.
#[tauri::command]
pub(crate) async fn import_all(
    app: AppHandle,
    state: State<'_, Db>,
    path: String,
    password: Option<String>,
    // "all" (default) | "data" | "settings": same three values and the same
    // restore_selective-style "only touch/roll back what that scope owns" contract
    // as restore_backup, just applied to a file import instead of a stored snapshot.
    scope: String,
) -> Result<ImportSummary, String> {
    // An import replaces the store wholesale and rolls the whole thing back if a
    // write fails, so the disk has to hold the exact state it is replacing first:
    // otherwise a rollback lands on a store missing the last collected counters.
    valid_scope(&scope)?;
    flush_settings_now(&app);
    let path = PathBuf::from(path);
    if !consume_granted_dir(&path, BACKUP_IMPORT_GRANT) {
        return Err("backup-not-picked".to_string());
    }
    // Try the caller-supplied password first, else the one stored for this machine. Resolved
    // here: the store lock never moves into the worker below.
    let pw = password.filter(|p| !p.is_empty()).or_else(|| {
        let store = lock(&state);
        stored_backup_password(&store)
    });
    // Reading the file and the password key derivation plus inflate run on a blocking worker.
    // Encrypted (PSB1) or a legacy plaintext .json backup.
    let read_path = path.clone();
    let (raw, decrypted) = tauri::async_runtime::spawn_blocking(move || {
        let raw = read_file_capped(&read_path, MAX_IMPORT_BYTES)?;
        let decrypted = backup_decrypt(&raw, pw.as_deref());
        Ok::<_, String>((raw, decrypted))
    })
    .await
    .map_err(|e| e.to_string())??;
    let decrypted = decrypted.inspect_err(|e| {
        if keeps_backup_grant(e) {
            grant_picked_dir(&path, BACKUP_IMPORT_GRANT);
        }
    })?;
    let content = match decrypted {
        Some(plain) => String::from_utf8(plain).map_err(|_| "corrupt backup".to_string())?,
        None => legacy_backup_text(raw)?,
    };
    let backup: Backup =
        serde_json::from_str(&content).map_err(|_| format!("not a {} backup", brand::DISPLAY_NAME))?;
    let want_data = scope != "settings";
    let want_settings = scope != "data";
    let network_links_removed = if want_data { count_network_links(&backup.prompts) } else { 0 };

    let (settings, count, dropped_hotkeys, backup_pw_dropped, vault_mismatch) = {
        let mut store = lock(&state);
        let ocr_was_on = ocr_index_flag_on(&store);
        // An import that overrides the decrypt lock replaces the table: the rows
        // that caused the lock are unknown to this process and would stay behind.
        let replace_prompts = want_data && store.prompts_locked;
        // The folders of this machine's own settings, never the ones the file brings.
        let roots = crate::asset_scope::attachment_source_roots(&app, &store.settings);
        let (count, dropped, backup_pw_dropped, vault_mismatch) = run_import(&mut store, backup, want_data, want_settings, &roots, |st, prompts, settings| {
            save_import(&app, st, prompts, settings, replace_prompts)
        })?;
        if want_settings && ocr_was_on && !ocr_index_flag_on(&store) {
            write_ocr_wipe(&app, &store, "import");
        }
        (store.settings.clone(), count, dropped, backup_pw_dropped, vault_mismatch)
    };
    // Re-apply the imported state without a restart, the same way a settings-only
    // import does.
    refresh_after_import(&app, &settings);
    Ok(ImportSummary {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        count,
        dropped_hotkeys,
        backup_pw_dropped,
        vault_mismatch,
        network_links_removed,
    })
}
