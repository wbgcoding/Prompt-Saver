// The "what's new" notice at the start (ui/main.js and ui/about.js, real extracted sources): it
// comes after the start questions and only with the window on screen, and a size just below the
// next unit never shows a thousands separator.
// Run:  node tests/ui/start_notice_check.js      Exit: 0 = clean, 1 = problems.
// UI_CHECK_DIR points it at another copy of ui/.
const { read, extractBlock, problems, check, later, pending, run } = require("./main_window_fixes_lib.js");
const tick = () => new Promise((r) => setTimeout(r, 0));

later(async () => {
  const main = read("main.js"), about = read("about.js"), core = read("core.js");
  const from = main.indexOf("      invoke(\"show_main_window\")");
  const chain = main.slice(from, main.indexOf("    setTimeout(reveal, 1500);")).replace(/\n    \};\s*$/, "\n");
  const check1 = about.indexOf("invoke(\"whats_new_check\")");
  const direct = !about.includes("tellWhatsNew = () => ");
  const code = core.slice(core.indexOf("let windowUp = false;"), core.indexOf("// An unprompted notice")).replace(/export /g, "") + "\n"
    + extractBlock(main, "function startRise(") + "\n" + extractBlock(main, "async function runGuarded(") + "\n"
    + "const whatsNewNotice = () => invoke('whats_new_check');\nthis.go = () => {" + (direct ? "whatsNewNotice();" : "") + chain + "};";
  check(check1 > 0, "the what's-new call is gone from about.js");
  for (const tray of [false, true]) {
    const calls = [];
    let answer, showing = null;
    const quiet = async () => {};
    const sb = run(code, {
      invoke: async (cmd) => { calls.push(cmd); return cmd === "show_main_window" ? !tray : null; },
      rise() {}, prepareRise: () => () => {}, gridEl: {}, document: { hidden: false }, showNotices() {}, errToast(e) { problems.push(String(e)); },
      window: { addEventListener() {}, removeEventListener() {} }, listen: (name, fn) => { if (name === "main-showing") showing = fn; },
      requestEditImage() {}, offerTakeover: () => new Promise((r) => { answer = r; }), seedExamplesIfNeeded: quiet, renderGrid: quiet,
      warnStoreUnsealed: quiet, warnSettingsWriteFailed: quiet, warnDataDirSyncFolder: quiet, maybeAskUpdateConsent: quiet,
      maybeOpenFirstRunTour: quiet, maybeOfferEditorDraftRecovery: quiet,
    });
    const asked = () => calls.includes("whats_new_check");
    sb.go();
    await tick();
    check(!asked(), `${tray ? "tray" : "window"}: the notice comes while the takeover question is open`);
    answer();
    await tick(); await tick();
    if (tray) {
      check(!asked(), "tray: the notice comes before the window was ever shown");
      showing();
      await tick();
    }
    check(asked(), `${tray ? "tray" : "window"}: the notice never comes`);
  }
});

later(async () => {
  const src = read("floatShared.js");
  const code = extractBlock(src, "export function fmtBytes(").replace("export ", "") + "\nthis.f = fmtBytes;";
  const { f } = run(code, { sizeUnit: (u) => u, fmtNum: (n, d) => new Intl.NumberFormat("en", { minimumFractionDigits: d, maximumFractionDigits: d }).format(n) });
  for (const n of [1000 * 1024 - 1, 1000 * 1024 * 1024 - 1]) check(!f(n).includes(","), `${n} bytes: ${f(n)}`);
  check(f(999 * 1024) === "999.0 KB", `999 KB: ${f(999 * 1024)}`);
});

const finished = require("../finish_guard.js")();
(async () => {
  await Promise.all(pending);
  finished();
  for (const p of problems) console.log("FAIL " + p);
  console.log(problems.length ? `start_notice_check: ${problems.length} problem(s)` : "start_notice_check: ok");
  process.exit(problems.length ? 1 : 0);
})();
