use super::*;

// Whether any copy-history row exists; an unreadable table counts as yes, so an
// unsure case is treated as an existing install.
pub(crate) fn copy_log_has_rows(conn: &Connection) -> bool {
    conn.query_row("SELECT EXISTS(SELECT 1 FROM copy_log)", [], |r| r.get::<_, i64>(0))
        .map(|v| v != 0)
        .unwrap_or(true)
}

// How long the app may go without a start and still purge by age. A bigger gap is more likely a
// wrong clock than a long break, and what a purge takes does not come back.
pub(crate) const PURGE_CLOCK_MAX_GAP_SECS: u64 = 30 * 86_400;

// How long the purges stay paused after such a gap, counted by the new clock.
const PURGE_PAUSE_SECS: u64 = 3 * 86_400;
// A date this far before the one the gap was seen at means the clock went back.
const PURGE_CLOCK_BACK_SECS: u64 = 86_400;

fn meta_secs(conn: &Connection, key: &str) -> Option<u64> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| r.get::<_, String>(0)).ok().and_then(|v| v.parse().ok())
}

// Records this start's time and says whether the age-based purges may run in it: not from the
// start that lies further past the recorded one than the limit until the pause is over or the
// clock goes back. `record` is false where this process may not write into the data folder.
pub(crate) fn purge_clock_check(conn: &Connection, now: u64, record: bool) -> bool {
    let jumped = meta_secs(conn, "purge_clock").is_some_and(|last| now.saturating_sub(last) > PURGE_CLOCK_MAX_GAP_SECS);
    let paused_from = if jumped {
        Some(now)
    } else {
        meta_secs(conn, "purge_jump").filter(|seen| now + PURGE_CLOCK_BACK_SECS >= *seen && now.saturating_sub(*seen) < PURGE_PAUSE_SECS)
    };
    if record {
        let write = |key: &str, value: u64| conn.execute("INSERT OR REPLACE INTO meta(key, value) VALUES(?1, ?2)", params![key, value.to_string()]);
        let paused = match paused_from {
            Some(seen) => write("purge_jump", seen),
            None => conn.execute("DELETE FROM meta WHERE key = 'purge_jump'", []),
        };
        if let Err(e) = write("purge_clock", now).and(paused) {
            append_crash_log(&format!("could not record the start time: {e}"));
        }
    }
    paused_from.is_none()
}

// Set for the rest of the run once a load found such a gap: a later load in the same run sees
// the time just recorded and must not undo it.
static AGE_PURGES_PAUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn pause_age_purges_after_clock_jump(conn: &Connection, now: u64, record: bool) {
    if !purge_clock_check(conn, now, record) {
        AGE_PURGES_PAUSED.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

// True while the trash, copy history and daily counts must not be purged by age.
pub(crate) fn age_purges_paused() -> bool {
    AGE_PURGES_PAUSED.load(std::sync::atomic::Ordering::Relaxed)
}

// Trim the history to the cap (the newest cap rows by rowid, which is insertion order) and the
// retention window. The cutoff is found by position, so rowid gaps left by deleted entries
// never make the history keep fewer rows than the cap. Steady state deletes at most one row
// per call.
pub(crate) fn db_trim_copy(conn: &Connection, cap: usize, cutoff: Option<u64>) -> rusqlite::Result<()> {
    if cap == 0 {
        conn.execute("DELETE FROM copy_log", [])?;
        return Ok(());
    }
    conn.execute(
        "DELETE FROM copy_log WHERE rowid < (SELECT rowid FROM copy_log ORDER BY rowid DESC LIMIT 1 OFFSET ?1)",
        params![cap as i64 - 1],
    )?;
    if let Some(c) = cutoff {
        conn.execute("DELETE FROM copy_log WHERE ts > 0 AND ts < ?1", params![c as i64])?;
    }
    Ok(())
}

// Append one copy event, then trim to the cap and the retention window.
pub(crate) fn db_append_copy(conn: &Connection, entry: &CopyEntry, cap: usize, cutoff: Option<u64>) -> rusqlite::Result<()> {
    conn.execute("INSERT INTO copy_log(ts, id) VALUES(?1, ?2)", params![entry.ts as i64, entry.id])?;
    db_trim_copy(conn, cap, cutoff)
}

// One journal row as shown in the UI. Unlike CopyEntry it carries the rowid, which a
// delete needs to target the exact row in grouped mode.
#[derive(Serialize)]
pub(crate) struct JournalEntry {
    pub(crate) rowid: i64,
    pub(crate) id: String,
    pub(crate) ts: u64,
}

// ---- Per-day copy counts for the statistics periods ----
// Counted only while the usage statistics are on, independent of the copy history (its own
// cap and retention do not apply); rows older than USAGE_DAILY_KEEP_DAYS are dropped.
pub(crate) const USAGE_DAILY_KEEP_DAYS: u64 = 400;

// The local-day bucket of a moment, the same one db_daily_copies_by_id groups by.
pub(crate) fn usage_day(ts: u64, offset_secs: i64) -> u64 {
    (ts as i64 + offset_secs).max(0) as u64 / 86400
}

// One copy of prompt `id` on local day `day`.
pub(crate) fn db_usage_daily_add(conn: &Connection, day: u64, id: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO usage_daily(day, id, n) VALUES(?1, ?2, 1) ON CONFLICT(day, id) DO UPDATE SET n = n + 1",
        params![day as i64, id],
    )
    .map(|_| ())
}

// Drops the rows older than the retention window.
pub(crate) fn db_usage_daily_prune(conn: &Connection, today: u64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM usage_daily WHERE day < ?1", params![today.saturating_sub(USAGE_DAILY_KEEP_DAYS) as i64])
        .map(|_| ())
}

// One-time seed from the copy history already on disk, so the periods are not empty right after
// the update. Marker and rows commit together; a table that already holds rows is only marked.
pub(crate) fn db_seed_usage_daily_once(conn: &Connection, offset_secs: i64) -> rusqlite::Result<()> {
    if conn.query_row("SELECT 1 FROM meta WHERE key='usage_daily_seeded'", [], |_| Ok(())).is_ok() {
        return Ok(());
    }
    let tx = conn.unchecked_transaction()?;
    let has_rows = tx.query_row("SELECT EXISTS(SELECT 1 FROM usage_daily)", [], |r| r.get::<_, i64>(0))? != 0;
    if !has_rows {
        // A row without a timestamp (timestamps switched off) has no day and is skipped.
        tx.execute(
            "INSERT INTO usage_daily(day, id, n) SELECT (ts + ?1) / 86400, id, COUNT(*) FROM copy_log WHERE ts > 0 GROUP BY 1, 2",
            params![offset_secs],
        )?;
    }
    tx.execute("INSERT OR REPLACE INTO meta(key, value) VALUES('usage_daily_seeded', '1')", [])?;
    tx.commit()
}

// Day of the last prune in this process: the delete runs at most once per local day.
static USAGE_DAILY_PRUNED_DAY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

// Counts one copy of `id` at `now`: seeds once, upserts today's row, prunes once per day.
pub(crate) fn db_usage_daily_record(conn: &Connection, id: &str, now: u64, offset_secs: i64) -> rusqlite::Result<()> {
    db_seed_usage_daily_once(conn, offset_secs)?;
    let today = usage_day(now, offset_secs);
    db_usage_daily_add(conn, today, id)?;
    if !age_purges_paused() && USAGE_DAILY_PRUNED_DAY.swap(today, std::sync::atomic::Ordering::Relaxed) != today {
        db_usage_daily_prune(conn, today)?;
    }
    Ok(())
}

// (day, id, n) rows from `from_day` on.
pub(crate) fn db_usage_daily_rows(conn: &Connection, from_day: u64) -> Vec<(u64, String, usize)> {
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT day, id, n FROM usage_daily WHERE day >= ?1") {
        if let Ok(rows) = stmt.query_map(params![from_day as i64], |r| {
            Ok((r.get::<_, i64>(0)?.max(0) as u64, r.get::<_, String>(1)?, r.get::<_, i64>(2)?.max(0) as usize))
        }) {
            out.extend(rows.flatten());
        }
    }
    out
}

// Whether any per-day row exists (the periods then read from it instead of the copy history).
pub(crate) fn db_usage_daily_has_rows(conn: &Connection) -> bool {
    conn.query_row("SELECT EXISTS(SELECT 1 FROM usage_daily)", [], |r| r.get::<_, i64>(0)).map(|v| v != 0).unwrap_or(false)
}

// The oldest local day that has a per-day row.
pub(crate) fn db_usage_daily_min_day(conn: &Connection) -> Option<u64> {
    conn.query_row("SELECT MIN(day) FROM usage_daily", [], |r| r.get::<_, Option<i64>>(0)).ok().flatten().map(|d| d.max(0) as u64)
}

// Undo of "clear copy history": the snapshot's counts are added to what was counted since.
pub(crate) fn db_restore_usage_daily(conn: &Connection, rows: &[(u64, String, usize)]) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    for (day, id, n) in rows {
        tx.execute(
            "INSERT INTO usage_daily(day, id, n) VALUES(?1, ?2, ?3) ON CONFLICT(day, id) DO UPDATE SET n = n + excluded.n",
            params![*day as i64, id, *n as i64],
        )?;
    }
    tx.commit()
}

// Newest copy events for the journal. grouped = one row per prompt (its most
// recent copy); otherwise every event. Capped so the UI never renders millions.
pub(crate) fn db_recent_copies(conn: &Connection, limit: usize, grouped: bool) -> Vec<JournalEntry> {
    let sql = if grouped {
        // The whole newest row per prompt, not MAX(rowid) beside a separately computed MAX(ts),
        // which could pair a delete target with another copy's timestamp.
        "SELECT rowid, id, ts FROM copy_log
         WHERE rowid IN (SELECT MAX(rowid) FROM copy_log GROUP BY id)
         ORDER BY rowid DESC LIMIT ?1"
    } else {
        "SELECT rowid, id, ts FROM copy_log ORDER BY rowid DESC LIMIT ?1"
    };
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(sql) {
        if let Ok(rows) = stmt.query_map(params![limit as i64], |r| {
            Ok(JournalEntry { rowid: r.get(0)?, id: r.get(1)?, ts: r.get::<_, i64>(2)? as u64 })
        }) {
            out.extend(rows.flatten());
        }
    }
    out
}
