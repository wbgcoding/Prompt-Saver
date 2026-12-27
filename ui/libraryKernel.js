// Library kernel: the state every library part shares. Parts read these bindings and change
// them only through the setters below.

export let libQuery = ""; // prompt library search text
// A search to open the library with: its open handler resets the query after its own
// awaits, so a query set right after the click would be wiped.
export let libPresetQuery = null;
// Ids whose recognized image text matched the last query sent to search_image_text, and the
// (trimmed, lowercased) query they were fetched for. image_text never reaches the frontend,
// so this is the only trace of a hit computeLibSearchScore sees.
export let imageHitIds = new Set();
export let imageHitQuery = "";
export let libIndexRequest = null;
export let libIndexedScores = null;
// Type filters are ADDITIVE and identical in both windows: an empty set means every
// type, each chip toggles its own, and the pick is stored per window.
export const libTypes = new Set();
export let libFav = false; // prompt library "favorites only" filter
export let libShowArchive = false; // show archived prompts even while browsing (not persisted)
export const libTags = new Set(); // Selected tag filters, as lowercase tag keys
export const libDeadTags = new Set(); // selected keys a pinned search asked for that no tag has: they match nothing
export let libSelectMode = false;
export let libSelected = new Set();
export let libLastId = null;          // anchor for shift-click range select
export let libDisplayOrder = [];      // ids in current display order (for range select)
export let gridDirty = false;         // batch ops changed prompts; rebuild grid on library close

export let _libObs = null;
export let _journalObs = null;
export let _activeVidObs = null; // observer the current render attaches new videos to

export let libItems = [];   // the filtered, sorted prompts of the current render
export let libShown = 0;    // how many of them have rows

export function presetLibQuery(v) { libPresetQuery = v; }
export function assignImageHitIds(v) { imageHitIds = v; }
export function assignImageHitQuery(v) { imageHitQuery = v; }
export function assignLibIndexRequest(v) { libIndexRequest = v; }
export function assignLibIndexedScores(v) { libIndexedScores = v; }
export function assignLibFav(v) { libFav = v; }
export function assignLibShowArchive(v) { libShowArchive = v; }
export function assignLibSelectMode(v) { libSelectMode = v; }
export function assignLibLastId(v) { libLastId = v; }
export function assignLibDisplayOrder(v) { libDisplayOrder = v; }
export function assignGridDirty(v) { gridDirty = v; }
export function assignLibObs(v) { _libObs = v; }
export function assignLibItems(v) { libItems = v; }
export function assignLibShown(v) { libShown = v; }
export function assignLibQuery(v) { libQuery = v; }
export function assignJournalObs(v) { _journalObs = v; }
export function assignActiveVidObs(v) { _activeVidObs = v; }
