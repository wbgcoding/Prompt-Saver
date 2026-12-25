// The copy history's single sort field (ui/journalSort.js, real module): the four entries,
// the saved value mapping (the old "recent" reads as "new", anything unknown too), which
// entry asks the backend for one row per prompt, and the order each entry puts the rows in.
// Run:  node tests/journal_sort_check.js      Exit: 0 = clean, 1 = problems.
const path = require("path");
const { pathToFileURL } = require("url");

const problems = [];
const expect = (label, got, want) => {
  const g = JSON.stringify(got);
  const w = JSON.stringify(want);
  if (g !== w) problems.push(`${label}: got ${g}, want ${w}`);
};

const finished = require("./finish_guard.js")();
async function main() {
  const { JOURNAL_SORTS, JOURNAL_SORT_LABELS, journalSortMode, journalSortGroups, journalOrder } =
    await import(pathToFileURL(path.join(__dirname, "..", "ui", "journalSort.js")).href);

  expect("entries", JOURNAL_SORTS, ["new", "old", "used", "grouped"]);
  expect("labels", JOURNAL_SORTS.map((m) => JOURNAL_SORT_LABELS[m]), ["histSortNewest", "histSortOldest", "histSortUsed", "histSortGrouped"]);

  for (const m of JOURNAL_SORTS) expect(`saved ${m}`, journalSortMode(m), m);
  expect("old recent value", journalSortMode("recent"), "new");
  expect("unset", journalSortMode(undefined), "new");
  expect("unknown", journalSortMode("sideways"), "new");

  expect("new does not group", journalSortGroups("new"), false);
  expect("old does not group", journalSortGroups("old"), false);
  expect("used does not group", journalSortGroups("used"), false);
  expect("grouped groups", journalSortGroups("grouped"), true);

  const rows = [{ id: "a", ts: 100 }, { id: "c", ts: 300 }, { id: "b", ts: 200 }, { id: "n" }];
  const ids = (list) => list.map((r) => r.id);
  expect("new is newest first, no stamp last", ids(journalOrder(rows, "new")), ["c", "b", "a", "n"]);
  expect("old is the exact reverse", ids(journalOrder(rows, "old")), ["n", "a", "b", "c"]);
  expect("grouped reads newest first", ids(journalOrder(rows, "grouped")), ["c", "b", "a", "n"]);
  expect("input is left alone", ids(rows), ["a", "c", "b", "n"]);
  const ties = [{ id: "x", ts: 5 }, { id: "y", ts: 5 }];
  expect("equal stamps keep their order", ids(journalOrder(ties, "new")), ["x", "y"]);
  expect("equal stamps reverse in old", ids(journalOrder(ties, "old")), ["y", "x"]);
  expect("empty list", journalOrder([], "old"), []);

  finished();
  if (problems.length) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log("journal sort check: ok");
}

main().catch((e) => { console.error(e); process.exit(1); });
