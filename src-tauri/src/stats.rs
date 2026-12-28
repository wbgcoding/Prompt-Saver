use super::*;

// ---- Usage statistics ----
#[derive(Serialize)]
pub(crate) struct StatBar {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) count: u32,
}
// One day's copy count. `ts` is that local day's midnight on the local civil timeline (unix
// seconds shifted by the zone offset), so it prints as the user's calendar date.
#[derive(Serialize)]
pub(crate) struct DayCount {
    pub(crate) ts: u64,
    pub(crate) count: usize,
}
// What the statistics dialog shows; the full numbers live in the export.
#[derive(Serialize)]
pub(crate) struct UsageStats {
    pub(crate) total_prompts: usize,
    pub(crate) copies7: u64,
    pub(crate) top: Vec<StatBar>,
    pub(crate) never_used: Vec<StatBar>,
    pub(crate) copies_today: u64,
    pub(crate) copies30: u64,
    // The chart of the chosen period, oldest first: one entry per local day (7, 30), per week
    // (12 months) or per month (all time, from the first per-day row; empty without one).
    pub(crate) daily: Vec<DayCount>,
    // The chosen period in days (0 = all time) and the copies counted inside it.
    pub(crate) period_days: u32,
    pub(crate) period_copies: u64,
    // Local midnight (written as UTC) of the oldest per-day row, and of the period's first day.
    pub(crate) data_since: Option<u64>,
    pub(crate) period_start: Option<u64>,
    // Every tool used at least once, most used first.
    pub(crate) tools: Vec<ToolStat>,
    #[serde(flatten)]
    pub(crate) summary: UsageSummary,
}

// One counted tool for the dashboard: its key (the UI maps it to a label), uses, last use.
#[derive(Serialize, Debug, PartialEq)]
pub(crate) struct ToolStat {
    pub(crate) name: String,
    pub(crate) count: u32,
    pub(crate) last_used: u64,
}

// The used tools, most used first, ties by key so the order is stable.
pub(crate) fn used_tools(usage: &std::collections::HashMap<String, u32>, last_used: &std::collections::HashMap<String, u64>) -> Vec<ToolStat> {
    let mut out: Vec<ToolStat> = TOOL_KEYS
        .iter()
        .filter_map(|k| {
            let key = tool_usage_key(k);
            let count = usage.get(&key).copied().unwrap_or(0);
            (count > 0).then(|| ToolStat { name: (*k).to_string(), count, last_used: last_used.get(&key).copied().unwrap_or(0) })
        })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    out
}

// Library-wide figures the dashboard shows beside the copy counts.
#[derive(Serialize, Default, Debug, PartialEq)]
pub(crate) struct UsageSummary {
    // Sum of every current prompt's copy counter (all time, not limited by the copy history).
    pub(crate) copies_total: u64,
    pub(crate) used_prompts: usize,
    pub(crate) favorites: usize,
    pub(crate) archived: usize,
}

pub(crate) fn usage_summary(prompts: &[Prompt], usage: &std::collections::HashMap<String, u32>, archive_tag_key: Option<&str>) -> UsageSummary {
    let mut out = UsageSummary::default();
    for p in prompts {
        let n = usage.get(&p.id).copied().unwrap_or(0);
        out.copies_total += u64::from(n);
        if n > 0 {
            out.used_prompts += 1;
        }
        if p.favorite {
            out.favorites += 1;
        }
        if is_archived(p, archive_tag_key) {
            out.archived += 1;
        }
    }
    out
}

// ---- Most-used tools ----
// The functions this counts, in the same usage/last_used maps a prompt copy uses (see
// record_tool_usage), under a key namespace no real prompt id can collide with (ids come
// from gen_id(), never the fixed "tool:" prefix). It is also the single list a test checks
// counted keys against, so a new tool call site cannot go uncounted unnoticed.
pub(crate) const TOOL_KEYS: [&str; 13] = [
    "screenshot",
    "screenshot_editor",
    "ocr",
    "recording_start",
    "video_editor",
    "video_export",
    "dictation",
    "color_pick",
    "chain",
    "rotation_advance",
    "folder_create",
    "duplicate_finder",
    "backup_create",
];

pub(crate) fn tool_usage_key(tool: &str) -> String {
    format!("tool:{tool}")
}

// Same "must be explicitly turned on" reading as the frontend's own shipsOn:
// an opt-in flag defaults to off, so only an explicit `true` counts as on.
pub(crate) fn tool_usage_enabled(settings: &Settings) -> bool {
    settings.ui_flags.get("usageStats") == Some(&true)
}

// The increment itself, apart from the command below so it is testable without a mock
// Tauri runtime (State<'_, Db> cannot be built in a unit test).
pub(crate) fn apply_tool_usage(settings: &mut Settings, tool: &str) {
    let key = tool_usage_key(tool);
    let slot = settings.usage.entry(key.clone()).or_insert(0);
    *slot += 1;
    settings.last_used.insert(key, now_secs());
}

// Record one use of a tool, called by the UI right after the action succeeds. Does nothing
// while usage statistics are off: unlike record_copy's usage/last_used (always collected),
// this counter set exists only for the dashboard, so nothing of it should survive the
// switch being off.
#[tauri::command]
pub(crate) async fn record_tool_usage(state: State<'_, Db>, tool: String) -> Result<(), String> {
    if !TOOL_KEYS.contains(&tool.as_str()) {
        return Err("unknown-tool".to_string());
    }
    let mut store = lock(&state);
    if !tool_usage_enabled(&store.settings) {
        return Ok(());
    }
    apply_tool_usage(&mut store.settings, &tool);
    save_settings_soon();
    Ok(())
}

// Coarse type of a prompt for the statistics breakdown.
pub(crate) fn prompt_stat_type(p: &Prompt) -> &'static str {
    if !p.file_path.is_empty() {
        let lc = p.file_path.to_lowercase();
        if [".mp4", ".webm", ".mkv", ".mov", ".avi", ".m4v"].iter().any(|e| lc.ends_with(e)) {
            "video"
        } else if lc.ends_with(".pdf") {
            "pdf"
        } else if [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".tiff", ".tga", ".ico"].iter().any(|e| lc.ends_with(e)) {
            "image"
        } else {
            "file"
        }
    } else if !p.image.is_empty() {
        "image"
    } else {
        "text"
    }
}

// Copies per local day and prompt over the last `days` days: the first day's bucket and
// (bucket, id, count) rows. Read without the store lock; filtered to live ids afterwards.
pub(crate) fn db_daily_copies_by_id(conn: &rusqlite::Connection, days: u32, offset_secs: i64) -> (u64, Vec<(u64, String, usize)>) {
    const DAY: u64 = 86400;
    let today_bucket = (now_secs() as i64 + offset_secs).max(0) as u64 / DAY;
    let start = today_bucket.saturating_sub(u64::from(days).saturating_sub(1));
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT (ts + ?2) / 86400, id, COUNT(*) FROM copy_log WHERE ts >= ?1 GROUP BY 1, 2") {
        if let Ok(rows) = stmt.query_map(params![(start * DAY) as i64 - offset_secs, offset_secs], |r| {
            Ok((r.get::<_, i64>(0)? as u64, r.get::<_, String>(1)?, r.get::<_, i64>(2)? as usize))
        }) {
            out.extend(rows.flatten());
        }
    }
    (start, out)
}

// One DayCount per day from `start`, summing only the rows whose id is in `live`.
pub(crate) fn live_daily_counts(start: u64, days: u32, rows: &[(u64, String, usize)], live: &std::collections::HashSet<&str>) -> Vec<DayCount> {
    const DAY: u64 = 86400;
    let mut counts = vec![0usize; days as usize];
    for (bucket, id, n) in rows {
        if live.contains(id.as_str()) {
            if let Some(slot) = bucket.checked_sub(start).and_then(|i| counts.get_mut(i as usize)) {
                *slot += n;
            }
        }
    }
    counts.into_iter().enumerate().map(|(i, count)| DayCount { ts: (start + i as u64) * DAY, count }).collect()
}

// Where the last `days` days are counted: the per-day table once it holds anything (read from
// `from_day` on, for periods that reach further back), else the copy history. The dashboard and
// the export both read this, so they name the same numbers.
pub(crate) struct DaySource {
    pub(crate) counted: bool,
    pub(crate) start: u64,
    pub(crate) rows: Vec<(u64, String, usize)>,
}

pub(crate) fn db_day_source(conn: &rusqlite::Connection, offset_secs: i64, days: u32, from_day: u64) -> DaySource {
    if db_usage_daily_has_rows(conn) {
        let start = usage_day(now_secs(), offset_secs).saturating_sub(u64::from(days).saturating_sub(1));
        DaySource { counted: true, start, rows: db_usage_daily_rows(conn, from_day) }
    } else {
        let (start, rows) = db_daily_copies_by_id(conn, days, offset_secs);
        DaySource { counted: false, start, rows }
    }
}

// The exported copies per day, oldest first, of prompts still in the library.
pub(crate) fn export_daily(conn: &rusqlite::Connection, days: u32, offset_secs: i64, live: &std::collections::HashSet<&str>) -> Vec<DayCount> {
    let from_day = usage_day(now_secs(), offset_secs).saturating_sub(u64::from(days).saturating_sub(1));
    let source = db_day_source(conn, offset_secs, days, from_day);
    live_daily_counts(source.start, days, &source.rows, live)
}

// ---- Statistics periods ----
// The period the dashboard asks for: the last n local days (7, 30), the last 52 calendar weeks
// ("12 months", 365 and up) or everything counted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum StatsPeriod {
    Days(u32),
    Year,
    All,
}

// `None` and 0 mean all time; anything from 365 up is the weekly year view.
pub(crate) fn stats_period(days: Option<u32>) -> StatsPeriod {
    match days {
        None | Some(0) => StatsPeriod::All,
        Some(n) if n >= 365 => StatsPeriod::Year,
        Some(n) => StatsPeriod::Days(n),
    }
}

// Weeks run Monday to Sunday: day 0 (1970-01-01) is a Thursday, hence the shift of three.
fn week_of(day: u64) -> u64 {
    (day + 3) / 7
}
fn week_start_day(week: u64) -> u64 {
    (week * 7).saturating_sub(3)
}
const YEAR_WEEKS: u64 = 52;

// First local day a period covers (None = no lower bound).
pub(crate) fn period_start_day(today: u64, period: StatsPeriod) -> Option<u64> {
    match period {
        StatsPeriod::Days(n) => Some(today.saturating_sub(u64::from(n).saturating_sub(1))),
        StatsPeriod::Year => Some(week_start_day(week_of(today).saturating_sub(YEAR_WEEKS - 1))),
        StatsPeriod::All => None,
    }
}

// Year and month of a day count (the calendar helper the backup rotation already uses).
fn month_index(day: u64) -> i64 {
    let (y, m, _) = crate::backups::civil_from_days(day as i64);
    i64::from(y) * 12 + i64::from(m) - 1
}
fn month_start_day(index: i64) -> u64 {
    crate::backups::days_from_civil(index.div_euclid(12), index.rem_euclid(12) + 1, 1).max(0) as u64
}

// The chart of a period from its per-day rows (day, id, n), counting only ids in `live`:
// days for 7/30, 52 weeks for the year, months from the oldest row for all time.
pub(crate) fn period_daily(rows: &[(u64, String, usize)], today: u64, period: StatsPeriod, live: &std::collections::HashSet<&str>) -> Vec<DayCount> {
    const DAY: u64 = 86400;
    match period {
        StatsPeriod::Days(n) => live_daily_counts(period_start_day(today, period).unwrap_or(0), n, rows, live),
        StatsPeriod::Year => {
            let last = week_of(today);
            let first = last.saturating_sub(YEAR_WEEKS - 1);
            let mut counts = vec![0usize; (last - first + 1) as usize];
            for (day, id, n) in rows {
                if live.contains(id.as_str()) {
                    if let Some(slot) = week_of(*day).checked_sub(first).and_then(|i| counts.get_mut(i as usize)) {
                        *slot += n;
                    }
                }
            }
            counts.into_iter().enumerate().map(|(i, count)| DayCount { ts: week_start_day(first + i as u64) * DAY, count }).collect()
        }
        StatsPeriod::All => {
            let Some(oldest) = rows.iter().map(|r| r.0).min() else { return Vec::new() };
            let first = month_index(oldest);
            let last = month_index(today).max(first);
            let mut counts = vec![0usize; (last - first + 1) as usize];
            for (day, id, n) in rows {
                if live.contains(id.as_str()) {
                    if let Some(slot) = usize::try_from(month_index(*day) - first).ok().and_then(|i| counts.get_mut(i)) {
                        *slot += n;
                    }
                }
            }
            counts.into_iter().enumerate().map(|(i, count)| DayCount { ts: month_start_day(first + i as i64) * DAY, count }).collect()
        }
    }
}

// Copies per live prompt inside a period (`start` = first day, None = no lower bound).
pub(crate) fn period_totals<'a>(rows: &'a [(u64, String, usize)], start: Option<u64>, live: &std::collections::HashSet<&str>) -> std::collections::HashMap<&'a str, u64> {
    let mut out: std::collections::HashMap<&str, u64> = std::collections::HashMap::new();
    for (day, id, n) in rows {
        if start.is_none_or(|s| *day >= s) && live.contains(id.as_str()) {
            *out.entry(id.as_str()).or_insert(0) += *n as u64;
        }
    }
    out
}

fn bar_count(n: u64) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

// The prompts copied inside the period, most copied first, ties by name.
pub(crate) fn period_top(prompts: &[Prompt], totals: &std::collections::HashMap<&str, u64>, top_n: usize) -> Vec<StatBar> {
    let mut used: Vec<&Prompt> = prompts.iter().filter(|p| totals.get(p.id.as_str()).copied().unwrap_or(0) > 0).collect();
    used.sort_by_cached_key(|p| (std::cmp::Reverse(totals.get(p.id.as_str()).copied().unwrap_or(0)), stats_display_name(p).to_lowercase()));
    used.iter()
        .take(top_n)
        .map(|p| StatBar { id: p.id.clone(), name: stats_display_name(p), count: bar_count(totals.get(p.id.as_str()).copied().unwrap_or(0)) })
        .collect()
}

// Live, non-archived prompts without a copy inside the period.
pub(crate) fn period_never_used(prompts: &[Prompt], totals: &std::collections::HashMap<&str, u64>, archive_tag_key: Option<&str>, limit: usize) -> Vec<StatBar> {
    let mut out: Vec<StatBar> = prompts
        .iter()
        .filter(|p| totals.get(p.id.as_str()).copied().unwrap_or(0) == 0)
        .filter(|p| !is_archived(p, archive_tag_key))
        .map(|p| StatBar { id: p.id.clone(), name: stats_display_name(p), count: 0 })
        .collect();
    out.truncate(limit);
    out
}

// What usage_stats reads from SQLite, off the store lock.
struct StatsReads {
    days: Option<DaySource>,
    oldest_day: Option<u64>,
}

// Aggregate everything in Rust so a 1000-prompt library returns one compact struct.
#[tauri::command]
pub(crate) async fn usage_stats(app: AppHandle, state: State<'_, Db>, top_n: usize, period_days: Option<u32>) -> Result<UsageStats, String> {
    let period = stats_period(period_days);
    // Local calendar days, so "today" starts at the user's midnight.
    let offset = local_utc_offset_secs();
    let today = usage_day(now_secs(), offset);
    // The first day any figure needs: the period and the 30 days behind today/7/30.
    let from_day = period_start_day(today, period).map_or(0, |s| s.min(today.saturating_sub(29)));
    let counting = tool_usage_enabled(&lock(&state).settings);
    // The first open after the update fills the per-day table from the copy history.
    if counting && !data_dir_write_blocked_quiet() {
        if let Some(conn) = db_conn_write(&app) {
            let _ = db_seed_usage_daily_once(&conn, offset);
        }
    }
    // The per-day counts and the copy journal live in SQLite and do not need the in-memory
    // store, so they are read before the store is locked; running the queries under that lock
    // made every copy and save wait for the statistics dialog to open.
    let reads = db_conn(&app).map(|c| {
        let days = db_day_source(&c, offset, 30, from_day);
        let oldest_day = if days.counted { db_usage_daily_min_day(&c) } else { None };
        StatsReads { days: Some(days), oldest_day }
    });
    let reads = reads.unwrap_or(StatsReads { days: None, oldest_day: None });
    let counted = reads.days.as_ref().is_some_and(|d| d.counted);
    // Per-day rows back the longer periods too; history rows only stand in for the 30 days.
    let rows: &[(u64, String, usize)] = match &reads.days {
        Some(d) if d.counted => &d.rows,
        _ => &[],
    };

    let store = lock(&state);
    let usage = &store.settings.usage;
    let name_of = stats_display_name;
    let total_prompts = store.prompts.len();
    // An archived-and-unused prompt is not flagged here too: the user
    // already set it aside on purpose, so it does not need a second nudge.
    let archive_tag_key = store.settings.ui_texts.get("archiveTag").map(|s| tag_key(s));
    let never_limit = top_n.max(10) * 2;
    // Only copies of prompts still in the library, like the all-time total beside them, so a
    // deleted prompt's copies cannot make "today" larger than "all time".
    let live: std::collections::HashSet<&str> = store.prompts.iter().map(|p| p.id.as_str()).collect();
    let summary = usage_summary(&store.prompts, usage, archive_tag_key.as_deref());
    let (top, never_used, period_copies) = if period == StatsPeriod::All {
        // All time: the lifetime counters, which also cover the time before the per-day table.
        let mut used: Vec<&Prompt> = store.prompts.iter().filter(|p| usage.get(&p.id).copied().unwrap_or(0) > 0).collect();
        // The lowercase name is built once per row, not twice per comparison under the lock.
        used.sort_by_cached_key(|p| (std::cmp::Reverse(usage.get(&p.id).copied().unwrap_or(0)), name_of(p).to_lowercase()));
        let top: Vec<StatBar> = used
            .iter()
            .take(top_n)
            .map(|p| StatBar { id: p.id.clone(), name: name_of(p), count: usage.get(&p.id).copied().unwrap_or(0) })
            .collect();
        let mut never_used: Vec<StatBar> = store
            .prompts
            .iter()
            // Never copied: not "not lately", so the list means exactly what it says.
            .filter(|p| usage.get(&p.id).copied().unwrap_or(0) == 0)
            .filter(|p| !is_archived(p, archive_tag_key.as_deref()))
            .map(|p| StatBar { id: p.id.clone(), name: name_of(p), count: 0 })
            .collect();
        never_used.truncate(never_limit);
        (top, never_used, summary.copies_total)
    } else {
        let totals = period_totals(rows, period_start_day(today, period), &live);
        let copies = totals.values().sum();
        (
            period_top(&store.prompts, &totals, top_n),
            period_never_used(&store.prompts, &totals, archive_tag_key.as_deref(), never_limit),
            copies,
        )
    };
    // Today/7/30 come from the per-day counts once they exist, else from the copy history.
    let days30 = reads.days.as_ref().map(|d| live_daily_counts(d.start, 30, &d.rows, &live)).unwrap_or_default();
    let copies_today = days30.last().map(|d| d.count as u64).unwrap_or(0);
    let copies7 = days30.iter().rev().take(7).map(|d| d.count as u64).sum();
    let copies30 = days30.iter().map(|d| d.count as u64).sum();
    let daily = if counted { period_daily(rows, today, period, &live) } else { Vec::new() };
    let tools = used_tools(usage, &store.settings.last_used);
    Ok(UsageStats {
        total_prompts,
        copies7,
        top,
        never_used,
        copies_today,
        copies30,
        daily,
        period_days: match period {
            StatsPeriod::Days(n) => n,
            StatsPeriod::Year => 365,
            StatsPeriod::All => 0,
        },
        period_copies,
        data_since: reads.oldest_day.map(|d| d * 86400),
        period_start: period_start_day(today, period).map(|d| d * 86400),
        tools,
        summary,
    })
}

// ---- Usage statistics export ----
// One row per prompt (not just the dashboard's top-N) plus the daily copy counts of the
// last 14 days and every tool counter, for a spreadsheet someone can sort and filter.
// `last_used`/`ts` stay raw unix seconds: the dashboard formats them through Intl on the JS
// side, and a calendar calculation here would be a second place for leap-year bugs.
#[derive(Serialize)]
pub(crate) struct StatsExportEntry {
    pub(crate) name: String,
    pub(crate) copies: u32,
    pub(crate) last_used: u64,
}

// The label a statistics row shows. A confidential prompt's text can be sealed
// ciphertext, so it never stands in for a missing name; the id does.
pub(crate) fn stats_display_name(p: &Prompt) -> String {
    stats_label(&p.name, if p.secret { "" } else { &p.text }, &p.id)
}

// Name, else the first 40 characters of the text, else the id.
pub(crate) fn stats_label(name: &str, text: &str, id: &str) -> String {
    if !name.is_empty() {
        name.to_string()
    } else if !text.is_empty() {
        text.chars().take(40).collect()
    } else {
        id.to_string()
    }
}

// One export row per prompt in the store.
pub(crate) fn stats_export_entries(store: &Store) -> Vec<StatsExportEntry> {
    let usage = &store.settings.usage;
    let last_used = &store.settings.last_used;
    let name_of = stats_display_name;
    let mut entries: Vec<StatsExportEntry> = store
        .prompts
        .iter()
        .map(|p| StatsExportEntry {
            name: name_of(p),
            copies: usage.get(&p.id).copied().unwrap_or(0),
            last_used: last_used.get(&p.id).copied().unwrap_or(0),
        })
        .collect();
    entries.sort_by_cached_key(|e| (std::cmp::Reverse(e.copies), e.name.to_lowercase()));
    entries
}

pub(crate) fn stats_to_csv(entries: &[StatsExportEntry], daily: &[DayCount], tools: &[StatsExportEntry]) -> String {
    let mut rows = vec![csv_row(&["name", "copies", "last_used"])];
    for e in entries {
        rows.push(csv_row(&[&e.name, &e.copies.to_string(), &e.last_used.to_string()]));
    }
    rows.push(String::new());
    rows.push(csv_row(&["date_ts", "copies"]));
    for d in daily {
        rows.push(csv_row(&[&d.ts.to_string(), &d.count.to_string()]));
    }
    if !tools.is_empty() {
        rows.push(String::new());
        rows.push(csv_row(&["tool", "uses", "last_used"]));
        for t in tools {
            rows.push(csv_row(&[&t.name, &t.copies.to_string(), &t.last_used.to_string()]));
        }
    }
    rows.join("\r\n")
}

// The words of the text export in the UI language. `copies` and `uses` carry `{n}` and
// `{date}`; a missing label falls back to English.
#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct StatsTxtLabels {
    pub(crate) prompts: String,
    pub(crate) daily: String,
    pub(crate) tools: String,
    pub(crate) copies: String,
    pub(crate) uses: String,
    pub(crate) never: String,
}

impl StatsTxtLabels {
    pub(crate) fn or_english(mut self) -> Self {
        let fill = |s: &mut String, en: &str| {
            if s.trim().is_empty() {
                *s = en.to_string();
            }
        };
        fill(&mut self.prompts, "Prompts");
        fill(&mut self.daily, "Daily copies");
        fill(&mut self.tools, "Tool usage");
        fill(&mut self.copies, "{n} copies, last used {date}");
        fill(&mut self.uses, "{n} uses, last used {date}");
        fill(&mut self.never, "never");
        self
    }
}

// A unix time in seconds as a calendar date (YYYY-MM-DD, readable in every language).
// The local zone's offset from UTC in seconds (positive east), from the same wall clock the
// backup names use, rounded to a quarter hour so the gap between the two clock reads vanishes.
pub(crate) fn local_utc_offset_secs() -> i64 {
    #[cfg(windows)]
    {
        if let Some(local) = crate::backups::stamp_secs(&local_stamp()) {
            let raw = local - now_secs() as i64;
            return (raw as f64 / 900.0).round() as i64 * 900;
        }
    }
    0
}

pub(crate) fn stats_date(secs: u64) -> String {
    let (y, m, d) = crate::backups::civil_from_days((secs / 86_400) as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

pub(crate) fn stats_to_txt(entries: &[StatsExportEntry], daily: &[DayCount], tools: &[StatsExportEntry], labels: StatsTxtLabels, utc_offset: i64) -> String {
    use std::fmt::Write;
    let l = labels.or_english();
    let heading = |out: &mut String, title: &str| {
        let _ = writeln!(out, "{title}\n{}", "=".repeat(title.chars().count().max(3)));
    };
    let line = |template: &str, n: u32, last: u64| {
        let date = if last == 0 { l.never.clone() } else { stats_date((last as i64 + utc_offset).max(0) as u64) };
        template.replace("{n}", &n.to_string()).replace("{date}", &date)
    };
    let mut out = String::new();
    heading(&mut out, &l.prompts);
    for e in entries {
        let _ = writeln!(out, "{}: {}", e.name, line(&l.copies, e.copies, e.last_used));
    }
    out.push('\n');
    heading(&mut out, &l.daily);
    for d in daily {
        let _ = writeln!(out, "{}: {}", stats_date(d.ts), d.count);
    }
    if !tools.is_empty() {
        out.push('\n');
        heading(&mut out, &l.tools);
        for t in tools {
            let _ = writeln!(out, "{}: {}", t.name, line(&l.uses, t.copies, t.last_used));
        }
    }
    out
}

pub(crate) fn stats_to_json(entries: &[StatsExportEntry], daily: &[DayCount], tools: &[StatsExportEntry]) -> String {
    #[derive(Serialize)]
    struct StatsExport<'a> {
        version: u32,
        entries: &'a [StatsExportEntry],
        daily: &'a [DayCount],
        tools: &'a [StatsExportEntry],
    }
    serde_json::to_string_pretty(&StatsExport { version: 1, entries, daily, tools }).unwrap_or_default()
}

// Same shape as export_prompts (format select, save dialog), fed from the statistics
// dashboard's own button so the export action sits next to the data on screen.
#[tauri::command]
pub(crate) async fn export_stats(app: AppHandle, state: State<'_, Db>, format: String, labels: Option<StatsTxtLabels>) -> Result<usize, String> {
    let (entries, tools, live) = {
        let store = lock(&state);
        export_guard(&store)?;
        let entries = stats_export_entries(&store);
        // Every tool, not just the dashboard's top-N: the export holds everything, the dashboard
        // only the top slice.
        let tools: Vec<StatsExportEntry> = TOOL_KEYS
            .iter()
            .map(|k| StatsExportEntry {
                name: (*k).to_string(),
                copies: store.settings.usage.get(&tool_usage_key(k)).copied().unwrap_or(0),
                last_used: store.settings.last_used.get(&tool_usage_key(k)).copied().unwrap_or(0),
            })
            .collect();
        let live: std::collections::HashSet<String> = store.prompts.iter().map(|p| p.id.clone()).collect();
        (entries, tools, live)
    };
    let daily = db_conn(&app)
        .map(|c| export_daily(&c, 14, local_utc_offset_secs(), &live.iter().map(String::as_str).collect()))
        .unwrap_or_default();
    let count = entries.len();
    let content = match format.as_str() {
        "csv" => stats_to_csv(&entries, &daily, &tools),
        "txt" => stats_to_txt(&entries, &daily, &tools, labels.unwrap_or_default(), local_utc_offset_secs()),
        "json" => stats_to_json(&entries, &daily, &tools),
        _ => return Err("unsupported-export-format".to_string()),
    };
    // The save dialog is modal: it waits on a blocking thread, not on an async worker.
    let dialog_app = app.clone();
    let dialog_format = format.clone();
    let file = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
        file_dialog(&dialog_app)
            .set_file_name(format!("usage-stats.{dialog_format}"))
            .add_filter(dialog_format.to_uppercase(), &[dialog_format.as_str()])
            .save_file()
        })
        .flatten()
    })
    .await
    .map_err(|e| e.to_string())?;
    match file {
        Some(path) => {
            write_bytes_atomic(&path, content.as_bytes()).map_err(|e| e.to_string())?;
            Ok(count)
        }
        None => Err("canceled".to_string()),
    }
}

// ---- Storage breakdown (statistics/backups window, storage section) ----
// One row per storage kind the app writes to disk. `key` is a stable id the frontend
// switches on; `path` is what an "open folder" button reveals, empty for a row with no
// single folder.
#[derive(Serialize, Clone)]
pub(crate) struct StorageItem {
    pub(crate) key: String,
    pub(crate) path: String,
    pub(crate) bytes: u64,
    pub(crate) count: u64,
    // The scan stopped at the entry cap, so the numbers are a lower bound. Kept apart from
    // `denied` so the frontend can word the two cases differently.
    pub(crate) capped: bool,
    // The folder exists but could not be listed (a permissions problem): reported as such
    // instead of as an empty 0 B row.
    pub(crate) denied: bool,
}

#[derive(Serialize, Clone)]
pub(crate) struct StorageBreakdown {
    pub(crate) items: Vec<StorageItem>,
    pub(crate) total_bytes: u64,
    pub(crate) measured_at: u64,
}

pub(crate) fn file_size_or_zero(path: &std::path::Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

// (count, bytes) of every distinct, still-existing attachment path: a file shared by two
// prompts (a rotating entry's variants, say) counts once, and a path that no longer
// resolves adds nothing instead of failing the readout. A path on another machine (outside
// the app's own folders) is skipped on its text, so measuring never contacts a host and an
// offline share cannot stall the window.
pub(crate) fn attachments_bytes(file_paths: &[String], own_dirs: &[PathBuf]) -> (u64, u64) {
    let mut seen = std::collections::HashSet::new();
    let mut bytes = 0u64;
    let mut count = 0u64;
    for path in file_paths {
        if path.is_empty() || is_foreign_network_path(path, own_dirs) || !seen.insert(path.as_str()) {
            continue;
        }
        if let Ok(meta) = fs::metadata(path) {
            bytes += meta.len();
            count += 1;
        }
    }
    (count, bytes)
}

// The attachment paths no folder row measures already: a kept screenshot (every file of its
// folders is counted there) or a kept recording (the videos of the recording folders) must not
// add to the total a second time.
pub(crate) fn outside_measured_folders(file_paths: &[String], shot_dirs: &[PathBuf], video_dirs: &[PathBuf]) -> Vec<String> {
    fn folder(dir: &std::path::Path) -> PathBuf {
        PathBuf::from(pending_key(&dir.to_string_lossy()))
    }
    let shots: Vec<PathBuf> = shot_dirs.iter().map(|d| folder(d)).collect();
    let videos: Vec<PathBuf> = video_dirs.iter().map(|d| folder(d)).collect();
    file_paths
        .iter()
        .filter(|p| {
            let path = std::path::Path::new(p.as_str());
            let Some(parent) = path.parent().map(folder) else { return true };
            !(shots.contains(&parent) || (videos.contains(&parent) && is_video_folder_file(path)))
        })
        .cloned()
        .collect()
}

// (count, bytes, capped, denied) for one folder, one level deep (never descending into
// subfolders, like video_folder_stats_in). The scan stops after `cap` files so a folder
// with millions of small files cannot hang the window. `read_dir` is injected so a
// permissions failure can be tested without changing real ACLs.
pub(crate) fn scan_dir_stats_with(
    dir: &std::path::Path,
    cap: usize,
    read_dir: impl Fn(&std::path::Path) -> std::io::Result<std::fs::ReadDir>,
) -> (u64, u64, bool, bool) {
    let entries = match read_dir(dir) {
        Ok(e) => e,
        // A folder nothing has written to yet (the recordings folder before a first capture) is
        // simply empty, not an error.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (0, 0, false, false),
        Err(e) => return (0, 0, false, e.kind() == std::io::ErrorKind::PermissionDenied),
    };
    let mut count = 0u64;
    let mut bytes = 0u64;
    let mut capped = false;
    for entry in entries.flatten() {
        if count as usize >= cap {
            capped = true;
            break;
        }
        // The note beside a discarded file is no file of the user's.
        if entry.file_name().to_string_lossy().ends_with(crate::media_files::TIME_MARKER_SUFFIX) {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                count += 1;
                bytes += meta.len();
            }
        }
    }
    (count, bytes, capped, false)
}

// The screenshots' holding folder as its own row, beside the recordings' one: a screenshot the
// manager discarded waits there until it ages out.
pub(crate) fn discarded_screenshots_row(screenshot_root: &std::path::Path) -> StorageItem {
    let dir = discard_trash_dir(screenshot_root);
    let (count, bytes, capped, denied) = scan_dir_stats(&dir, STORAGE_SCAN_CAP);
    StorageItem { key: "discarded_screenshots".into(), path: dir.to_string_lossy().into_owned(), bytes, count, capped, denied }
}

pub(crate) fn scan_dir_stats(dir: &std::path::Path, cap: usize) -> (u64, u64, bool, bool) {
    scan_dir_stats_with(dir, cap, |p| std::fs::read_dir(p))
}

// (count, bytes, capped, denied) for the backups folder: each snapshot lives in its own
// subfolder; a folder counts as a snapshot the way the backup list finds them (one database
// file per folder), and its size is every file directly inside it. Stops after `cap` of them.
pub(crate) fn backup_dir_stats(dir: &std::path::Path, cap: usize) -> (u64, u64, bool, bool) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (0, 0, false, false),
        Err(e) => return (0, 0, false, e.kind() == std::io::ErrorKind::PermissionDenied),
    };
    let (mut count, mut bytes) = (0u64, 0u64);
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if backup_db_file(&path).is_none() {
            continue;
        }
        if count as usize >= cap {
            return (count, bytes, true, false);
        }
        count += 1;
        // Every regular file one level in, so the names cache, version files and leftover
        // temp files show up in the row too.
        if let Ok(files) = std::fs::read_dir(&path) {
            for f in files.flatten() {
                if let Ok(m) = f.metadata() {
                    if m.is_file() {
                        bytes += m.len();
                    }
                }
            }
        }
    }
    (count, bytes, false, false)
}

// A runaway folder (a sync target pointed at something huge, say) stops
// counting here rather than freezing the window open while it walks on.
pub(crate) const STORAGE_SCAN_CAP: usize = 20_000;

// Row count and stored bytes of the saved editor states, as the storage and retention
// readouts both show them.
pub(crate) fn edit_state_stats(conn: &rusqlite::Connection) -> (u64, u64) {
    let count = conn.query_row("SELECT COUNT(*) FROM edit_state", [], |r| r.get::<_, i64>(0)).unwrap_or(0) as u64;
    let bytes = conn
        .query_row("SELECT COALESCE(SUM(LENGTH(ops)), 0) FROM edit_state", [], |r| r.get::<_, i64>(0))
        .unwrap_or(0) as u64;
    (count, bytes)
}

// Subfolder of a media folder that holds discarded files until the retention sweep.
pub(crate) const DISCARD_SUBDIR: &str = "verworfen";

#[tauri::command]
pub(crate) async fn storage_breakdown(app: AppHandle, state: State<'_, Db>, force: bool) -> Result<StorageBreakdown, String> {
    if !force {
        if let Some(cached) = STORAGE_CACHE.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Ok(cached);
        }
    }
    // The edit-state byte count lives in SQLite, so it is read before the
    // store is locked, same reasoning as usage_stats' copy_log reads.
    let (edit_state_count, edit_state_bytes) = db_conn(&app)
        .map(|c| edit_state_stats(&c))
        .unwrap_or((0, 0));
    let own_dirs = own_storage_dirs(&app, &state);
    let (file_paths, screenshot_custom, recording_custom) = {
        let store = lock(&state);
        (
            store.prompts.iter().map(|p| p.file_path.clone()).collect::<Vec<_>>(),
            store.settings.ui_texts.get("screenshotDir").cloned().unwrap_or_default(),
            store.settings.ui_texts.get("recordingDir").cloned().unwrap_or_default(),
        )
    };
    // Every folder walk and attachment stat is blocking disk work (a share can stall for tens
    // of seconds), so it runs on a blocking worker, not on the async runtime.
    let measure_app = app.clone();
    let fresh = tauri::async_runtime::spawn_blocking(move || {
        let app = measure_app;
        let dd = data_dir(&app);
        let mut items = Vec::new();

        // Database + its write-ahead log (and shared-memory file, when SQLite has
        // one open right now).
        {
            let db = dd.join("data.db");
            let wal = dd.join("data.db-wal");
            let shm = dd.join("data.db-shm");
            let bytes = file_size_or_zero(&db) + file_size_or_zero(&wal) + file_size_or_zero(&shm);
            let count = [&db, &wal, &shm].iter().filter(|p| p.exists()).count() as u64;
            items.push(StorageItem { key: "database".into(), path: db.to_string_lossy().into_owned(), bytes, count, capped: false, denied: false });
        }

        let shot_target = screenshot_dir(&screenshot_custom);
        let rec_target = recording_dir(&recording_custom);

        // Attachments: the files the prompts point to, wherever they lie, without those the
        // screenshot and recording rows below already count.
        {
            let others = outside_measured_folders(
                &file_paths,
                &[shot_target.clone(), discard_trash_dir(&shot_target)],
                &[rec_target.clone(), rec_target.join(DISCARD_SUBDIR)],
            );
            let (count, bytes) = attachments_bytes(&others, &own_dirs);
            items.push(StorageItem { key: "attachments".into(), path: String::new(), bytes, count, capped: false, denied: false });
        }

        // Screenshots
        {
            let target = shot_target;
            let (count, bytes, capped, denied) = scan_dir_stats(&target, STORAGE_SCAN_CAP);
            items.push(StorageItem { key: "screenshots".into(), path: target.to_string_lossy().into_owned(), bytes, count, capped, denied });
            items.push(discarded_screenshots_row(&target));
        }

        // Recordings, plus the discard trash as a separate row: the same folder the expert menu's
        // recording-folder readout reads.
        {
            let target = rec_target;
            let (count, bytes) = video_folder_stats_in(&target);
            items.push(StorageItem { key: "recordings".into(), path: target.to_string_lossy().into_owned(), bytes, count, capped: false, denied: false });
            let discard = target.join(DISCARD_SUBDIR);
            let (dcount, dbytes) = video_folder_stats_in(&discard);
            items.push(StorageItem { key: "discarded_recordings".into(), path: discard.to_string_lossy().into_owned(), bytes: dbytes, count: dcount, capped: false, denied: false });
        }

        // Backups
        {
            let target = backups_dir(&app);
            let (count, bytes, capped, denied) = backup_dir_stats(&target, STORAGE_SCAN_CAP);
            items.push(StorageItem { key: "backups".into(), path: target.to_string_lossy().into_owned(), bytes, count, capped, denied });
        }

        // Temporary files: the scratch folder OCR, the language-pack install and
        // the update stager all write into.
        {
            let target = std::env::temp_dir().join(brand::TEMP_DIR);
            let (count, bytes, capped, denied) = scan_dir_stats(&target, STORAGE_SCAN_CAP);
            items.push(StorageItem { key: "temp_files".into(), path: target.to_string_lossy().into_owned(), bytes, count, capped, denied });
        }

        // Edit states: `ops` is the JSON blob actually held in the database; the
        // row's own `size` column is the edited file's size, not storage cost.
        items.push(StorageItem {
            key: "edit_states".into(),
            path: String::new(),
            bytes: edit_state_bytes,
            count: edit_state_count,
            capped: false,
            denied: false,
        });

        // Error log
        {
            let path = crash_log_path();
            let bytes = file_size_or_zero(&path);
            items.push(StorageItem {
                key: "crash_log".into(),
                path: path.to_string_lossy().into_owned(),
                bytes,
                count: u64::from(path.exists()),
                capped: false,
                denied: false,
            });
        }

        let total_bytes = items.iter().map(|i| i.bytes).sum();
        StorageBreakdown { items, total_bytes, measured_at: now_secs() }
    })
    .await
    .map_err(|e| e.to_string())?;
    *STORAGE_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(fresh.clone());
    Ok(fresh)
}

// Cached across calls: reopening the statistics/backups window should not
// re-walk every folder every time; the "measure again" button passes force=true.
pub(crate) static STORAGE_CACHE: Mutex<Option<StorageBreakdown>> = Mutex::new(None);

// Empties the error log on the user's request (storage panel). Taken under the log's own lock
// so a line being written meanwhile is not torn; a missing file is already empty.
#[tauri::command(async)]
pub(crate) fn clear_error_log_file() -> Result<(), String> {
    let path = crash_log_path();
    let _lock = CrashLogLock::acquire(&path);
    match fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }
    forget_measurements();
    Ok(())
}

// Drops both cached measurements after something on disk changed.
pub(crate) fn forget_measurements() {
    *STORAGE_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *RETENTION_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

// Opens a storage-breakdown row's own folder (or the data folder a takeover just moved to).
// The path comes over IPC, so a network spelling outside the app's own folders is refused on
// its text before Explorer or any stat sees it.
#[tauri::command(async)]
pub(crate) fn open_storage_folder(app: AppHandle, state: State<'_, Db>, path: String) -> Result<(), String> {
    if is_foreign_network_path(&path, &own_storage_dirs(&app, &state)) {
        return Err("folder not found".to_string());
    }
    open_explorer_at(&path)
}

// One row per kept-data category (trash, copy history, clipboard inbox, recordings,
// discarded recordings, temporary exports, edit states) for the statistics/backups
// window's overview. Distinct from StorageBreakdown above, which is disk usage by folder:
// this is retention grouped by what a setting governs. It reuses each category's existing
// counting (video_folder_stats_in for the recording rows, the SQL other commands here run
// against copy_log/clip_inbox/edit_state) instead of a second way to measure the same thing.
#[derive(Serialize, Clone)]
pub(crate) struct RetentionItem {
    pub(crate) key: String,
    pub(crate) count: u64,
    pub(crate) bytes: u64,
}

#[derive(Serialize, Clone)]
pub(crate) struct RetentionOverview {
    pub(crate) items: Vec<RetentionItem>,
    pub(crate) measured_at: u64,
}

pub(crate) static RETENTION_CACHE: Mutex<Option<RetentionOverview>> = Mutex::new(None);

#[tauri::command]
pub(crate) async fn retention_overview(app: AppHandle, state: State<'_, Db>, force: bool) -> Result<RetentionOverview, String> {
    if !force {
        if let Some(cached) = RETENTION_CACHE.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Ok(cached);
        }
    }
    // Only the paths are collected under the lock; measuring them touches the disk.
    let own_dirs = own_storage_dirs(&app, &state);
    let (trash_count, trash_paths, recording_custom) = {
        let store = lock(&state);
        let trash_paths: Vec<String> = store.trash.iter().map(|p| p.file_path.clone()).collect();
        (store.trash.len() as u64, trash_paths, store.settings.ui_texts.get("recordingDir").cloned().unwrap_or_default())
    };
    let (copy_count, copy_bytes) = db_conn(&app)
        .map(|c| {
            c.query_row("SELECT COUNT(*), COALESCE(SUM(LENGTH(id)), 0) FROM copy_log", [], |r| {
                Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64))
            })
            .unwrap_or((0, 0))
        })
        .unwrap_or((0, 0));
    let (clip_count, clip_bytes) = db_conn(&app)
        .map(|c| {
            c.query_row("SELECT COUNT(*), COALESCE(SUM(LENGTH(text)), 0) FROM clip_inbox", [], |r| {
                Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64))
            })
            .unwrap_or((0, 0))
        })
        .unwrap_or((0, 0));
    // The attachment stats and folder walks are blocking disk work, so they run on a blocking
    // worker, not on the async runtime.
    let rec_dir = recording_dir(&recording_custom);
    let (trash_bytes, rec_count, rec_bytes, discarded_count, discarded_bytes, temp_count, temp_bytes) = tauri::async_runtime::spawn_blocking(move || {
        let (_, trash_bytes) = attachments_bytes(&trash_paths, &own_dirs);
        let (rec_count, rec_bytes) = video_folder_stats_in(&rec_dir);
        let (discarded_count, discarded_bytes) = video_folder_stats_in(&rec_dir.join(DISCARD_SUBDIR));
        let (temp_count, temp_bytes) = clip_export_temp_stats();
        (trash_bytes, rec_count, rec_bytes, discarded_count, discarded_bytes, temp_count, temp_bytes)
    })
    .await
    .map_err(|e| e.to_string())?;
    let (edit_count, edit_bytes) = db_conn(&app)
        .map(|c| edit_state_stats(&c))
        .unwrap_or((0, 0));
    let items = vec![
        RetentionItem { key: "trash".into(), count: trash_count, bytes: trash_bytes },
        RetentionItem { key: "copyHistory".into(), count: copy_count, bytes: copy_bytes },
        RetentionItem { key: "clipInbox".into(), count: clip_count, bytes: clip_bytes },
        RetentionItem { key: "recordings".into(), count: rec_count, bytes: rec_bytes },
        RetentionItem { key: "discardedRecordings".into(), count: discarded_count, bytes: discarded_bytes },
        RetentionItem { key: "tempExports".into(), count: temp_count, bytes: temp_bytes },
        RetentionItem { key: "editStates".into(), count: edit_count, bytes: edit_bytes },
    ];
    let fresh = RetentionOverview { items, measured_at: now_secs() };
    *RETENTION_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(fresh.clone());
    Ok(fresh)
}

// ---- Duplicate finder ----
#[derive(Serialize)]
pub(crate) struct DupMember {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) text: String,
    pub(crate) usage: u32,
    pub(crate) views: Vec<String>,
}
#[derive(Serialize)]
pub(crate) struct DupGroup {
    pub(crate) score: f64,
    pub(crate) members: Vec<DupMember>,
}

pub(crate) fn normalize_dup(s: &str) -> String {
    s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}
pub(crate) fn dup_trigrams(s: &str) -> std::collections::HashSet<[char; 3]> {
    let chars: Vec<char> = s.chars().collect();
    let mut set = std::collections::HashSet::new();
    for w in chars.windows(3) {
        set.insert([w[0], w[1], w[2]]);
    }
    set
}
pub(crate) fn dup_dice(a: &std::collections::HashSet<[char; 3]>, b: &std::collections::HashSet<[char; 3]>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let inter = small.iter().filter(|t| large.contains(*t)).count();
    2.0 * inter as f64 / (a.len() + b.len()) as f64
}
pub(crate) fn uf_find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

// True if some previously-ignored group contains BOTH ids - a pair only
// counts as ignored when some single ignore_dups call covered them together,
// not just because each independently belongs to some (possibly different)
// ignored group.
pub(crate) fn dup_pair_is_ignored(groups: &[Vec<String>], a: &str, b: &str) -> bool {
    groups.iter().any(|g| g.iter().any(|id| id == a) && g.iter().any(|id| id == b))
}

// The few fields the duplicate scan reads. Cloning whole prompts under the store
// lock would copy every stored image (hundreds of kilobytes each) for nothing.
// A confidential entry is left out here: its stored text is ciphertext.
pub(crate) struct DupSource {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) text: String,
}

pub(crate) fn dup_sources(prompts: &[Prompt]) -> Vec<DupSource> {
    prompts
        .iter()
        .filter(|p| !p.secret)
        .map(|p| DupSource { id: p.id.clone(), name: p.name.clone(), text: p.text.clone() })
        .collect()
}

// Prompt id -> names of the views it belongs to. Membership is `View.members`
// (a prompt in a grid folder or without a cell on the current grid size still
// belongs); the per-size layouts are history and say nothing about it.
pub(crate) fn view_names_by_prompt(views: &[View]) -> std::collections::HashMap<&str, Vec<String>> {
    let mut out: std::collections::HashMap<&str, Vec<String>> = std::collections::HashMap::new();
    for v in views {
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for id in &v.members {
            if seen.insert(id.as_str()) {
                out.entry(id.as_str()).or_default().push(v.name.clone());
            }
        }
    }
    out
}

// Every pair of entries at or above `thr`, leaving out the pairs `skip` names. Only pairs whose
// later entry sits at `first_new` or behind are compared: 0 compares everything with everything,
// the position of the first added entry compares just the added ones with the library.
pub(crate) fn dup_edges(
    grams: &[std::collections::HashSet<[char; 3]>],
    first_new: usize,
    thr: f64,
    skip: impl Fn(usize, usize) -> bool + Sync,
) -> Vec<(usize, usize, f64)> {
    let n = grams.len();
    // Distinct-trigram counts, so a pair that cannot reach the threshold is skipped before the
    // intersection is counted.
    let lens: Vec<usize> = grams.iter().map(|g| g.len()).collect();
    crate::parallel::par_map_indexed(n, |i| {
        let gi = &grams[i];
        let mut local = Vec::new();
        for j in (i + 1).max(first_new)..n {
            if !dup_length_could_match(lens[i], lens[j], thr) {
                continue;
            }
            let d = dup_dice(gi, &grams[j]);
            if d >= thr && !skip(i, j) {
                local.push((i, j, d));
            }
        }
        local
    })
    .into_iter()
    .flatten()
    .collect()
}

// Find near-duplicate prompts by trigram/Dice similarity. Thread-parallel over the
// upper-triangle of pairs; 1000 prompts finish well under a second.
// `added` is for the check after a create or an import: that many prompts were just appended to
// the library, and only groups one of them is part of are looked for, so it costs added x library
// instead of library x library. The finder itself passes none and compares every pair.
#[tauri::command]
pub(crate) async fn find_duplicates(state: State<'_, Db>, threshold: f64, added: Option<usize>) -> Result<Vec<DupGroup>, String> {
    use std::collections::{HashMap as Map, HashSet as Set};
    // Clone the few fields this scan needs and drop the lock before the O(n^2) comparison,
    // which would otherwise block every command needing the store mutex for as long as
    // comparing a few hundred prompts takes. The result is a snapshot: a prompt changed
    // mid-scan may be slightly stale in this one report, an acceptable trade for a read-only
    // finder.
    let (prompts, new_ids, dup_ignored, views, usage) = {
        let store = lock(&state);
        (
            dup_sources(&store.prompts),
            added.map(|count| store.prompts.iter().rev().take(count).map(|p| p.id.clone()).collect::<Set<String>>()),
            store.settings.dup_ignored.clone(),
            store.settings.views.clone(),
            store.settings.usage.clone(),
        )
    };
    // Floor, not just a 0..1 clamp: at a threshold of 0 every pair passes and the
    // edge list below becomes the full n^2 triangle. The setting itself never goes
    // below 70 %, so this only bounds what a malformed call could ask for.
    let thr = (threshold / 100.0).clamp(0.5, 1.0);
    // A rotating prompt is compared on entry 1 (p.text) only: two prompts that share their
    // first entry but differ in the rest are not near duplicates, and comparing every entry
    // pair would turn this O(n^2) scan into O(n^2 * entries).
    let items: Vec<(&DupSource, String)> = prompts
        .iter()
        // Confidential entries were already left out of the snapshot (their stored
        // text is ciphertext, never a real body to compare).
        .map(|p| {
            let base = if !p.text.is_empty() { p.text.as_str() } else { p.name.as_str() };
            (p, normalize_dup(base))
        })
        .filter(|(_, n)| n.chars().count() >= 3)
        .collect();
    let n = items.len();
    // The added prompts sit at the end of the library, so also at the end of this list.
    let first_new = new_ids.map_or(0, |ids| items.iter().position(|(p, _)| ids.contains(&p.id)).unwrap_or(n));
    if n < 2 || first_new == n {
        return Ok(Vec::new());
    }
    let grams: Vec<Set<[char; 3]>> = crate::parallel::par_map(&items, |(_, s)| dup_trigrams(s));
    let edges = dup_edges(&grams, first_new, thr, |i, j| dup_pair_is_ignored(&dup_ignored, &items[i].0.id, &items[j].0.id));
    // Union-find into connected components; track the strongest edge per group.
    let mut parent: Vec<usize> = (0..n).collect();
    let mut best: Map<usize, f64> = Map::new();
    for &(i, j, _) in &edges {
        let (ri, rj) = (uf_find(&mut parent, i), uf_find(&mut parent, j));
        if ri != rj {
            parent[ri] = rj;
        }
    }
    for &(i, _, d) in &edges {
        let r = uf_find(&mut parent, i);
        let e = best.entry(r).or_insert(0.0);
        if d > *e {
            *e = d;
        }
    }
    let mut groups: Map<usize, Vec<usize>> = Map::new();
    for i in 0..n {
        let r = uf_find(&mut parent, i);
        if best.contains_key(&r) {
            groups.entry(r).or_default().push(i);
        }
    }
    // Precompute view membership: prompt id -> view names containing it.
    let in_views = view_names_by_prompt(&views);
    let mut out: Vec<(usize, DupGroup)> = groups
        .into_iter()
        .filter(|(_, m)| m.len() >= 2)
        .map(|(root, idxs)| {
            let members = idxs
                .iter()
                .map(|&i| {
                    let p = items[i].0;
                    DupMember {
                        id: p.id.clone(),
                        name: stats_label(&p.name, &p.text, &p.id),
                        text: p.text.clone(),
                        usage: usage.get(&p.id).copied().unwrap_or(0),
                        views: in_views.get(p.id.as_str()).cloned().unwrap_or_default(),
                    }
                })
                .collect();
            (idxs[0], DupGroup { score: best.get(&root).copied().unwrap_or(0.0), members })
        })
        .collect();
    sort_dup_groups(&mut out);
    Ok(out.into_iter().map(|(_, g)| g).collect())
}

// Best score first; equal scores in library order of their first member, since the groups come
// out of a hash map and the list would otherwise jump with every scan.
pub(crate) fn sort_dup_groups(groups: &mut [(usize, DupGroup)]) {
    groups.sort_by(|a, b| b.1.score.partial_cmp(&a.1.score).unwrap_or(std::cmp::Ordering::Equal).then(a.0.cmp(&b.0)));
}

// ---- Similar-on-save hint ----
// How long the after-save similarity scan may run before it gives up and reports nothing
// rather than be felt as a stall. find_duplicates needs no such budget: it is an explicit
// "scan now" action the user chose to wait for, while this runs after every ordinary save,
// unasked.
pub(crate) const SIMILAR_HINT_BUDGET: std::time::Duration = std::time::Duration::from_millis(40);

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SimilarHit {
    pub(crate) id: String,
    pub(crate) name: String,
}

// Whether two trigram-set sizes could clear `thr` under trigram Dice similarity. Dice is
// 2*shared/(|A|+|B|) and the shared count cannot exceed the smaller set, so it never exceeds
// 2*min/(min+max); a pair whose set sizes differ enough is provably impossible and skipped
// before the intersection is counted. The bound is over distinct trigrams, not characters: a
// long repetitive text has few of them, so a character-length bound would wrongly skip it.
pub(crate) fn dup_length_could_match(a: usize, b: usize, thr: f64) -> bool {
    if a == 0 || b == 0 {
        return false;
    }
    let (hi, lo) = if a > b { (a, b) } else { (b, a) };
    2.0 * lo as f64 / (hi + lo) as f64 >= thr
}

// The same trigram/Dice calculation find_duplicates uses, run against just the one prompt
// that was saved instead of every pair. Pure and synchronous, so a unit test can call it
// without a Db/AppHandle; the command below adds the store lookup. Time-boxed
// (SIMILAR_HINT_BUDGET) and length-filtered, so a 10,000-entry store does not turn an
// ordinary save into a stall; it runs after the save returned, so reaching the budget only
// delays the hint.
pub(crate) fn find_similar_prompt(target: &Prompt, others: &[&Prompt], threshold: f64) -> Option<SimilarHit> {
    let start = std::time::Instant::now();
    let thr = (threshold / 100.0).clamp(0.5, 1.0);
    let base = if !target.text.is_empty() { target.text.as_str() } else { target.name.as_str() };
    let target_norm = normalize_dup(base);
    let target_chars = target_norm.chars().count();
    if target_chars < 3 {
        return None;
    }
    let target_grams = dup_trigrams(&target_norm);
    let target_len = target_grams.len();
    let mut best: Option<(SimilarHit, f64)> = None;
    for p in others {
        if start.elapsed() > SIMILAR_HINT_BUDGET {
            break;
        }
        let base = if !p.text.is_empty() { p.text.as_str() } else { p.name.as_str() };
        let norm = normalize_dup(base);
        let len = norm.chars().count();
        if len < 3 {
            continue;
        }
        let grams = dup_trigrams(&norm);
        if !dup_length_could_match(target_len, grams.len(), thr) {
            continue;
        }
        let d = dup_dice(&target_grams, &grams);
        if d >= thr && best.as_ref().is_none_or(|(_, b)| d > *b) {
            best = Some((
                SimilarHit { id: p.id.clone(), name: stats_display_name(p) },
                d,
            ));
        }
    }
    best.map(|(hit, _)| hit)
}

// The target and the prompts it may be compared with. A confidential prompt is
// neither compared nor offered as a match: its stored text can be ciphertext and
// its name must not surface as a hint, and a pair the user marked "not duplicates" is not
// offered either. None when the target is missing or secret.
// Only id, name and text are copied (all the comparison reads), so the lock is not held
// while a whole library's image data URLs are cloned.
pub(crate) fn similar_inputs(prompts: &[Prompt], id: &str, ignored: &[Vec<String>]) -> Option<(Prompt, Vec<Prompt>)> {
    let slim = |p: &Prompt| Prompt { id: p.id.clone(), name: p.name.clone(), text: p.text.clone(), ..Default::default() };
    let target = slim(prompts.iter().find(|p| p.id == id).filter(|p| !p.secret)?);
    let others = prompts
        .iter()
        .filter(|p| p.id != id && !p.secret && !dup_pair_is_ignored(ignored, id, &p.id))
        .map(slim)
        .collect();
    Some((target, others))
}

// Called by the frontend after add_prompt/update_prompt already returned, never awaited as
// part of saving, so a slow scan can only delay the hint toast. A missing id (deleted in
// the instant between save and this call) is "nothing to report", not an error.
#[tauri::command]
pub(crate) async fn similar_to_saved(state: State<'_, Db>, id: String, threshold: f64) -> Result<Option<SimilarHit>, String> {
    // Snapshot and drop the lock before the scan, as find_duplicates does: the bounded but real
    // comparison must not block every other command.
    let Some((target, others)) = ({
        let store = lock(&state);
        similar_inputs(&store.prompts, &id, &store.settings.dup_ignored)
    }) else {
        return Ok(None);
    };
    let others_ref: Vec<&Prompt> = others.iter().collect();
    Ok(find_similar_prompt(&target, &others_ref, threshold))
}

// Mark this whole group of prompt ids as "not duplicates" (of each other).
// One entry for the whole group instead of every pairwise combination - see the
// dup_ignored field comment for why.
#[tauri::command]
pub(crate) async fn ignore_dups(app: AppHandle, state: State<'_, Db>, ids: Vec<String>) -> Result<(), String> {
    if ids.len() < 2 {
        return Ok(()); // nothing to ignore a duplicate relationship between
    }
    let mut store = lock(&state);
    let mut sorted = ids;
    sorted.sort();
    sorted.dedup();
    // Skip an exact repeat of an already-stored group (e.g. a double-click) so this
    // cannot grow unbounded from the same action fired twice.
    if !store.settings.dup_ignored.iter().any(|g| {
        let mut existing = g.clone();
        existing.sort();
        existing == sorted
    }) {
        store.settings.dup_ignored.push(sorted);
    }
    save_settings(&app, &store.settings);
    Ok(())
}
