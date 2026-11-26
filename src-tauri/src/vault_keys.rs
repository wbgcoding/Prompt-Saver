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

// The file's bytes: a header that says what it is and one line with the key. Plain text on
// purpose, so a user can read why it matters and keep it anywhere.
pub(crate) fn recovery_file_bytes(recovery: &[u8; 32]) -> zeroize::Zeroizing<Vec<u8>> {
    let mut out = zeroize::Zeroizing::new(Vec::with_capacity(RECOVERY_FILE_CAPACITY));
    out.extend_from_slice(format!("{} recovery key\n", brand::DISPLAY_NAME).as_bytes());
    out.extend_from_slice(b"Anyone with this file can open your confidential prompts. Keep it safe and away from this PC.\n");
    out.extend_from_slice(RECOVERY_TAG);
    out.extend_from_slice(&*key_to_b64(recovery));
    out.push(b'\n');
    out
}

pub(crate) fn recovery_from_file(raw: &[u8]) -> Result<SecretKey, String> {
    let raw = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(raw);
    raw.split(|&b| b == b'\n')
        .map(|l| l.trim_ascii())
        .find_map(|l| l.strip_prefix(RECOVERY_TAG))
        .and_then(|rest| key_from_b64(rest.trim_ascii()))
        .ok_or_else(|| "bad-recovery-file".to_string())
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
// `undo`. The target is untouched until the last step.
pub(crate) fn commit_recovery_file(
    path: &Path,
    bytes: &[u8],
    store: impl FnOnce() -> Result<(), String>,
    undo: impl FnOnce(),
) -> Result<(), String> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".new-{}", gen_id()));
    let temp = path.with_file_name(name);
    write_bytes_atomic_strict(&temp, bytes).map_err(|e| e.to_string())?;
    if let Err(e) = store() {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    if let Err(e) = fs::rename(&temp, path) {
        undo();
        let _ = fs::remove_file(&temp);
        return Err(e.to_string());
    }
    Ok(())
}

// ---------- Vault identity ----------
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
