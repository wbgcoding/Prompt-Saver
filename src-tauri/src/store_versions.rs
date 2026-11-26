use super::*;

// Prompt version history: snapshots of a prompt's previous name/text, encrypted like the
// prompt rows, in data.db so history never bloats settings.
#[derive(Serialize)]
pub(crate) struct PromptVersion {
    pub(crate) id: i64,
    pub(crate) ts: u64,
    pub(crate) name: String,
    pub(crate) text: String,
    // Entries are content: without them a restore would drop entries 2..n. JSON-encoded in its
    // own column.
    pub(crate) variants: Vec<String>,
}

pub(crate) fn encode_variants(variants: &[String]) -> String {
    serde_json::to_string(variants).unwrap_or_default()
}
pub(crate) fn decode_variants(raw: &str) -> Vec<String> {
    serde_json::from_str(raw).unwrap_or_default()
}

pub(crate) fn history_enabled(settings: &Settings) -> bool {
    settings.ui_flags.get("promptHistory") != Some(&false) // on by default
}
pub(crate) fn history_cap(settings: &Settings) -> usize {
    ui_value(settings, "historyPerPrompt") as usize
}

pub(crate) fn db_add_version(conn: &Connection, prompt_id: &str, ts: u64, name: &str, text: &str, variants: &[String], cap: usize) -> rusqlite::Result<()> {
    db_insert_version(conn, prompt_id, ts, name, text, variants)?;
    db_trim_versions(conn, prompt_id, cap)
}
// The insert alone: a caller that may still take the row back (an undo snapshot) trims only once
// its write went through, so a failed attempt never evicts a real history row.
pub(crate) fn db_insert_version(conn: &Connection, prompt_id: &str, ts: u64, name: &str, text: &str, variants: &[String]) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO prompt_versions(prompt_id, ts, name, text, variants) VALUES(?1, ?2, ?3, ?4, ?5)",
        params![prompt_id, ts as i64, enc_str(name), enc_str(text), enc_str(&encode_variants(variants))],
    )?;
    Ok(())
}
// Keep only the newest `cap` snapshots for this prompt.
pub(crate) fn db_trim_versions(conn: &Connection, prompt_id: &str, cap: usize) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM prompt_versions WHERE prompt_id = ?1 AND id NOT IN
            (SELECT id FROM prompt_versions WHERE prompt_id = ?1 ORDER BY id DESC LIMIT ?2)",
        params![prompt_id, cap as i64],
    )?;
    Ok(())
}
pub(crate) fn db_list_versions(conn: &Connection, prompt_id: &str) -> Vec<PromptVersion> {
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT id, ts, name, text, variants FROM prompt_versions WHERE prompt_id = ?1 ORDER BY id DESC") {
        if let Ok(rows) = stmt.query_map(params![prompt_id], |r| {
            Ok(PromptVersion {
                id: r.get::<_, i64>(0)?,
                ts: r.get::<_, i64>(1)? as u64,
                name: dec_str(&r.get::<_, String>(2)?),
                // Display only: an old snapshot reads in the new spelling without a write.
                text: upgrade_placeholders(&dec_str(&r.get::<_, String>(3)?)),
                variants: decode_variants(&dec_str(&r.get::<_, String>(4)?)).iter().map(|v| upgrade_placeholders(v)).collect(),
            })
        }) {
            out.extend(rows.flatten());
        }
    }
    out
}
// A prompt's last real content edit is the newest ts in prompt_versions (only name or text
// changes get a version row). One GROUP BY for all prompts; a prompt absent from the
// result was never edited with history on, or never edited.
pub(crate) fn db_last_edited(conn: &Connection) -> std::collections::HashMap<String, u64> {
    let mut out = std::collections::HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT prompt_id, MAX(ts) FROM prompt_versions GROUP BY prompt_id") {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64))) {
            out.extend(rows.flatten());
        }
    }
    out
}
// None when the row is missing or any of its sealed columns cannot be read (the
// store was written under another Windows account): handing back empty fields
// would let a restore overwrite a live prompt with nothing.
pub(crate) fn db_get_version(conn: &Connection, id: i64) -> Option<(String, String, String, Vec<String>)> {
    let (prompt_id, name, text, variants): (String, String, String, String) = conn
        .query_row(
            "SELECT prompt_id, name, text, variants FROM prompt_versions WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .ok()?;
    let name = dec_str_strict(&name)?;
    let text = dec_str_strict(&text)?;
    let variants = dec_str_strict(&variants)?;
    Some((
        prompt_id,
        name,
        upgrade_placeholders(&text),
        decode_variants(&variants).iter().map(|v| upgrade_placeholders(v)).collect(),
    ))
}
// The orphan sweep deletes rows: never in a read-only instance (the store belongs to
// another machine) and never while a JSON fallback still holds prompts.
pub(crate) fn version_sweep_allowed(dir: &Path, read_only: bool) -> bool {
    !read_only && !dir.join("prompts.json").exists()
}

// Removes version history whose prompt is in neither the library nor the trash. Works on
// the plaintext id column alone, so it is safe even when the rows could not be decrypted.
// Returns the number of rows removed.
pub(crate) fn db_sweep_orphan_versions(conn: &Connection) -> usize {
    match conn.execute(
        "DELETE FROM prompt_versions WHERE prompt_id NOT IN (SELECT id FROM prompts UNION SELECT id FROM trash)",
        [],
    ) {
        Ok(n) => n,
        Err(e) => {
            append_crash_log(&format!("could not sweep orphaned version history: {e}"));
            0
        }
    }
}
pub(crate) fn db_delete_versions(conn: &Connection, prompt_id: &str) {
    // Called from a permanent purge: a failure silently leaving the text behind in
    // prompt_versions is a privacy gap, not clutter.
    if let Err(e) = conn.execute("DELETE FROM prompt_versions WHERE prompt_id = ?1", params![prompt_id]) {
        append_crash_log(&format!("could not delete version history for purged prompt {prompt_id}: {e}"));
    }
}

// ---- Clipboard watcher ----
#[derive(Serialize)]
pub(crate) struct ClipItem {
    pub(crate) id: i64,
    pub(crate) ts: u64,
    pub(crate) text: String,
}
pub(crate) fn text_hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

// Fingerprint of a seeded example prompt's editable content, so "remove examples" can tell
// whether the user made it their own. Mirrors SlimPrompt's image_rev instead of a stored
// field.
pub(crate) fn example_seed_fingerprint(name: &str, text: &str, image: &str) -> u64 {
    let image_rev = if image.is_empty() { 0 } else { text_hash(image) };
    text_hash(&format!("{name}\u{0}{text}\u{0}{image_rev}"))
}
pub(crate) fn db_add_clip(conn: &Connection, ts: u64, text: &str, cap: usize) -> rusqlite::Result<()> {
    conn.execute("INSERT INTO clip_inbox(ts, text) VALUES(?1, ?2)", params![ts as i64, enc_str(text)])?;
    db_trim_clips(conn, cap)
}
// Keeps the newest `cap` rows. Counts rows, not id distance: ids have gaps after a
// single dismiss, and an undo can bring older ids back.
pub(crate) fn db_trim_clips(conn: &Connection, cap: usize) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM clip_inbox WHERE id NOT IN (SELECT id FROM clip_inbox ORDER BY id DESC LIMIT ?1)",
        params![cap as i64],
    )?;
    Ok(())
}
// A restored row goes back under its old id when that id is free, so it still sorts
// older than anything stored since; otherwise it is a plain new row.
pub(crate) fn db_insert_clip_at(conn: &Connection, id: Option<i64>, ts: u64, text: &str) -> rusqlite::Result<()> {
    if let Some(id) = id {
        let taken: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM clip_inbox WHERE id = ?1)", params![id], |r| r.get(0))?;
        if !taken {
            conn.execute("INSERT INTO clip_inbox(id, ts, text) VALUES(?1, ?2, ?3)", params![id, ts as i64, enc_str(text)])?;
            return Ok(());
        }
    }
    conn.execute("INSERT INTO clip_inbox(ts, text) VALUES(?1, ?2)", params![ts as i64, enc_str(text)])?;
    Ok(())
}
pub(crate) fn db_list_clips(conn: &Connection) -> Vec<ClipItem> {
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT id, ts, text FROM clip_inbox ORDER BY id DESC") {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok(ClipItem { id: r.get::<_, i64>(0)?, ts: r.get::<_, i64>(1)? as u64, text: dec_str(&r.get::<_, String>(2)?) })
        }) {
            out.extend(rows.flatten());
        }
    }
    out
}
