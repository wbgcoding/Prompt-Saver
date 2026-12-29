// Small fixes in the select picker, hotkey capture, shortcuts overview, tag suggestions,
// library, folder window and lightbox scripts. Each section runs the real extracted source in
// a node vm. UI_CHECK_DIR points the test at another copy of ui/ (to prove it fails on older code).
// Run:  node tests/ui/small_ui_fixes_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const uiDir = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const read = (name) => fs.readFileSync(path.join(uiDir, name), "utf8").replace(/\r\n/g, "\n");
// The library is split into several modules; its checks read the parts as one text, in source order.
const readLibrary = () => ["libraryKernel.js", "libraryThumbs.js", "libraryFilters.js", "librarySearch.js", "libraryList.js", "libraryBatch.js", "libraryCopy.js", "libraryBind.js"]
  .map((n) => read(n)).join("\n").replace(/^import .*$/gm, "");
// The kernel setters, for a vm that stands in for the kernel by plain globals.
const librarySetters = () => read("libraryKernel.js").split("\n").filter((l) => /^export function (assign\w+|presetLibQuery)\(/.test(l))
  .map((l) => l.replace(/^export /, "")).join("\n");
function extractBlock(src, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find (text changed?): ${marker}`);
  const braceStart = src.indexOf("{", src.indexOf(")", start));
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces after: ${marker}`);
}
const problems = [];
const check = (ok, what) => { if (!ok) problems.push(what); };
const pending = [];
const later = (fn) => { pending.push(fn().catch((e) => problems.push(String(e.stack || e.message || e)))); };
const run = (code, sandbox) => { vm.createContext(sandbox); vm.runInContext(code, sandbox); return sandbox; };
const tick = () => new Promise((r) => setImmediate(r));

// A just-enough element: listeners, children, classes, attributes.
function fakeEl(tag = "div") {
  const listeners = {};
  const classes = new Set();
  const el = {
    tagName: tag, children: [], style: {}, dataset: {}, attrs: {}, textContent: "", disabled: false,
    classList: {
      add: (c) => classes.add(c), remove: (c) => classes.delete(c),
      contains: (c) => classes.has(c),
      toggle: (c, on) => { const want = on === undefined ? !classes.has(c) : !!on; if (want) classes.add(c); else classes.delete(c); return want; },
    },
    set className(v) { classes.clear(); String(v).split(/\s+/).filter(Boolean).forEach((c) => classes.add(c)); },
    get className() { return [...classes].join(" "); },
    set innerHTML(v) { el.children = []; },
    addEventListener: (type, fn) => { (listeners[type] = listeners[type] || []).push(fn); },
    dispatch: (type, ev) => { for (const fn of listeners[type] || []) fn(ev); },
    dispatchEvent: (ev) => { for (const fn of listeners[ev.type] || []) fn(ev); return true; },
    appendChild: (c) => { el.children.push(c); return c; },
    querySelectorAll: () => el.children.filter((c) => !c.classList.contains("sep") && !c.classList.contains("dis")),
    contains: (t) => t === el || el.children.includes(t),
    setAttribute: (k, v) => { el.attrs[k] = String(v); },
    removeAttribute: (k) => { delete el.attrs[k]; },
    getBoundingClientRect: () => ({ left: 0, top: 0, right: 10, bottom: 10, width: 10, height: 10 }),
    scrollIntoView: () => {},
    focus: () => {},
  };
  return el;
}

// colorDot.js: a scroll closes the palette only when it moves the dot.
later(async () => {
  const src = read("colorDot.js").replace(/^import .*$/gm, "").replace(/export /g, "");
  const onWindow = fakeEl("window");
  class Node {}
  const holder = (...held) => Object.assign(new Node(), { contains: (t) => held.includes(t) });
  const sandbox = run(src + "\n;globalThis.api = { attachColorDot };", {
    Node, window: onWindow, placePopover: () => {}, trapTabWithin: () => {},
    document: { ...fakeEl("document"), body: fakeEl("body"), querySelector: () => null },
  });
  const dot = fakeEl("button");
  const pop = fakeEl("div");
  pop.querySelector = () => null;
  pop.contains = () => false;
  sandbox.api.attachColorDot(dot, pop);
  dot.dispatch("click", {});
  onWindow.dispatch("scroll", { target: holder() });
  check(dot.attrs["aria-expanded"] === "true", "a scroll elsewhere, like the timeline following the playhead, leaves the palette open");
  onWindow.dispatch("scroll", { target: holder(dot) });
  check(dot.attrs["aria-expanded"] === "true", "the late event of a scroll from before leaves the palette open");
  dot.getBoundingClientRect = () => ({ left: 0, top: -20 });
  onWindow.dispatch("scroll", { target: holder(dot) });
  check(dot.attrs["aria-expanded"] === "false", "a scroll of what holds the dot closes the palette");
  dot.dispatch("click", {});
  dot.getBoundingClientRect = () => ({ left: 0, top: 15 });
  onWindow.dispatch("scroll", { target: sandbox.document });
  check(dot.attrs["aria-expanded"] === "false", "a scroll of the page closes the palette");
});

// videoLoad.js: undo brings earlier versions back, so a restored draft reads them too.
later(async () => {
  const src = read("videoLoad.js");
  const sandbox = run("async " + extractBlock(src, "function refreshExtraSourceAvailability(") + "\n;globalThis.refresh = refreshExtraSourceAvailability;", {
    VE: { loadGen: 1, ops: [] },
    invoke: async (cmd) => (cmd === "probe_extra_video_source" ? { rotation_quarters: 1 } : null),
    pictureInfo: async () => ({ rotQuarters: 3, animated: true }),
    renderClipList: () => {}, renderOverlayList: () => {}, afterOpsChanged: () => {},
  });
  const picture = { tool: "overlay", kind: "image", path: "p.jpg" };
  const video = { tool: "overlay", kind: "video", path: "v.mp4" };
  sandbox.VE.ops = [
    { ...picture, _prev: { ...picture, _prev: { ...picture } } },
    { ...video, _prev: { ...video } },
  ];
  await sandbox.refresh(1);
  const [img, vid] = sandbox.VE.ops;
  check([img, img._prev, img._prev._prev].every((o) => o.rotQuarters === 3 && o.animated === true), "every earlier version of a picture gets its orientation and movement");
  check(vid.rotQuarters === 1 && vid._prev.rotQuarters === 1, "every earlier version of a video overlay gets its orientation");
});

// selectpop.js: only the primary button picks an entry or opens the list.
later(async () => {
  let src = read("selectpop.js").replace(/^import .*$/m, "").replace(/export /g, "");
  const doc = { ...fakeEl("document"), body: fakeEl("body"), createElement: (t) => fakeEl(t) };
  const sandbox = run(src + "\n;globalThis.api = { openValuePop, attachSelectPicker, closeValuePop };", {
    document: doc,
    window: fakeEl("window"),
    placePopover: (el) => el.classList.remove("hidden"),
    PointerEvent: class { constructor(type, init) { this.type = type; Object.assign(this, init); } },
    Event: class { constructor(type) { this.type = type; } },
  });
  const { openValuePop, attachSelectPicker, closeValuePop } = sandbox.api;
  const ev = (type, button) => ({ type, button, preventDefault() {}, stopPropagation() {}, target: null });

  const picks = [];
  const anchor = fakeEl("button");
  openValuePop(anchor, [{ value: "a", label: "A" }, { value: "b", label: "B" }], "a", (v) => picks.push(v));
  const pop = doc.body.children[0];
  const rowB = pop.children[1];
  rowB.dispatch("pointerdown", ev("pointerdown", 2));
  check(picks.length === 0, "a right-click on an entry picks nothing");
  rowB.dispatch("pointerdown", ev("pointerdown", 1));
  check(picks.length === 0, "a middle-click on an entry picks nothing");
  rowB.dispatch("pointerdown", ev("pointerdown", 0));
  check(picks.join() === "b", "a primary click picks the entry");
  closeValuePop();

  // Only a marked option is a heading; an unavailable choice (Lossless for AVI) stays a greyed,
  // announced option that cannot be picked.
  const picks2 = [];
  openValuePop(fakeEl("button"), [
    { value: "g", label: "Group", disabled: true, sep: true },
    { value: "h", label: "High" },
    { value: "lossless", label: "Lossless", disabled: true },
  ], "h", (v) => picks2.push(v));
  const [rowSep, rowHigh, rowOff] = doc.body.children[0].children;
  check(rowSep.classList.contains("sep") && !rowSep.attrs.role, "a marked option is a heading row without option role");
  check(rowOff.attrs.role === "option" && rowOff.attrs["aria-disabled"] === "true" && !rowOff.classList.contains("sep"), "an unavailable option stays an aria-disabled option");
  rowOff.dispatch("pointerdown", ev("pointerdown", 0));
  check(picks2.length === 0, "an unavailable option cannot be picked");
  rowHigh.dispatch("pointerdown", ev("pointerdown", 0));
  check(picks2.join() === "h", "an available option still picks");
  closeValuePop();

  // A synthetic keyboard pick carries no button field set explicitly: PointerEvent default is 0.
  const sel = fakeEl("select");
  sel.options = [{ value: "x", textContent: "X", style: {}, dataset: {}, disabled: false }];
  sel.value = "x";
  attachSelectPicker(sel);
  sel.dispatch("mousedown", ev("mousedown", 2));
  check(!(pop.classList.contains("hidden") === false && pop.children.length > 0 && pop.children[0].textContent === "X"), "a right-click on a select does not open its list");
  sel.dispatch("mousedown", ev("mousedown", 0));
  check(pop.children.length === 1 && pop.children[0].textContent === "X", "a primary press opens the list");

  // A right-click on the select closes its open list; the next primary press opens it again.
  const press = (button) => {
    doc.dispatch("pointerdown", { ...ev("pointerdown", button), target: sel });
    sel.dispatch("mousedown", { ...ev("mousedown", button), target: sel });
  };
  press(2);
  check(pop.classList.contains("hidden"), "a right-click on the select closes its open list");
  press(0);
  check(!pop.classList.contains("hidden"), "the primary press after a right-click opens the list");
  press(0);
  check(pop.classList.contains("hidden"), "a primary press on the select closes its open list");
});

// tags.js: ArrowUp on an open list with nothing highlighted (typing re-renders it) lands on the last row.
later(async () => {
  const src = read("tags.js");
  const a = src.indexOf("let tagSuggestActive");
  const b = src.indexOf("// ---- Editor: assigned chips");
  if (a === -1 || b === -1) { check(false, "tag suggestion keyboard state missing"); return; }
  const code = src.slice(a, b).replace(/export /g, "") + "\n" + extractBlock(src, "export function wireTagInput").replace(/export /g, "")
    + "\n;globalThis.wire = wireTagInput; globalThis.unhighlight = () => { tagSuggestActive = -1; };";
  const mkItem = (id) => ({ id, setAttribute() {}, scrollIntoView() {}, click() {}, classList: { toggle() {} } });
  const items = [mkItem("i0"), mkItem("i1"), mkItem("i2")];
  const tagSuggest = { classList: { contains: () => false, add() {}, remove() {} }, querySelectorAll: () => items };
  const attrs = {}; const handlers = {};
  const input = { value: "", addEventListener: (t, f) => { handlers[t] = f; }, setAttribute: (k, v) => { attrs[k] = v; }, removeAttribute: (k) => { delete attrs[k]; } };
  const sandbox = run(code, {
    $: (id) => (id === "modal-tag-input" ? input : null), tagSuggest,
    modalState: { tags: [] }, toast() {}, failToast() {}, t: (k) => k, renderTagSuggest() {}, addTagToModal: () => true, renderTagChips() {},
  });
  sandbox.wire();
  const key = (k) => handlers.keydown({ key: k, preventDefault() {}, stopPropagation() {} });
  sandbox.unhighlight();
  key("ArrowUp");
  check(attrs["aria-activedescendant"] === "i2", `ArrowUp with nothing highlighted picks the last row, got ${attrs["aria-activedescendant"]}`);
  sandbox.unhighlight();
  key("ArrowDown");
  check(attrs["aria-activedescendant"] === "i0", `ArrowDown with nothing highlighted picks the first row, got ${attrs["aria-activedescendant"]}`);
});

// shortcuts.js: two actions that share one description (close and keep, close and drop) list both keys in one row.
later(async () => {
  const { pathToFileURL } = require("url");
  const shortcuts = await import(pathToFileURL(path.join(uiDir, "shortcuts.js")).href);
  const rows = shortcuts.rowsForScope("snipEditor", (k) => k, "en");
  const close = rows.find((r) => r.desc === "snipEditCloseTip");
  check(close && /ESC/.test(close.keys) && !/Enter/.test(close.keys), `the editor close row lists ESC and not Enter, got ${close && close.keys}`);
  check(rows.filter((r) => r.desc === "snipEditCloseTip").length === 1, "the close row appears once");
  const redo = rows.find((r) => r.desc === "snipEditRedoTip");
  check(redo && !/ \/ /.test(redo.keys), `an Alt binding stays folded into its primary row, got ${redo && redo.keys}`);
});

// library.js doBatch("delete"): the paging counter follows the rows left, so the prompts that move up get their row.
later(async () => {
  const code = librarySetters() + "\n" + extractBlock(readLibrary(), "export async function doBatch").replace(/export /g, "") + "\n;globalThis.doBatch = doBatch;";
  const mk = (id) => ({ id, dataset: { id }, remove() { rows.splice(rows.indexOf(this), 1); } });
  const rows = ["a", "b", "c"].map(mk); // rendered rows; d, e have none yet
  const sandbox = run(code, {
    libItems: ["a", "b", "c", "d", "e"].map((id) => ({ id })),
    libShown: 3, libDisplayOrder: ["a", "b", "c"], libSelected: new Set(), libLastId: null,
    gridDirty: false, prompts: [], mirrorBatch: async () => true,
    $: () => ({ querySelectorAll: () => [...rows] }),
    renderLibrary() {}, updateLibraryCount() {}, updateBatchBar() {}, pruneChain() {}, renderViews() {}, glideLibrary() {}, flipRows: (box, change) => change(),
    libMatches: () => true, libraryHitsPartial: () => false,
  });
  await sandbox.doBatch("delete", {}, ["a"]);
  check(sandbox.libItems.length === 4, "the deleted prompt left the list");
  check(sandbox.libShown === 2, `libShown counts the rows still rendered, got ${sandbox.libShown}`);
});

// windowChrome.js lightbox: the same number of wheel notches in and out lands exactly on 1, not 1.0000000000000002.
later(async () => {
  const src = read("windowChrome.js");
  const code = "let lbScale = 1, lbX = 0, lbY = 0, lbDrag = null;\n"
    + ["export function lbMedia", "export function lbApply", "export function lbToLocal", "export function wireLightbox"]
      .map((m) => extractBlock(src, m).replace(/export /g, "")).join("\n")
    + "\n;globalThis.wire = wireLightbox; globalThis.state = () => ({ lbScale, lbX, lbY });";
  const handlers = {};
  const media = { style: {}, classList: { contains: () => false }, getBoundingClientRect: () => ({ left: 0, top: 0 }) };
  const stage = { classList: { toggle() {}, add() {}, remove() {} }, addEventListener: (t, f) => { handlers[t] = f; } };
  const els = { "lightbox-img": media, "lightbox-stage": stage, "lightbox-close": { addEventListener() {} } };
  const sandbox = run(code, { $: (id) => els[id], closeLightbox() {} });
  sandbox.wire();
  for (let n = 1; n <= 24; n++) {
    const wheel = (dy) => handlers.wheel({ deltaY: dy, clientX: 40, clientY: 30, preventDefault() {} });
    for (let i = 0; i < n; i++) wheel(-1);
    for (let i = 0; i < n; i++) wheel(1);
    const st = sandbox.state();
    check(st.lbScale === 1 && st.lbX === 0 && st.lbY === 0, `${n} notches in and out are back at 1 with no pan, got ${st.lbScale} ${st.lbX} ${st.lbY}`);
  }
});

// windowChrome.js lightbox: zooming out with the button still held ends the drag, and the click
// that follows leaves the viewer open.
later(async () => {
  const src = read("windowChrome.js");
  const code = "let lbScale = 1, lbX = 0, lbY = 0, lbDrag = null;\n"
    + ["export function lbMedia", "export function lbApply", "export function lbToLocal", "export function wireLightbox"]
      .map((m) => extractBlock(src, m).replace(/export /g, "")).join("\n")
    + "\n;globalThis.wire = wireLightbox; globalThis.state = () => ({ lbScale, lbX, lbY });";
  const handlers = {};
  let closed = 0;
  const media = { style: {}, classList: { contains: () => false }, getBoundingClientRect: () => ({ left: 0, top: 0 }) };
  const stage = { classList: { toggle() {}, add() {}, remove() {} }, addEventListener: (t, f) => { handlers[t] = f; }, closest: () => null };
  const els = { "lightbox-img": media, "lightbox-stage": stage, "lightbox-close": { addEventListener() {} } };
  const sandbox = run(code, { $: (id) => els[id], closeLightbox() { closed++; } });
  sandbox.wire();
  const at = (x) => ({ target: stage, clientX: x, clientY: 30, pointerId: 1, preventDefault() {} });
  handlers.wheel({ ...at(40), deltaY: -1 });
  handlers.pointerdown(at(40));
  handlers.wheel({ ...at(40), deltaY: 1 });
  handlers.pointermove(at(90));
  const st = sandbox.state();
  check(st.lbScale === 1 && st.lbX === 0 && st.lbY === 0, `the drag ends at 100 %, got ${st.lbScale} ${st.lbX} ${st.lbY}`);
  handlers.pointerup(at(90));
  handlers.click(at(90));
  check(closed === 0, "the click that ends a drag keeps the viewer open");
  handlers.pointerdown(at(5));
  handlers.click(at(5));
  check(closed === 1, "a plain backdrop click still closes it");
});

// hotkeys.js prettyAccel: named keys and Alt follow the UI language.
later(async () => {
  const src = read("hotkeys.js");
  const a = src.indexOf("export const MOD_LABELS");
  const b = src.indexOf("// ---- Per-prompt hotkey");
  const code = src.slice(a, b).replace(/export /g, "") + "\n;globalThis.pretty = prettyAccel;";
  const sandbox = run(code, { t: (k) => `<${k}>` });
  const pretty = sandbox.pretty;
  check(pretty("CommandOrControl+Shift+Space") === "<keyCtrl> + <keyShift> + <keySpace>", `Space is translated, got ${pretty("CommandOrControl+Shift+Space")}`);
  check(pretty("Alt+Up") === "<keyAlt> + <keyUp>", `Alt and Up are translated, got ${pretty("Alt+Up")}`);
  check(pretty("Alt+Down") === "<keyAlt> + <keyDown>" && pretty("Alt+Left") === "<keyAlt> + <keyLeft>" && pretty("Alt+Right") === "<keyAlt> + <keyRight>", "all four arrows are translated");
  check(pretty("Alt+Home") === "<keyAlt> + <keyHome>" && pretty("Alt+End") === "<keyAlt> + <keyEnd>", "Home and End are translated");
  check(pretty("CommandOrControl+P") === "<keyCtrl> + P" && pretty("Alt+Equal") === "<keyAlt> + =", "letters and the plus key stay as they are");
  check(pretty("Option+F5") === "<keyAlt> + F5" && pretty("Super+X") === "Win + X", "Option reads as Alt, Super as Win");
});

// hotkeys.js bindHotkeyField: a lone modifier is no combo yet, and Delete/Backspace with a modifier is a binding, not a clear.
later(async () => {
  const src = read("hotkeys.js");
  const code = extractBlock(src, "export function accelFromEvent").replace(/export /g, "") + "\n" + extractBlock(src, "export function bindHotkeyField").replace(/export /g, "")
    + "\n;globalThis.bind = bindHotkeyField;";
  const handlers = {};
  const input = { value: "", addEventListener: (t, f) => { handlers[t] = f; } };
  const log = { errs: [], commits: [] };
  const sandbox = run(code, {
    hotkeyCapture() {}, reassertHotkeyCapture() {}, hotkeyOwner: () => null, hotkeyTakenMsg: () => "taken", hotkeyMessage: String,
    prettyAccel: (a) => a, t: (k) => k, toast: (m) => log.errs.push(m), failToast: (m) => log.errs.push(m),
  });
  const errEl = { textContent: "", classList: { toggle() {} } };
  sandbox.bind(input, { errEl, current: () => "", onCommit: async (a) => { log.commits.push(a); return a; } });
  const press = async (key, mods = {}) => {
    await handlers.keydown({ key, code: key, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods, preventDefault() {}, stopPropagation() {} });
    await tick();
  };
  await press("Control", { ctrlKey: true });
  check(errEl.textContent === "" && log.commits.length === 0, `a lone modifier shows no error and commits nothing, got "${errEl.textContent}"`);
  await press("Shift", { shiftKey: true });
  await press("Alt", { altKey: true });
  await press("Meta", { metaKey: true });
  check(errEl.textContent === "" && log.commits.length === 0, "no modifier alone shows an error");
  await press("Delete", { ctrlKey: true, shiftKey: true });
  check(log.commits.join() === "CommandOrControl+Shift+Delete", `Ctrl+Shift+Delete binds, got ${log.commits}`);
  log.commits.length = 0;
  await press("Backspace", { ctrlKey: true });
  check(log.commits.join() === "CommandOrControl+Backspace", `Ctrl+Backspace binds, got ${log.commits}`);
  log.commits.length = 0;
  await press("Backspace");
  check(log.commits.length === 1 && log.commits[0] === "", "a bare Backspace still clears");
  log.commits.length = 0;
  await press("Delete");
  check(log.commits.length === 1 && log.commits[0] === "", "a bare Delete still clears");
  log.commits.length = 0;
  const held = { ctrlKey: true, altKey: true };
  await press("k", held);
  await press("k", { ...held, repeat: true });
  check(log.commits.length === 1, `a held combination is saved once, got ${log.commits.length}`);
});

// folder.js openPopover: the grid is drawn once the popover is visible, so the name fitting can measure it.
later(async () => {
  const src = read("folder.js");
  const code = ["async function layout(kind, el, token) {", "async function openPopover(kind) {", "async function closePopover(instant) {"]
    .map((m) => extractBlock(src, m)).join("\n") + "\n;globalThis.openPopover = openPopover;";
  const mkEl = () => { const cls = new Set(["hidden"]); return { style: {}, classList: { add: (c) => cls.add(c), remove: (c) => cls.delete(c), contains: (c) => cls.has(c) } }; };
  const popEl = mkEl(), menuEl = mkEl();
  let hiddenAtRender = null;
  const sandbox = run(code, {
    open: null, seq: 0, openReq: 0, opening: false, blurredWhileOpening: false, pendingEl: null,
    animMs: 0, folderId: "f1", POP_GAP: 4, state: { scale: 1 },
    menuEl, popEl, memberMenu: mkEl(), iconEl: mkEl(),
    document: { body: { classList: { add() {}, remove() {} }, dataset: {} } },
    requestAnimationFrame: (f) => f(),
    px: (v) => v + "px", popoverSize: () => ({ w: 10, h: 10 }),
    renderGrid() { hiddenAtRender = popEl.classList.contains("hidden"); },
    sleep: () => Promise.resolve(), openEl: () => popEl,
    invoke: async () => ({ side: "r", icon_x: 0, icon_y: 0, pop_x: 0, pop_y: 0 }),
  });
  await sandbox.openPopover("grid");
  check(hiddenAtRender === false, `the grid is rendered while the popover is visible, hidden was ${hiddenAtRender}`);
});

// The recording bar opens with the red Stop button and ends with Discard.
{
  const html = read("recbar.html");
  const bar = html.slice(html.indexOf('id="bar"'), html.indexOf("</body>"));
  const buttons = [...bar.matchAll(/<button\b[^>]*>/g)].map((m) => m[0]);
  check(buttons.length > 0 && /id="stop-btn"/.test(buttons[0]) && /class="[^"]*\brec-btn-stop\b/.test(buttons[0]),
    `the first recording bar button is the red Stop, got ${buttons[0]}`);
  check(/id="cancel-btn"/.test(buttons[buttons.length - 1]), "Discard is the last recording bar button");
}

// tags.js: pressing a suggestion keeps the field focused, so a slow click still lands.
later(async () => {
  const src = read("tags.js");
  const tagSuggest = fakeEl();
  const doc = { ...fakeEl("document"), body: fakeEl("body") };
  const sandbox = run(extractBlock(src, "export function wireTags").replace(/export /g, "") + "\n;globalThis.wire = wireTags;", {
    tagSuggest, document: doc, $: () => null, wireTagInput() {}, closeTagSuggest() {}, closeTagManager() {},
  });
  sandbox.wire();
  let kept = false;
  tagSuggest.dispatch("mousedown", { preventDefault() { kept = true; } });
  check(kept, "a press on a tag suggestion keeps the field focused");
});

// tags.js: a comma too many is skipped, a name that is too long stays with a message.
later(async () => {
  const src = read("tags.js");
  const input = { value: "" };
  const sandbox = run(`const TAG_MAX_LEN = 60, tagKey = (s) => s.toLowerCase(), allTags = () => [], closeTagSuggest = () => {}, renderTagChips = () => {};
    ${extractBlock(src, "export function commitTagInput").replace(/export /g, "")}
    ${extractBlock(src, "export function addTagToModal").replace(/export /g, "")}
    ;globalThis.commit = commitTagInput;`, { $: () => input, modalState: { tags: [] }, toasts: 0, t: (k) => k, toast() { sandbox.toasts++; }, failToast() { sandbox.toasts++; } });
  const commit = (text) => { input.value = text; sandbox.modalState.tags = []; sandbox.toasts = 0; sandbox.commit(); return `${sandbox.modalState.tags}|${input.value}|${sandbox.toasts}`; };
  check(commit(",") === "||0", `a lone comma is dropped silently, got ${commit(",")}`);
  check(commit("a,,b,") === "a,b||0", `empty parts between commas are skipped, got ${commit("a,,b,")}`);
  const long = "x".repeat(61);
  check(commit(long) === `|${long}|1`, "a name that is too long stays with a message");
});

// A theme colour field that still has the focus after Enter shows the colour in use.
{
  const doc = { createElement: (t) => fakeEl(t), activeElement: null };
  const box = run(extractBlock(read("theme.js"), "export function themeVarRow(").replace("export ", "") + ";globalThis.row = themeVarRow;", {
    document: doc, t: (k) => k, THEME_VAR_LABELS: { bg: "bg" }, CLEAR_SVG: "", HEX_RE: /^#[0-9a-f]{6}$/i,
    themeDraft: { vars: {} }, themeRowPainters: [], shake() {}, setTimeout() {}, openColorPop() {}, previewThemeDraft() {},
    deriveTheme: (bg) => ({ bg }), paintThemeRows() {},
  });
  const row = { kids: [] };
  doc.createElement = (t) => { const el = fakeEl(t); el.append = (...k) => { row.kids = k; }; return el; };
  box.row("bg", "#101010", { bg: "#101010", accent: "#202020" });
  const hex = row.kids[2];
  doc.activeElement = hex;
  hex.value = "aabbcc";
  hex.dispatch("change", {});
  check(hex.value === "#aabbcc", `a colour typed without # is completed, got ${hex.value}`);
  hex.value = "#12";
  hex.dispatch("change", {});
  check(hex.value === "#aabbcc", `an invalid colour gives way to the last valid one, got ${hex.value}`);
}

// A tile with nothing to drag out ends the gesture, so its release is no click.
{
  let drag = { out: true };
  let ended = 0;
  const box = run(extractBlock(read("tiles.js"), "export function startDragOut(").replace("export ", "") + ";globalThis.go = startDragOut;", {
    dragOutText: (p) => p.text, optFlag: () => true, assignDrag: (v) => { drag = v; }, endDragVisuals: () => { ended++; }, fileUri: String,
  });
  let prevented = 0;
  box.go({ preventDefault: () => { prevented++; } }, { text: "" });
  check(prevented === 1 && drag === null && ended === 1, "an empty drag out is cancelled and forgets the pressed tile");
}

// Tooltips switched off: the plain title goes too, or Windows would show its own hint.
{
  const doc = { ...fakeEl("document"), body: fakeEl("body"), createElement: (t) => { const el = fakeEl(t); el.querySelector = () => fakeEl(); return el; } };
  let on = false;
  const box = run(extractBlock(read("windowChrome.js"), "export function wireTooltips(").replace("export ", "") + ";globalThis.go = wireTooltips;", {
    document: doc, tipEl: null, tipCur: null, tipPending: null, tipExpired: null, tipTimer: null, tipShowTimer: null, tipPtrX: 0, tipPtrY: 0,
    drag: null, flag: () => on, clearTipShow() {}, hideTileTip() {}, setTimeout: () => { box.armed = (box.armed || 0) + 1; return 1; }, TOOLTIP_DELAY_MS: 1, TOOLTIP_HIDE_MS: 1,
  });
  box.go();
  const hover = (attrs) => {
    const el = fakeEl("button");
    Object.assign(el.attrs, attrs);
    el.hasAttribute = (k) => k in el.attrs; el.getAttribute = (k) => el.attrs[k];
    el.closest = (sel) => (sel.includes("[title]") ? el : null);
    doc.dispatch("pointerover", { target: el, clientX: 1, clientY: 1 });
    return el;
  };
  const off = hover({ title: "Copy" });
  check(!("title" in off.attrs) && off.dataset.tip === "Copy" && !box.armed, "with tooltips off a title is moved away and nothing is shown");
  on = true;
  hover({ title: "Copy" });
  check(box.armed === 1, "with tooltips on the same title arms the themed tooltip");
}

// The maximize button names its action for screen readers and never carries a title.
later(async () => {
  const btn = fakeEl("button");
  let max = false;
  const box = run(extractBlock(read("windowChrome.js"), "export async function wireWindowControls(").replace("export ", "") + ";globalThis.go = wireWindowControls;", {
    window: { __TAURI__: { window: { getCurrentWindow: () => ({ isMaximized: async () => max, toggleMaximize: async () => { max = !max; }, onResized: async () => {} }) } } },
    document: { body: fakeEl("body") }, $: (id) => (id === "win-max" ? btn : null), t: (k) => k,
  });
  await box.go();
  await tick();
  check(btn.attrs["aria-label"] === "winMaximize" && !btn.title, `the button reads Maximize without a title, got ${btn.attrs["aria-label"]} / ${btn.title}`);
  btn.dispatch("click", {});
  await tick(); await tick();
  check(btn.attrs["aria-label"] === "winRestore" && !btn.title, `a maximized window reads Restore, got ${btn.attrs["aria-label"]} / ${btn.title}`);
  const i18n = extractBlock(read("windowChrome.js"), "export function applyI18n(");
  check(!/winMax\.title/.test(i18n) && /winMax\.setAttribute\("aria-label", t\(document\.body\.classList\.contains\("win-maximized"\)/.test(i18n), "a language switch updates the same label");
});

// Picking a pinned search closes the list although the field reports a change.
{
  const doc = { body: fakeEl("body"), createElement: (t) => fakeEl(t) };
  const input = fakeEl("input");
  input.getAttribute = () => ""; input.value = "";
  const picks = [];
  run(extractBlock(read("windowChrome.js"), "export function wireSearchSuggest(").replace("export ", "") + ";wireSearchSuggest(input);", {
    document: doc, window: fakeEl("window"), input, searchSuggestSeq: 0, flag: () => true, rememberSearch() {}, placePopover: (p) => p.classList.remove("hidden"), placeBelow() {}, t: (k) => k,
    pinnedList: () => [{ query: "tag:work", tags: [] }], recentList: () => [], setTimeout: (fn) => fn(), clearTimeout() {},
    recentRow: (text, o) => { picks.push(o); return fakeEl("div"); }, Event: class { constructor(type) { this.type = type; } },
  });
  input.dispatch("pointerdown", {});
  const pop = doc.body.children[0];
  check(picks.length > 0 && !pop.classList.contains("hidden"), "a click opens the list with the pinned search");
  picks[0]?.onPick();
  check(input.value === "tag:work" && pop.classList.contains("hidden"), "the pinned search is entered and the list is closed");
}

// The list of recent searches takes its name when it opens, so it follows a language switch.
{
  const doc = { body: fakeEl("body"), createElement: (t) => fakeEl(t) };
  const input = fakeEl("input");
  let name = "A";
  input.getAttribute = (k) => (k === "aria-label" ? name : ""); input.value = "";
  run(extractBlock(read("windowChrome.js"), "export function wireSearchSuggest(").replace("export ", "") + ";wireSearchSuggest(input);", {
    document: doc, window: fakeEl("window"), input, searchSuggestSeq: 0, flag: () => true, rememberSearch() {}, placePopover: (p) => p.classList.remove("hidden"), placeBelow() {}, t: (k) => k,
    pinnedList: () => [], recentList: () => ["term"], setTimeout: (fn) => fn(), clearTimeout() {},
    recentRow: () => fakeEl("div"), Event: class { constructor(type) { this.type = type; } },
  });
  name = "B";
  input.dispatch("pointerdown", {});
  check(doc.body.children[0].attrs["aria-label"] === "B", `the list is named like its field, got ${doc.body.children[0].attrs["aria-label"]}`);
}

// A confidential entry shows no picture while the vault is closed, in the grid and in the library.
{
  const box = run(extractBlock(read("tiles.js"), "export function tileMedia(").replace("export ", "")
    + extractBlock(read("libraryThumbs.js"), "export function thumbEl(").replace("export ", "") + ";globalThis.media = tileMedia; globalThis.thumb = thumbEl;", {
    mediaKind: (p) => (/mp4$/.test(p) ? "video" : "image"), hasImage: (p) => !!p.has_image, imageOf: () => "data:x", flag: () => true,
    thumbDot: () => ({ dot: true, dataset: {} }), videoSrc: (p) => p.icon_path, thumbSrc: () => "data:x", IMG_WAIT: "w", _activeVidObs: null,
    document: { createElement: (t) => fakeEl(t) },
  });
  const p = { id: "a", show_image: true, has_image: true, icon_path: "", file_path: "" };
  check(box.media(p).stored === "data:x", "an open entry shows its picture");
  const shut = box.media({ ...p, locked: true });
  check(!shut.has && !shut.stored && !shut.showKind, "a locked tile shows no stored picture");
  const clip = box.media({ id: "b", locked: true, icon_path: "C:/a.mp4", file_path: "" });
  check(!clip.showKind && !clip.showPath, "a locked tile shows no video either");
  check(box.thumb({ ...p, icon_path: "C:/a.mp4", locked: true }, new Map()).dot === true, "a locked library row shows a dot");
  // The folder tile's mini cards ask for the picture directly, and a drag hands out the path.
  const src = read("tiles.js");
  const box2 = run(extractBlock(src, "export function imageOf(").replace("export ", "") + extractBlock(src, "export function dragOutText(").replace("export ", "")
    + ";globalThis.pic = imageOf; globalThis.drag = dragOutText;", { imgCache: new Map([["a", "data:x"]]), imgCacheRev: new Map([["a", 0]]), imgPending: new Set(), dragRotationPeek: new Map(), invoke: async () => "" });
  check(box2.pic(p) === "data:x" && box2.pic({ ...p, locked: true }) === "" && box2.pic({ ...p, image: "data:y", locked: true }) === "", "a locked entry has no picture for any caller");
  check(box2.drag({ id: "a", file_path: "C:/a.pdf", text: "" }) === "C:/a.pdf" && box2.drag({ id: "a", file_path: "C:/a.pdf", text: "", locked: true }) === "", "a locked entry hands out no path");
}

// A preset swatch of the batch bar drops the free colour that still waits for its timer.
later(async () => {
  const src = extractBlock(readLibrary(), "function buildBatchColors(");
  for (const [bar, writer] of [["lib-batch-colors", "doBatch"], ["grid-batch-colors", "doGridBatch"]]) {
    let now = 0, timers = [], preset, free, pick;
    const writes = [];
    const writeTo = (name) => (action, extra) => { writes.push(`${name} ${action} ${extra.color}`); };
    const box = run(src + "\n;globalThis.build = buildBatchColors;", {
      COLORS: ["#111111", "#222222"], $: () => fakeEl(),
      libSelected: new Set(["a", "b"]), gridSelected: new Set(["a", "b"]),
      doBatch: writeTo("doBatch"), doGridBatch: writeTo("doGridBatch"),
      buildSwatches: (wrap, sel, onPreset, onFree) => { preset = onPreset; free = onFree; },
      openColorPop: (anchor, cur, onPick) => { pick = onPick; },
      setTimeout: (fn, ms) => timers.push({ fn, at: now + ms }),
      clearTimeout: (id) => { if (id) timers[id - 1].fn = null; },
    });
    const advance = (ms) => { now += ms; for (const tm of timers) if (tm.fn && tm.at <= now) { const fn = tm.fn; tm.fn = null; fn(); } };
    box.build(bar);
    free(fakeEl("button"), "#000000");
    pick("#aaaaaa");
    advance(100);
    preset("#222222");
    advance(300);
    check(writes.join() === `${writer} color #222222`, `${bar}: the preset clicked last stays, got ${writes.join()}`);
  }
});

// A section awaiting a promise that never settles would let node drain its loop and exit 0 unseen.
let guard;
const timedOut = new Promise((resolve) => { guard = setTimeout(() => { problems.push("an async check never finished"); resolve(); }, 3000); });
Promise.race([Promise.all(pending), timedOut]).then(() => {
  clearTimeout(guard);
  if (problems.length) {
    console.log(`small_ui_fixes_check: ${problems.length} problem(s)`);
    for (const p of problems) console.log(" -", p);
    process.exit(1);
  }
  console.log("small_ui_fixes_check: clean");
});

// An escaped quote in a page is part of the class name, so no rule ever matches it.
for (const page of require("fs").readdirSync(require("path").join(__dirname, "..", "..", "ui")).filter((f) => f.endsWith(".html"))) {
  const html = require("fs").readFileSync(require("path").join(__dirname, "..", "..", "ui", page), "utf8");
  if (/<[^>]*=\\["']/.test(html)) { console.error(`FAIL ${page}: an attribute with an escaped quote`); process.exitCode = 1; }
}
