// Readable dates and times for the copy history and the backup cards. Pure helpers with the
// locale and "now" passed in, so a node test can pin both.

// Intl rejects a locale tag it does not know; English is the fallback.
function withLocale(make, locale) {
  try { return make(locale); } catch (_) { return make("en"); }
}

const timeOf = (d, locale) =>
  withLocale((l) => new Intl.DateTimeFormat(l, { hour: "numeric", minute: "2-digit" }), locale).format(d);

// Whole calendar days from `now` to `d` (0 = same day, 1 = tomorrow, -1 = yesterday).
function dayDiff(d, now) {
  const a = Date.UTC(d.getFullYear(), d.getMonth(), d.getDate());
  const b = Date.UTC(now.getFullYear(), now.getMonth(), now.getDate());
  return Math.round((a - b) / 86400000);
}

// A unix-seconds stamp without relative wording: this year "15. Juni, 17:08", older years
// with the four-digit year ("15.06.2024, 17:08").
export function fmtStamp(ts, locale, now = new Date()) {
  if (!ts) return "";
  const d = new Date(ts * 1000);
  const opts = d.getFullYear() === now.getFullYear()
    ? { day: "numeric", month: "long" }
    : { dateStyle: "medium" };
  const date = withLocale((l) => new Intl.DateTimeFormat(l, opts), locale).format(d);
  return `${date}, ${timeOf(d, locale)}`;
}

// The copy history's wording: today reads relative ("vor 5 Min."), any other day the stamp.
export function fmtRelativeStamp(ts, locale, now = new Date()) {
  if (!ts) return "";
  const then = new Date(ts * 1000);
  if (dayDiff(then, now) !== 0) return fmtStamp(ts, locale, now);
  const mins = Math.max(0, Math.round((now - then) / 60000));
  const rtf = withLocale((l) => new Intl.RelativeTimeFormat(l, { numeric: "auto", style: "short" }), locale);
  return mins < 60 ? rtf.format(-mins, "minute") : rtf.format(-Math.floor(mins / 60), "hour");
}

// A backup time as the date part and the time part, no seconds: yesterday, today and tomorrow
// by name ("heute" / "22:37"), any other day by its date.
export function fmtBackupParts(d, locale, now = new Date()) {
  const diff = dayDiff(d, now);
  const date = Math.abs(diff) <= 1
    ? withLocale((l) => new Intl.RelativeTimeFormat(l, { numeric: "auto" }), locale).format(diff, "day")
    : withLocale((l) => new Intl.DateTimeFormat(l), locale).format(d);
  return { date, time: timeOf(d, locale) };
}

// How long ago a moment was, in the largest whole unit ("vor 5 Min.", "vor 2 Tagen",
// "vor 3 Monaten"). Under a minute reads "jetzt"; a moment in the future also reads as now.
export function fmtAge(d, locale, now = new Date()) {
  const rtf = withLocale((l) => new Intl.RelativeTimeFormat(l, { numeric: "always", style: "long" }), locale);
  const nowRtf = withLocale((l) => new Intl.RelativeTimeFormat(l, { numeric: "auto" }), locale);
  const mins = Math.floor((now - d) / 60000);
  if (mins < 1) return nowRtf.format(0, "second");
  if (mins < 60) return rtf.format(-mins, "minute");
  const hours = Math.floor(mins / 60);
  if (hours < 24) return rtf.format(-hours, "hour");
  const days = Math.max(1, -dayDiff(d, now));
  if (days < 30) return rtf.format(-days, "day");
  if (days < 365) return rtf.format(-Math.floor(days / 30), "month");
  return rtf.format(-Math.floor(days / 365), "year");
}

// A month heading for a grouped list: "November 2026".
export function fmtMonth(d, locale) {
  return withLocale((l) => new Intl.DateTimeFormat(l, { month: "long", year: "numeric" }), locale).format(d);
}
