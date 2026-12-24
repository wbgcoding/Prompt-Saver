// Library, grid and editor behaviour around the keyboard, tags, the chain and local search
// (real extracted source of ui/*.js in node vms).
// Run:  node tests/ui/library_keyboard_check.js      Exit: 0 = clean, 1 = problems.
// UI_CHECK_DIR points it at another copy of ui/.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const UI = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const read = (rel) => fs.readFileSync(path.join(UI, rel), "utf8").replace(/\r\n/g, "\n");

// The text from `marker` to the end of the brace block that follows its parameter list.
function extractBlock(src, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find (source text changed?): ${marker}`);
  let i = src.indexOf("(", start), depth = 0;
  for (; i < src.length; i++) {
    if (src[i] === "(") depth++;
    else if (src[i] === ")" && --depth === 0) break;
  }
  for (i = src.indexOf("{", i), depth = 0; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) break;
  }
  return src.slice(start, i + 1);
}
// A top-level function of a UI file, without its export keyword.
const fn = (file, name) => {
  const src = read(file);
  const marker = [`async function ${name}(`, `function ${name}(`].find((m) => src.includes(m));
  if (!marker) throw new Error(`no function ${name} in ${file}`);
  return extractBlock(src, marker);
};
// Runs the code in a fresh context over `globals` and hands back the context.
const load = (globals, code) => {
  const sandbox = vm.createContext(globals);
  vm.runInContext(code, sandbox);
  return sandbox;
};

const problems = [];
const check = (ok, msg) => { if (!ok) problems.push(msg); };
const cases = [];
const test = (name, run) => cases.push({ name, run });
setImmediate(async () => {
  for (const c of cases) {
    try { await c.run(); } catch (e) { problems.push(`${c.name}: ${e.stack || e}`); }
  }
  if (problems.length) {
    console.error("library_keyboard_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("library_keyboard_check: ok");
});

// ---- A tag's length is counted in characters, as the backend counts it
test("tag length in characters", () => {
  const sb = load({
    modalState: { tags: [] }, TAG_MAX_LEN: 60, tagKey: (s) => s.toLowerCase(),
    allTags: () => [], renderTagChips() {},
  }, fn("tags.js", "addTagToModal"));
  const emoji = "\u{1F600}".repeat(31); // 31 characters, 62 UTF-16 units
  check(sb.addTagToModal(emoji) === true, "a tag of 31 emoji is added");
  check(sb.modalState.tags[0] === emoji, "it is stored unchanged");
  check(sb.addTagToModal("a".repeat(61)) === false, "61 characters are still refused");
});

// ---- A video tile's cached player is rebuilt when a video setting changes
test("video tile follows the video settings", () => {
  const state = { videoControls: true, videoAutoplay: false, videoMuted: true, videoLoop: false, videoVolume: 100 };
  const el = () => ({ children: [], append(...c) { this.children.push(...c); }, play: () => Promise.resolve() });
  const sb = load({
    videoCache: new Map(), settings: {}, document: { createElement: el },
    flag: (k) => state[k], optFlag: (k) => state[k], val: (k) => state[k],
    buildMediaBar: () => ({ bar: true }), mediaBarLabels: () => ({}), applyVideoPrefs() {}, invoke: async () => {},
  }, fn("tiles.js", "getVideoWrap"));
  const get = () => sb.getVideoWrap({ id: "v" }, "asset://a.mp4");
  let wrap = get();
  check(get() === wrap, "an unchanged video tile keeps its player");
  for (const key of Object.keys(state)) {
    state[key] = key === "videoVolume" ? 40 : !state[key];
    const next = get();
    check(next !== wrap, `changing ${key} rebuilds the player`);
    wrap = next;
  }
  const config = read("expertConfig.js");
  const set = (name) => config.slice(config.indexOf(`const ${name} = `)).split("]);")[0];
  for (const key of ["videoControls", "videoAutoplay", "videoMuted", "videoLoop"]) {
    check(set("TILE_DOM_FLAGS").includes(`"${key}"`), `switching ${key} redraws the grid`);
  }
  check(set("GRID_DOM_VALUES").includes('"videoVolume"'), "a changed video volume redraws the grid");
});

// ---- A rebuilt library list hands keyboard focus back to the same control
test("library rebuild keeps keyboard focus", () => {
  const document = { activeElement: null, body: {}, createDocumentFragment: () => [], createElement: () => ({ style: {} }) };
  let rows = [];
  const node = (cls) => {
    const el = { cls, classList: { contains: (c) => c === cls }, focus() { document.activeElement = el; } };
    return el;
  };
  const row = (id, icons) => {
    const r = node("lib-item");
    r.dataset = { id };
    r.icons = icons.map((c) => { const i = node(c); i.closest = () => r; return i; });
    r.closest = () => r;
    r.querySelector = (sel) => r.icons.find((i) => `.${i.cls}` === sel) || null;
    return r;
  };
  const list = {
    scrollTop: 0, contains: (el) => rows.includes(el), querySelectorAll: () => rows,
    appendChild(frag) { rows.push(...frag); },
    set innerHTML(v) { rows = []; document.activeElement = document.body; },
  };
  const box = { closest: () => ({}), classList: { toggle() {} } };
  const sb = load({
    document, prompts: ["a", "b", "c"].map((id) => ({ id })),
    $: (id) => (id === "library-list" ? list : box),
    libQuery: "", libShown: 0, libItems: [], libCtx: null, libById: new Map(), libMoreObs: null, _libObs: null,
    invalidateLibrarySearch() {}, assignLibIndexedScores() {}, t: (k) => k, archiveTagName: () => "",
    libScoreCache: new Map(), fillLibrarySort() {}, fillLibraryType() {}, syncLibraryCols() {},
    assignLibObs() {}, assignActiveVidObs() {}, makeVideoObserver: () => null, renderTagFilter() {},
    flag: () => true, tagsOn: () => false, libraryItems: () => sb.prompts.slice(), updateLibraryCount() {},
    libraryHitsPartial: () => false, layoutOf: () => ({}), activeView: () => ({ id: "v" }), foldersOfView: () => [],
    assignLibDisplayOrder() {}, assignLibItems(items) { sb.libItems = items; }, assignLibShown(n) { sb.libShown = n; },
  }, "");
  sb.appendLibRows = () => {
    rows = sb.libItems.map((p) => row(p.id, p.placed ? ["lib-delete", "lib-fav"] : ["lib-add", "lib-delete", "lib-fav"]));
    sb.libShown = rows.length;
  };
  const src = read("libraryList.js");
  const hold = src.includes("function holdRowFocus(") ? fn("libraryList.js", "holdRowFocus") : "";
  vm.runInContext(`${hold}\n${fn("libraryList.js", "renderLibrary")}`, sb);
  const at = () => {
    const r = rows.find((x) => x === document.activeElement || x.icons.includes(document.activeElement));
    return r ? `${r.dataset.id} ${document.activeElement.cls}` : "nothing";
  };
  const focusOn = (i, cls) => (cls ? rows[i].querySelector(`.${cls}`) : rows[i]).focus();
  sb.renderLibrary();
  focusOn(1, "lib-fav");
  sb.renderLibrary({ keepPlace: true });
  check(at() === "b lib-fav", `the star keeps focus over a redraw (got ${at()})`);
  focusOn(1, "lib-delete");
  sb.prompts = sb.prompts.filter((p) => p.id !== "b");
  sb.renderLibrary({ keepPlace: true });
  check(at() === "c lib-delete", `after a delete the next row takes focus (got ${at()})`);
  focusOn(1, "lib-delete");
  sb.prompts = sb.prompts.filter((p) => p.id !== "c");
  sb.renderLibrary({ keepPlace: true });
  check(at() === "a lib-delete", `deleting the last row focuses the one before (got ${at()})`);
  focusOn(0, "lib-add");
  sb.prompts[0].placed = true;
  sb.renderLibrary({ keepPlace: true });
  check(at() === "a lib-item", `a control that is gone leaves focus on its row (got ${at()})`);
  document.activeElement = document.body;
  sb.renderLibrary({ keepPlace: true });
  check(at() === "nothing", "a redraw takes no focus from elsewhere");
});
