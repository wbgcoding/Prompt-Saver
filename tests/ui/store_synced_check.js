// Run the main window's real sync listener against a scripted backend and grid.
// Run: node tests/ui/store_synced_check.js
const assert = require("node:assert/strict");
const vm = require("node:vm");
const { mainWindowSource } = require("../ui_sources.js");

const source = mainWindowSource();
const start = source.indexOf("  let syncedTimer = ");
const end = source.indexOf('  listen("missing-files"', start);
assert.ok(start >= 0 && end > start, "the main window sync listener is present");
const listenerSource = source.slice(start, end);

function harness({ libraryHidden = true, captureChanged = false, missing = false } = {}) {
  const calls = [];
  const prompts = Array.from({ length: 10_000 }, (_, i) => ({ id: String(i), text: "original" }));
  const tiles = ["2", "3", "4"].map((id) => ({
    dataset: { id },
    replaceWith(row) { calls.push("tile:" + row.id); },
  }));
  let handler;
  let timer;
  const libSelected = new Set();
  const sandbox = vm.createContext({
    prompts,
    libSelected,
    dropFromLibSelection: (ids) => { for (const id of ids) libSelected.delete(id); calls.push("unselect:" + ids.join(",")); },
    settings: {},
    invoke: async (cmd, { ids }) => {
      assert.equal(cmd, "get_prompts_by_ids");
      calls.push("fetch:" + ids.join(","));
      return missing ? [] : ids.map((id) => ({ id, text: "edited" }));
    },
    renderGrid: async (cached) => { calls.push(cached ? "grid:cached" : "grid:fetch"); },
    renderLibrary: () => { calls.push("library"); },
    markLibrarySearchStale: () => { calls.push("stale"); },
    gridEl: { querySelectorAll: () => tiles },
    buildTile: (row) => row,
    tileFolderList: () => [],
    hideTileTip: () => {},
    fitAllTiles: () => {},
    redrawKbFocus: () => { calls.push("ring"); },
    document: { body: { classList: { contains: () => captureChanged } } },
    flag: (key) => key === "captureTools",
    applyFlags: () => { calls.push("flags"); },
    renderExpert: () => { calls.push("expert"); },
    $: () => ({ classList: { contains: () => false } }),
    libraryEl: { classList: { contains: () => libraryHidden } },
    errToast: (error) => { throw error; },
    listen: (event, fn) => { assert.equal(event, "store-synced"); handler = fn; },
    clearTimeout: () => { timer = undefined; },
    setTimeout: (fn) => { timer = fn; },
  });
  vm.runInContext(listenerSource, sandbox);
  return {
    calls,
    prompts,
    libSelected,
    async deliver(...events) {
      for (const payload of events) handler({ payload });
      timer();
      await vm.runInContext("syncedWork", sandbox);
    },
  };
}

const finished = require("../finish_guard.js")();
(async () => {
  const delta = harness({ libraryHidden: false });
  const unchanged = delta.prompts[3];
  await delta.deliver({ full: false, ids: ["2"] }, { full: false, ids: ["2", "5"] });
  assert.deepEqual(delta.calls, ["fetch:2,5", "stale", "tile:2", "ring", "library"]);
  assert.equal(delta.prompts[2].text, "edited");
  assert.equal(delta.prompts[5].text, "edited", "off-grid prompts still update in place");
  assert.equal(delta.prompts[3], unchanged);

  const legacy = harness({ libraryHidden: false });
  await legacy.deliver({ full: false, ids: ["2"] }, undefined);
  assert.deepEqual(legacy.calls, ["grid:fetch", "library"]);

  const full = harness({ captureChanged: true });
  await full.deliver({ full: true, ids: [] }, { full: false, ids: ["2"] });
  assert.deepEqual(full.calls, ["grid:fetch", "flags", "expert"]);

  const missing = harness({ missing: true });
  await missing.deliver({ full: false, ids: ["2"] });
  assert.deepEqual(missing.calls, ["fetch:2", "grid:fetch"]);
  assert.equal(missing.prompts[2].text, "original");
  // A selected prompt the sync deleted leaves the library selection before the library redraws.
  const gone = harness({ libraryHidden: false });
  gone.libSelected.add("1").add("deleted");
  await gone.deliver({ full: true, ids: [] });
  assert.deepEqual(gone.calls, ["grid:fetch", "unselect:deleted", "library"]);
  assert.deepEqual([...gone.libSelected], ["1"]);
  finished();
  console.log("ok");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
