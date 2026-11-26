use super::*;

// Whether any copy-history row exists; an unreadable table counts as yes, so an
// unsure case is treated as an existing install.
pub(crate) fn copy_log_has_rows(conn: &Connection) -> bool {
    conn.query_row("SELECT EXISTS(SELECT 1 FROM copy_log)", [], |r| r.get::<_, i64>(0))
        .map(|v| v != 0)
        .unwrap_or(true)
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

// Copy counts for the last `days` days, oldest first, zero-filled: one GROUP BY by
// day-since-epoch merged against a dense day range in Rust. `offset_secs` is the local offset
// from UTC, so a day is the user's calendar day; each returned `ts` is that day's midnight on
// the local civil timeline (it prints as the local date).
pub(crate) fn db_daily_copies(conn: &Connection, days: u32, offset_secs: i64) -> Vec<DayCount> {
    const DAY: u64 = 86400;
    let today_bucket = (now_secs() as i64 + offset_secs).max(0) as u64 / DAY;
    let start_bucket = today_bucket.saturating_sub((days as u64).saturating_sub(1));
    let mut counts: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT (ts + ?2) / 86400, COUNT(*) FROM copy_log WHERE ts >= ?1 GROUP BY (ts + ?2) / 86400") {
        if let Ok(rows) = stmt.query_map(params![(start_bucket * DAY) as i64 - offset_secs, offset_secs], |r| {
            Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as usize))
        }) {
            counts.extend(rows.flatten());
        }
    }
    (0..days as u64)
        .map(|i| {
            let bucket = start_bucket + i;
            DayCount { ts: bucket * DAY, count: counts.get(&bucket).copied().unwrap_or(0) }
        })
        .collect()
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
    if USAGE_DAILY_PRUNED_DAY.swap(today, std::sync::atomic::Ordering::Relaxed) != today {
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
