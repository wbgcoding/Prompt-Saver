// Library search: tiered scoring, field weights, archive and pin helpers.
import { $, errToast, flag, invoke, optFlag, prompts, settings, t, toast, txt, val } from "./core.js";
import { PINNED_SEARCH_MAX, pinSearch } from "./recentSearches.js";
import { extractVars, parseVar } from "./promptVars.js";
import { notesOn } from "./tiles.js";
import { parseSearchQuery } from "./search.js";
import { renderTagFilter, tagKey, tagsOn } from "./tags.js";
import { assignImageHitIds, assignImageHitQuery, assignLibIndexRequest, assignLibQuery, imageHitIds, imageHitQuery, libFav, libIndexRequest, libIndexedScores, libQuery, libShowArchive, libTags, libTypes } from "./libraryKernel.js";
import { renderLibrary } from "./libraryList.js";
import { typeAllowed } from "./libraryFilters.js";

// ---- Fuzzy search: tiered scoring (exact > prefix > fuzzy). Fuzzy only kicks in when no
// substring hit exists, so the common case stays cheap on 1000+ prompts. ----
export function fuzzyMaxTyposFor(term) {
  return term.length <= 5 ? 1 : 2;
}
// Bounded Levenshtein: returns max+1 as soon as every cell exceeds max (early out).
export function editDistWithin(a, b, max) {
  const la = a.length, lb = b.length;
  if (Math.abs(la - lb) > max) return max + 1;
  let prev = Array.from({ length: lb + 1 }, (_, j) => j);
  for (let i = 1; i <= la; i++) {
    const cur = new Array(lb + 1);
    cur[0] = i;
    let rowMin = i;
    const ca = a.charCodeAt(i - 1);
    for (let j = 1; j <= lb; j++) {
      const cost = ca === b.charCodeAt(j - 1) ? 0 : 1;
      cur[j] = Math.min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + cost);
      if (cur[j] < rowMin) rowMin = cur[j];
    }
    if (rowMin > max) return max + 1;
    prev = cur;
  }
  return prev[lb];
}
// Weighted match score for the active query. score 0 = no match; fuzzy = true when only the
// typo-tolerant tier matched (rendered dimmed).
// Per-render memo: libSearchScore runs for every prompt in the filter, twice per comparison
// in the sort and once more per row, and fuzzy mode runs bounded edit distance over every
// token. Cleared at the top of each renderLibrary.
export let libScoreCache = new Map();
export function libSearchScore(p) {
  const hit = libScoreCache.get(p.id);
  if (hit) return hit;
  const res = computeLibSearchScore(p);
  libScoreCache.set(p.id, res);
  return res;
}

export function invalidateLibrarySearch() {
  assignLibIndexRequest(null);
}
// A prompt changed inside the same list: the next render asks the index again, but still knows how
// many hits were loaded, so the place in a long result stays.
export function markLibrarySearchStale() {
  if (libIndexRequest) libIndexRequest.prompts = null;
}

// A library of more prompts than this asks the index for its best hits a page at a time, so a
// query matching nearly everything (one letter) does not ship every hit record.
export const LIB_HIT_PAGE = 300;

// The answer of search_prompts: a page of hits, how many prompts matched, and the hits of the ids
// asked about. A failed call is null.
function hitPage(answer) {
  if (!answer) return null;
  if (Array.isArray(answer)) return { hits: answer, total: answer.length, wanted: [] };
  return { hits: answer.hits || [], total: answer.total || 0, wanted: answer.wanted || [] };
}
function takeHits(request, page, q) {
  for (const hit of page.hits.concat(page.wanted)) request.scores.set(hit.id, { ...hit, q, folded: true });
  request.loaded += page.hits.length;
  request.total = Math.max(page.total, request.loaded);
  // Every hit not loaded yet ranks at or below the last one that is.
  const last = page.hits[page.hits.length - 1];
  request.floor = request.loaded >= request.total || !last ? null : last.score;
}

// `paging` ({ favorites }) lets the list work from the best hits alone: the caller has checked that
// nothing needs the whole answer (relevance order, no other filter, no picture hits) and names the
// starred prompts, which the list floats to the top whatever their rank.
export function prepareIndexedSearch(keepPlace, paging = null) {
  const ctx = libQueryContext();
  const ocr = optFlag("ocrIndex");
  const flags = [ctx.fuzzy, tagsOn(), notesOn(), flag("choiceVars"), ocr, paging ? paging.favorites.join(",") : "all"].join(",");
  const previous = libIndexRequest;
  if (previous?.query === ctx.raw && previous.prompts === prompts && previous.flags === flags) {
    previous.keepPlace &&= keepPlace;
    return previous.done;
  }
  const request = { query: ctx.raw, prompts, flags, keepPlace, done: false, scores: null, paged: !!paging, loaded: 0, total: 0, floor: null, fetching: null };
  assignLibIndexRequest(request);
  // A redraw that keeps the place (a star, an edit) asks for as many hits as the list had loaded, so
  // the rows the user scrolled to are still there.
  const reload = keepPlace && previous?.paged && previous.query === ctx.raw ? previous.loaded : 0;
  const args = paging ? { query: ctx.raw, limit: Math.max(LIB_HIT_PAGE, reload), want: paging.favorites } : { query: ctx.raw };
  Promise.all([
    invoke("search_prompts", args).catch(() => null),
    ocr ? invoke("search_image_text", { query: ctx.raw }).catch(() => []) : [],
  ]).then(([answer, imageIds]) => {
    if (libIndexRequest !== request) return;
    if (libQuery.trim().toLowerCase() !== request.query) {
      invalidateLibrarySearch();
      return;
    }
    const page = hitPage(answer);
    if (page) {
      request.scores = new Map();
      takeHits(request, page, foldSearchText(ctx.q));
    }
    assignImageHitIds(new Set(imageIds || []));
    assignImageHitQuery(request.query);
    request.done = true;
    renderLibrary({ keepPlace: request.keepPlace });
  });
  return false;
}

// True while the answer holds only the best hits of the query.
export function libraryHitsPartial() {
  return !!(libIndexRequest?.done && libIndexRequest.floor !== null);
}
// The number of prompts matching the query when the answer is partial: the index's own count plus the
// confidential prompts, which are scored here.
export function libraryMatchCount() {
  let secret = 0;
  for (const p of prompts) if (p.secret && libSearchScore(p).score > 0) secret++;
  return libIndexRequest.total + secret;
}
// Fetches the next page of hits (every remaining hit with `all`). True when new hits arrived, so the
// caller redraws; false when there is nothing more, the call failed or the query moved on.
export async function loadMoreSearchHits(all = false) {
  const request = libIndexRequest;
  if (!request?.done || !request.paged) return false;
  while (request.fetching) await request.fetching;
  if (libIndexRequest !== request || request.floor === null) return false;
  const args = { query: request.query, offset: request.loaded };
  if (!all) args.limit = LIB_HIT_PAGE;
  request.fetching = invoke("search_prompts", args).catch(() => null);
  const page = hitPage(await request.fetching);
  request.fetching = null;
  if (libIndexRequest !== request || !page || !page.hits.length) return false;
  takeHits(request, page, foldSearchText(libQueryContext().q));
  return true;
}

const NO_SEARCH_HIT = { score: 0, fuzzy: false, entryIndex: 0 };
export function libraryRowScore(p) {
  if (p.secret && libIndexedScores && libIndexRequest?.floor != null) {
    // Only part of the index answer is in: a confidential prompt joins the list once it ranks
    // above every hit still to come (a starred one at once, as the full list floats it to the top),
    // and is counted either way.
    const own = libSearchScore(p);
    return own.score > libIndexRequest.floor || (p.favorite && own.score > 0) ? own : NO_SEARCH_HIT;
  }
  if (!libIndexedScores || p.secret) return libSearchScore(p);
  const hit = libIndexedScores.get(p.id);
  if (hit) return hit;
  if (optFlag("ocrIndex") && imageHitQuery === libQueryContext().raw && imageHitIds.has(p.id)) {
    return libSearchScore(p);
  }
  return NO_SEARCH_HIT;
}

function foldSearchText(s) {
  return s.toLowerCase().normalize("NFD").replace(/\p{M}+/gu, "").replaceAll("ß", "ss");
}
// Lowercased searchable fields of one prompt, kept while its text stays the same: a keystroke
// re-scores every prompt, and lowercasing every body (or tokenizing it in fuzzy mode) each time
// is what made a big store lag. Keyed by the prompt object and re-checked against the source
// strings, so an edited prompt is never read stale.
const libFieldCache = new WeakMap();
function sameList(a, b) {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
  return true;
}
function libFieldsOf(p) {
  const tOn = tagsOn(), nOn = notesOn();
  const variants = p.variants || [], tags = p.tags || [];
  let e = libFieldCache.get(p);
  if (e && e.name === p.name && e.text === p.text && e.file === p.file_path && e.notes === p.notes
    && e.tOn === tOn && e.nOn === nOn && sameList(e.variants, variants) && sameList(e.tags, tags)) return e;
  // entryIndex says which entry a body-field match came from (0 = p.text, 1+ =
  // variants[entryIndex-1]), so a rotating prompt is findable by any entry and the row can show
  // the one that matched. The fourth element names the field, so a row can say where its hit
  // came from.
  const fields = [[(p.name || "").toLowerCase(), 3, -1, "name"], [(p.text || "").toLowerCase(), 1, 0, "text"], [(p.file_path || "").toLowerCase(), 1, -1, "file"]];
  variants.forEach((v, i) => fields.push([(v || "").toLowerCase(), 1, i + 1, "variant"]));
  // A tag is a deliberate label, so it ranks between the name and the body.
  if (tOn && tags.length) fields.push([tags.join(" ").toLowerCase(), 2, -1, "tags"]);
  // A note is private context, so it matches but ranks below the prompt body.
  if (nOn && p.notes) fields.push([p.notes.toLowerCase(), 0.5, -1, "notes"]);
  e = { name: p.name, text: p.text, file: p.file_path, notes: p.notes, tOn, nOn, variants: variants.slice(), tags: tags.slice(), fields, words: [], varNames: null };
  libFieldCache.set(p, e);
  return e;
}
// Whether a prompt satisfies one tag:/var: condition from the search query. tag: matches a
// tag's identity (tagKey) case-insensitively, not as a substring (the plain search already
// does that). var: matches a placeholder's name, read as the variable dialog reads it (VAR_RE
// over the body, then the "|options" split).
export function searchConditionMet(c, p) {
  let hit;
  if (c.prefix === "tag") {
    hit = (p.tags || []).some((name) => tagKey(name) === tagKey(c.value));
  } else {
    const e = libFieldsOf(p);
    if (!e.varNames) e.varNames = [p.text, ...(p.variants || [])].flatMap((t) => extractVars(t || "")).map((tok) => parseVar(tok).name.toLowerCase());
    hit = e.varNames.includes(c.value);
  }
  return c.neg ? !hit : hit;
}
// The query side of the score, parsed once per query text instead of once per prompt.
let libQueryMemo = null;
function libQueryContext() {
  const raw = libQuery.trim().toLowerCase();
  const fuzzy = !!flag("fuzzySearch");
  if (libQueryMemo && libQueryMemo.raw === raw && libQueryMemo.fuzzy === fuzzy) return libQueryMemo;
  // tag:word and var:word (and their negated "-tag:"/"-var:" forms) are hard conditions pulled
  // out first: a prompt that fails one is out whatever the rest of the query would score.
  const ctx = { raw, fuzzy, conditions: [], rest: "", excludes: [], q: "", qWords: [] };
  if (raw) {
    const parsed = parseSearchQuery(raw);
    ctx.conditions = parsed.conditions;
    ctx.rest = parsed.rest;
    // A "-word" term excludes any prompt whose searchable text contains it, checked across
    // every field first.
    const terms = parsed.rest.split(/\s+/).filter(Boolean);
    const isExclude = (t) => t.length > 1 && t[0] === "-";
    ctx.excludes = terms.filter(isExclude).map((t) => t.slice(1));
    ctx.q = terms.filter((t) => !isExclude(t)).join(" ");
    // Tokenize on any non-alphanumeric so "code," / "code." / code blocks split into
    // clean words (scripts without spaces, e.g. CJK, stay one token: substring wins).
    if (fuzzy && ctx.q) ctx.qWords = fuzzyTokens(ctx.q);
  }
  libQueryMemo = ctx;
  return ctx;
}
// `imageHits` ({ query, ids }) lets another search surface bring its own recognized-text hits
// instead of the library's; left out, the library's own lookup is used.
export function computeLibSearchScore(p, imageHits = null) {
  const ctx = libQueryContext();
  const rawInput = ctx.raw;
  if (!rawInput) return { score: 1, fuzzy: false, entryIndex: 0 };
  if (ctx.conditions.length && !ctx.conditions.every((c) => searchConditionMet(c, p))) {
    return { score: 0, fuzzy: false, entryIndex: 0 };
  }
  if (!ctx.rest) return { score: 1, fuzzy: false, entryIndex: 0 }; // only tag:/var: terms given
  const entry = libFieldsOf(p);
  const fields = entry.fields;
  if (ctx.excludes.some((ex) => fields.some(([val]) => val.includes(ex)))) return { score: 0, fuzzy: false, entryIndex: 0 };
  const q = ctx.q;
  if (!q) return { score: 1, fuzzy: false, entryIndex: 0 }; // exclusion-only query matches everything not excluded
  let best = 0, bestEntry = 0, bestKind = "";
  for (const [val, w, entryAt, kind] of fields) {
    if (val && val.includes(q)) {
      const s = (val.startsWith(q) ? 120 : 100) * w;
      if (s > best) { best = s; bestEntry = entryAt >= 0 ? entryAt : 0; bestKind = kind; }
    }
  }
  if (best) return { score: best, fuzzy: false, entryIndex: bestEntry, field: bestKind, q };
  // The typo tier is optional; the picture-text fallback below runs either way.
  const qWords = ctx.fuzzy ? ctx.qWords : [];
  for (let i = 0; qWords.length && i < fields.length; i++) {
    const [val, w, entryAt, kind] = fields[i];
    if (!val) continue;
    const words = entry.words[i] || (entry.words[i] = fuzzyTokens(val));
    let matched = 0;
    for (const qw of qWords) {
      const max = fuzzyMaxTyposFor(qw);
      if (words.some((vw) => fuzzyWordHit(qw, vw, max))) matched++;
    }
    if (matched === qWords.length) {
      const s = 40 * w;
      if (s > best) { best = s; bestEntry = entryAt >= 0 ? entryAt : 0; bestKind = kind; }
    }
  }
  if (best) return { score: best, fuzzy: true, entryIndex: bestEntry, field: bestKind, q };
  // Last resort: text recognized inside an attached picture. Only reached when nothing else
  // matched, so it never outranks a match on the name, body, a tag or a note.
  const hits = imageHits || { query: imageHitQuery, ids: imageHitIds };
  if (optFlag("ocrIndex") && hits.query === rawInput && hits.ids.has(p.id)) {
    return { score: 90, fuzzy: false, entryIndex: 0, fromImage: true };
  }
  return { score: 0, fuzzy: false, entryIndex: 0 };
}
// Fills `el` with `str`, every case-insensitive occurrence of `q` wrapped in a mark.
// Text nodes only, never markup, so a name or preview can not inject anything.
export function markHits(el, str, q, folded) {
  el.textContent = "";
  // Folded per character and only where the length stays: toLowerCase() on the whole
  // string turns U+0130 into two code units and would shift every later index.
  const offsets = [];
  let low;
  if (folded) {
    low = foldSearchText(str);
    for (const m of str.matchAll(/\P{M}\p{M}*|\p{M}+/gu)) {
      const length = foldSearchText(m[0]).length;
      for (let i = 0; i < length; i++) offsets.push(m);
    }
  } else {
    low = Array.from(str, (ch) => { const l = ch.toLowerCase(); return l.length === ch.length ? l : ch; }).join("");
  }
  let at = 0;
  for (let i = low.indexOf(q); q && i >= 0; i = low.indexOf(q, i + q.length)) {
    const start = folded ? offsets[i].index : i;
    const last = folded ? offsets[i + q.length - 1] : null;
    const end = last ? last.index + last[0].length : i + q.length;
    if (start < at) continue;
    if (start > at) el.appendChild(document.createTextNode(str.slice(at, start)));
    const m = document.createElement("mark");
    m.className = "lib-hit";
    m.textContent = str.slice(start, end);
    el.appendChild(m);
    at = end;
  }
  if (at < str.length) el.appendChild(document.createTextNode(str.slice(at)));
}
// The only place image_text is read back, via a backend lookup (the state payload never
// carries it). Fired once per query change, never inside computeLibSearchScore (which runs
// several times per prompt per render), and cached until the query changes. A stubbed or
// failing call just means no image hits.
export async function refreshImageHits(rawInput) {
  if (!optFlag("ocrIndex") || !rawInput) {
    assignImageHitIds(new Set());
    assignImageHitQuery(rawInput);
    return;
  }
  let ids = [];
  try { ids = (await invoke("search_image_text", { query: rawInput })) || []; } catch { ids = []; }
  // A slower reply for an older query must not draw its hit set over the newer one.
  if (rawInput !== libQuery.trim().toLowerCase()) return;
  assignImageHitIds(new Set(ids));
  assignImageHitQuery(rawInput);
  libScoreCache.clear();
  renderLibrary({ keepPlace: true });
}
// Split into alphanumeric tokens (Unicode-aware).
export function fuzzyTokens(s) {
  return s.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
}
// A query word matches a field word by substring, whole-word edit distance, or, for longer
// field words, edit distance against its leading prefix ("cde" matches "code" and
// "codebase").
export function fuzzyWordHit(qw, vw, max) {
  if (vw.includes(qw)) return true;
  if (editDistWithin(qw, vw, max) <= max) return true;
  if (vw.length > qw.length + max) return editDistWithin(qw, vw.slice(0, qw.length + max), max) <= max;
  return false;
}

// The archive is a reserved tag, not a new prompt field, so every tag-aware path (search,
// export, backup, sync) carries it without knowing about it.
export function archiveTagName() {
  return txt("archiveTag") || t("archiveTagName");
}
// The resolved tag text is only persisted on first real use, so a fresh install
// never writes a setting it never needed.
export let archiveTagEnsuring = null;
export async function ensureArchiveTagName() {
  const name = archiveTagName();
  if (txt("archiveTag")) return name;
  if (!archiveTagEnsuring) {
    settings.ui_texts = { ...(settings.ui_texts || {}), archiveTag: name };
    archiveTagEnsuring = invoke("set_ui_text", { key: "archiveTag", value: name }).catch((err) => errToast(err));
  }
  await archiveTagEnsuring;
  return name;
}
export function isArchived(p) {
  const name = txt("archiveTag");
  if (!name) return false;
  const key = tagKey(name);
  return (p.tags || []).some((t2) => tagKey(t2) === key);
}

// Browsing without a query leaves an archived prompt out of the list; the show-archive toggle
// or a typed query brings it back. The header counts follow the same rule.
export function archiveHidden() {
  return flag("archiveTag") && !libQuery.trim() && !libShowArchive;
}

export function libMatches(p) {
  if (libFav && !p.favorite) return false;
  if (!typeAllowed(libTypes, p)) return false;
  if (!tagMatches(p)) return false;
  // An archived prompt is hidden unless the show-archive toggle is on, but a typed query still
  // finds it.
  if (archiveHidden() && isArchived(p)) return false;
  return libraryRowScore(p).score > 0;
}

// Pinned searches (see recentSearches.js): query text, active tag filters and sort.
export function applyPinnedSearch(entry) {
  assignLibQuery(entry.query || "");
  $("library-q").value = libQuery;
  libTags.clear();
  for (const k of entry.tags || []) libTags.add(k);
  if (entry.sort && $("library-sort")) {
    $("library-sort").value = entry.sort;
    settings.ui_texts = { ...(settings.ui_texts || {}), librarySort: entry.sort };
    invoke("set_ui_text", { key: "librarySort", value: entry.sort }).catch((err) => errToast(err));
  }
  renderTagFilter();
  renderLibrary();
}
// Pins the whole current search: query, tag filters and sort.
export function pinCurrentSearch() {
  if (!libQuery.trim() && !libTags.size) { toast(t("pinSearchEmptyToast")); return; }
  if (!pinSearch({ query: libQuery, tags: [...libTags], sort: txt("librarySort") || "" })) {
    toast(t("pinSearchLimitToast").replace("{max}", String(PINNED_SEARCH_MAX)));
    return;
  }
  toast(t("pinSearchDoneToast"));
}

// Selected tag chips narrow the list, combined with search and the other filters: a prompt
// needs every selected chip.
export function tagMatches(p) {
  if (!tagsOn() || !libTags.size) return true;
  const own = new Set((p.tags || []).map(tagKey));
  return [...libTags].every((k) => own.has(k));
}

// "Last edited" per prompt, from prompt_versions (a version row is only written on a real
// name/text change, see update_prompt), refetched when the library opens or an edit lands
// while it is open. A prompt absent from the map has no version row and sorts to the end,
// like an unused prompt under "most used".
