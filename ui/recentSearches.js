// The one recent-search list shared by the library, the journal and the global search.
// Terms live in settings.state (encrypted like the rest of the settings), newest first, deduped
// case-insensitively, capped at the searchListMax expert value. Pinned searches live beside
// them in their own key, newest first, at most 10, and hide a recent twin.
import { flag, invoke, saveState, settings, stateText, t, toast, val } from "./core.js";

const KEY = "recentSearches";
const PIN_KEY = "pinnedSearches";
export const PINNED_SEARCH_MAX = 10;
// Per-field lists of earlier versions, merged into the shared one on first read.
const OLD_KEYS = ["globalSearchRecent", "recentSearchLib", "recentSearchJournal"];

function rsParse(raw) {
  try {
    const a = JSON.parse(raw || "[]");
    return Array.isArray(a) ? a.filter((x) => typeof x === "string" && x.trim().length >= 2) : [];
  } catch { return []; }
}

function rsDedupe(list) {
  const seen = new Set();
  const out = [];
  for (const term of list) {
    const k = term.toLowerCase();
    if (seen.has(k)) continue;
    seen.add(k);
    out.push(term);
  }
  return out;
}

function rsWrite(key, value) {
  if (OLD_KEYS.includes(key)) {
    // An old per-field list is only ever emptied, and it still sits among the texts.
    if (settings.ui_texts?.[key] === value) return;
    settings.ui_texts = { ...(settings.ui_texts || {}), [key]: value };
    invoke("set_ui_text", { key, value }).catch(() => {});
    return;
  }
  if (stateText(key) === value) return;
  saveState(key, value);
}

// Keeps entries until searchListMax terms that no pin holds are in. A pinned twin met on the
// way stays stored without counting, so a later unpin keeps its place.
function rsCap(list) {
  const pinned = new Set(pinStored().map((e) => e.query.toLowerCase()));
  const max = val("searchListMax");
  const out = [];
  let shown = 0;
  for (const term of list) {
    if (!pinned.has(term.toLowerCase())) {
      if (shown >= max) continue;
      shown++;
    }
    out.push(term);
  }
  return out;
}

function rsSave(list) {
  rsWrite(KEY, JSON.stringify(rsCap(list)));
}

// Folds the old per-field keys into the shared key (global, library, journal order after the
// terms already in the shared list), then empties them.
function rsMigrate() {
  const texts = settings.ui_texts || {};
  const old = OLD_KEYS.filter((k) => texts[k]);
  if (!old.length) return;
  const merged = rsDedupe([KEY, ...OLD_KEYS].flatMap((k) => rsParse(k === KEY ? stateText(KEY) : texts[k])));
  rsSave(merged);
  for (const k of old) rsWrite(k, "");
}

function rsStored() {
  rsMigrate();
  return rsCap(rsParse(stateText(KEY)));
}

// ---- Pinned searches: {query, tags (lowercase keys, sorted), sort}, newest first ----
function pinNorm(e) {
  const tags = [...new Set((Array.isArray(e?.tags) ? e.tags : []).map((x) => String(x ?? "").trim().toLowerCase()).filter(Boolean))].sort();
  return { query: String(e?.query ?? "").trim(), tags, sort: typeof e?.sort === "string" ? e.sort : "" };
}

// Same search = same query (case-insensitive) and the same tag set.
const pinKey = (e) => e.query.toLowerCase() + "\u0000" + e.tags.join(",");

function pinStored() {
  try {
    const a = JSON.parse(stateText(PIN_KEY) || "[]");
    if (!Array.isArray(a)) return [];
    const seen = new Set();
    const out = [];
    for (const raw of a) {
      const e = pinNorm(raw);
      if ((!e.query && !e.tags.length) || seen.has(pinKey(e))) continue;
      seen.add(pinKey(e));
      out.push(e);
    }
    return out.slice(0, PINNED_SEARCH_MAX);
  } catch { return []; }
}

function pinSave(list) {
  rsWrite(PIN_KEY, JSON.stringify(list.slice(0, PINNED_SEARCH_MAX)));
}

// The pinned searches to offer, newest first; nothing while the recent-searches switch is off.
export function pinnedList() {
  return flag("searchSuggest") ? pinStored() : [];
}

// Pins a search (moves an existing twin to the top). False at the cap, nothing saved then.
export function pinSearch(entry) {
  const e = pinNorm(entry);
  if (!e.query && !e.tags.length) return false;
  const rest = pinStored().filter((x) => pinKey(x) !== pinKey(e));
  const had = rest.length !== pinStored().length;
  if (!had && rest.length >= PINNED_SEARCH_MAX) return false;
  pinSave([e, ...rest]);
  return true;
}

// Pins like pinSearch and says so when the list is full.
export function pinSearchOrWarn(entry) {
  const ok = pinSearch(entry);
  if (!ok) toast(t("pinSearchLimitToast").replace("{max}", String(PINNED_SEARCH_MAX)));
  return ok;
}

// Removes the pin and gives its query back to the top of the recent searches.
export function unpinSearch(entry) {
  forgetPinned(entry);
  rememberSearch(entry.query);
}

// Removes the pin only.
export function forgetPinned(entry) {
  const e = pinNorm(entry);
  pinSave(pinStored().filter((x) => pinKey(x) !== pinKey(e)));
}

// A renamed or merged tag keeps its pins: the key in them is rewritten. Returns the way back for
// an undo; pins added or removed since stay as they are.
export function retagPins(from, into) {
  const [a, b] = [from, into].map((x) => String(x).trim().toLowerCase());
  const before = pinStored();
  if (a === b || !before.some((e) => e.tags.includes(a))) return () => {};
  const after = before.map((e) => pinNorm({ ...e, tags: e.tags.map((x) => (x === a ? b : x)) }));
  pinSave(after);
  const changed = new Set(after.filter((_, i) => before[i].tags.includes(a)).map(pinKey));
  return () => {
    const originals = (key) => before.filter((_, i) => pinKey(after[i]) === key);
    // back in their old places; a pin added since stays in front
    const place = (e) => before.findIndex((x) => pinKey(x) === pinKey(e));
    pinSave(pinStored().flatMap((e) => (changed.has(pinKey(e)) ? originals(pinKey(e)) : [e])).sort((x, y) => place(x) - place(y)));
  };
}

// The terms to offer; nothing while the recent-searches switch is off. A term a pin already
// holds is left out; the cap counts the terms shown, not the pins.
export function recentList() {
  if (!flag("searchSuggest")) return [];
  rsMigrate();
  const pinned = new Set(pinStored().map((e) => e.query.toLowerCase()));
  return rsParse(stateText(KEY)).filter((x) => !pinned.has(x.toLowerCase())).slice(0, val("searchListMax"));
}

export function rememberSearch(term) {
  term = (term || "").trim();
  if (term.length < 2 || !flag("searchSuggest")) return;
  rsSave([term, ...rsStored().filter((x) => x.toLowerCase() !== term.toLowerCase())]);
}

export function forgetSearch(term) {
  rsSave(rsStored().filter((x) => x.toLowerCase() !== term.toLowerCase()));
}

export function clearSearches() {
  rsSave([]);
}

// One row of the list, the same markup and classes in every place that shows it.
// opts: id, rowClass / delClass (extra hooks), onPick(term), onForget(term). With onPin (a
// recent row) or onUnpin (a pinned one) a pin button sits before the x; a pinned row also
// passes pinned: true and its entry, which adds its tags after the text.
export function recentRow(term, opts) {
  const row = document.createElement("div");
  row.className = "search-suggest-item" + (opts.rowClass ? " " + opts.rowClass : "");
  if (opts.id) row.id = opts.id;
  row.setAttribute("role", "option");
  row.setAttribute("aria-selected", "false");
  row.dataset.term = term;
  const label = document.createElement("span");
  label.className = "search-suggest-text";
  label.textContent = term;
  const parts = term ? [label] : [];
  if (opts.pinned) {
    row.dataset.pinned = "1";
    const tags = opts.entry?.tags || [];
    if (tags.length) {
      const span = document.createElement("span");
      span.className = "search-suggest-tags";
      span.textContent = tags.map((x) => "#" + x).join(" ");
      parts.push(span);
    }
  }
  if (opts.onPin || opts.onUnpin) {
    const pin = document.createElement("button");
    pin.type = "button";
    pin.className = "search-suggest-pin row-acts";
    const name = t(opts.pinned ? "searchUnpin" : "searchPin");
    pin.title = name;
    pin.setAttribute("aria-label", name);
    pin.setAttribute("aria-pressed", String(!!opts.pinned));
    pin.innerHTML = '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path fill="currentColor" d="M7 3h10a1 1 0 0 1 1 1v17l-6-4.2L6 21V4a1 1 0 0 1 1-1Z"/></svg>';
    pin.addEventListener("click", (e) => {
      e.stopPropagation();
      if (opts.pinned) opts.onUnpin?.(opts.entry); else opts.onPin?.(term);
    });
    parts.push(pin);
  }
  const del = document.createElement("button");
  del.type = "button";
  del.className = "search-suggest-del row-acts" + (opts.delClass ? " " + opts.delClass : "");
  del.innerHTML = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>';
  del.setAttribute("aria-label", t("delete"));
  // The field keeps the focus: a press must not blur it before the click lands.
  row.addEventListener("mousedown", (e) => e.preventDefault());
  del.addEventListener("click", (e) => {
    e.stopPropagation();
    opts.onForget(term);
  });
  row.addEventListener("click", () => opts.onPick(term));
  row.append(...parts, del);
  return row;
}
