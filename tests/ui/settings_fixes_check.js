// Settings and expert menu fixes, real extracted source in a node vm.
// Run:  node tests/ui/settings_fixes_check.js      Exit: 0 = clean, 1 = problems.
const { readExpert, extractBlock, problems, pending, check, later, run } = require("./main_window_fixes_lib.js");

const src = readExpert();
const block = (marker) => extractBlock(src, marker).replace(/^export /, "");

// Category reset: colour rows count as changed and are reset, and "done" is only said when
// nothing stayed changed.
later(async () => {
  const code = [block("export function isRowChanged("), block("export function changedKeysInGroup("),
    block("export async function resetExpertGroup(")].join("\n") + ";globalThis.api = { changedKeysInGroup, resetExpertGroup };";
  const make = (refuse) => {
    const toasts = [];
    const settings = { ui_texts: { outline: "#ff0000" }, ui_flags: {}, ui_values: {} };
    const sb = run(code, {
      settings, toasts, HEX_RE: /^#[0-9a-fA-F]{6}$/, EXPERT_COLORS: { outline: { def: "#2563eb" }, pen: { def: () => "#00ff00" } },
      groupFlags: () => [], confirmDialog: async () => true, t: (k) => k, toast: (m) => toasts.push(m),
      persistUiText: async (key, value) => { if (refuse) { toasts.push("error"); return false; } settings.ui_texts[key] = value; return true; },
      applyFlags: () => {}, applyValues: () => {}, renderViews: () => {}, renderGrid: async () => {}, fitAllTiles: () => {}, renderExpert: () => {},
    });
    return { api: sb.api, settings, toasts };
  };
  const group = { title: "g", colors: ["outline", "pen"] };
  let r = make(false);
  const changed = r.api.changedKeysInGroup(group);
  check(String(changed.colors) === "outline", "a changed colour row counts, an unset one does not");
  await r.api.resetExpertGroup(group, changed, 1);
  check(r.settings.ui_texts.outline === "#2563eb", "the category reset restores the colour");
  check(String(r.toasts) === "expertResetGroupDone", "a clean reset says done");
  r = make(true);
  await r.api.resetExpertGroup(group, r.api.changedKeysInGroup(group), 1);
  check(String(r.toasts) === "error", "a refused write keeps its error on screen");
});

Promise.all(pending).then(() => {
  for (const p of problems) console.log("FAIL: " + p);
  console.log(problems.length ? `${problems.length} problem(s)` : "OK");
  process.exit(problems.length ? 1 : 0);
});
