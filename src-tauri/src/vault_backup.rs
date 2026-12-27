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
// One ceiling for every password (bounds the KDF input), counted in bytes as the derivation reads it.
pub(crate) const PASSWORD_MAX_BYTES: usize = 128;
// The shortest password accepted for the vault and the backup file (counted in characters).
pub(crate) const PASSWORD_MIN_CHARS: usize = 15;
pub(crate) const BACKUP_PW_KEY: &str = "backupPw"; // ui_texts slot (DPAPI-sealed via enc_str)

pub(crate) fn check_password_length(password: &str) -> Result<(), String> {
    if password.len() > PASSWORD_MAX_BYTES {
        return Err(format!("password too long (limit {} bytes)", PASSWORD_MAX_BYTES));
    }
    Ok(())
}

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
