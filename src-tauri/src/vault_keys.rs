use super::*;

// ---------- Recovery file ----------
// The recovery key lives in one small text file the user keeps. Everything that touches its
// bytes works on pre-sized buffers that are wiped on drop and decodes into a fixed array, so no
// grown or copied buffer is left behind holding the key.

pub(crate) const RECOVERY_FILE_MAX: u64 = 4096;
const RECOVERY_TAG: &[u8] = b"PSRK1:";
const RECOVERY_FILE_CAPACITY: usize = 1024;

// Standard base64 of a 32-byte key: 43 digits and one '=' pad.
pub(crate) fn key_to_b64(key: &[u8; 32]) -> zeroize::Zeroizing<[u8; 44]> {
    let mut out = zeroize::Zeroizing::new([b'='; 44]);
    for (i, c) in key.chunks(3).enumerate() {
        let n = ((c[0] as u32) << 16) | ((*c.get(1).unwrap_or(&0) as u32) << 8) | (*c.get(2).unwrap_or(&0) as u32);
        let digits = [(n >> 18) & 63, (n >> 12) & 63, (n >> 6) & 63, n & 63];
        let used = c.len() + 1;
        for (j, d) in digits.iter().take(used).enumerate() {
            out[i * 4 + j] = B64_ALPHABET[*d as usize];
        }
    }
    out
}

// Inverse of `key_to_b64`; None unless the text is exactly one 32-byte key (the pad is optional).
pub(crate) fn key_from_b64(text: &[u8]) -> Option<SecretKey> {
    let end = text.iter().rposition(|&b| b != b'=').map(|i| i + 1)?;
    let digits = &text[..end];
    if digits.len() != 43 || text.len() - end > 1 {
        return None;
    }
    let mut key = SecretKey::new([0u8; 32]);
    let (mut acc, mut bits, mut n) = (0u32, 0u32, 0usize);
    for &b in digits {
        let v = B64_DECODE_TABLE[b as usize];
        if v == 0xFF {
            return None;
        }
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            *key.get_mut(n)? = (acc >> bits) as u8;
            n += 1;
            acc &= (1 << bits) - 1;
        }
    }
    (n == 32).then_some(key)
}

// What a recovery file holds: the key, and the id of the vault it was saved for (a file from
// before ids has none).
pub(crate) struct RecoveryFile {
    pub(crate) key: SecretKey,
    pub(crate) vault_id: Option<String>,
}

// Prefix of the error that names a recovery file left next to its target.
pub(crate) const RECOVERY_FILE_KEPT: &str = "recovery-file-kept: ";

// A short checksum over the key line and the vault id: it tells a damaged or edited file from a
// file that is intact but does not fit. Four bytes of a hash say nothing useful about the key.
fn recovery_check(key_text: &[u8], vault_id: &str) -> String {
    let check = recovery_check_hash(key_text, vault_id);
    scrub_stack();
    check
}

// The digest keeps the text it hashed in its own buffer, on this function's stack frame, and
// gives no way to wipe it. This frame is left before the scrub below runs over the same stack
// depth, which is as far as safe code can go.
#[inline(never)]
fn recovery_check_hash(key_text: &[u8], vault_id: &str) -> String {
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    ctx.update(RECOVERY_TAG);
    ctx.update(key_text);
    ctx.update(b":");
    ctx.update(vault_id.as_bytes());
    hex_lower(&ctx.finish().as_ref()[..4])
}

#[inline(never)]
fn scrub_stack() {
    let pad = [0u8; 1024];
    std::hint::black_box(&pad);
}

// The file's bytes: a header that says what it is, the vault it belongs to, the key line and a
// checksum. Plain text on purpose, so a user can read why it matters and keep it anywhere.
pub(crate) fn recovery_file_bytes(recovery: &[u8; 32], vault_id: &str) -> zeroize::Zeroizing<Vec<u8>> {
    let mut out = zeroize::Zeroizing::new(Vec::with_capacity(RECOVERY_FILE_CAPACITY));
    out.extend_from_slice(format!("{} recovery key\n", brand::DISPLAY_NAME).as_bytes());
    out.extend_from_slice(b"Anyone with this file can open your confidential prompts. Keep it safe and away from this PC.\n");
    out.extend_from_slice(format!("Vault: {vault_id}\n").as_bytes());
    let text = key_to_b64(recovery);
    out.extend_from_slice(RECOVERY_TAG);
    out.extend_from_slice(&*text);
    out.push(b'\n');
    out.extend_from_slice(format!("Check: {}\n", recovery_check(&*text, vault_id)).as_bytes());
    out
}

// Reads a recovery file. bad-recovery-file: not a recovery file, or damaged (the checksum of a
// file that has one does not fit).
pub(crate) fn recovery_from_file(raw: &[u8]) -> Result<RecoveryFile, String> {
    let bad = || "bad-recovery-file".to_string();
    let raw = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(raw);
    let mut key_text: Option<&[u8]> = None;
    let mut vault_id: Option<&[u8]> = None;
    let mut check: Option<&[u8]> = None;
    for line in raw.split(|&b| b == b'\n').map(|l| l.trim_ascii()) {
        if let Some(rest) = line.strip_prefix(RECOVERY_TAG) {
            key_text.get_or_insert(rest.trim_ascii());
        } else if let Some(rest) = line.strip_prefix(b"Vault:") {
            vault_id.get_or_insert(rest.trim_ascii());
        } else if let Some(rest) = line.strip_prefix(b"Check:") {
            check.get_or_insert(rest.trim_ascii());
        }
    }
    let key_text = key_text.ok_or_else(bad)?;
    let key = key_from_b64(key_text).ok_or_else(bad)?;
    let vault_id = match vault_id {
        Some(id) if !id.is_empty() && id.len() <= 64 && id.iter().all(|b| b.is_ascii_alphanumeric()) => {
            Some(String::from_utf8_lossy(id).into_owned())
        }
        Some(_) => return Err(bad()),
        None => None,
    };
    if let Some(check) = check {
        if check != recovery_check(key_text, vault_id.as_deref().unwrap_or("")).as_bytes() {
            return Err(bad());
        }
    }
    Ok(RecoveryFile { key, vault_id })
}

// Reads a recovery file into a buffer sized from its length (no growth, so no stale copy), and
// refuses anything larger than a real file can be.
pub(crate) fn read_recovery_file(path: &Path) -> Result<zeroize::Zeroizing<Vec<u8>>, String> {
    use std::io::Read;
    let bad = || "bad-recovery-file".to_string();
    let len = fs::metadata(path).map_err(|_| bad())?.len();
    if len == 0 || len > RECOVERY_FILE_MAX {
        return Err(bad());
    }
    let mut buf = zeroize::Zeroizing::new(vec![0u8; len as usize]);
    fs::File::open(path).and_then(|mut f| f.read_exact(&mut buf)).map_err(|_| bad())?;
    Ok(buf)
}

// Puts the recovery file in place without ever losing the user's current one: the new file is
// written next to the target first, `store` records its wrap, and only then does it replace the
// target. A failed store removes just the new file; a failed replace takes the wrap back with
// `undo` (true when the vault is back as it was). The target is untouched until the last step.
// When the undo fails too, the vault holds a wrap for the new file's key: the new file is then
// the only copy of that key, so it stays and the error (recovery-file-kept) names it.
pub(crate) fn commit_recovery_file(
    path: &Path,
    bytes: &[u8],
    store: impl FnOnce() -> Result<(), String>,
    undo: impl FnOnce() -> bool,
) -> Result<(), String> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".new-{}", gen_id()));
    let temp = path.with_file_name(name);
    write_bytes_atomic_strict(&temp, bytes).map_err(|e| e.to_string())?;
    if let Err(e) = store() {
        log_err("vault_keys remove file temp", fs::remove_file(&temp));
        return Err(e);
    }
    if let Err(e) = fs::rename(&temp, path) {
        if undo() {
            log_err("vault_keys remove file temp", fs::remove_file(&temp));
            return Err(e.to_string());
        }
        let path = temp.display();
        return Err(format!("recovery-file-kept: {path}"));
    }
    Ok(())
}

// ---------- Vault identity ----------
// Whether two vault ids name different vaults: both known, and not equal. An unknown id (no
// vault, or a backup from before there were any) never counts as different.
pub(crate) fn vault_ids_differ(live: Option<&str>, theirs: Option<&str>) -> bool {
    matches!((live, theirs), (Some(a), Some(b)) if a != b)
}

// Every vault has an id that outlives its password changes. Two sets of vault rows with the same
// id are the same vault (the same data key) in different states, so restoring an older one must
// not replace the rows that work now. A vault from before ids has none stored: its id is taken
// from the salt it has at that moment, and written once at the next unlock or password change.

fn id_from_salt(salt_row: &str) -> String {
    hex_lower(&sha256(salt_row.as_bytes()))
}

pub(crate) fn new_vault_id() -> String {
    let mut raw = [0u8; 16];
    os_random(&mut raw);
    hex_lower(&raw)
}

// None when the settings hold no vault.
pub(crate) fn vault_identity(settings: &Settings) -> Option<String> {
    let row = |k: &str| settings.ui_texts.get(k).filter(|v| !v.is_empty());
    match row(SECRET_ID_KEY) {
        Some(id) => Some(id.clone()),
        None => row(SECRET_SALT_KEY).map(|salt| id_from_salt(salt)),
    }
}

// The identity row a vault without one should be given: derived from the salt it has now.
pub(crate) fn id_row_if_missing(settings: &Settings) -> Option<(&'static str, String)> {
    if settings.ui_texts.get(SECRET_ID_KEY).is_some_and(|v| !v.is_empty()) {
        return None;
    }
    vault_identity(settings).map(|id| (SECRET_ID_KEY, id))
}

// Decides which vault rows a restore ends with. `local` holds this machine's vault rows only,
// `theirs` the backup's, `target` the settings being built. The backup's own rows come along with
// its prompts, except when it is the same vault as this machine's: then the rows that work now
// stay, and the backup's older password or recovery rows are not brought back. A backup without
// a vault leaves the local rows.
pub(crate) fn vault_rows_for_restore(local: &Settings, theirs: &Settings, target: &mut Settings) {
    let same = match (vault_identity(local), vault_identity(theirs)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    };
    if same || !has_vault_keys(theirs) {
        carry_vault_keys(local, target);
    } else {
        carry_vault_keys(theirs, target);
    }
}

// ---------- Key wraps ----------
// A wrap seals one 32-byte key under another: base64(magic | nonce(12) | AES-256-GCM ciphertext).
// The magic, the role (password or recovery) and the vault id are authenticated as associated
// data, so a wrap cannot be moved to the other slot or into another vault. Wraps written before
// that have no magic and no associated data; they still open and are written again on the next
// successful unlock.

const WRAP_MAGIC: &[u8; 4] = b"PSW2";
pub(crate) const WRAP_ROLE_PASSWORD: &str = "pw";
pub(crate) const WRAP_ROLE_RECOVERY: &str = "rec";

fn wrap_aad(role: &str, vault_id: &str) -> Vec<u8> {
    let mut aad = Vec::with_capacity(WRAP_MAGIC.len() + role.len() + 1 + vault_id.len());
    aad.extend_from_slice(WRAP_MAGIC);
    aad.extend_from_slice(role.as_bytes());
    aad.push(0);
    aad.extend_from_slice(vault_id.as_bytes());
    aad
}

pub(crate) fn key_wrap(inner: &[u8; 32], outer: &[u8; 32], role: &str, vault_id: &str) -> Result<String, String> {
    let mut nonce = [0u8; 12];
    os_random(&mut nonce);
    let ct = aead_seal_aad(outer, nonce, inner, &wrap_aad(role, vault_id)).ok_or_else(|| "secret-seal-failed".to_string())?;
    let mut out = Vec::with_capacity(WRAP_MAGIC.len() + nonce.len() + ct.len());
    out.extend_from_slice(WRAP_MAGIC);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Ok(base64_encode(&out))
}

pub(crate) struct Unwrapped {
    pub(crate) key: SecretKey,
    // Written in the first format: the caller writes it again in the current one.
    pub(crate) legacy: bool,
}

// None for a wrong outer key, a changed byte, another role or vault, or a value that is not a
// wrapped 32-byte key.
pub(crate) fn key_unwrap(wrap_b64: &str, outer: &[u8; 32], role: &str, vault_id: &str) -> Option<Unwrapped> {
    let raw = base64_decode(wrap_b64);
    let to_key = |plain: Vec<u8>, legacy: bool| {
        let plain = zeroize::Zeroizing::new(plain);
        let mut key = SecretKey::new([0u8; 32]);
        (plain.len() == 32).then(|| {
            key.copy_from_slice(&plain);
            Unwrapped { key, legacy }
        })
    };
    if raw.len() >= WRAP_MAGIC.len() + 12 && raw.starts_with(WRAP_MAGIC) {
        let opened = aead_open_aad(outer, &raw[4..16], &raw[16..], &wrap_aad(role, vault_id));
        if let Some(plain) = opened {
            return to_key(plain, false);
        }
    }
    // The first format: nonce | ciphertext, nothing authenticated beside it.
    if raw.len() < 12 {
        return None;
    }
    to_key(aead_open(outer, &raw[..12], &raw[12..])?, true)
}

// What an unlock needs from the settings.
pub(crate) struct VaultMeta {
    pub(crate) salt: String,
    pub(crate) verify: String,
    pub(crate) wrap: String,
    pub(crate) id: String,
    pub(crate) kdf: String,
}

impl VaultMeta {
    pub(crate) fn from_settings(settings: &Settings) -> Self {
        let text = |k: &str| settings.ui_texts.get(k).cloned().unwrap_or_default();
        VaultMeta {
            salt: text(SECRET_SALT_KEY),
            verify: text(SECRET_VERIFY_KEY),
            wrap: text(SECRET_WRAP_KEY),
            id: vault_identity(settings).unwrap_or_default(),
            kdf: text(SECRET_KDF_KEY),
        }
    }
}

pub(crate) struct VaultOpen {
    pub(crate) key: SecretKey,
    // The password's key, when the password wrap is in the first format and should be rewritten.
    pub(crate) upgrade: Option<SecretKey>,
}

// Verifies the password and returns the vault's data key: the password's own key for a vault
// that was never reset, the key unwrapped with it afterwards.
pub(crate) fn secret_vault_open(password: &str, meta: &VaultMeta) -> Result<VaultOpen, String> {
    let kek = secret_vault_verify(password, &meta.salt, &meta.verify, kdf_from_row(&meta.kdf)?)?;
    if meta.wrap.is_empty() {
        return Ok(VaultOpen { key: kek, upgrade: None });
    }
    let un = key_unwrap(&meta.wrap, &kek, WRAP_ROLE_PASSWORD, &meta.id).ok_or_else(|| "corrupt-vault".to_string())?;
    Ok(VaultOpen { key: un.key, upgrade: un.legacy.then_some(kek) })
}

// Proves the password belongs to this vault and opens the very key the session holds
// (constant-time compare), so an unlocked app alone cannot create a recovery file.
pub(crate) fn secret_reauth(password: &str, meta: &VaultMeta, session_key: &[u8; 32]) -> Result<(), String> {
    let opened = secret_vault_open(password, meta)?;
    if same_key(&opened.key, session_key) {
        Ok(())
    } else {
        Err("wrong-password".to_string())
    }
}

// Writes the password wrap again in the current format. Only when the row still holds what the
// unlock read, so a change made in between is never overwritten.
pub(crate) fn upgrade_password_wrap(
    settings: &mut Settings,
    data_key: &[u8; 32],
    kek: &[u8; 32],
    old_wrap: &str,
    save: impl FnOnce(&Settings) -> bool,
) -> Result<bool, String> {
    if settings.ui_texts.get(SECRET_WRAP_KEY).map(String::as_str) != Some(old_wrap) {
        return Ok(false);
    }
    let wrap = key_wrap(data_key, kek, WRAP_ROLE_PASSWORD, &vault_identity(settings).unwrap_or_default())?;
    set_vault_rows(settings, &[(SECRET_WRAP_KEY, wrap)], save).map(|_| true)
}

// Writes the recovery wrap again for the same recovery key (the file stays valid).
pub(crate) fn secret_recovery_rewrap(
    settings: &mut Settings,
    data_key: &[u8; 32],
    recovery: &[u8; 32],
    save: impl FnOnce(&Settings) -> bool,
) -> Result<(), String> {
    let wrap = key_wrap(data_key, recovery, WRAP_ROLE_RECOVERY, &vault_identity(settings).unwrap_or_default())?;
    set_vault_rows(settings, &[(SECRET_RECOVERY_KEY, wrap)], save)
}

// The data key a recovery file opens. recovery-other-vault: the file was saved for another vault;
// wrong-recovery: it fits this vault but not its current wrap (an earlier file, or one from before
// files carried an id); no-recovery: the vault has none.
pub(crate) fn secret_recovery_open(settings: &Settings, file: &RecoveryFile) -> Result<SecretKey, String> {
    if let (Some(theirs), Some(ours)) = (&file.vault_id, vault_identity(settings)) {
        if *theirs != ours {
            return Err("recovery-other-vault".to_string());
        }
    }
    secret_recovery_data_key(settings, &file.key)
}

// ---------- Vault state checks ----------
// A key captured before an await belongs to the vault that was live then. An import, a restore or
// a folder switch can install another vault in between, so a step that writes the key's wrap
// compares the vault rows with what they were at the start and refuses when they differ.

pub(crate) type VaultFingerprint = Vec<Option<String>>;

// The rows that make a vault this vault: salt, verifier, both wraps and the identity.
pub(crate) fn vault_fingerprint(settings: &Settings) -> VaultFingerprint {
    let row = |k: &str| settings.ui_texts.get(k).filter(|v| !v.is_empty()).cloned();
    vec![
        row(SECRET_SALT_KEY),
        row(SECRET_VERIFY_KEY),
        row(SECRET_WRAP_KEY),
        row(SECRET_RECOVERY_KEY),
        vault_identity(settings),
    ]
}

pub(crate) fn ensure_vault_unchanged(settings: &Settings, expected: &VaultFingerprint) -> Result<(), String> {
    if vault_fingerprint(settings) == *expected {
        Ok(())
    } else {
        Err("vault-changed".to_string())
    }
}

pub(crate) fn same_key(a: &[u8; 32], b: &[u8; 32]) -> bool {
    // No early exit: the time does not depend on where the keys first differ.
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

// Records a recovery key's wrap only when the vault is still the one it was made for and the live
// session still holds the same data key. vault-changed otherwise; nothing is written then.
pub(crate) fn secret_recovery_store_checked(
    settings: &mut Settings,
    expected: &VaultFingerprint,
    session_key: Option<&[u8; 32]>,
    data_key: &[u8; 32],
    recovery: &[u8; 32],
    save: impl FnOnce(&Settings) -> bool,
) -> Result<(), String> {
    ensure_vault_unchanged(settings, expected)?;
    if !session_key.is_some_and(|k| same_key(k, data_key)) {
        return Err("vault-changed".to_string());
    }
    secret_recovery_store(settings, data_key, recovery, save)
}

// What a password reset through the recovery file puts in place.
pub(crate) struct PasswordReset<'a> {
    pub(crate) data_key: &'a [u8; 32],
    pub(crate) recovery: &'a [u8; 32],
    pub(crate) salt: &'a [u8],
    pub(crate) kek: &'a [u8; 32],
    pub(crate) kdf: u32,
}

// Sets the new password, only when the vault is still the one the recovery file was checked
// against. The recovery wrap is written again in the current format (the file stays valid); a
// failed save of that second row is left for the next time.
pub(crate) fn secret_recovery_reset(
    settings: &mut Settings,
    expected: &VaultFingerprint,
    reset: &PasswordReset,
    mut save: impl FnMut(&Settings) -> bool,
) -> Result<(), String> {
    ensure_vault_unchanged(settings, expected)?;
    secret_vault_set_password(settings, reset.data_key, reset.salt, reset.kek, reset.kdf, &mut save)?;
    let _ = secret_recovery_rewrap(settings, reset.data_key, reset.recovery, &mut save);
    Ok(())
}
