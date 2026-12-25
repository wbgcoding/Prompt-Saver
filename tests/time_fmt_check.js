// Readable dates (ui/timeFmt.js, real module, "now" and locale pinned): the copy history reads
// today relative ("vor 5 Min."), this year as day, month name and time ("15. Juni, 17:08"),
// older years with the four-digit year; the backup cards name yesterday, today and tomorrow
// and leave out the seconds everywhere.
// Run:  node tests/time_fmt_check.js      Exit: 0 = clean, 1 = problems.
const path = require("path");
const { pathToFileURL } = require("url");

const problems = [];
const expect = (label, got, want) => {
  if (got !== want) problems.push(`${label}: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
};

const finished = require("./finish_guard.js")();
async function main() {
  const { fmtStamp, fmtRelativeStamp, fmtBackupParts, fmtAge, fmtMonth } =
    await import(pathToFileURL(path.join(__dirname, "..", "ui", "timeFmt.js")).href);

  const now = new Date(2026, 10, 26, 18, 30); // Thu 26 Nov 2026, 18:30 local
  const at = (y, mo, d, h, mi) => new Date(y, mo - 1, d, h, mi).getTime() / 1000;

  // The copy history: three cases per language.
  expect("history de today", fmtRelativeStamp(at(2026, 11, 26, 18, 25), "de", now), "vor 5 Min.");
  expect("history de hours", fmtRelativeStamp(at(2026, 11, 26, 16, 25), "de", now), "vor 2 Std.");
  expect("history de this year", fmtRelativeStamp(at(2026, 6, 15, 17, 8), "de", now), "15. Juni, 17:08");
  expect("history de older year", fmtRelativeStamp(at(2024, 6, 15, 17, 8), "de", now), "15.06.2024, 17:08");
  expect("history de yesterday is no longer relative", fmtRelativeStamp(at(2026, 11, 25, 23, 50), "de", now), "25. November, 23:50");
  expect("history en today", fmtRelativeStamp(at(2026, 11, 26, 18, 25), "en", now), "5 min. ago");
  expect("history en this year", fmtRelativeStamp(at(2026, 6, 15, 17, 8), "en", now), "June 15, 5:08 PM");
  expect("history en older year", fmtRelativeStamp(at(2024, 6, 15, 17, 8), "en", now), "Jun 15, 2024, 5:08 PM");
  expect("history empty stamp", fmtRelativeStamp(0, "en", now), "");
  expect("stamp de this year", fmtStamp(at(2026, 6, 15, 17, 8), "de", now), "15. Juni, 17:08");
  expect("stamp de older year has four digits", /2024/.test(fmtStamp(at(2024, 6, 15, 17, 8), "de", now)), true);
  expect("unknown locale falls back", fmtStamp(at(2026, 6, 15, 17, 8), "xx-invalid-tag-", now), "June 15, 5:08 PM");

  // Backup cards: today and tomorrow by name, otherwise the date, never seconds.
  const night = new Date(2026, 10, 26, 22, 37, 41);
  // The card shows both parts side by side.
  const fmtBackupWhen = (d, locale, ref) => {
    const p = fmtBackupParts(d, locale, ref);
    return `${p.date} ${p.time}`;
  };
  expect("backup de today", fmtBackupWhen(night, "de", now), "heute 22:37");
  expect("backup de tomorrow", fmtBackupWhen(new Date(2026, 10, 27, 22, 37, 41), "de", now), "morgen 22:37");
  expect("backup de yesterday", fmtBackupWhen(new Date(2026, 10, 25, 22, 37, 41), "de", now), "gestern 22:37");
  expect("backup de later day", fmtBackupWhen(new Date(2026, 10, 29, 22, 37, 41), "de", now), "29.11.2026 22:37");
  expect("backup en today", fmtBackupWhen(night, "en", now), "today 10:37 PM");
  expect("backup en tomorrow", fmtBackupWhen(new Date(2026, 10, 27, 7, 5, 9), "en", now), "tomorrow 7:05 AM");
  const parts = fmtBackupParts(night, "de", now);
  expect("backup parts", `${parts.date}|${parts.time}`, "heute|22:37");
  expect("backup never shows seconds", /\d:\d\d:\d\d/.test(fmtBackupWhen(night, "de", now)), false);

  // Age of a backup: the largest whole unit, never a negative or empty text.
  const ago = (d, loc) => fmtAge(d, loc, now);
  expect("age de seconds", ago(new Date(2026, 10, 26, 18, 29, 40), "de"), "jetzt");
  expect("age de future", ago(new Date(2026, 10, 26, 19, 0), "de"), "jetzt");
  expect("age de minutes", ago(new Date(2026, 10, 26, 18, 25), "de"), "vor 5 Minuten");
  expect("age de hours", ago(new Date(2026, 10, 26, 15, 0), "de"), "vor 3 Stunden");
  expect("age de late yesterday counts days", ago(new Date(2026, 10, 25, 23, 0), "de"), "vor 19 Stunden");
  expect("age de days", ago(new Date(2026, 10, 24, 9, 0), "de"), "vor 2 Tagen");
  expect("age de months", ago(new Date(2026, 2, 1), "de"), "vor 9 Monaten");
  expect("age de years", ago(new Date(2024, 1, 1), "de"), "vor 2 Jahren");
  expect("age en days", ago(new Date(2026, 10, 24, 9, 0), "en"), "2 days ago");
  expect("age en one month", ago(new Date(2026, 9, 20), "en"), "1 month ago");
  expect("age unknown locale falls back", ago(new Date(2026, 10, 24, 9, 0), "xx-invalid-tag-"), "2 days ago");

  expect("month de", fmtMonth(new Date(2026, 10, 3), "de"), "November 2026");
  expect("month en", fmtMonth(new Date(2026, 2, 3), "en"), "March 2026");
  expect("month unknown locale falls back", fmtMonth(new Date(2026, 2, 3), "xx-invalid-tag-"), "March 2026");

  finished();
  if (problems.length) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log("time fmt check: ok");
}

main().catch((e) => { console.error(e); process.exit(1); });
