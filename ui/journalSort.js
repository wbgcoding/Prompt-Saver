// The copy history's single sort field: four entries, stored as text under
// settings.ui_texts.journalSort. Pure helpers, no imports, so a node test can drive them.

export const JOURNAL_SORTS = ["new", "old", "used", "grouped"];

// The label key of each entry in the select.
export const JOURNAL_SORT_LABELS = {
  new: "histSortNewest",
  old: "histSortOldest",
  used: "histSortUsed",
  grouped: "histSortGrouped",
};

// The saved pick of the sort field. The old two-way "recent" value reads as "new";
// anything unknown falls back to "new" too.
export function journalSortMode(raw) {
  return JOURNAL_SORTS.includes(raw) ? raw : "new";
}

// Only the grouped entry asks the backend for one row per prompt.
export const journalSortGroups = (mode) => mode === "grouped";

// Order the copy rows ({ ts }) for a mode. Every mode but "old" is newest first; the sort is
// stable, so equal timestamps keep their incoming order. "used" has its own list.
export function journalOrder(rows, mode) {
  const out = rows.slice().sort((a, b) => (b.ts || 0) - (a.ts || 0));
  if (mode === "old") out.reverse();
  return out;
}
