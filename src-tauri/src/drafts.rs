use super::*;

// Unfinished screenshot/video editor work, remembered so closing the window by accident
// does not lose it. One row per (kind, target): kind is "snip" or "video", target the source
// path. `ops` is the editor's own JSON, never parsed here (its embedded version can change
// without a migration). size/mtime are the file's stat at save time; load matches on the
// exact triple, so a changed source file misses instead of restoring onto other content.

// The (size, mtime) pair save_edit_state/load_edit_state key on: a plain stat, cheap enough
// to call on every open.
#[tauri::command]
pub(crate) async fn stat_file(app: AppHandle, state: State<'_, Db>, path: String) -> Result<(i64, i64), String> {
    // A network spelling is refused on its text, before the stat would contact the host.
    if is_foreign_network_path(&path, &own_storage_dirs(&app, &state)) {
        return Err("source-not-allowed".to_string());
    }
    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Ok((meta.len() as i64, mtime))
}

// Rows are keyed by a hash of the file path and carry the path and ops sealed, so the table
// does not list recording paths or text overlay contents in clear. A row in the legacy form
// (plain "kind:path" id, plain columns) is still found through its legacy id.
pub(crate) fn edit_state_id(kind: &str, target: &str) -> String {
    format!("{kind}:{}", crate::ffmpeg::hex_lower(&crate::ffmpeg::sha256(target.as_bytes())))
}

pub(crate) fn edit_state_legacy_id(kind: &str, target: &str) -> String {
    format!("{kind}:{target}")
}

pub(crate) fn edit_state_write(conn: &Connection, kind: &str, target: &str, size: i64, mtime: i64, ops: &str, updated_at: i64) -> Result<(), String> {
    conn.execute(
        "INSERT INTO edit_state(id, kind, target, size, mtime, ops, updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7)
         ON CONFLICT(id) DO UPDATE SET target=excluded.target, size=excluded.size, mtime=excluded.mtime, ops=excluded.ops, updated_at=excluded.updated_at",
        params![edit_state_id(kind, target), kind, enc_row(conn, target), size, mtime, enc_row(conn, ops), updated_at],
    )
    .map_err(|e| e.to_string())?;
    // Drop the legacy plain-path row for the same state.
    let _ = conn.execute("DELETE FROM edit_state WHERE id = ?1", params![edit_state_legacy_id(kind, target)]);
    Ok(())
}

// Rewrites every row whose target or ops are still in clear through the sealing
// writer, keeping each row's own timestamp. Returns how many rows it rewrote; a
// second run finds nothing left to do.
pub(crate) fn edit_state_seal_all(conn: &Connection) -> usize {
    type Row = (String, String, i64, i64, String, String, i64);
    let rows: Vec<Row> = {
        let Ok(mut st) = conn.prepare("SELECT kind, target, size, mtime, ops, id, updated_at FROM edit_state WHERE NOT (target LIKE 'enc:v1:%' OR target LIKE 'enc:v2:%') OR NOT (ops LIKE 'enc:v1:%' OR ops LIKE 'enc:v2:%')") else {
            return 0;
        };
        let Ok(it) = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))) else {
            return 0;
        };
        it.flatten().collect()
    };
    let mut done = 0;
    let reader = RowReader::for_conn(conn);
    for (kind, target, size, mtime, ops, old_id, updated_at) in rows {
        let plain_target = reader.dec(&target);
        let plain_ops = reader.dec(&ops);
        if edit_state_write(conn, &kind, &plain_target, size, mtime, &plain_ops, updated_at).is_ok() {
            // A row that sat under some other id (legacy form) is dropped once the hashed one exists.
            if old_id != edit_state_id(&kind, &plain_target) {
                let _ = conn.execute("DELETE FROM edit_state WHERE id = ?1", params![old_id]);
            }
            done += 1;
        }
    }
    done
}

// Points every saved editor state whose source file lay below the old data folder at the same
// file in the new one. A row is keyed by a hash of its path, so it is rewritten under the new
// key and the old one dropped, keeping its timestamp. Returns how many rows moved.
pub(crate) fn rebase_edit_state(conn: &Connection, old: &Path, new: &Path) -> Result<usize, String> {
    type Row = (String, String, i64, i64, String, String, i64);
    let rows: Vec<Row> = {
        let mut st = conn
            .prepare("SELECT kind, target, size, mtime, ops, id, updated_at FROM edit_state")
            .map_err(|e| e.to_string())?;
        let it = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
            .map_err(|e| e.to_string())?;
        it.flatten().collect()
    };
    let mut moved = 0;
    let reader = RowReader::for_conn(conn);
    for (kind, target, size, mtime, ops, old_id, updated_at) in rows {
        let Some(new_target) = rebase_media_path(&reader.dec(&target), old, new) else { continue };
        // The sealed vetted list moves with the row as it is: it names files, not the data folder.
        let vetted: Option<String> = match conn.query_row("SELECT vetted FROM edit_state WHERE id = ?1", params![old_id], |r| r.get::<_, Option<String>>(0)) {
            Ok(v) => v,
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            Err(e) => return Err(e.to_string()),
        };
        edit_state_write(conn, &kind, &new_target, size, mtime, &reader.dec(&ops), updated_at)?;
        if let Some(v) = vetted {
            conn.execute("UPDATE edit_state SET vetted = ?1 WHERE id = ?2", params![v, edit_state_id(&kind, &new_target)]).map_err(|e| e.to_string())?;
        }
        if old_id != edit_state_id(&kind, &new_target) {
            conn.execute("DELETE FROM edit_state WHERE id = ?1", params![old_id]).map_err(|e| e.to_string())?;
        }
        moved += 1;
    }
    Ok(moved)
}

// Whether two spellings name the same file (case and separators ignored).
fn same_spelling(a: &str, b: &str) -> bool {
    let parts = |p: &str| crate::snip::split_path_parts(p).iter().map(|c| c.to_lowercase()).collect::<Vec<_>>();
    parts(a) == parts(b)
}

// The state's JSON with every clip or overlay path `old` turned into `new`; None when none names it.
fn ops_with_path(ops: &str, old: &str, new: &str) -> Option<String> {
    let mut value = serde_json::from_str::<serde_json::Value>(ops).ok()?;
    let mut changed = false;
    for op in value.get_mut("ops")?.as_array_mut()? {
        let Some(path) = op.get_mut("path") else { continue };
        if path.as_str().is_some_and(|p| same_spelling(p, old)) {
            *path = serde_json::Value::from(new);
            changed = true;
        }
    }
    changed.then(|| value.to_string())
}

// rebase_edit_state for one moved file: the state of `old` is stored under `new`, and states that
// name it as a clip or overlay (ops and vetted list) name `new`. Running it again changes nothing.
// The new file's time replaces the stored one when the target drive only rounded it.
pub(crate) fn rebase_edit_state_file(conn: &Connection, old: &Path, new: &Path) -> Result<usize, String> {
    type Row = (String, String, i64, i64, String, String, i64, Option<String>);
    let rows: Vec<Row> = {
        let mut st = conn
            .prepare("SELECT kind, target, size, mtime, ops, id, updated_at, vetted FROM edit_state")
            .map_err(|e| e.to_string())?;
        let it = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))
            .map_err(|e| e.to_string())?;
        it.collect::<Result<_, _>>().map_err(|e| e.to_string())?
    };
    let old_text = old.to_string_lossy().to_string();
    let new_text = new.to_string_lossy().to_string();
    let stat = fs::metadata(new).ok().map(|m| {
        let secs = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
        (m.len() as i64, secs)
    });
    let mut moved = 0;
    let reader = RowReader::for_conn(conn);
    for (kind, target, size, mtime, ops, id, updated_at, vetted) in rows {
        let own = same_spelling(&reader.dec(&target), &old_text);
        let plain_ops = reader.dec(&ops);
        let new_ops = ops_with_path(&plain_ops, &old_text, &new_text);
        let new_vetted = vetted.as_ref().and_then(|raw| {
            let mut list = serde_json::from_str::<Vec<String>>(&reader.dec(raw)).ok()?;
            let mut changed = false;
            for path in list.iter_mut().filter(|p| same_spelling(p, &old_text)) {
                *path = new_text.clone();
                changed = true;
            }
            changed.then(|| serde_json::to_string(&list).ok().map(|json| enc_row(conn, &json))).flatten()
        });
        if !own && new_ops.is_none() && new_vetted.is_none() {
            continue;
        }
        let stored_vetted = new_vetted.or(vetted);
        let row_id = if own {
            let mtime = match stat {
                Some((len, time)) if len == size && (time - mtime).abs() <= 2 => time,
                _ => mtime,
            };
            edit_state_write(conn, &kind, &new_text, size, mtime, new_ops.as_deref().unwrap_or(&plain_ops), updated_at)?;
            let row_id = edit_state_id(&kind, &new_text);
            if id != row_id {
                conn.execute("DELETE FROM edit_state WHERE id = ?1", params![id]).map_err(|e| e.to_string())?;
            }
            row_id
        } else {
            if let Some(ops) = new_ops {
                conn.execute("UPDATE edit_state SET ops = ?1 WHERE id = ?2", params![enc_row(conn, &ops), id]).map_err(|e| e.to_string())?;
            }
            id
        };
        conn.execute("UPDATE edit_state SET vetted = ?1 WHERE id = ?2", params![stored_vetted, row_id]).map_err(|e| e.to_string())?;
        moved += 1;
    }
    Ok(moved)
}

// (row id, ops as stored, decrypted) for the exact (size, mtime) triple, hashed id first.
#[cfg(test)]
pub(crate) fn edit_state_read(conn: &Connection, kind: &str, target: &str, size: i64, mtime: i64) -> Option<(String, String)> {
    edit_state_read_with(conn, kind, target, size, mtime, true)
}

// `reseal` false is the read-only instance's read: a clear row is returned decrypted as it is and
// nothing is written into a folder another machine owns.
pub(crate) fn edit_state_read_with(conn: &Connection, kind: &str, target: &str, size: i64, mtime: i64, reseal: bool) -> Option<(String, String)> {
    for id in [edit_state_id(kind, target), edit_state_legacy_id(kind, target)] {
        let row = conn
            .query_row(
                "SELECT ops, target, updated_at FROM edit_state WHERE id = ?1 AND size = ?2 AND mtime = ?3",
                params![id, size, mtime],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)),
            )
            .ok();
        if let Some((ops, stored_target, updated_at)) = row {
            let plain_ops = dec_row(conn, &ops);
            // A row stored in clear is sealed the first time it is read: rewritten under the hashed id
            // (the legacy row is dropped), keeping its timestamp so the retention clock does not restart.
            if !is_sealed(&ops) || !is_sealed(&stored_target) {
                if !reseal {
                    return Some((id, plain_ops));
                }
                let _ = edit_state_write(conn, kind, target, size, mtime, &plain_ops, updated_at);
                let hashed = edit_state_id(kind, target);
                return Some((hashed, plain_ops));
            }
            return Some((id, plain_ops));
        }
    }
    None
}

pub(crate) fn edit_state_discard(conn: &Connection, kind: &str, target: &str) -> Result<(), String> {
    let mut discards = edit_state_discards();
    *discards.entry(edit_state_id(kind, target)).or_insert(0) += 1;
    for id in [edit_state_id(kind, target), edit_state_legacy_id(kind, target)] {
        conn.execute("DELETE FROM edit_state WHERE id = ?1", params![id]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// How often each target was thrown away in this run. A save still checking its files when that
// happens must not bring the row back, so the count is compared and the row written in one lock.
static EDIT_STATE_DISCARDS: std::sync::LazyLock<Mutex<HashMap<String, u64>>> = std::sync::LazyLock::new(Default::default);

fn edit_state_discards() -> std::sync::MutexGuard<'static, HashMap<String, u64>> {
    EDIT_STATE_DISCARDS.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn edit_state_discard_count(kind: &str, target: &str) -> u64 {
    edit_state_discards().get(&edit_state_id(kind, target)).copied().unwrap_or(0)
}

// Writes the row unless the target was thrown away since `since` was read.
pub(crate) fn edit_state_write_unless_discarded(conn: &Connection, kind: &str, target: &str, size: i64, mtime: i64, ops: &str, vetted: &[String], updated_at: i64, since: u64) -> Result<(), String> {
    let discards = edit_state_discards();
    if discards.get(&edit_state_id(kind, target)).copied().unwrap_or(0) != since {
        return Ok(());
    }
    edit_state_write_vetted(conn, kind, target, size, mtime, ops, vetted, updated_at)
}

// The files a save of this state may keep as vetted without a fresh trust check: the stored list,
// or for a row from before the list existed (stored ops, no list) the files its ops name, because
// the old rule allowed them. No row, or a row that is another state's, gives nothing.
pub(crate) fn edit_state_prev_vetted(conn: &Connection, kind: &str, target: &str, own_dirs: &[PathBuf]) -> Vec<String> {
    let hashed = edit_state_id(kind, target);
    if let Some(list) = edit_state_vetted_by_id(conn, &hashed) {
        return list;
    }
    let stored_ops = |id: &str| conn.query_row("SELECT ops FROM edit_state WHERE id = ?1", params![id], |r| r.get::<_, String>(0)).ok();
    let legacy = edit_state_legacy_id(kind, target);
    let ops = stored_ops(&hashed).or_else(|| stored_ops(&legacy).filter(|raw| !is_sealed(raw)));
    ops.map(|raw| edit_state_asset_paths(&dec_row(conn, &raw), own_dirs)).unwrap_or_default()
}

#[tauri::command]
pub(crate) async fn save_edit_state(app: AppHandle, state: State<'_, Db>, kind: String, target: String, size: i64, mtime: i64, ops: String) -> Result<(), String> {
    // The switch may have been turned off while an editor was still open; its timer must not
    // keep storing sessions the user chose not to keep.
    let keep = app.try_state::<Db>().map(|s| s.lock().unwrap_or_else(|e| e.into_inner()).settings.ui_flags.get("editStateKeep") != Some(&false)).unwrap_or(true);
    if !keep { return Ok(()); }
    // Read before anything slow: a discard from here on wins over this save.
    let since = edit_state_discard_count(&kind, &target);
    let conn = db_conn_write(&app).ok_or_else(|| "db unavailable".to_string())?;
    let updated_at = (now_ms() / 1000) as i64;
    // Which of the files the ops name are trusted right now (a pick, a stored attachment, an app
    // folder) or were already vetted by an earlier save of this state. Only those are allowed again
    // on a restore, so ops a subverted page wrote cannot widen the asset scope.
    let own_dirs = own_storage_dirs(&app, &state);
    let prev = edit_state_prev_vetted(&conn, &kind, &target, &own_dirs);
    let named = edit_state_asset_paths(&ops, &own_dirs);
    // The trust check canonicalizes the roots and every named file: roots and stored keys are taken
    // once, and the filter runs on a blocking worker with no lock held.
    let (roots, stored, marked) = crate::asset_scope::trust_snapshot(&app, &state);
    let vetted: Vec<String> = tauri::async_runtime::spawn_blocking(move || {
        named.into_iter().filter(|p| prev.iter().any(|v| v == p) || crate::asset_scope::source_trusted_unmarked(p, &roots, &stored, &marked)).collect()
    })
    .await
    .map_err(|e| e.to_string())?;
    edit_state_write_unless_discarded(&conn, &kind, &target, size, mtime, &ops, &vetted, updated_at, since)
}
#[tauri::command]
pub(crate) async fn load_edit_state(app: AppHandle, kind: String, target: String, size: i64, mtime: i64) -> Result<Option<String>, String> {
    let conn = db_conn(&app).ok_or_else(|| "db unavailable".to_string())?;
    // A read-only instance (another machine owns the folder) only reads: the re-seal and the
    // discard below would land in the owner's database.
    let may_write = !data_dir_write_blocked_quiet();
    let Some((id, ops)) = edit_state_read_with(&conn, &kind, &target, size, mtime, may_write) else { return Ok(None) };
    // Malformed JSON or an unknown "v" must never reach the editor, which would try to replay
    // operations it cannot understand. Decided here so "usable" is defined in one place; the
    // caller gets an empty editor, and the discard is logged so real corruption stays visible.
    let is_known_version = edit_state_ops_version(&ops) == Some(1);
    if !is_known_version {
        // The file name only: the full path would put the recording location back into
        // the log that sealing the row keeps out of the database.
        let shown = std::path::Path::new(&target).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        append_crash_log(&format!("load_edit_state: discarding unreadable saved state for {shown}"));
        if may_write {
            let _ = conn.execute("DELETE FROM edit_state WHERE id = ?1", params![id]);
        }
        return Ok(None);
    }
    Ok(Some(ops))
}
// File types an editor overlay or section clip can reference. A saved state naming anything else
// is never re-allowed for the asset protocol.
const EDIT_STATE_MEDIA_EXT: [&str; 20] = [
    "png", "jpg", "jpeg", "jfif", "gif", "bmp", "webp", "tif", "tiff", "apng", "ico", "svg", "mp4", "m4v", "webm", "avi", "mov", "mkv", "mpg", "mpeg",
];

// The files a saved editor state points at through its overlays and section clips: each one must
// still exist as a regular file, have a media extension and not name another machine (checked on
// the text first, so a share is never touched). Nothing else the state mentions is returned.
pub(crate) fn edit_state_asset_paths(ops: &str, own_dirs: &[PathBuf]) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(ops) else { return Vec::new() };
    let Some(list) = value.get("ops").and_then(|o| o.as_array()) else { return Vec::new() };
    let mut out: Vec<String> = Vec::new();
    for op in list {
        let tool = op.get("tool").and_then(|v| v.as_str()).unwrap_or("");
        if tool != "clip" && tool != "overlay" {
            continue;
        }
        let Some(raw) = op.get("path").and_then(|v| v.as_str()) else { continue };
        if raw.trim().is_empty() || out.iter().any(|p| p == raw) || is_foreign_network_path(raw, own_dirs) {
            continue;
        }
        let path = Path::new(raw);
        let media = path.extension().and_then(|e| e.to_str()).is_some_and(|e| EDIT_STATE_MEDIA_EXT.contains(&e.to_ascii_lowercase().as_str()));
        if media && fs::metadata(path).is_ok_and(|m| m.is_file()) {
            out.push(raw.to_string());
        }
    }
    out
}

// The files to allow again for a restored state: the ones its ops name (see above) that were also
// trusted when the state was saved. `vetted` None is a row from before that list existed and keeps
// the old rule; Some(list) never adds a path the ops do not name, and an empty list grants nothing.
pub(crate) fn edit_state_reallow_paths(ops: &str, vetted: Option<&[String]>, own_dirs: &[PathBuf]) -> Vec<String> {
    let named = edit_state_asset_paths(ops, own_dirs);
    match vetted {
        None => named,
        Some(list) => named.into_iter().filter(|p| list.iter().any(|v| v == p)).collect(),
    }
}

// The vetted list saved with a row, unsealed. Only no row, or a row from before the column, gives
// None (the old rule); a list that cannot be read, or a query that fails, gives an empty one, so
// nothing is allowed.
#[cfg(test)]
pub(crate) fn edit_state_vetted_read(conn: &Connection, kind: &str, target: &str) -> Option<Vec<String>> {
    edit_state_vetted_by_id(conn, &edit_state_id(kind, target))
}

// The same for the row stored under exactly `id`.
fn edit_state_vetted_by_id(conn: &Connection, id: &str) -> Option<Vec<String>> {
    match conn.query_row("SELECT vetted FROM edit_state WHERE id = ?1", params![id], |r| r.get::<_, Option<String>>(0)) {
        Ok(Some(raw)) => Some(serde_json::from_str::<Vec<String>>(&dec_row(conn, &raw)).unwrap_or_default()),
        Ok(None) | Err(rusqlite::Error::QueryReturnedNoRows) => None,
        Err(_) => Some(Vec::new()),
    }
}

// edit_state_write plus the vetted list, in the same single upsert so a row never exists with new
// ops and a stale list.
#[allow(clippy::too_many_arguments)]
pub(crate) fn edit_state_write_vetted(conn: &Connection, kind: &str, target: &str, size: i64, mtime: i64, ops: &str, vetted: &[String], updated_at: i64) -> Result<(), String> {
    let list = serde_json::to_string(vetted).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO edit_state(id, kind, target, size, mtime, ops, updated_at, vetted) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
         ON CONFLICT(id) DO UPDATE SET target=excluded.target, size=excluded.size, mtime=excluded.mtime, ops=excluded.ops, updated_at=excluded.updated_at, vetted=excluded.vetted",
        params![edit_state_id(kind, target), kind, enc_row(conn, target), size, mtime, enc_row(conn, ops), updated_at, enc_row(conn, &list)],
    )
    .map_err(|e| e.to_string())?;
    let _ = conn.execute("DELETE FROM edit_state WHERE id = ?1", params![edit_state_legacy_id(kind, target)]);
    Ok(())
}

// The files to allow again for the state stored for (kind, target, size, mtime). The paths come
// from the stored row, never from the call, and the vetted list is read from the very row the
// ops came from. The target is a plain string from the page, and the hash of one target is the
// legacy id of that target's real row: a sealed row reached through the legacy spelling is
// somebody else's state and grants nothing; only a row stored in clear keeps the old rule.
pub(crate) fn edit_state_restore_paths(conn: &Connection, kind: &str, target: &str, size: i64, mtime: i64, reseal: bool, own_dirs: &[PathBuf]) -> Vec<String> {
    let Some((id, ops)) = edit_state_read_with(conn, kind, target, size, mtime, reseal) else { return Vec::new() };
    if id != edit_state_id(kind, target) && edit_state_row_is_sealed(conn, &id) {
        return Vec::new();
    }
    let vetted = edit_state_vetted_by_id(conn, &id);
    edit_state_reallow_paths(&ops, vetted.as_deref(), own_dirs)
}

// Whether the row under `id` is stored sealed. A row that cannot be read counts as sealed.
fn edit_state_row_is_sealed(conn: &Connection, id: &str) -> bool {
    conn.query_row("SELECT ops, target FROM edit_state WHERE id = ?1", params![id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map(|(ops, target)| is_sealed(&ops) && is_sealed(&target))
        .unwrap_or(true)
}

// Called by the editor once the user chose to continue with a saved state: the overlay and clip
// files it names are allowed for the asset protocol again (an earlier session's pick is gone).
// The paths come from the stored state, never from the call, and only vetted ones are allowed.
#[tauri::command]
pub(crate) async fn allow_edit_state_files(app: AppHandle, state: State<'_, Db>, kind: String, target: String, size: i64, mtime: i64) -> Result<u32, String> {
    let conn = db_conn(&app).ok_or_else(|| "db unavailable".to_string())?;
    let own_dirs = own_storage_dirs(&app, &state);
    let paths = edit_state_restore_paths(&conn, &kind, &target, size, mtime, !data_dir_write_blocked_quiet(), &own_dirs);
    for p in &paths {
        crate::asset_scope::allow_file(&app, p);
    }
    Ok(paths.len() as u32)
}

// A minimal sniff, not a full parse of every op inside: this table's whole point
// is staying opaque to the individual op shapes JS invents, it only ever needs to
// know "can any of this be understood at all".
pub(crate) fn edit_state_ops_version(ops: &str) -> Option<i64> {
    serde_json::from_str::<serde_json::Value>(ops)
        .ok()?
        .get("v")?
        .as_i64()
}
#[tauri::command]
pub(crate) async fn discard_edit_state(app: AppHandle, kind: String, target: String) -> Result<(), String> {
    let conn = db_conn_write(&app).ok_or_else(|| "db unavailable".to_string())?;
    edit_state_discard(&conn, &kind, &target)
}

// ---- Editor draft autosave ----
// The live row (id = "current"): only one prompt editor modal is open at a time. A draft found at
// launch is parked under its own id ("kept:..."), out of reach of the next editor. prompt_id
// is the edited entry's id, or "neu" for a still-unsaved new entry. Only the text side
// (name/text/variants) is drafted; an attached image stays with the prompt itself.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EditorDraft {
    pub(crate) id: String,
    pub(crate) prompt_id: String,
    pub(crate) name: String,
    pub(crate) text: String,
    pub(crate) variants: String,
    pub(crate) updated_at: i64,
}

// The text side is sealed like a prompt is: a draft holds whatever the user
// was typing, and a plain row would leak it into data.db and every backup.
// Old unsealed rows still read back (dec_str passes plaintext through).
pub(crate) fn editor_draft_write(conn: &Connection, prompt_id: &str, name: &str, text: &str, variants: &str, updated_at: i64) -> Result<(), String> {
    conn.execute(
        "INSERT INTO editor_drafts(id, prompt_id, name, text, variants, updated_at) VALUES('current',?1,?2,?3,?4,?5)
         ON CONFLICT(id) DO UPDATE SET prompt_id=excluded.prompt_id, name=excluded.name, text=excluded.text, variants=excluded.variants, updated_at=excluded.updated_at",
        params![prompt_id, enc_row(conn, name), enc_row(conn, text), enc_row(conn, variants), updated_at],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

#[cfg(test)]
pub(crate) fn editor_draft_read(conn: &Connection) -> Option<EditorDraft> {
    editor_draft_read_with(conn, true)
}

pub(crate) fn editor_draft_park(conn: &Connection) {
    let _ = conn.execute("UPDATE editor_drafts SET id = 'kept:' || lower(hex(randomblob(8))) WHERE id = 'current'", []);
}

// The live row without an id, else the parked draft named by it; never the composer's row.
pub(crate) fn editor_draft_discard(conn: &Connection, id: Option<&str>) -> bool {
    conn.execute("DELETE FROM editor_drafts WHERE id = ?1 AND id != ?2", params![id.unwrap_or("current"), COMPOSER_DRAFT_ID]).is_ok()
}

// The newest readable draft, the live row first. `heal` false is the read-only instance's read: an
// unreadable draft is skipped and a clear one returned as it is, without touching the owner's
// database.
pub(crate) fn editor_draft_read_with(conn: &Connection, heal: bool) -> Option<EditorDraft> {
    let rows: Vec<EditorDraft> = conn
        .prepare(
            "SELECT id, prompt_id, name, text, variants, updated_at FROM editor_drafts WHERE id != ?1
             ORDER BY id = 'current' DESC, updated_at DESC",
        )
        .ok()?
        .query_map(params![COMPOSER_DRAFT_ID], |r| {
            Ok(EditorDraft { id: r.get(0)?, prompt_id: r.get(1)?, name: r.get(2)?, text: r.get(3)?, variants: r.get(4)?, updated_at: r.get(5)? })
        })
        .ok()?
        .filter_map(Result::ok)
        .collect();
    let reader = RowReader::for_conn(conn);
    rows.into_iter().find_map(|raw| {
        let fields = [&raw.name, &raw.text, &raw.variants];
        let (name, text, variants) = (reader.dec(&raw.name), reader.dec(&raw.text), reader.dec(&raw.variants));
        // A sealed draft that no longer decrypts (data.db restored on another account or
        // machine) reads back empty: that is no draft, never an empty one to "restore".
        if fields.iter().any(|v| is_sealed(v)) && name.is_empty() && text.is_empty() && variants.is_empty() {
            // A v2 value while this database has no readable key is unknown, not foreign: the key may
            // come back (another start, a repaired key row), the draft may not.
            let unknown = !reader.has_key() && fields.iter().any(|v| v.starts_with(ENC_PREFIX_V2));
            if heal && !unknown {
                editor_draft_discard(conn, Some(&raw.id));
            }
            return None;
        }
        // An old draft written in clear is sealed on this first read.
        if heal && !fields.iter().all(|v| v.is_empty() || is_sealed(v)) {
            let _ = conn.execute(
                "UPDATE editor_drafts SET name = ?2, text = ?3, variants = ?4 WHERE id = ?1",
                params![raw.id, enc_row(conn, &name), enc_row(conn, &text), enc_row(conn, &variants)],
            );
        }
        Some(EditorDraft { name, text, variants, ..raw })
    })
}

#[tauri::command]
pub(crate) async fn save_editor_draft(app: AppHandle, prompt_id: String, name: String, text: String, variants: String) -> Result<(), String> {
    let conn = db_conn_write(&app).ok_or_else(|| "db unavailable".to_string())?;
    let updated_at = (now_ms() / 1000) as i64;
    editor_draft_write(&conn, &prompt_id, &name, &text, &variants, updated_at)
}

#[tauri::command]
pub(crate) async fn load_editor_draft(app: AppHandle) -> Result<Option<EditorDraft>, String> {
    let conn = db_conn(&app).ok_or_else(|| "db unavailable".to_string())?;
    let heal = !data_dir_write_blocked_quiet();
    if heal {
        editor_draft_park(&conn);
    }
    Ok(editor_draft_read_with(&conn, heal))
}

#[tauri::command]
pub(crate) async fn discard_editor_draft(app: AppHandle, id: Option<String>) -> Result<(), String> {
    let conn = db_conn_write(&app).ok_or_else(|| "db unavailable".to_string())?;
    if !editor_draft_discard(&conn, id.as_deref()) {
        return Err("db unavailable".to_string());
    }
    Ok(())
}

// The composer's unsaved text, kept in its own editor_drafts row so a crash, power loss or forced
// shutdown never loses it. Sealed like the editor draft; an empty text removes the row, so the
// row exists exactly while the field holds text.
const COMPOSER_DRAFT_ID: &str = "composer";

pub(crate) fn composer_draft_write(conn: &Connection, text: &str, updated_at: i64) -> Result<(), String> {
    if text.trim().is_empty() {
        return conn
            .execute("DELETE FROM editor_drafts WHERE id = ?1", params![COMPOSER_DRAFT_ID])
            .map(|_| ())
            .map_err(|e| e.to_string());
    }
    conn.execute(
        "INSERT INTO editor_drafts(id, prompt_id, name, text, variants, updated_at) VALUES(?1,'','',?2,'',?3)
         ON CONFLICT(id) DO UPDATE SET text=excluded.text, updated_at=excluded.updated_at",
        params![COMPOSER_DRAFT_ID, enc_row(conn, text), updated_at],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

// `heal` false is the read-only instance's read: nothing is rewritten or deleted.
pub(crate) fn composer_draft_read_with(conn: &Connection, heal: bool) -> Option<String> {
    let (raw, updated_at): (String, i64) = conn
        .query_row(
            "SELECT text, updated_at FROM editor_drafts WHERE id = ?1",
            params![COMPOSER_DRAFT_ID],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok()?;
    let reader = RowReader::for_conn(conn);
    let text = reader.dec(&raw);
    if text.is_empty() {
        // Sealed on another account or machine: no draft to restore. A v2 value without a readable
        // key is unknown, not foreign, and stays.
        let unknown = !reader.has_key() && raw.starts_with(ENC_PREFIX_V2);
        if heal && !unknown {
            let _ = conn.execute("DELETE FROM editor_drafts WHERE id = ?1", params![COMPOSER_DRAFT_ID]);
        }
        return None;
    }
    if heal && !is_sealed(&raw) {
        let _ = composer_draft_write(conn, &text, updated_at);
    }
    Some(text)
}

#[tauri::command]
pub(crate) async fn save_composer_draft(app: AppHandle, text: String) -> Result<(), String> {
    let conn = db_conn_write(&app).ok_or_else(|| "db unavailable".to_string())?;
    composer_draft_write(&conn, &text, (now_ms() / 1000) as i64)
}

#[tauri::command]
pub(crate) async fn load_composer_draft(app: AppHandle) -> Result<Option<String>, String> {
    let conn = db_conn(&app).ok_or_else(|| "db unavailable".to_string())?;
    Ok(composer_draft_read_with(&conn, !data_dir_write_blocked_quiet()))
}

// Shared by delete_prompt and batch_prompts's "delete" branch: a draft outlives the modal
// that wrote it, so it must not outlive its entry. `matches` decides on the draft's own prompt_id.
// The draft of one prompt, in a single statement (the write of a delete runs it inside its own
// transaction).
pub(crate) fn discard_editor_draft_of(conn: &Connection, prompt_id: &str) {
    let _ = conn.execute("DELETE FROM editor_drafts WHERE id != ?2 AND prompt_id = ?1", params![prompt_id, COMPOSER_DRAFT_ID]);
}

pub(crate) fn discard_editor_draft_if(conn: &Connection, matches: impl Fn(&str) -> bool) {
    let targets: Vec<String> = conn
        .prepare("SELECT prompt_id FROM editor_drafts WHERE id != ?1")
        .and_then(|mut q| q.query_map(params![COMPOSER_DRAFT_ID], |r| r.get::<_, String>(0))?.collect())
        .unwrap_or_default();
    for target in targets.iter().filter(|t| matches(t)) {
        discard_editor_draft_of(conn, target);
    }
}

// Periodic cleanup for edit_state, run through the job scheduler. A row disappears once its
// source file is gone (deleted from the library, swept from the recordings folder, or aged
// out of the "verworfen" folder) without hooks into those call sites. keep_days = 0 means
// "never expire by age" (like trashRetentionDays); a missing file is removed on the next tick
// regardless. A row whose drive or share root cannot be reached stays. `exists` is a parameter so
// a test can use paths that are not real files.
pub(crate) fn sweep_edit_state_conn(conn: &Connection, exists: impl Fn(&str) -> bool, keep_days: f64) -> usize {
    let cutoff = (now_ms() / 1000) as i64 - (keep_days.max(0.0) * 86400.0) as i64;
    let mut stmt = match conn.prepare("SELECT id, target, updated_at FROM edit_state") {
        Ok(s) => s,
        Err(_) => return 0,
    };
    let rows: Vec<(String, String, i64)> = match stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))) {
        Ok(it) => it.filter_map(|r| r.ok()).collect(),
        Err(_) => return 0,
    };
    drop(stmt);
    let mut removed = 0usize;
    let reader = RowReader::for_conn(conn);
    for (id, target, updated_at) in rows {
        // A target this account cannot unseal (the folder was used under another Windows account) says
        // nothing about the file: only age may expire that row.
        let target = reader.dec_strict(&target);
        // An unplugged drive or an offline share says nothing about its files.
        if target.as_ref().is_some_and(|t| !exists(root_of(t))) {
            continue;
        }
        let gone = target.is_some_and(|t| !exists(&t));
        let expired = keep_days > 0.0 && updated_at < cutoff;
        if (gone || expired) && conn.execute("DELETE FROM edit_state WHERE id = ?1", params![id]).is_ok() {
            removed += 1;
        }
    }
    removed
}

// The drive or share root of a path ("C:\", "\\server\share\").
fn root_of(path: &str) -> &str {
    std::path::Path::new(path).ancestors().last().and_then(|r| r.to_str()).unwrap_or(path)
}

// Re-read every round, same as recording_sweep_interval, so a changed value takes
// effect without a restart.
pub(crate) fn edit_state_keep_days(app: &AppHandle) -> f64 {
    app.try_state::<Db>()
        .map(|s| ui_value(&s.lock().unwrap_or_else(|e| e.into_inner()).settings, "editStateKeepDays"))
        .unwrap_or_else(|| ui_default("editStateKeepDays"))
}

// A state's source is there, or its keep marker says a move of it is still to be finished.
pub(crate) fn state_source_present(path: &str) -> bool {
    let path = Path::new(path);
    path.exists() || crate::keep_marker_path(path).exists()
}

pub(crate) fn sweep_edit_state_tick(app: &AppHandle) {
    // "Path missing" is judged on this machine; in a folder another machine owns that would
    // delete the owner's saved editor states.
    let Some(conn) = db_conn_write(app) else { return };
    // After a jump of the clock no row expires by age (0 days); rows of gone files still go.
    let keep = if age_purges_paused() { 0.0 } else { edit_state_keep_days(app) };
    sweep_edit_state_conn(&conn, state_source_present, keep);
}

// The edit-states row's on-demand trigger: runs the same rule as the periodic tick, so a
// click removes exactly what the next tick would have. It returns a row count only, since
// sweep_edit_state_conn reports nothing more.
#[tauri::command(async)]
pub(crate) fn sweep_edit_states_now(app: AppHandle) -> u32 {
    if data_dir_write_blocked(&app) {
        return 0;
    }
    let Some(conn) = db_conn_write(&app) else { return 0 };
    sweep_edit_state_conn(&conn, state_source_present, edit_state_keep_days(&app)) as u32
}

// Emergency purge: something sensitive (a password) in the clipboard inbox may also sit in
// the rotating backup snapshots, DPAPI-sealed but on disk. This walks every backup folder,
// opens its snapshot, deletes clip_inbox rows if any, and VACUUMs so the bytes are really
// overwritten (a bare DELETE leaves them in SQLite's free pages). Returns (purged, failed):
// a snapshot that could not be opened, or a scrub not confirmed written back, must never be
// folded into "nothing to purge", so the caller can tell which backups may still hold the data.
#[tauri::command]
pub(crate) async fn purge_clip_inbox_from_backups(app: AppHandle) -> Result<(usize, usize), String> {
    // The scrub rewrites every snapshot: not in a folder another machine owns.
    if data_dir_write_blocked(&app) {
        return Err("readonly".to_string());
    }
    Ok(purge_clip_inbox_from_backups_impl(&backups_dir(&app)))
}

// Empties clip_inbox in one snapshot and repacks it so the freed pages are
// overwritten. Some(rows removed) only when both steps worked: a delete whose
// repack failed leaves the old bytes in the free pages, so it is no scrub.
pub(crate) fn scrub_clip_inbox(conn: &Connection) -> Option<i64> {
    let removed = conn.execute("DELETE FROM clip_inbox", []).ok()? as i64;
    if removed > 0 && conn.execute("VACUUM", []).is_err() {
        return None;
    }
    Some(removed)
}

pub(crate) fn purge_clip_inbox_from_backups_impl(dir: &std::path::Path) -> (usize, usize) {
    let mut purged = 0usize;
    let mut failed = 0usize;
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let folder = entry.path();
        if !folder.is_dir() {
            continue;
        }
        let Some(db) = backup_db_file(&folder) else { continue };
        let is_gz = db.extension().is_some_and(|e| e == "gz");
        let staged_tmp = folder.join("purge.tmp");
        let staged = if is_gz {
            match gunzip_to(&db, &staged_tmp) {
                Ok(()) => staged_tmp.clone(),
                // Could not even look inside: count as a failure, since it might hold exactly what this scrubs.
                Err(_) => {
                    failed += 1;
                    // The half-written copy holds clip text in plain form: it must not stay.
                    log_err("drafts remove file staged_tmp", fs::remove_file(&staged_tmp));
                    continue;
                }
            }
        } else {
            db.clone()
        };
        let mut removed = 0i64;
        let mut inspected = false;
        if let Ok(conn) = Connection::open(&staged) {
            let has_table: Result<i64, _> = conn.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='clip_inbox'",
                [],
                |r| r.get(0),
            );
            match has_table {
                Ok(0) => inspected = true, // genuinely nothing to remove, not a failure
                Ok(_) => {
                    // None here means "could not confirm the rows are actually gone"
                    // (the delete or the repack failed): inspected stays false,
                    // counted as a failure below.
                    if let Some(n) = scrub_clip_inbox(&conn) {
                        inspected = true;
                        removed = n;
                    }
                }
                // A damaged or locked snapshot may still hold the text.
                Err(_) => {}
            }
        }
        if !inspected {
            failed += 1;
        } else if removed > 0 {
            let repacked = if is_gz { gzip_to(&staged, &db) } else { Ok(()) };
            if repacked.is_ok() {
                purged += 1;
            } else {
                // Scrubbed in the decompressed copy, but it never made it back
                // into the actual backup file: the original rows are untouched.
                failed += 1;
            }
        }
        if is_gz {
            log_err("drafts remove file staged_tmp", fs::remove_file(&staged_tmp));
        }
    }
    (purged, failed)
}
