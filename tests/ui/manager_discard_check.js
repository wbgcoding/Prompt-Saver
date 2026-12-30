// Media manager (ui/manager.js): the undo of a partial discard restores only the files that
// really moved, and a double click on a per-row restore sends one call. A stale format filter
// falls back, actions reach the hidden selection, a custom accent derives its shades. Runs the real
// extracted source in a node vm with a fake backend and a toast spy.
// Run:  node tests/ui/manager_discard_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const dir = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const src = fs.readFileSync(path.join(dir, "manager.js"), "utf8").replace(/\r\n/g, "\n");

function extractBlock(marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find ${marker} (source text changed?)`);
  const braceStart = src.indexOf("{", start);
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces extracting ${marker}`);
}

const problems = [];
const check = (label, actual, expected) => {
  const a = JSON.stringify(actual), e = JSON.stringify(expected);
  if (a !== e) problems.push(`${label}: got ${a}, expected ${e}`);
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// Module-level state the extracted functions read, declared the way manager.js does.
const prefix = `
let files = [{ name: "a" }, { name: "b" }];
const byName = (name) => files.find((f) => f.name === name);
const discarding = new Set();
const restoring = new Set();
const selected = new Set();
let kind = "video";
const UNDO_TOAST_MS = 5000;
const fill = (k, v) => (v && v.names ? k + ":" + v.names : k);
const t = (k) => k;
`;

function makeSandbox(invokeFn) {
  const sb = {
    toasts: [], calls: [],
    toast(msg, action) { sb.toasts.push({ msg, action }); }, failToast(msg) { sb.toasts.push({ msg }); },
    errToast() {},
    invoke: (cmd, args) => { sb.calls.push([cmd, args]); return invokeFn(cmd, args, sb); },
    loadList: async () => { vm.runInContext('files = [{ name: "b" }];', sb); return true; },
  };
  vm.createContext(sb);
  vm.runInContext(prefix + extractBlock("async function restoreNames(entries, announce) {")
    + extractBlock("async function usedFilesMayGo(asked, names) {")
    + extractBlock("async function discardNames(names) {"), sb);
  return sb;
}
const restoredNames = (sb) => sb.calls.filter((c) => c[0] === "media_restore").map((c) => c[1].name);
const msgs = (sb) => sb.toasts.map((x) => x.msg);

const finished = require("../finish_guard.js")();
(async () => {
  // A partial discard: "a" moved, "b" stayed (locked). The undo must ask for "a" only.
  {
    const sb = makeSandbox(async (cmd, args) => {
      if (cmd === "media_discard") return [[{ name: "a", held: "a" }], 24];
      if (cmd === "media_restore") return args.name === "a";
      throw new Error("unexpected " + cmd);
    });
    await sb.discardNames(["a", "b"]);
    // One toast element: only the last message is read, so it has to carry both.
    const shown = sb.toasts.at(-1);
    check("partial discard: failure notice stays beside the undo", [shown.msg.includes("mmDeleteFailedN"), !!shown.action], [true, true]);
    const undo = sb.toasts.find((x) => x.action);
    check("partial discard: undo notice offered", !!undo, true);
    sb.toasts.length = 0;
    if (undo) await undo.action.onClick();
    check("partial undo: only the moved file is restored", restoredNames(sb), ["a"]);
    check("partial undo: no restore failure notice", msgs(sb).includes("mmRestoreFailed"), false);
  }

  // A file prompts still use is deleted only after a yes to a question that names them.
  for (const [answer, sent] of [[false, 0], [true, 1]]) {
    const sb = makeSandbox(async (cmd) => (cmd === "media_used_by" ? ["P1", "P2", "P3", "P4"] : [[{ name: "a", held: "a" }], 24]));
    const asked = [];
    sb.confirmDialog = async (o) => { asked.push(o.message); await sleep(20); return answer; };
    const first = sb.discardNames(["a"]);
    await sb.discardNames(["a"]);
    await first;
    check("used file: asked once, with the names", asked, ["mmDeleteUsedAsk:P1, P2, P3 (+1)"]);
    check(`used file: answer ${answer}`, sb.calls.filter((c) => c[0] === "media_discard").length, sent);
  }
  {
    const sb = makeSandbox(async (cmd) => (cmd === "media_used_by" ? ["P1"] : [[{ name: "a", held: "a" }], 24]));
    sb.confirmDialog = async () => { vm.runInContext('kind = "screenshots"', sb); return true; };
    await sb.discardNames(["a"]);
    check("used file: nothing goes after the section was switched", sb.calls.filter((c) => c[0] === "media_discard").length, 0);
  }

  // A double click on the per-row restore sends one call and no failure notice.
  {
    let first = true;
    const sb = makeSandbox(async (cmd, args) => {
      if (cmd !== "media_restore") throw new Error("unexpected " + cmd);
      await sleep(30);
      const ok = first && args.name === "a";
      first = false;
      return ok;
    });
    const p1 = sb.restoreNames(["a"], true);
    const p2 = sb.restoreNames(["a"], true);
    await Promise.all([p1, p2]);
    check("double restore: one media_restore call", restoredNames(sb), ["a"]);
    check("double restore: no failure notice", msgs(sb).includes("mmRestoreFailed"), false);
    check("double restore: success notice once", msgs(sb).filter((m) => m === "mmRestored").length, 1);
    // The guard is released afterwards: a later restore of the same name goes through again.
    await sb.restoreNames(["a"], true);
    check("restore after the first finished: sent again", restoredNames(sb).length, 2);
  }

  // A saved format without any file falls back to all; one that still matches stays.
  for (const [saved, expected] of [["gif", ""], ["mp4", "mp4"]]) {
    const sb = {
      invoke: async () => [{ name: "a.mp4", ext: "mp4" }],
      renderAll() {}, buildFilterOptions() {}, probeMissing() {}, loadDiscarded() {}, errToast() {},
      preview: { sync() {} }, stored: [],
    };
    vm.createContext(sb);
    vm.runInContext(`let files = [], epoch = 0, lastListAt = 0, selected = new Set(), kind = "recordings";
      let viewPrefs = { format: "${saved}" };
      const saveViewPrefs = () => stored.push(viewPrefs.format);
      ${src.slice(src.indexOf("async function loadList("), src.indexOf("async function probeMissing("))}
      globalThis.format = () => viewPrefs.format;`, sb);
    await sb.loadList();
    check(`saved format ${saved} after listing`, sb.format(), expected);
  }

  // Once lengths can be read again, the missing-ffmpeg note goes and failed pictures are retried.
  for (const [label, fails, expected] of [
    ["ffmpeg is back", false, [false, ["mm-note", "mm-get-ffmpeg"], ["b"], 1, 1]],
    ["the probe failed otherwise", true, [true, [], ["a", "b"], 0, 0]],
  ]) {
    const hidden = [];
    const sb = {
      invoke: async () => { if (fails) throw "disk error"; return [{ name: "a" }]; },
      $: (id) => ({ classList: { add: () => hidden.push(id), remove() {} } }),
      renderEmpty() {}, renderFiles() {}, applyProbes() {}, drawn: 0, synced: 0,
    };
    vm.createContext(sb);
    vm.runInContext(`let noPosterNote = true, measuringFor = 0;
      const epoch = 1, kind = "recordings", PROBE_CHUNK = 8, viewPrefs = {}, probes = new Map(), files = [{ name: "a" }];
      const fileKey = (f) => f.name, byName = (name) => files.find((f) => f.name === name);
      const posterUrls = new Map([["a", ""], ["b", "asset:b"]]);
      const renderAll = () => { drawn++; }, preview = { sync: () => { synced++; } };
      ${extractBlock("async function probeMissing(mine) {")}
      globalThis.state = () => [noPosterNote, [...posterUrls.keys()]];`, sb);
    await sb.probeMissing(1);
    const [note, keys] = sb.state();
    check(`${label}: note, hidden parts, cached pictures, redraws`, [note, hidden, keys, sb.drawn, sb.synced], expected);
  }

  // A redraw while the large view's file is being moved away must not load it again.
  {
    const preview = fs.readFileSync(path.join(dir, "managerPreview.js"), "utf8").replace(/\r\n/g, "\n");
    const block = (marker) => preview.slice(preview.indexOf(marker), preview.indexOf("\n  }\n", preview.indexOf(marker)) + 4);
    let release;
    const sb = { drawn: 0, discard: () => new Promise((r) => { release = r; }) };
    vm.createContext(sb);
    vm.runInContext(`let current = "a", lastAt = 0;
      const leaving = new Set(), ctx = { byName: () => ({ name: "a" }), view: () => [], actions: { discard: () => discard() } };
      const render = () => { drawn++; }, releaseStage = () => {}, close = () => {};
      ${block("  function sync() {")}
      ${block("  async function discardCurrent() {")}
      globalThis.run = () => discardCurrent();
      globalThis.redraw = () => sync();`, sb);
    const moving = sb.run();
    sb.redraw();
    check("a file being moved is not drawn again", sb.drawn, 0);
    release();
    await moving;
    sb.redraw();
    check("afterwards it is drawn as before", sb.drawn, 2);
  }

  // A selected file the filter hides is deleted with the others, as the footer counts it.
  {
    const sb = {};
    vm.createContext(sb);
    vm.runInContext(`const view = [{ name: "b" }], selected = new Set(["a", "b"]), focusName = "b";
      ${extractBlock("function currentTargets() {")}`, sb);
    check("targets include the hidden selection", sb.currentTargets(), ["b", "a"]);
  }

  // A custom accent brings its own fill and text shade instead of the base theme's.
  {
    const { readableTokens } = await import(require("url").pathToFileURL(path.join(dir, "themeDerive.js")).href);
    const props = new Map([["--accent-text", "#000000"]]);
    const base = { "--bg": "#101010", "--surface": "#181818", "--surface-2": "#202020", "--border": "#303030", "--accent-fg": "#ffffff" };
    const style = { setProperty: (k, v) => props.set(k, v), removeProperty: (k) => props.delete(k) };
    const sb = {
      document: { documentElement: { style } },
      getComputedStyle: () => ({ getPropertyValue: (k) => props.get(k) || base[k] || "" }),
      applyFloatTheme() {}, readableTokens,
    };
    vm.createContext(sb);
    const decl = (name) => src.match(new RegExp(`^const ${name} = .*$`, "m"))?.[0] || "";
    vm.runInContext(`${decl("THEME_VARS")}\n${decl("HEX_RE")}\n${decl("ACCENT_TOKENS")}\n${extractBlock("function applyTheme(theme, vars) {")}`, sb);
    sb.applyTheme("dark", { accent: "#ffcc00" });
    check("accent fill derived", /^#[0-9a-f]{6}$/i.test(props.get("--accent-strong") || ""), true);
    check("accent text derived", /^#[0-9a-f]{6}$/i.test(props.get("--accent-text") || "") && props.get("--accent-text") !== "#000000", true);
    sb.applyTheme("dark", {});
    check("built-in theme keeps its own shades", [props.has("--accent-strong"), props.has("--accent-text")], [false, false]);
  }

  // Ticking a box picks that file, so Delete, Space and Enter act on it once the tick is gone.
  {
    const tiles = ["a", "b"].map((name) => ({ dataset: { name }, tabIndex: name === "a" ? 0 : -1 }));
    const box = { checked: false, addEventListener(type, fn) { this[type] = fn; } };
    const sb = { box, tiles, $: () => ({ children: tiles }) };
    vm.createContext(sb);
    vm.runInContext(`const view = [{ name: "a" }, { name: "b" }], selected = new Set(), f = view[1];
      let focusName = "a";
      const toggleSelected = (name, on) => { if (on) selected.add(name); else selected.delete(name); };
      ${src.includes("function markFocus(") ? extractBlock("function markFocus(") : ""}
      ${extractBlock("function currentTargets() {")}
      ${extractBlock('box.addEventListener("change", () => {')});`, sb);
    box.checked = true; box.change();
    box.checked = false; box.change();
    check("a ticked and unticked file is the one Delete takes", sb.currentTargets(), ["b"]);
    check("it is the tab stop too", tiles.map((x) => x.tabIndex), [-1, 0]);
  }

  // A range starts at the file clicked last, or at the current one once that file is gone.
  {
    const start = src.indexOf('grid.addEventListener("click", (e) => {');
    const handler = src.slice(start, src.indexOf("\n});", start) + 4);
    const sb = { grid: { addEventListener(type, fn) { this[type] = fn; } } };
    vm.createContext(sb);
    vm.runInContext(`let view = ["a", "b", "c", "d", "e"].map((name) => ({ name }));
      let selected = new Set(), anchorName = "", focusName = "";
      const paintSelection = () => {}, preview = { open() {} };
      const setFocus = (name) => { focusName = name; };
      ${extractBlock("function toggleSelected(name, on) {")}
      ${extractBlock("function selectRangeTo(")}
      ${handler}
      globalThis.click = (name, mods) => grid.click({ target: { closest: () => ({ dataset: { name } }) }, ...mods });
      globalThis.picked = () => [...selected].sort();
      globalThis.drop = (name) => { view = view.filter((f) => f.name !== name); selected = new Set(); };`, sb);
    sb.click("a"); sb.click("c"); sb.click("e", { shiftKey: true });
    check("range starts at the last clicked file", sb.picked(), ["c", "d", "e"]);
    sb.drop("c");
    sb.click("b", { shiftKey: true });
    check("range starts at the current file when the anchor is gone", sb.picked(), ["b", "d", "e"]);
    check("a new section starts without an anchor", /anchorName = ""/.test(extractBlock("function setKind(")), true);
  }

  // Switching the section while files come back finishes the restore for the section it began in.
  {
    let listed = 0;
    const sb = makeSandbox(async (cmd, args, box) => { vm.runInContext('kind = "screenshots";', box); return args.kind === "video"; });
    sb.loadList = async () => { listed++; };
    await sb.restoreNames(["a", "b"], true);
    check("restore keeps its section", sb.calls.map((c) => [c[1].kind, c[1].name]), [["video", "a"], ["video", "b"]]);
    check("restore leaves the other section's list alone", listed, 0);
    check("restore across a switch reports no failure", msgs(sb).includes("mmRestoreFailed"), false);
  }

  // A newer listing overtakes the one after a delete: the undo still knows the deleted files.
  {
    const sb = {
      toasts: [], calls: [], lists: [],
      toast(msg, action) { sb.toasts.push({ msg, action }); }, failToast(msg) { sb.toasts.push({ msg }); },
      errToast() {}, renderAll() {}, buildFilterOptions() {}, probeMissing() {}, loadDiscarded() {}, saveViewPrefs() {},
      preview: { sync() {} },
      invoke(cmd, args) {
        sb.calls.push([cmd, args]);
        if (cmd === "media_discard") return Promise.resolve([[{ name: "a", held: "a" }], 24]);
        if (cmd === "media_used_by") return Promise.resolve([]);
        if (cmd === "list_media") return new Promise((r) => sb.lists.push(r));
        return Promise.resolve(true);
      },
    };
    vm.createContext(sb);
    vm.runInContext(prefix.replace("const selected", "let selected") + "let epoch = 0, lastListAt = 0, viewPrefs = {};\n"
      + src.slice(src.indexOf("async function loadList("), src.indexOf("async function probeMissing("))
      + extractBlock("async function restoreNames(entries, announce) {") + extractBlock("async function usedFilesMayGo(asked, names) {")
      + extractBlock("async function discardNames(names) {"), sb);
    const gone = sb.discardNames(["a"]);
    await sleep(5);
    const newer = sb.loadList();
    sb.lists[0]([{ name: "b" }]);
    await gone;
    const undo = sb.toasts.find((x) => x.action);
    if (undo) undo.action.onClick();
    await sleep(5);
    check("overtaken list: undo restores the deleted file", restoredNames(sb), ["a"]);
    for (const r of sb.lists) r([{ name: "b" }]);
    await newer;
  }

  // A held Delete key discards one file, also across the relist that moves the focus on.
  {
    const sent = [];
    let onKey = null;
    const sb = {
      HTMLElement: class {}, HTMLButtonElement: class {},
      $: () => ({ classList: { contains: () => true } }),
      preview: { isOpen: () => false },
      document: { addEventListener: (_, fn) => { onKey = fn; }, querySelector: () => null },
      focus: "a",
      currentTargets: () => [sb.focus],
      discardNames: (names) => { sent.push(...names); sb.focus = "b"; },
    };
    vm.createContext(sb);
    vm.runInContext(extractBlock('document.addEventListener("keydown", (e) => {') + ");", sb);
    const press = (key, repeat, target = {}) => {
      let stopped = false;
      onKey({ key, repeat, target, preventDefault: () => { stopped = true; } });
      return stopped;
    };
    press("Delete", false);
    press("Delete", true);
    press("Delete", true);
    check("held Delete: one file", sent, ["a"]);
    check("held Enter on the large view's delete button clicks once", press("Enter", true, { id: "mm-view-del" }), true);
  }

  // A file that only left the filtered list stays in the large view.
  {
    const pv = fs.readFileSync(path.join(dir, "managerPreview.js"), "utf8").replace(/\r\n/g, "\n");
    const from = pv.indexOf("  function sync() {");
    const sb = { renders: 0 };
    vm.createContext(sb);
    vm.runInContext(`let current = "a", lastAt = 0;
      const ctx = { byName: (n) => ({ name: n }), view: () => [{ name: "b" }] };
      const indexOf = (n) => ctx.view().findIndex((f) => f.name === n);
      const close = () => { current = ""; }; const leaving = new Set();
      const render = () => { renders++; };
      ${pv.slice(from, pv.indexOf("\n  }\n", from) + 4)}
      sync();
      globalThis.shown = current;`, sb);
    check("filtered out: the large view keeps its file", sb.shown, "a");
  }

  // Lengths arrive in blocks: the first one shows while the second is still being measured.
  {
    const sb = { rendered: [], texts: {}, release: null, calls: 0 };
    const el = (id) => sb.texts[id] || (sb.texts[id] = { classList: { toggle() {}, add() {}, remove() {} }, textContent: "" });
    sb.$ = el;
    sb.invoke = (_, { names }) => {
      if (++sb.calls === 1) return Promise.resolve(names.map((name) => ({ name, duration_ms: 1000 })));
      return new Promise((r) => { sb.release = () => r([]); });
    };
    vm.createContext(sb);
    vm.runInContext(`const PROBE_CHUNK = 2, probes = new Map(), fileKey = (f) => f.name, t = (k) => k;
      let files = [{ name: "a" }, { name: "b" }, { name: "c" }], view = [], kind = "recordings";
      let epoch = 1, measuringFor = 0, noPosterNote = false, listError = "", settings = null, viewPrefs = { dur: "short" };
      const byName = (n) => files.find((f) => f.name === n);
      const applyProbes = () => {};
      const renderFiles = () => { rendered.push([...probes.keys()]); };
      ${extractBlock("function renderEmpty() {")}
      ${extractBlock("async function probeMissing(mine) {")}`, sb);
    const run = sb.probeMissing(1);
    check("unmeasured files: the empty text says they are being measured", el("mm-empty-text").textContent, "mmMeasuring");
    await sleep(5);
    check("first block shows before the second one is measured", sb.rendered, [["a", "b"]]);
    sb.release();
    await run;
    vm.runInContext("renderEmpty();", sb);
    check("all measured: a filter without a match says so", el("mm-empty-text").textContent, "mmEmptyFilter");
  }

  // A row button of the discarded list keeps the focus through the rebuild.
  {
    const node = () => ({
      children: [], classes: new Set(), parent: null,
      classList: { toggle() {}, contains() { return false; } },
      setAttribute() {}, addEventListener() {},
      append(...c) { for (const x of c) { x.parent = this; this.children.push(x); } },
      appendChild(c) { this.append(c); },
      set textContent(_) { this.children = []; },
      contains(x) { return !!x && (x === this || this.children.some((c) => c.contains(x))); },
      closest() { return this.parent; },
      querySelectorAll() { return this.children.filter((c) => c.type === "button"); },
      focus() { doc.activeElement = this; },
    });
    const byId = {};
    const doc = { activeElement: null, createElement: node };
    const sb = { document: doc, $: (id) => byId[id] || (byId[id] = node()) };
    vm.createContext(sb);
    vm.runInContext(`let discarded = [{ name: "a", size: 1 }, { name: "b", size: 1 }], discOpen = true;
      const t = (k) => k, fmtBytes = () => "", LANG = "en", restoreNames = () => {}, deleteNow = () => {};
      ${extractBlock("function renderDiscarded() {")}
      renderDiscarded();`, sb);
    sb.$("mm-disc-list").children[0].children[2].focus();
    vm.runInContext('discarded = [{ name: "b", size: 1 }]; renderDiscarded();', sb);
    check("discarded list: focus stays inside after a rebuild", sb.$("mm-disc-list").contains(doc.activeElement), true);
  }

  for (const p of problems) console.log("FAIL", p);
  finished();
  console.log(problems.length ? `${problems.length} problem(s)` : "PASS");
  process.exit(problems.length ? 1 : 0);
})();
