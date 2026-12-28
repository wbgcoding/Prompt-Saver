// Small windows: the float button reads its entry again after the library changed behind it and
// leaves its live region alone, and the tray filter waits for an input method and takes a
// cancelled hand-off down again. Runs the real extracted sources in a node vm.
// Run:  node tests/ui/side_windows_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.join(__dirname, "..", "..");
const read = (...p) => fs.readFileSync(path.join(root, ...p), "utf8").replace(/\r\n/g, "\n");
const problems = [];
const check = (ok, text) => { if (!ok) problems.push(text); };
const finished = require("../finish_guard.js")();

function block(src, head) {
  const at = src.indexOf(head);
  const end = src.indexOf("\n}\n", at);
  if (at === -1 || end === -1) throw new Error(`could not find ${head} (source text changed?)`);
  return src.slice(at, end + 2);
}

// The introduction survives a grid drawn again; dialogs hand the focus back on every way out.
function tourAndDialogs() {
  const node = (name) => ({ name, isConnected: true, marks: new Set(), getBoundingClientRect: () => ({ left: 0, right: 0, top: 0, bottom: 0 }) });
  const withClass = (n) => { n.classList = { add: (c) => n.marks.add(c), remove: (c) => n.marks.delete(c), contains: (c) => n.marks.has(c) }; return n; };
  const page = { input: withClass(node("input")), tile: withClass(node("tile")) };
  const parts = {};
  const placed = [];
  const src = read("ui", "tour.js").split("\n").filter((l) => !l.startsWith("import ")).join("\n").replace(/export /g, "").replace(/^let /gm, "var ");
  const sb = {
    TOUR_STEPS: [], t: (k) => k, toast() {}, trapTabWithin() {}, hideSettings() {}, saveUiState: async () => {}, EXPERT_ACTIONS: {},
    placePopover: () => placed.push(sb.tourTarget?.name), MutationObserver: class { observe() {} disconnect() {} }, window: {},
    document: { querySelector: (s) => page[s] || null, addEventListener() {}, removeEventListener() {} },
    $: (id) => (parts[id] ||= withClass({ marks: new Set(["hidden"]), focus() {} })),
  };
  vm.createContext(sb);
  vm.runInContext(src, sb);
  sb.tourSteps = [{ target: "input", hintKey: "a" }, { target: "tile", hintKey: "b" }];
  try {
    sb.tourGoto(1);
    page.tile.isConnected = false;
    page.tile = withClass(node("new tile"));
    sb.placeTourHint();
    check(page.tile.marks.has("tour-target") && placed.at(-1) === "new tile", "tour: the hint does not follow the redrawn tile");
    sb.tourGoto(0);
    page.tile = null;
    sb.tourGoto(1);
    check(sb.tourSteps.length === 1 && sb.tourTarget === page.input, "tour: a gone tile keeps its hint");
  } catch (e) { problems.push(`tour: ${e.message}`); }

  const help = read("ui", "helpView.js");
  check(!/helpEl\.classList\.add\("hidden"\)/.test(help), "help: a close path drops the focus");
  check(/debounced\(\(\) => \{ renderHelp\(\); \$\("help-body"\)\.scrollTop = 0; \}\)/.test(help), "help: a new query keeps the old scroll position");
  for (const [file, open, close] of [["dictation.js", "export function openLangsModal(", "export function closeLangsModal("], ["whisperModels.js", "export async function openWhisperModels(", "export function closeWhisperModels("]]) {
    const text = read("ui", file);
    const o = block(text, open);
    check(o.includes("rememberOpener(") && o.indexOf("rememberOpener(") < o.indexOf('classList.remove("hidden"'), `${file}: the opener is not remembered before the dialog shows`);
    check(block(text, close).includes("hideRestoringFocus("), `${file}: closing drops the focus`);
  }
  const about = read("ui", "about.js");
  check((about.match(/rememberOpener\(updateModal\.root\)/g) || []).length === 2 && about.includes("hideRestoringFocus(updateModal.root)"), "about.js: the update dialog drops the focus");
}

async function main() {
  tourAndDialogs();
  const floating = read("ui", "floating.js");
  // The pill: the event the backend sends after a swap makes it read the entry again.
  const line = floating.split("\n").find((l) => l.startsWith('listen("prompts-reloaded"'));
  let loads = 0;
  if (line) vm.runInNewContext(line, { listen: (_n, fn) => fn({}), loadName: async () => { loads += 1; } });
  check(loads === 1, "pill: a replaced library does not reload the entry");
  for (const [file, head] of [["store_data_dir_lock.rs", "fn refresh_after_store_swap("], ["vault_export.rs", "fn refresh_after_import("], ["md_sync_poll.rs", "fn notify(&self, refresh: StoreSyncRefresh<'_>) {\n"]]) {
    const src = read("src-tauri", "src", file);
    const at = src.indexOf(head);
    const end = src.slice(at).search(/\n {0,4}\}\n/);
    check(at >= 0 && src.slice(at, at + end).includes('emit("prompts-reloaded"'), `${file}: ${head}...) does not tell the float buttons`);
  }

  // Applying the texts must not announce "Copied!".
  const els = {};
  const el = () => ({ textContent: "", title: "", setAttribute() {} });
  const sb = {
    resolveLang: () => "en", LANGS: {}, compactTexts: () => ({ copied: "Copied!" }), copiedText: "", pillTexts: null,
    document: { documentElement: {}, getElementById: (id) => (els[id] ||= el()), querySelectorAll: () => [] },
    parkedBadge: el(), mediaBar: { setLabels() {} },
  };
  vm.createContext(sb);
  vm.runInContext(block(floating, "function applyTexts("), sb);
  sb.applyTexts({ language: "en" });
  check(!els.feedback || els.feedback.textContent === "", "pill: applying the texts writes into the live region");
  check(sb.copiedText === "Copied!", "pill: the copy text is not set");

  // Tray filter.
  const tray = read("ui", "tray.js");
  const calls = [];
  const keys = {};
  const t = {
    calls, closed: false, searchEl: { value: "" }, setTimeout: () => 1, clearTimeout() {}, HANDOFF_MAX_MS: 3000,
    handover: null, tailSent: false, tailTimer: 0, rows: [], active: -1,
    close: () => calls.push("close"), setActive() {}, activate() {},
    invoke: async (cmd, args) => { calls.push(args ? `${cmd} ${args.query}` : cmd); },
    document: { addEventListener: (type, fn) => { keys[type] = fn; } },
  };
  vm.createContext(t);
  const from = tray.indexOf("function sendTail()");
  const to = tray.indexOf("// Grace period");
  vm.runInContext(tray.slice(from, to), t);
  t.searchEl.value = "n";
  t.onSearchInput({ isComposing: true });
  check(calls.length === 0, `tray: a half-composed letter starts the hand-off (${calls})`);
  t.searchEl.value = "日本";
  t.onSearchInput({});
  check(calls.join("|") === "tray_open_launcher 日本", `tray: after the composition: ${calls}`);
  check(/addEventListener\("compositionend", onSearchInput\)/.test(tray), "tray: the end of a composition starts nothing");
  keys.keydown({ key: "Escape", preventDefault() {} });
  t.sendTail();
  await new Promise((r) => setImmediate(r));
  check(calls.includes("launcher_close"), "tray: Escape leaves the launcher under construction alive");
  check(!calls.some((c) => c.startsWith("tray_launcher_prefill")), "tray: a cancelled hand-off still passes the text on");

  // A composing Escape is held before any window or dialog handler sees it.
  const shared = read("ui", "floatShared.js");
  const g = { window: null };
  vm.createContext(g);
  vm.runInContext(block(shared, "export function holdComposingEscape(").replace("export ", ""), g);
  for (const [composing, held] of [[true, 1], [false, 0]]) {
    let stopped = 0;
    g.holdComposingEscape({ key: "Escape", isComposing: composing, stopImmediatePropagation: () => { stopped += 1; } });
    check(stopped === held, `Escape, composing ${composing}: held ${stopped} times`);
  }
  check(/window\.addEventListener\?\.\("keydown", holdComposingEscape, true\)/.test(shared), "the Escape guard is not registered");
}

main().then(() => {
  finished();
  if (problems.length) {
    console.error("side_windows_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("side_windows_check: ok");
}).catch((e) => { console.error(e); process.exit(1); });
