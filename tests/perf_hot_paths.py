"""Hot-path timing: grid, library, search and expert menu at growing sizes.

Point 219 -- measured, not guessed. Boots the real UI headless (same mechanism
as tests/ui/smoke_test.py) against a stubbed backend seeded with synthetic
prompts (10% of them with a stored image), then times, from the real DOM's own
perspective (click to fully-rendered), the four hot paths: opening the library
(all rows, unfiltered), typing a search query, switching views (forces a full
grid re-render), and opening the expert menu.

Point 433 -- the 30.08. baseline only ever measured 1000 entries, which says
nothing about where it tips over. The run now repeats the four paths at 1000,
5000 and 10000 entries, each stage against its own target, and prints one
table at the end covering every stage instead of stopping at the first miss --
so a real regression at, say, 10000 is never hidden by 1000 and 5000 passing.
Set PERF_QUICK=1 to measure only the 1000-entry stage (for a fast loop while
developing; the full three-stage run is what CI/release should use).

Timing is wall clock: the page runs in real time (no virtual-time budget, under
which performance.now() stands still during synchronous script and every render
would read as a few milliseconds). The probe posts its result to a loopback
listener of the runner, which then stops the browser.

This does not hard-fail on ordinary machine-to-machine speed variance -- only
on numbers far enough past a generous target to mean an actual regression, not
noise. Load on the machine is measured, not guessed: every probe times a fixed
CPU workload in the same page (CALIBRATE_JS) before, between and after the timed
paths, and every target scales by how much slower the slowest sample ran than on
an idle machine (CALIB_REF_MS, the slowest idle sample), never below 1. A busy PC stretches the workload
and the paths alike, so a loaded run no longer reads as a regression; a real
slowdown of one path leaves the workload alone and still fails. Skips cleanly when no Chromium browser is installed, same as smoke_test.

Requires a browser found by browser_path.py (a headless shell, else an installed one).

Run:  python tests/perf_hot_paths.py [--rust-only]
Exit: 0 = all under target (or skipped), 1 = something is genuinely slow.
"""
import argparse
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
HERE = Path(__file__).parent
sys.path.insert(0, str(REPO / "tests"))
from browser_path import find_browser, headless_args  # noqa: E402

# Generous on purpose: this catches an actual O(n^2)-class regression, not
# machine-to-machine noise. A number that stays comfortably under these on a
# throwaway headless run is nowhere near what a user would call "slow".
# Targets for the 1000-entry stage; 5000 gets 3x, 10000 gets 6x (see
# STAGE_MULTIPLIER) -- a linear or n*log(n) hot path has headroom to spare at
# either multiplier, an O(n^2) one blows straight through it.
BASE_TARGETS_MS = {
    "librarySearch": 400,
    # Same budget as librarySearch above -- the overlay's prompt group reuses
    # that exact scoring pass, just capped to a handful of rows per group.
    "globalSearch": 400,
    # One keystroke with typos and fuzzy matching on: the backend index answers, the overlay
    # only merges and draws. Measured from the render call, without the typing debounce.
    "globalSearchFuzzy": 50,
    "libraryOpen": 800,
    "viewSwitch": 800,
    "expertMenuOpen": 800,
    # The grid draws at most cols x rows tiles, so a render must not grow with the library:
    # one full rebuild without the state fetch.
    "gridRender": 60,
    # Saving one edited prompt redraws that tile only: no state fetch, no grid rebuild.
    "singleEditSave": 30,
}
STAGE_MULTIPLIER = {1000: 1, 5000: 3, 10000: 6}
# Paths that do not grow with the prompt count keep their one budget at every size.
FLAT_TARGETS = {"singleEditSave", "globalSearchFuzzy", "gridRender", "tagList", "folderOpen", "libraryPage", "coldStart"}
# Stages added with the 100,000-prompt bench (every size measures them, flat budgets).
BASE_TARGETS_MS.update({
    # Seeded state to the first drawn tile (the stub answers get_state at once; the backend
    # side of the start is measured by the ignored Rust bench).
    "coldStart": 3000,
    "tagList": 100,
    "folderOpen": 100,
    # One page of library rows appended while scrolling.
    "libraryPage": 200,
    # A full store-synced refresh: debounce, state fetch and grid rebuild.
    "storeSynced": 800,
})
# The 100,000-prompt run (`--n 100000`): the plan's budgets, flat. The typing stages include the
# 120 ms typing debounce that the page waits out before it searches, so they carry it on top of
# the 50 ms a keystroke may cost. A single main-thread task may not pass LONG_TASK_BUDGET_MS.
BIG_N = 10001
SEARCH_DEBOUNCE_MS = 120
BIG_TARGETS_MS = {
    "coldStart": 3000,
    "ipcParse": 1500,
    "gridRender": 50,
    "libraryOpen": 300,
    "librarySearch": 50 + SEARCH_DEBOUNCE_MS,
    "globalSearch": 50 + SEARCH_DEBOUNCE_MS,
    "globalSearchFuzzy": 50,
    "viewSwitch": 300,
    "singleEditSave": 30,
    "storeSynced": 500 + SEARCH_DEBOUNCE_MS,
    "tagList": 50,
    "folderOpen": 50,
    "libraryPage": 50,
    "expertMenuOpen": 300,
}
LONG_TASK_BUDGET_MS = 50
# A one-letter query matching every prompt: the index answers a page, the list and the overlay draw
# from it, typing debounce included. The stubbed answer is paged like the command's.
BIG_TARGETS_MS.update({"librarySearchLetter": 50 + SEARCH_DEBOUNCE_MS, "globalSearchLetter": 50 + SEARCH_DEBOUNCE_MS})
BASE_TARGETS_MS.update({"librarySearchLetter": 400, "globalSearchLetter": 400})
FLAT_TARGETS.update({"librarySearchLetter", "globalSearchLetter"})
LONG_TASK_STAGES = ("libraryOpen", "librarySearch", "globalSearch", "globalSearchFuzzy", "viewSwitch",
                    "gridRender", "singleEditSave", "storeSynced", "libraryScroll", "folderOpen", "tagList")
LONG_TASK_STAGES += ("librarySearchLetter", "libraryLetterScroll", "globalSearchLetter")

# A fixed CPU workload (string build + sort + detached DOM) timed in the page itself.
# CALIB_REF_MS is the slowest sample seen on an idle machine; the ratio of a sample to it is how much
# slower this run's CPU currently is.
CALIB_REF_MS = 20.0
CALIBRATE_JS = """
  const calibrate = () => {
    const t = performance.now();
    const a = [];
    for (let i = 0; i < 60000; i++) a.push("k" + ((i * 7919) % 10007));
    a.sort();
    const d = document.createElement("div");
    for (let i = 0; i < 400; i++) {
      const s = document.createElement("span");
      s.textContent = a[i * 7];
      d.appendChild(s);
    }
    d.querySelectorAll("span");
    return performance.now() - t;
  };
  calibrate();
  calibrate();
"""
CALIBRATE_TOKEN = "__CALIBRATE__"
PERF_SIZES = [1000] if os.environ.get("PERF_QUICK") else [1000, 5000, 10000]
BIG_SIZE_NOTE = "100000-prompt run: python tests/perf_hot_paths.py --n 100000"

# The video editor opens a full 10-minute 1080p30 recording (filmstrip
# populated, both waveforms drawn) in well under 3s. Unrelated to prompt
# count, so it is measured once, not per stage.
VIDEO_TARGET_MS = 3000
RUST_SEARCH_TARGET_MS = 20

# Appended after tauri_stub.js's own script tag -- overrides its 12-prompt
# fixture with N synthetic prompts (10% carrying an image) across two views,
# and turns multiView on so the view tabs used for the grid-switch timing exist.
def perf_seed(n):
    with_images = max(1, n // 10)
    grid_cells = min(150, n)
    return """
<script>
(function () {
  const N = %d;
  const WITH_IMAGES = %d;
  const GRID_CELLS = %d;
  const PROMPTS = Array.from({ length: N }, (_, i) => ({
    id: "perf" + i,
    name: "Prompt " + (i + 1),
    text: "Sample body number " + (i + 1) + ". Rewrite this so it reads clearly. ".repeat(4),
    color: ["", "#3b82f6", "#ef4444", "#10b981", "#f59e0b"][i %% 5],
    favorite: i %% 25 === 0,
    tags: i %% 3 === 0 ? ["Work"] : i %% 3 === 1 ? ["Draft"] : [],
    notes: "",
    hotkey: "",
    file_path: "",
    variants: [],
    rotate_mode: "",
    has_image: i < WITH_IMAGES,
    image_rev: i < WITH_IMAGES ? 1 : 0,
    show_image: i < WITH_IMAGES,
  }));
  const LAYOUT_HOME = {};
  // Only the first GRID_CELLS cells of a 10x15 grid are placed -- the rest
  // live in the library only, same as a real library that outgrew its grid. The last cell holds
  // a folder whose members sit at the far end of the library (the worst case for a member lookup).
  PROMPTS.slice(0, GRID_CELLS - 1).forEach((p, i) => { LAYOUT_HOME[p.id] = [i %% 10, Math.floor(i / 10)]; });
  const LOWER = PROMPTS.map((p) => p.text.toLowerCase());

  SETTINGS.views = [
    { id: "home", name: "Home", cols: 10, rows: 15, layouts: { "10x15": LAYOUT_HOME }, color: "", members: PROMPTS.map((p) => p.id) },
    { id: "work", name: "Work", cols: 10, rows: 15, layouts: {}, color: "", members: [] },
  ];
  SETTINGS.active_view = "home";
  SETTINGS.ui_flags.multiView = true;
  SETTINGS.ui_flags.folders = true;
  SETTINGS.tile_folders = [{ id: "pf1", name: "Bench folder", color: "", view_id: "home", cell: [(GRID_CELLS - 1) %% 10, Math.floor((GRID_CELLS - 1) / 10)],
    members: PROMPTS.slice(-12).map((p) => p.id) }];

  RESULTS.get_state = () => ({ prompts: PROMPTS, settings: JSON.parse(JSON.stringify(SETTINGS)) });
  // Stands in for the backend index; a few known typos are mended to give the fuzzy tier hits.
  // Answers like the command: { hits, total, wanted }; `limit` and `offset` page the ranked hits (here
  // in prompt order, every hit scoring alike) and `want` names ids whose hits come back whatever the page.
  RESULTS.search_prompts = ({ query, limit, offset, want }) => {
    const q = query.toLowerCase();
    const fixed = q.replace("sampel", "sample").replace("bodey", "body").replace("numbr", "number");
    const fuzzy = fixed !== q;
    const from = offset || 0;
    const to = limit == null ? Infinity : from + limit;
    const wanted = new Set(want || []);
    const hits = [], extra = [];
    let total = 0;
    for (let i = 0; i < PROMPTS.length; i++) {
      if (!LOWER[i].includes(fixed)) continue;
      const hit = () => ({ id: PROMPTS[i].id, score: fuzzy ? 80 : 120, fuzzy, entryIndex: 0, field: "text" });
      if (total >= from && total < to) hits.push(hit());
      if (wanted.size && wanted.has(PROMPTS[i].id)) extra.push(hit());
      total++;
    }
    return { hits, total, wanted: extra };
  };
  window.__PERF_PROMPTS__ = PROMPTS;
  window.__PERF_SEEDED__ = performance.now();
  RESULTS.update_prompt = (a) => {
    const p = PROMPTS.find((x) => x.id === (a && a.id));
    if (!p) return null;
    if (a.name !== undefined) p.name = a.name;
    return p;
  };
  RESULTS.set_active_view = (a) => {
    if (SETTINGS.views.some((v) => v.id === (a && a.id))) SETTINGS.active_view = a.id;
    return JSON.parse(JSON.stringify(SETTINGS));
  };
})();
</script>
""" % (n, with_images, grid_cells)


PROBE = """
<script>
(async () => {
  const out = { timings: {}, errors: [], counts: {}, calib: [], longTasks: {}, ipcMB: 0 };
  window.addEventListener("error", (e) => out.errors.push(String(e.message)));
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const waitFor = async (check, timeoutMs) => {
    const start = performance.now();
    while (performance.now() - start < timeoutMs) {
      if (check()) return true;
      await sleep(10);
    }
    return false;
  };
  // Long tasks (main-thread tasks over 50 ms), attributed to the stage that was running when the
  // task began; the page reports the longest per stage.
  const marks = [[0, "boot"]];
  const stage = (name) => marks.push([performance.now(), name]);
  const longTaskLog = [];
  let longObs = null;
  try {
    longObs = new PerformanceObserver((list) => longTaskLog.push(...list.getEntries().map((e) => [e.startTime, e.duration])));
    longObs.observe({ type: "longtask", buffered: true });
  } catch {}
__CALIBRATE__
  const rowCount = () => document.querySelectorAll("#library-list .lib-item").length;
  // The library draws its rows a page at a time, so "fully rendered" means the first page
  // (or every row of a smaller store); the header count says how many rows match.
  const firstPage = Math.min(Math.floor(window.__PERF_N * 0.9), 100);
  const countText = () => document.getElementById("library-count").textContent;

  await waitFor(() => document.querySelectorAll(".tile").length > 0, 20000);
  // Seeded state to the first drawn tile; the poll above ticks every 10 ms.
  out.timings.coldStart = performance.now() - (window.__PERF_SEEDED__ || 0);
  await sleep(300);
  for (let i = 0; i < 3; i++) { out.calib.push(calibrate()); await sleep(20); }

  // 0) What one full state answer costs the window to read: the same prompts as one JSON text of
  // the slim shape the backend sends (bodies lengthened to a typical 800 characters), parsed.
  stage("ipcParse");
  if (window.__PERF_N >= 10000) {
    const wire = JSON.stringify(window.__PERF_PROMPTS__.map((p) => ({ ...p, text: p.text.repeat(3) })));
    out.ipcMB = wire.length / 1048576;
    const runs = [];
    for (let i = 0; i < 3; i++) {
      const s0 = performance.now();
      const parsed = JSON.parse(wire);
      runs.push(performance.now() - s0);
      if (parsed.length !== window.__PERF_N) out.errors.push("ipc payload lost rows");
    }
    out.timings.ipcParse = Math.min(...runs);
    await sleep(100);
  }
  stage("libraryOpen");

  // 1) Library open -- all N unfiltered rows.
  let t0 = performance.now();
  document.getElementById("library-btn").click();
  await waitFor(() => rowCount() >= firstPage, 20000);
  out.timings.libraryOpen = performance.now() - t0;
  out.counts.libraryOpen = rowCount();
  out.calib.push(calibrate());

  // 1b) Scrolling the library: ten more pages, one after the other.
  stage("libraryScroll");
  {
    const list = document.getElementById("library-list");
    const pages = [];
    for (let i = 0; i < 10; i++) {
      const before = rowCount();
      const s0 = performance.now();
      list.scrollTop = list.scrollHeight;
      if (!(await waitFor(() => rowCount() > before, 5000))) break;
      pages.push(performance.now() - s0);
    }
    if (pages.length) out.timings.libraryPage = Math.max(...pages);
    list.scrollTop = 0;
    await sleep(100);
  }
  stage("librarySearch");

  // 2) Search filter, library already open.
  const q = document.getElementById("library-q");
  const nativeSetter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set;
  const countAll = countText();
  t0 = performance.now();
  nativeSetter.call(q, "Sample body number 5");
  q.dispatchEvent(new Event("input", { bubbles: true }));
  await waitFor(() => countText() !== countAll && rowCount() > 0, 15000);
  out.timings.librarySearch = performance.now() - t0;
  out.counts.librarySearch = rowCount();
  out.calib.push(calibrate());
  nativeSetter.call(q, "");
  q.dispatchEvent(new Event("input", { bubbles: true }));
  await waitFor(() => countText() === countAll && rowCount() >= firstPage, 20000);

  // 2a) A one-letter query that matches every prompt: the first page of hits draws, and scrolling to the
  // end of the rows loads further hits from the index.
  stage("librarySearchLetter");
  t0 = performance.now();
  nativeSetter.call(q, "e");
  q.dispatchEvent(new Event("input", { bubbles: true }));
  await waitFor(() => document.querySelector("#library-list mark.lib-hit") !== null && rowCount() > 0, 15000);
  out.timings.librarySearchLetter = performance.now() - t0;
  out.counts.librarySearchLetter = rowCount();
  out.calib.push(calibrate());
  stage("libraryLetterScroll");
  if (window.__PERF_N >= 1000) {
    const letterList = document.getElementById("library-list");
    let reached = rowCount();
    for (let i = 0; i < 12 && reached < 340; i++) {
      const before = rowCount();
      letterList.scrollTop = letterList.scrollHeight;
      if (!(await waitFor(() => rowCount() > before, 5000))) break;
      reached = rowCount();
    }
    out.counts.libraryLetterRows = reached;
    if (reached < 340) out.errors.push("scrolling a one-letter result loaded no further hits (" + reached + " rows)");
    letterList.scrollTop = 0;
  }
  nativeSetter.call(q, "");
  q.dispatchEvent(new Event("input", { bubbles: true }));
  await waitFor(() => countText() === countAll && rowCount() >= firstPage, 20000);

  document.getElementById("library-close").click();
  await sleep(150);
  stage("globalSearch");

  // 2c) Search everything, opened over N prompts -- typing a query and having
  // the overlay's own prompt group settle, same target budget as the library
  // search above (it reuses the very same scoring pass, just over a smaller
  // per-group cap).
  document.getElementById("global-search-btn").click();
  await sleep(50);
  const gsInput = document.getElementById("gs-input");
  const gsRowCount = () => document.querySelectorAll("#gs-results .gs-row").length;
  t0 = performance.now();
  nativeSetter.call(gsInput, "Sample body number 5");
  gsInput.dispatchEvent(new Event("input", { bubbles: true }));
  await waitFor(() => gsRowCount() > 0, 15000);
  out.timings.globalSearch = performance.now() - t0;
  out.counts.globalSearch = gsRowCount();
  out.calib.push(calibrate());

  // 2c2) A two-letter query matching every prompt: the overlay draws its first page and says how many
  // more there are.
  stage("globalSearchLetter");
  t0 = performance.now();
  nativeSetter.call(gsInput, "re");
  gsInput.dispatchEvent(new Event("input", { bubbles: true }));
  // The row of the previous query stays until the new answer redraws, so wait for the new count.
  const gsMoreNamed = () => ((document.querySelector("#gs-results .gs-more-row") || {}).textContent || "")
    .includes(String(window.__PERF_N - 8));
  await waitFor(gsMoreNamed, 15000);
  out.timings.globalSearchLetter = performance.now() - t0;
  out.counts.globalSearchLetter = gsRowCount();
  const gsMoreText = (document.querySelector("#gs-results .gs-more-row") || {}).textContent || "";
  if (!gsMoreText.includes(String(window.__PERF_N - 8))) {
    out.errors.push("the overlay's more row does not name the whole count: " + gsMoreText);
  }
  out.calib.push(calibrate());

  // 2d) The same overlay with a typo query and fuzzy matching on: one keystroke from the
  // render call to the drawn rows, the debounce excluded.
  stage("globalSearchFuzzy");
  {
    const gs = await import("./globalSearch.js");
    nativeSetter.call(gsInput, "Sampel bodey numbr 5");
    gsInput.dispatchEvent(new Event("input", { bubbles: true }));
    gs.gsRenderDebounced.cancel();
    const before = document.querySelector("#gs-results .gs-row");
    t0 = performance.now();
    gs.gsRender();
    await waitFor(() => document.querySelector("#gs-results .gs-row") !== before && gsRowCount() > 0, 15000);
    out.timings.globalSearchFuzzy = performance.now() - t0;
    out.counts.globalSearchFuzzy = gsRowCount();
    out.calib.push(calibrate());
  }
  document.getElementById("gs-close").click();
  await sleep(100);
  stage("viewSwitch");

  // 3) Grid re-render via a view switch (N-prompt store, up to 150-tile grid).
  t0 = performance.now();
  const workTab = document.querySelector('.view-btn[data-view-id="work"]');
  workTab.click();
  await waitFor(() => document.querySelector('.view-btn[data-view-id="work"]').classList.contains("active"), 15000);
  await sleep(50); // renderGrid's own async tail (image lookups etc.)
  out.timings.viewSwitch = performance.now() - t0;
  out.calib.push(calibrate());
  const homeTab = document.querySelector('.view-btn[data-view-id="home"]');
  homeTab.click();
  await waitFor(() => homeTab.classList.contains("active"), 15000);

  stage("gridRender");
  // 3a) The grid alone: a full rebuild without the state fetch costs the same at every library
  // size, and the layout rules hold (a prompt gone from the library, a cell outside the grid
  // and a taken cell lose their entry; the first prompt keeps a contested cell).
  {
    const views = await import("./views.js");
    const core = await import("./core.js");
    const placed = Math.min(150, window.__PERF_N);
    const gridTiles = () => document.querySelectorAll("#grid .tile").length;
    const runs = [];
    for (let i = 0; i < 5; i++) {
      const s = performance.now();
      await views.renderGrid(true);
      runs.push(performance.now() - s);
      await sleep(20);
    }
    out.timings.gridRender = Math.min(...runs);
    out.counts.gridRender = gridTiles();
    if (gridTiles() !== placed) out.errors.push("grid draws " + gridTiles() + " tiles, expected " + placed);
    const [a, b, c] = core.prompts.slice(0, 3).map((p) => p.id);
    const probeView = { id: "probe", cols: 3, rows: 2, layouts: { "3x2": { [a]: [0, 0], [b]: [0, 0], [c]: [5, 5], ghost: [1, 1] } } };
    const changed = views.normalizeLayout(probeView);
    const kept = Object.keys(probeView.layouts["3x2"]);
    if (!changed || kept.length !== 1 || kept[0] !== a) out.errors.push("normalizeLayout kept " + JSON.stringify(kept));
    if (views.normalizeLayout(probeView)) out.errors.push("normalizeLayout changed an already clean layout");
    out.calib.push(calibrate());
  }

  // 3c) Opening a folder tile whose members sit at the far end of the library, and the tag list.
  stage("folderOpen");
  {
    const folder = document.querySelector("#grid .folder-tile");
    if (folder) {
      const gf = await import("./gridFolders.js");
      const f = gf.folderById("pf1");
      const s0 = performance.now();
      gf.openTileFolderPop(f, folder);
      out.timings.folderOpen = performance.now() - s0;
      const shown = gf.tileFolderPop.querySelectorAll(".tile-folder-grid > *").length;
      if (shown !== 12) out.errors.push("the folder popover drew " + shown + " of 12 members");
      gf.closeTileFolderPop();
      await sleep(100);
    } else out.errors.push("the bench folder tile is not drawn");
  }
  stage("tagList");
  {
    const tags = await import("./tags.js");
    const runs = [];
    for (let i = 0; i < 5; i++) {
      const s0 = performance.now();
      tags.allTags();
      runs.push(performance.now() - s0);
    }
    out.timings.tagList = Math.min(...runs);
  }

  // 3d) A store-synced event asking for a full refresh (the backend changed the library): the
  // debounce, the state fetch and the grid rebuild, up to the first tile of the new render.
  stage("storeSynced");
  {
    const before = document.querySelector("#grid .tile");
    const fetches = () => (window.__SMOKE_CALLS__ || []).filter((c) => c === "get_state").length;
    const f0 = fetches();
    const s0 = performance.now();
    window.__FIRE__("store-synced", { ids: [], full: true });
    await waitFor(() => fetches() > f0 && document.querySelector("#grid .tile") !== before, 15000);
    out.timings.storeSynced = performance.now() - s0;
    await sleep(100);
  }
  stage("singleEditSave");

  // 3b) One edit saved from the editor: the grid shows the new name on that tile alone, without
  // asking the backend for the whole state again. The median of three: one stray pause of the
  // machine is as long as the whole save.
  {
    const ed = await import("./editorSession.js");
    const target = document.querySelector("#grid .tile").dataset.id;
    const tileText = () => document.querySelector('#grid .tile[data-id="' + target + '"]').textContent;
    const hidden = () => document.getElementById("modal").classList.contains("hidden");
    const fetchesBefore = (window.__SMOKE_CALLS__ || []).filter((c) => c === "get_state").length;
    const saves = [];
    for (const name of ["Edited once", "Edited twice", "Edited again"]) {
      await ed.editPrompt(target);
      await waitFor(() => !hidden(), 5000);
      document.getElementById("modal-name").value = name;
      t0 = performance.now();
      document.getElementById("modal-confirm").click();
      await waitFor(() => tileText().includes(name), 15000);
      saves.push(performance.now() - t0);
      await waitFor(hidden, 5000);
      await sleep(300);
    }
    out.timings.singleEditSave = saves.sort((a, b) => a - b)[1];
    out.counts.singleEditSave = (window.__SMOKE_CALLS__ || []).filter((c) => c === "get_state").length - fetchesBefore;
    if (out.counts.singleEditSave !== 0) out.errors.push("an edit save fetched the state " + out.counts.singleEditSave + " time(s)");
    out.calib.push(calibrate());
  }

  // 4) Expert menu open.
  stage("expertMenuOpen");
  t0 = performance.now();
  document.getElementById("gear").click();
  await sleep(50);
  document.getElementById("expert-open").click();
  await waitFor(() => document.getElementById("expert-flags").children.length > 0, 15000);
  out.timings.expertMenuOpen = performance.now() - t0;
  for (let i = 0; i < 3; i++) { out.calib.push(calibrate()); await sleep(20); }

  await sleep(200);
  stage("end");
  const log = longTaskLog.concat((longObs ? longObs.takeRecords() : []).map((e) => [e.startTime, e.duration]));
  for (const [start, dur] of log) {
    let name = "boot";
    for (const [at, n] of marks) if (at <= start) name = n;
    out.longTasks[name] = Math.max(out.longTasks[name] || 0, dur);
  }
  fetch("http://127.0.0.1:__PERF_PORT__/", { method: "POST", mode: "no-cors", body: JSON.stringify(out) });
})();
</script>
"""

# Video editor: no seed override needed here -- tauri_stub.js's own
# probe_recording/generate_filmstrip/generate_waveform_peaks fixtures already
# model a 10-minute 1080p30 recording (600000 ms, 1920x1080, system + mic audio),
# which is exactly the non-degenerate case this timing wants. The window pulls
# its source on boot (video_editor_source), so the timer just has to start
# essentially at navigation and wait for the populated result -- same "click (or
# here, boot) to fully-rendered" contract the four cases above use.
VIDEO_PROBE = """
<script>
(async () => {
  const out = { timings: {}, errors: [], counts: {}, calib: [] };
  window.addEventListener("error", (e) => out.errors.push(String(e.message)));
  window.addEventListener("unhandledrejection", (e) =>
    out.errors.push(String((e.reason && e.reason.message) || e.reason)));
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const waitFor = async (check, timeoutMs) => {
    const start = performance.now();
    while (performance.now() - start < timeoutMs) {
      if (check()) return true;
      await sleep(10);
    }
    return false;
  };
__CALIBRATE__
  // Both waveform canvases carry a hardcoded placeholder width of 10 in the
  // markup, so "still 10" is what an un-rendered waveform looks like.
  const ready = () =>
    document.getElementById("ve-stage-msg").classList.contains("hidden") &&
    document.querySelectorAll("#ve-filmstrip .ve-thumb").length > 0 &&
    document.getElementById("ve-wave-sys").width > 10 &&
    document.getElementById("ve-wave-mic").width > 10;

  const t0 = performance.now();
  await waitFor(ready, 15000);
  out.timings.videoEditorOpen10Min1080p30 = performance.now() - t0;
  out.counts.videoEditorOpen10Min1080p30 = document.querySelectorAll("#ve-filmstrip .ve-thumb").length;
  for (let i = 0; i < 3; i++) { out.calib.push(calibrate()); await sleep(20); }

  fetch("http://127.0.0.1:__PERF_PORT__/", { method: "POST", mode: "no-cors", body: JSON.stringify(out) });
})();
</script>
"""


PROBE = PROBE.replace(CALIBRATE_TOKEN, CALIBRATE_JS)
VIDEO_PROBE = VIDEO_PROBE.replace(CALIBRATE_TOKEN, CALIBRATE_JS)

RESULT_PORT_TOKEN = "__PERF_PORT__"


def run_browser(browser, profile, page, size, limit_s):
    """Load `page` in real time and return the JSON its probe posts back, or None.

    A loopback listener receives the probe's result (the console of a headless
    browser is not readable from outside); `limit_s` is a real-time cap.
    """
    got = []
    done = threading.Event()

    class Sink(BaseHTTPRequestHandler):
        def do_POST(self):
            body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
            got.append(body.decode("utf-8", "replace"))
            self.send_response(204)
            self.send_header("Access-Control-Allow-Origin", "*")
            self.end_headers()
            done.set()

        def do_OPTIONS(self):
            self.send_response(204)
            self.send_header("Access-Control-Allow-Origin", "*")
            self.send_header("Access-Control-Allow-Headers", "*")
            self.end_headers()

        def log_message(self, *a):
            pass

    srv = HTTPServer(("127.0.0.1", 0), Sink)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    text = page.read_text(encoding="utf-8").replace(RESULT_PORT_TOKEN, str(srv.server_port))
    page.write_text(text, encoding="utf-8")
    proc = subprocess.Popen(
        [browser, *headless_args(browser), "--disable-gpu", "--no-first-run",
         f"--user-data-dir={profile}", "--allow-file-access-from-files",
         f"--window-size={size}", "--disable-background-timer-throttling",
         "--disable-renderer-backgrounding", page.as_uri()],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        done.wait(limit_s)
    finally:
        proc.kill()
        proc.wait()
        srv.shutdown()
        srv.server_close()
    return json.loads(got[0]) if got else None


def stage_targets(n):
    """The target in ms of every path at n prompts, for an idle machine."""
    if n >= BIG_N:
        return dict(BIG_TARGETS_MS)
    mult = STAGE_MULTIPLIER.get(n, 1)
    return {k: t * (1 if k in FLAT_TARGETS else mult) for k, t in BASE_TARGETS_MS.items()}


# Another program taking the machine for a moment hits one stage and not the calibration around it.
# A size with a path over its target is measured again, and each path keeps its best time: what the
# app itself made slow stays slow in every run.
STAGE_RUNS = 3


def run_stage(browser, tmp_root, n):
    best = None
    targets = stage_targets(n)
    for attempt in range(STAGE_RUNS):
        r = run_stage_once(browser, tmp_root / f"n{n}-{attempt}", n)
        if r is None:
            continue
        if best is None:
            best = r
        else:
            for name, ms in r["timings"].items():
                best["timings"][name] = min(ms, best["timings"].get(name, ms))
            best["errors"].extend(r["errors"])
            for name, ms in r.get("longTasks", {}).items():
                best["longTasks"][name] = min(ms, best["longTasks"].get(name, ms))
        factor = load_factor(best.get("calib", []))
        slow = [k for k, t in targets.items() if best["timings"].get(k, 0) > t * factor]
        if n >= BIG_N and max((v for k, v in best["longTasks"].items() if k in LONG_TASK_STAGES), default=0) > LONG_TASK_BUDGET_MS * factor:
            slow.append("maxLongTask")
        if not slow:
            break
        print(f"n={n}: run {attempt + 1} over target: {', '.join(slow)}")
    return best


def run_stage_once(browser, tmp, n):
    shutil.copytree(REPO / "ui", tmp / "ui")
    shutil.copy(HERE / "ui" / "tauri_stub.js", tmp / "ui" / "tauri_stub.js")
    page = tmp / "ui" / "index.html"
    html = page.read_text(encoding="utf-8")
    html = html.replace(
        "<script",
        '<script src="tauri_stub.js"></script>\n'
        + perf_seed(n)
        + f"\n<script>window.__PERF_N = {n};</script>\n<script",
        1,
    )
    html = html.replace("</body>", PROBE + "</body>")
    page.write_text(html, encoding="utf-8")

    return run_browser(browser, tmp / "profile", page, "1280,900", 120 + n // 20)


def run_rust_search():
    name = "indexedLibrarySearch"
    try:
        result = subprocess.run(
            ["cargo", "test", "--offline", "--jobs", str(max(1, (os.cpu_count() or 2) // 2)),
             "--lib", "indexed_search_10k_under_20_ms",
             "--", "--ignored", "--nocapture"],
            cwd=REPO / "src-tauri", capture_output=True, text=True, encoding="utf-8",
            errors="replace", timeout=900,
        )
    except (OSError, subprocess.TimeoutExpired) as err:
        return ("10000", name, None, RUST_SEARCH_TARGET_MS, str(err))
    match = re.search(r"^RUST_SEARCH_MS=([\d.]+)$", result.stdout, re.MULTILINE)
    if result.returncode or not match:
        print(result.stdout + result.stderr)
        return ("10000", name, None, RUST_SEARCH_TARGET_MS, "Rust search timing test failed")
    return ("10000", name, float(match[1]), RUST_SEARCH_TARGET_MS, None)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-only", action="store_true")
    parser.add_argument("--n", type=int, default=0,
                        help="measure this one library size (e.g. 100000) instead of the default sizes")
    args = parser.parse_args()
    sizes = [args.n] if args.n else PERF_SIZES
    rows = [run_rust_search()] if not args.n else []
    all_errors = []
    calib = []
    if args.rust_only:
        return report(rows, all_errors, calib)
    browser = find_browser()
    if not browser:
        missing_on_ci = bool(os.environ.get("CI"))
        print("FAIL: no Chromium browser found on a CI runner" if missing_on_ci
              else "SKIP: no Chromium browser found for UI timings")
        return report(rows, all_errors, calib) or int(missing_on_ci)

    tmp_root = Path(tempfile.mkdtemp(prefix="ps-perf-"))
    try:
        for n in sizes:
            r = run_stage(browser, tmp_root, n)
            if r is None:
                rows.append((str(n), None, None, None, "the UI produced no perf result"))
                continue
            calib.extend(r.get("calib", []))
            for e in r["errors"]:
                all_errors.append(f"n={n}: {e}")
            big = n >= BIG_N
            for name, target in stage_targets(n).items():
                ms = r["timings"].get(name)
                if ms is None and name == "ipcParse":
                    continue  # only measured from 10,000 prompts up
                rows.append((str(n), name, ms, target, None))
            longest = {k: v for k, v in r.get("longTasks", {}).items() if k in LONG_TASK_STAGES}
            if big:
                # Only the 100,000 run holds the single-task budget; the smaller sizes just list them.
                rows.append((str(n), "maxLongTask", max(longest.values(), default=0.0), LONG_TASK_BUDGET_MS, None))
            print(f"n={n}: longest task per stage (ms): " + ", ".join(f"{k}={v:.0f}" for k, v in sorted(r.get("longTasks", {}).items()))
                  + (f"; state payload {r.get('ipcMB', 0):.0f} MB" if r.get("ipcMB") else ""))

        if args.n:
            return report(rows, all_errors, calib)
        # Video editor: independent of prompt count, measured once regardless
        # of PERF_SIZES.
        video_tmp = tmp_root / "video"
        shutil.copytree(REPO / "ui", video_tmp / "ui")
        shutil.copy(HERE / "ui" / "tauri_stub.js", video_tmp / "ui" / "tauri_stub.js")
        video_page = video_tmp / "ui" / "video.html"
        video_html = video_page.read_text(encoding="utf-8")
        video_html = video_html.replace(
            "<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        video_html = video_html.replace("</body>", VIDEO_PROBE + "</body>")
        video_page.write_text(video_html, encoding="utf-8")

        r_video = run_browser(browser, video_tmp / "profile-video", video_page, "1100,720", 60)
        if r_video is None:
            rows.append(("-", "videoEditorOpen10Min1080p30", None, VIDEO_TARGET_MS,
                         "the video editor produced no perf result"))
        else:
            calib.extend(r_video.get("calib", []))
            all_errors.extend(f"video: {e}" for e in r_video["errors"])
            ms = r_video["timings"].get("videoEditorOpen10Min1080p30")
            rows.append(("-", "videoEditorOpen10Min1080p30", ms, VIDEO_TARGET_MS, None))
    finally:
        shutil.rmtree(tmp_root, ignore_errors=True)
    return report(rows, all_errors, calib)


# Beyond this the scaled targets say nothing about the app any more.
MAX_LOAD_FACTOR = 5.0


def load_factor(calib):
    """How much slower the calibration ran than on an idle machine (>= 1): the median sample, so a
    single stall does not loosen every target."""
    return max(1.0, statistics.median(calib) / CALIB_REF_MS) if calib else 1.0


def report(rows, all_errors, calib):
    for e in all_errors:
        print(f"FAIL JS error: {e}")

    failed = len(all_errors)
    factor = load_factor(calib)
    if factor > MAX_LOAD_FACTOR:
        print(f"FAIL: the machine is too busy to time anything (x{factor:.1f}), repeat on a quieter one")
        failed += 1
    if calib:
        print(f"machine load factor x{factor:.2f} (calibration {min(calib):.1f}-{max(calib):.1f} ms "
              f"against {CALIB_REF_MS} ms idle); every target below is scaled by it")
    print(f"{'size':>6}  {'path':<20} {'ms':>8}  target")
    for size, name, ms, target, err in rows:
        if target is not None:
            target = target * factor
        if err is not None:
            print(f"{size:>6}  {name or '':<20} FAIL: {err}")
            failed += 1
            continue
        if ms is None:
            print(f"{size:>6}  {name:<20} FAIL: no timing recorded")
            failed += 1
            continue
        status = "ok" if ms <= target else "SLOW"
        precision = 2 if name == "indexedLibrarySearch" else 0
        print(f"{size:>6}  {name:<20} {ms:>8.{precision}f}  <= {target:.0f} ms  {status}")
        if ms > target:
            failed += 1

    print("PASS" if not failed else f"FAIL: {failed} hot path(s) over target")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
