// Search everything overlay.
import { copyOnCooldown, recordCopy } from "./copyFlow.js";
import { assignLibQuery, computeLibSearchScore, copyResolved, hideOpenLibrary, libQuery, toastCopied } from "./library.js";
import { $, debounced, flag, gateOpen, invoke, modal, optFlag, prompts, settings, t, val } from "./core.js";
import { tagsOn } from "./tags.js";
import { notesOn } from "./tiles.js";
import { editPrompt } from "./editor.js";
import { switchToView } from "./views.js";
import { hideSettings } from "./settingsPanel.js";
import { varPreview } from "./floatShared.js";
import { clearSearches, forgetPinned, forgetSearch, pinnedList, pinSearchOrWarn, recentList, recentRow, rememberSearch, unpinSearch } from "./recentSearches.js";
import { EXPERT_DEFS, EXPERT_LABEL_KEYS } from "./expertMenuRegistry.js";
import { jumpToExpertSetting } from "./expertMenuControls.js";
import { openSettingsDirectoryEntry, settingHit, SETTINGS_DIRECTORY, settingsDirectoryHit } from "./settingsSearch.js";
import { EXPERT_TABS, flagLabelKey, groupFlags, SETTINGS_AREA_LABEL } from "./expertConfig.js";
import { assignHelpCollapsed, assignHelpQuery, helpCategories, helpNorm, helpSectionLabel, renderHelp } from "./helpView.js";

// ---- Search everything ----
// One overlay over the main window that searches six sources at once: the prompt grid,
// the copy history, file attachments, views, settings (the expert menu and the normal
// settings directory) and the in-app help. It sits above those sources' own search fields
// and replaces none. It borrows the quick launcher's card/row look but is a plain overlay
// in this window, not a second webview: everything that makes settings searchable
// (EXPERT_TABS, SETTINGS_DIRECTORY, i18nHit, gateOpen) lives in this script's state, and
// a second window would need a copy of it or a risky expert-menu rebuild.
export let gsOpen = false;
export let gsQuery = "";
export let gsActive = -1; // index into gsFlatRows, the flat list a rendered pass produced
export let gsExpanded = new Set(); // group keys currently past their "show more"
let gsRowSeq = 0; // unique ids for the result rows
let gsScope = "all"; // "all" or a GS_GROUPS key, chosen by the chips under the field
// Only these scopes list prompts, so only they wait for the search index.
const gsAsksPrompts = () => ["all", "prompts", "history"].includes(gsScope);
export let gsFlatRows = []; // [{ el, run }], in on-screen order, across every group
export let gsHistoryLog = []; // recent_copies, refetched each time the overlay opens

// Copies a prompt like the copy history's "copy again": cooldown guard, variable/rotation
// resolution through copyResolved, usage recorded, toast. Not libraryCopy(): that also
// reads the library's closeAfterCopy/auto-paste-double-click state, which does not apply
// to a result picked here.
export async function gsCopyPrompt(p) {
  if (copyOnCooldown(p.id)) return;
  const copied = {};
  if (!(await copyResolved(p, copied))) return;
  recordCopy(p.id);
  toastCopied(p, copied.text);
}

// Recognized picture text for the overlay's own query. Owned here: the library keeps its own
// hit set for its own search field, and this one never touches it. `gsImageAsked` is the
// query already sent, so a render never fires the same lookup twice.
let gsImageHits = { query: "", ids: new Set() };
let gsImageAsked = "";
export function gsResetImageHits() {
  gsImageHits = { query: "", ids: new Set() };
  gsImageAsked = "";
}
export async function gsRefreshImageHits() {
  const q = gsQuery.trim().toLowerCase();
  if (!optFlag("ocrIndex") || q.length < 2 || q === gsImageAsked) return;
  gsImageAsked = q;
  let ids = [];
  try { ids = (await invoke("search_image_text", { query: q })) || []; } catch { ids = []; }
  // An answer for an older query, or one that lands after the overlay closed, is dropped.
  if (!gsOpen || q !== gsQuery.trim().toLowerCase()) {
    // Going back to this query must ask again.
    if (gsImageAsked === q) gsImageAsked = "";
    return;
  }
  gsImageHits = { query: q, ids: new Set(ids) };
  if (ids.length) gsRender(true);
}

// The preview reads the whole body, so `sub` is built only for a row that is really drawn: a
// short query can match thousands of prompts while the list shows a handful. `id` is the
// hit's identity across re-renders.
function gsPromptHit(p) {
  return {
    id: p.id,
    label: p.name || "",
    get sub() { return varPreview(p.text).replace(/\s+/g, " ").trim().slice(0, 80); },
    color: p.color,
    run: () => gsCopyPrompt(p),
  };
}

// The prompt group is scored by the backend search index, the same one the library uses, so a
// keystroke costs one round trip instead of a pass over every prompt on the UI thread. One
// request is current at a time: an answer for an older query is dropped, and the current
// answer is kept so a re-render for the same query (late picture hits, "show more") asks
// nothing again. Prompts the index never holds (secret ones) are scored here.
// The index answers a page of hits at a time: a query that matches nearly everything (one letter)
// does not ship every hit. Its count is kept, and "show more" asks for the next page.
const GS_HIT_PAGE = 200;
let gsPromptReq = null; // { key, q, prompts, keep, done, hits, map, byId, secret, loaded, total, floor, fetching, promise }
// The index ignores case, so an answer also serves the same words typed in another case.
const sameQuery = (a, b) => a.toLowerCase() === b.toLowerCase();
function gsPromptKey(q) {
  return [q.toLowerCase(), flag("fuzzySearch"), tagsOn(), notesOn(), flag("choiceVars")].join("|");
}
function gsPromptRequest(q) {
  const key = gsPromptKey(q);
  if (gsPromptReq && gsPromptReq.key === key && gsPromptReq.prompts === prompts) return gsPromptReq;
  const req = { key, q, prompts, keep: null, done: false, hits: [], map: new Map(), byId: new Map(), secret: [], loaded: 0, total: 0, floor: null, fetching: null, promise: null };
  gsPromptReq = req;
  // The copy history lists prompts by their own score, so its ids are named: their hits come
  // with the answer whatever the page.
  const want = [...new Set(gsHistoryLog.map((e) => e.id))];
  req.promise = Promise.resolve(invoke("search_prompts", { query: q, skipFile: true, limit: GS_HIT_PAGE, want })).catch(() => null).then((answer) => {
    if (gsPromptReq !== req) return;
    gsTakeHits(req, answer);
    req.byId = new Map(prompts.map((p) => [p.id, p]));
    req.secret = prompts.filter((p) => p.secret);
    req.done = true;
    if (gsOpen && gsAsksPrompts() && sameQuery(gsQuery.trim(), req.q)) gsRender(req.keep);
  });
  return req;
}

// Adds an answer of search_prompts ({ hits, total, wanted }, or a bare list of hits) to a request.
function gsTakeHits(req, answer) {
  const page = Array.isArray(answer) ? { hits: answer, total: answer.length, wanted: [] } : (answer || {});
  const hits = page.hits || [];
  req.hits = req.hits.concat(hits);
  for (const h of hits.concat(page.wanted || [])) req.map.set(h.id, h);
  req.loaded += hits.length;
  req.total = Math.max(page.total || 0, req.loaded);
  // Every hit not loaded yet ranks at or below the last one that is.
  req.floor = req.loaded >= req.total || !hits.length ? null : hits[hits.length - 1].score;
}

// Fetches the next page of the prompt hits. True when new hits arrived.
async function gsLoadMoreHits(req) {
  while (req.fetching) await req.fetching;
  if (gsPromptReq !== req || req.floor === null) return false;
  req.fetching = Promise.resolve(invoke("search_prompts", { query: req.q, skipFile: true, offset: req.loaded, limit: GS_HIT_PAGE })).catch(() => null);
  const answer = await req.fetching;
  req.fetching = null;
  if (gsPromptReq !== req || !answer || !(answer.hits || []).length) return false;
  gsTakeHits(req, answer);
  return true;
}

// How many prompt hits the index still holds beyond the loaded pages.
function gsUnloadedPrompts(q) {
  const req = gsReadyRequest(q);
  return req && req.floor !== null ? req.total - req.loaded : 0;
}

// Reuses the library's scoring (computeLibSearchScore) for a secret prompt. It reads the
// module-level libQuery instead of taking a query, so the query is swapped in and restored
// around one synchronous pass. A prompt that matches only through its file path is listed
// under attachments, as the index does with its file-less search.
function gsSecretScore(p, q) {
  const saved = libQuery;
  assignLibQuery(q);
  try {
    const r = computeLibSearchScore(p, gsImageHits);
    if (r.score <= 0) return 0;
    if (r.field === "file" && computeLibSearchScore({ ...p, file_path: "" }, gsImageHits).score <= 0) return 0;
    return r.score;
  } finally {
    assignLibQuery(saved);
  }
}

// One prompt's score for the answer of the current request, 0 = no match. A prompt only found
// through recognized picture text scores below every text match, like the library.
function gsScoreOf(req, p, q) {
  if (p.secret) return gsSecretScore(p, q);
  const hit = req.map.get(p.id);
  if (hit) return hit.score;
  const lower = q.toLowerCase();
  return optFlag("ocrIndex") && gsImageHits.query === lower && gsImageHits.ids.has(p.id) ? 90 : 0;
}

function gsReadyRequest(q) {
  return gsPromptReq && gsPromptReq.done && sameQuery(gsPromptReq.q, q) ? gsPromptReq : null;
}

export function gsPromptHits(q) {
  const req = gsReadyRequest(q);
  if (!req) return [];
  const scored = [];
  for (const h of req.hits) {
    const p = req.byId.get(h.id);
    if (p && !p.secret) scored.push({ p, score: h.score });
  }
  // With hits still at the index, a prompt scored here joins once it ranks above all of them.
  const floor = req.floor ?? 0;
  const extra = [];
  for (const p of req.secret) {
    const score = gsSecretScore(p, q);
    if (score > floor) extra.push({ p, score });
  }
  if (optFlag("ocrIndex") && gsImageHits.query === q.toLowerCase() && 90 > floor) {
    for (const id of gsImageHits.ids) {
      const p = req.byId.get(id);
      if (p && !p.secret && !req.map.has(id)) extra.push({ p, score: 90 });
    }
  }
  // Stable: equal scores keep the index order, secret and picture hits after it.
  const all = extra.length ? scored.concat(extra).sort((a, b) => b.score - a.score) : scored;
  return all.map(({ p }) => gsPromptHit(p));
}

// The copy history has no text of its own to search: each entry is just an id
// and a timestamp: so a hit here is "one of the recently-copied prompts whose
// name/body/tags/notes match", read from the very same answer as the prompt
// group above. One entry per prompt (a prompt copied five times shows once).
export function gsHistoryHits(q) {
  const req = gsReadyRequest(q);
  if (!req) return [];
  const seen = new Set();
  const scored = [];
  for (const e of gsHistoryLog) {
    const p = req.byId.get(e.id);
    if (!p || seen.has(p.id)) continue;
    const score = gsScoreOf(req, p, q);
    if (score > 0) { scored.push({ p, score }); seen.add(p.id); }
  }
  scored.sort((a, b) => b.score - a.score);
  return scored.map(({ p }) => gsPromptHit(p));
}

// A prompt's attached file (p.file_path) is the only per-prompt attachment in the data
// model; matched on the full path so a hit works for the file name or a folder it lives
// under. "Open" uses the edit dialog a tile double-click opens (it renders the attachment
// preview); there is no separate viewer. A locked prompt keeps its path to itself, as its tile does.
export function gsAttachmentHits(q) {
  const ql = q.toLowerCase();
  return prompts
    .filter((p) => !p.locked && p.file_path && p.file_path.toLowerCase().includes(ql))
    .map((p) => ({
      id: p.id,
      label: p.name || p.file_path.split(/[\\/]/).pop(),
      sub: p.file_path,
      color: p.color,
      run: () => editPrompt(p.id),
    }));
}

export function gsViewHits(q) {
  const ql = q.toLowerCase();
  return (settings.views || [])
    .filter((v) => (v.name || "").toLowerCase().includes(ql))
    .map((v) => ({ id: v.id, label: v.name || "", sub: "", color: v.color, run: () => { hideOpenLibrary(); hideSettings(); return switchToView(v.id); } }));
}

// Walks both settings surfaces: SETTINGS_DIRECTORY (normal page, toolbar, library dialog,
// backup manager) and every EXPERT_TABS row, filtered like the expert menu's own search
// (renderExpert()).
export function gsSettingsHits(q) {
  const out = [];
  for (const entry of SETTINGS_DIRECTORY) {
    if (settingsDirectoryHit(entry, q)) {
      out.push({ label: t(entry.label), sub: t(SETTINGS_AREA_LABEL[entry.area]), run: () => openSettingsDirectoryEntry(entry) });
    }
  }
  for (const tab of EXPERT_TABS) {
    for (const group of tab.groups) {
      if (!gateOpen(group.gate)) continue;
      for (const f of groupFlags(group)) {
        if (!gateOpen(f.gate)) continue;
        const labelKey = flagLabelKey(f.key);
        if (settingHit(f.key, labelKey, q)) out.push({ label: t(labelKey), sub: t(tab.title), run: () => jumpToExpertSetting(f.key, "flags") });
      }
      for (const kind of ["values", "selects", "dropdowns", "paths"]) {
        for (const key of group[kind] || []) {
          if (!gateOpen(EXPERT_DEFS[kind]?.[key]?.gate)) continue;
          const labelKey = EXPERT_LABEL_KEYS[kind](key);
          if (settingHit(key, labelKey, q)) out.push({ label: t(labelKey), sub: t(tab.title), run: () => jumpToExpertSetting(key, kind) });
        }
      }
    }
  }
  return out;
}

// The in-app help is EN/DE only (ui/help.js); helpCategories() falls back to English for
// the other languages, like the help dialog's search.
export function gsHelpHits(q) {
  const ql = helpNorm(q);
  const out = [];
  for (const cat of helpCategories()) {
    const hay = helpNorm([cat.title, cat.whatItIs, (cat.howTo || []).join(" "), cat.whatHappens || "", (cat.settings || []).join(" "), cat.tip || ""].join(" "));
    if (hay.includes(ql)) out.push({ label: cat.title, sub: helpSectionLabel(cat.section), run: () => gsOpenHelp(cat) });
  }
  return out;
}

// Opens the help dialog pre-filtered to the matched article, through the dialog's own
// search field/renderHelp().
export function gsOpenHelp(cat) {
  assignHelpQuery(cat.title);
  $("help-search").value = cat.title;
  assignHelpCollapsed(new Set());
  renderHelp();
  hideOpenLibrary();
  $("help").classList.remove("hidden");
}

export const GS_GROUPS = [
  { key: "prompts", headerKey: "globalSearchGroupPrompts", hits: gsPromptHits, unloaded: gsUnloadedPrompts },
  { key: "history", headerKey: "globalSearchGroupHistory", hits: gsHistoryHits },
  { key: "attachments", headerKey: "globalSearchGroupAttachments", hits: gsAttachmentHits },
  { key: "views", headerKey: "globalSearchGroupViews", hits: gsViewHits },
  { key: "settings", headerKey: "globalSearchGroupSettings", hits: gsSettingsHits },
  { key: "help", headerKey: "globalSearchGroupHelp", hits: gsHelpHits },
];

// `groupKey` (e.g. "prompts", "settings") stamps a stable, language-independent
// marker on the row: tests/ui/smoke_test.py finds a specific source group by
// this attribute instead of the translated heading text.
export function gsGroupHead(headerKey, groupKey, clearAll) {
  const head = document.createElement("div");
  head.className = "gs-group-head";
  const label = document.createElement("span");
  label.textContent = t(headerKey);
  head.appendChild(label);
  if (groupKey) head.dataset.group = groupKey;
  if (clearAll) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "gs-clear-all";
    btn.textContent = t("gsRecentClearAll");
    btn.addEventListener("mousedown", (e) => e.preventDefault());
    btn.addEventListener("click", (e) => { e.stopPropagation(); gsClearRecent(); });
    head.appendChild(btn);
  }
  return head;
}

export function gsRow(label, sub, color, onActivate) {
  const row = document.createElement("div");
  row.className = "gs-row";
  row.setAttribute("role", "option");
  row.id = `gs-opt-${++gsRowSeq}`;
  if (color) row.style.setProperty("--row-color", color);
  const name = document.createElement("span");
  name.className = "gs-row-name";
  name.textContent = label;
  row.appendChild(name);
  if (sub) {
    const subEl = document.createElement("span");
    subEl.className = "gs-row-sub";
    subEl.textContent = sub;
    row.appendChild(subEl);
  }
  row.addEventListener("mousedown", (e) => e.preventDefault()); // keep focus in the search field
  row.addEventListener("click", onActivate);
  return row;
}

// A recent-search row: the shared recent-searches row, with the nav classes this overlay
// needs (its own id for the active descendant, gs-recent-row / gs-recent-del hooks).
export function gsRecentRow(term) {
  return recentRow(term, {
    id: `gs-opt-${++gsRowSeq}`,
    rowClass: "gs-recent-row",
    delClass: "gs-recent-del",
    onPick: gsPickRecent,
    onPin: (x) => { pinSearchOrWarn({ query: x, tags: [], sort: "" }); gsRender(); $("gs-input").focus(); },
    onForget: gsForgetRecent,
  });
}

// A pinned-search row: same markup with the tags span and the lit pin button. Picking it
// sets the query only; the pin button unpins, the x deletes the pin.
export function gsPinnedRow(entry) {
  return recentRow(entry.query, {
    id: `gs-opt-${++gsRowSeq}`,
    rowClass: "gs-recent-row",
    delClass: "gs-recent-del",
    pinned: true,
    entry,
    onPick: () => gsPickRecent(entry.query),
    onUnpin: (e) => { unpinSearch(e); gsRender(); $("gs-input").focus(); },
    onForget: () => gsForgetPinned(entry),
  });
}

function gsPickRecent(term) {
  $("gs-input").value = term;
  gsQuery = term;
  gsRender();
}

// Deleting a term keeps keyboard focus on a delete button at (or near) the
// same position so repeated Tab + Enter can clear several terms in a row.
export function gsForgetRecent(term) {
  const idx = pinnedList().length + recentList().findIndex((x) => x.toLowerCase() === term.toLowerCase());
  forgetSearch(term);
  gsRender();
  const dels = $("gs-results").querySelectorAll(".gs-recent-del");
  if (dels.length) dels[Math.max(0, Math.min(idx, dels.length - 1))].focus();
  else $("gs-input").focus();
}

export function gsForgetPinned(entry) {
  const idx = pinnedList().findIndex((x) => x.query.toLowerCase() === entry.query.toLowerCase() && x.tags.join(",") === entry.tags.join(","));
  forgetPinned(entry);
  gsRender();
  const dels = $("gs-results").querySelectorAll(".gs-recent-del");
  if (dels.length) dels[Math.max(0, Math.min(idx, dels.length - 1))].focus();
  else $("gs-input").focus();
}

export function gsClearRecent() {
  clearSearches();
  gsRender();
  $("gs-input").focus();
}

export function gsSetActive(i) {
  gsActive = i;
  gsFlatRows.forEach((r, idx) => {
    r.el.classList.toggle("active", idx === i);
    r.el.setAttribute("aria-selected", idx === i ? "true" : "false");
  });
  // Focus stays in the search field, so the highlighted row is announced through the active descendant.
  const input = $("gs-input");
  const cur = gsFlatRows[i]?.el;
  if (cur) input.setAttribute("aria-activedescendant", cur.id);
  else input.removeAttribute("aria-activedescendant");
  gsFlatRows[i]?.el.scrollIntoView({ block: "nearest" });
}

// Picking a result closes the overlay BEFORE running its action: every action
// (copy, switch view, open a dialog) wants the overlay itself out of the way
// first, same order the launcher uses for its own select().
export function gsActivate(hit) {
  rememberSearch(gsQuery);
  closeGlobalSearch();
  hit.run();
}

const gsHitId = (group, hit) => `${group.key}:${hit.id ?? hit.label}`;
// `keep` puts the highlight back where the user had it after a re-render that is not a new
// query (late picture hits, "show more"): true = the row that is active now, or the identity
// of the row to land on.
export function gsRender(keep = null) {
  if (!gsOpen) return; // a keystroke's delayed render must not refill a closed overlay
  const keepId = keep === true ? gsFlatRows[gsActive]?.id : keep;
  const q = gsQuery.trim();
  if (q.length >= 2 && gsAsksPrompts()) {
    // The rows of the previous query stay until the answer for this one is in.
    const req = gsPromptRequest(q);
    req.keep = keepId;
    if (!req.done) return;
  }
  const box = $("gs-results");
  const empty = $("gs-empty");
  box.innerHTML = "";
  gsFlatRows = [];
  if (q.length < 2) {
    const list = recentList();
    const pins = pinnedList();
    if (!list.length && !pins.length) {
      empty.textContent = t("globalSearchHint");
      empty.classList.remove("hidden");
      gsSetActive(-1);
      return;
    }
    empty.classList.add("hidden");
    box.appendChild(gsGroupHead("globalSearchRecentLabel", "recent", list.length > 0));
    for (const entry of pins) {
      const run = () => gsPickRecent(entry.query);
      const row = gsPinnedRow(entry);
      box.appendChild(row);
      gsFlatRows.push({ el: row, run });
    }
    for (const term of list) {
      const run = () => gsPickRecent(term);
      const row = gsRecentRow(term);
      box.appendChild(row);
      gsFlatRows.push({ el: row, run });
    }
    gsSetActive(gsFlatRows.length ? 0 : -1);
    return;
  }
  // One chosen kind has the list to itself: five times the rows and no heading, the chip names it.
  const scoped = gsScope !== "all";
  const limit = val("searchListMax") * (scoped ? 5 : 1);
  let any = false;
  for (const group of scoped ? GS_GROUPS.filter((g) => g.key === gsScope) : GS_GROUPS) {
    const hits = group.hits(q);
    if (!hits.length) continue;
    any = true;
    if (!scoped) box.appendChild(gsGroupHead(group.headerKey, group.key));
    const expanded = gsExpanded.has(group.key);
    const unloaded = group.unloaded ? group.unloaded(q) : 0;
    const shown = expanded ? hits : hits.slice(0, limit);
    for (const hit of shown) {
      const row = gsRow(hit.label, hit.sub, hit.color, () => gsActivate(hit));
      box.appendChild(row);
      gsFlatRows.push({ el: row, run: () => gsActivate(hit), id: gsHitId(group, hit) });
    }
    const hidden = !expanded && hits.length > limit ? hits.length - limit : 0;
    if (hidden || unloaded) {
      // Expanding lands on the first row it reveals, the one the user was heading for; with
      // every loaded hit already shown, that is the first of the next page.
      const run = async () => {
        gsExpanded.add(group.key);
        if (hidden) { gsRender(gsHitId(group, hits[limit])); return; }
        const had = hits.length;
        if (!(await gsLoadMoreHits(gsPromptReq)) || !gsOpen) return;
        gsRender(gsHitId(group, group.hits(q)[had] || hits[had - 1]));
      };
      const row = gsRow(t("globalSearchMore").replace("{n}", String(hidden + unloaded)), "", "", run);
      row.classList.add("gs-more-row");
      box.appendChild(row);
      gsFlatRows.push({ el: row, run, id: `${group.key}:more` });
    }
  }
  empty.classList.toggle("hidden", any);
  if (!any) empty.textContent = t("globalSearchNoResults");
  if (!any && scoped) {
    const run = () => { gsSetScope("all"); $("gs-input").focus(); };
    const row = gsRow(t("globalSearchBtn"), "", "", run);
    row.classList.add("gs-more-row");
    box.appendChild(row);
    gsFlatRows.push({ el: row, run, id: "all:back" });
  }
  const at = keepId ? gsFlatRows.findIndex((r) => r.id === keepId) : -1;
  gsSetActive(at >= 0 ? at : gsFlatRows.length ? 0 : -1);
  gsRefreshImageHits();
}
function gsShowScope() {
  for (const chip of $("gs-scopes").children) {
    const on = chip.dataset.scope === gsScope;
    chip.classList.toggle("active", on);
    chip.setAttribute("aria-checked", on ? "true" : "false");
    chip.tabIndex = on ? 0 : -1;
  }
}

function gsSetScope(key) {
  gsScope = key;
  gsShowScope();
  gsExpanded = new Set();
  $("gs-results").scrollTop = 0;
  gsRender();
}

function gsBuildScopes() {
  const row = $("gs-scopes");
  for (const [key, label] of [["all", "filterAll"], ...GS_GROUPS.map((g) => [g.key, g.headerKey])]) {
    const chip = document.createElement("button");
    chip.type = "button";
    chip.className = "lib-type";
    chip.setAttribute("role", "radio");
    chip.dataset.scope = key;
    chip.dataset.i18n = label;
    chip.textContent = t(label);
    chip.addEventListener("click", () => { gsSetScope(key); $("gs-input").focus(); });
    row.appendChild(chip);
  }
  // Left and Right move the choice and the focus along the row.
  row.addEventListener("keydown", (e) => {
    if (e.altKey || e.ctrlKey || e.metaKey || (e.key !== "ArrowLeft" && e.key !== "ArrowRight")) return;
    e.preventDefault();
    e.stopPropagation();
    const chips = [...row.children];
    const at = chips.findIndex((c) => c.dataset.scope === gsScope);
    const next = chips[(at + (e.key === "ArrowRight" ? 1 : chips.length - 1)) % chips.length];
    gsSetScope(next.dataset.scope);
    next.focus();
  });
  gsShowScope();
}

// True from a keystroke until its render ran, so Enter can render first instead of
// acting on the rows of the previous query.
let gsRenderPending = false;
export const gsRenderDebounced = debounced(() => { gsRenderPending = false; gsRender(); });

// The element that had focus before the overlay opened, so closing hands focus back.
let gsOpener = null;

export async function openGlobalSearch() {
  if (gsOpen) return;
  gsOpen = true;
  gsOpener = document.activeElement;
  gsQuery = "";
  gsExpanded = new Set();
  gsScope = "all";
  gsShowScope();
  gsResetImageHits();
  gsPromptReq = null;
  $("gs-input").value = "";
  try { gsHistoryLog = await invoke("recent_copies", { limit: 500, grouped: false }); } catch { gsHistoryLog = []; }
  // A toggle or Escape during the fetch already closed it: showing it now would leave an
  // overlay on screen that every close path ignores (they all check gsOpen).
  if (!gsOpen) return;
  gsRender();
  $("global-search").classList.remove("hidden");
  $("gs-input").focus();
}

export function closeGlobalSearch() {
  if (!gsOpen) return;
  gsOpen = false;
  $("global-search").classList.add("hidden");
  // Focus would otherwise fall to the body once the hidden overlay drops it. A hit's own
  // action runs after this and may still move focus where it wants.
  const back = gsOpener;
  gsOpener = null;
  const cur = document.activeElement;
  if (back?.isConnected && back !== document.body && (!cur || cur === document.body || $("global-search").contains(cur))) {
    try { back.focus({ preventScroll: true }); } catch {}
  }
  // A hit shows prompt text: none stays behind the closed overlay, where a later lock of the
  // vault would not reach it.
  $("gs-results").innerHTML = "";
  gsFlatRows = [];
  gsPromptReq = null;
}

export function toggleGlobalSearch() {
  if (gsOpen) closeGlobalSearch();
  else openGlobalSearch();
}

export function bindGlobalSearch() {
  const gsEl = $("global-search");
  gsBuildScopes();
  $("global-search-btn").addEventListener("click", toggleGlobalSearch);
  $("gs-close").addEventListener("click", closeGlobalSearch);
  gsEl.addEventListener("pointerdown", (e) => { if (e.target === gsEl) closeGlobalSearch(); });
  $("gs-input").addEventListener("input", (e) => { gsQuery = e.target.value; gsRenderPending = true; gsRenderDebounced(); });
  $("gs-input").addEventListener("keydown", (e) => {
    if (e.isComposing) return; // the IME owns its own keys
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeGlobalSearch(); }
    else if (e.key === "ArrowDown") { e.preventDefault(); if (gsFlatRows.length) gsSetActive(Math.min(gsActive + 1, gsFlatRows.length - 1)); }
    else if (e.key === "ArrowUp") { e.preventDefault(); if (gsFlatRows.length) gsSetActive(Math.max(gsActive - 1, 0)); }
    else if (e.key === "Enter") {
      e.preventDefault();
      if (gsRenderPending) { gsRenderDebounced.cancel(); gsRenderPending = false; gsRender(); }
      const go = () => { const row = gsFlatRows[gsActive]; if (row) row.run(); };
      const req = gsPromptReq;
      // The answer for the typed query is still on its way: act on its rows, not the old ones.
      if (gsQuery.trim().length >= 2 && gsAsksPrompts() && req && !req.done) req.promise.then(() => { if (gsOpen && gsPromptReq === req) go(); });
      else go();
    }
  });
  document.addEventListener("keydown", (e) => {
    // An open editor may hold unsaved text; a search hit would act behind it.
    if (!modal.root.classList.contains("hidden")) return;
    // These two lie above the search: it would open behind them.
    if (["snip-edit", "shortcuts-modal"].some((id) => !$(id).classList.contains("hidden"))) return;
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "k") {
      e.preventDefault();
      toggleGlobalSearch();
    }
  });
}
