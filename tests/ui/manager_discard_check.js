// Media manager (ui/manager.js): the undo of a partial discard restores only the files that
// really moved, and a double click on a per-row restore sends one call. Runs the real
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
const UNDO_TOAST_FALLBACK_MS = 8000;
var settings = { ui_values: { undoToastMs: 5000 } };
const fill = (k) => k;
const t = (k) => k;
`;

function makeSandbox(invokeFn) {
  const sb = {
    toasts: [], calls: [],
    toast(msg, action) { sb.toasts.push({ msg, action }); },
    errToast() {},
    invoke: (cmd, args) => { sb.calls.push([cmd, args]); return invokeFn(cmd, args, sb); },
    loadList: async () => { vm.runInContext('files = [{ name: "b" }];', sb); },
  };
  vm.createContext(sb);
  vm.runInContext(prefix + extractBlock("async function restoreNames(names, announce) {")
    + extractBlock("async function discardNames(names) {"), sb);
  return sb;
}
const restoredNames = (sb) => sb.calls.filter((c) => c[0] === "media_restore").map((c) => c[1].name);
const msgs = (sb) => sb.toasts.map((x) => x.msg);

(async () => {
  // A partial discard: "a" moved, "b" stayed (locked). The undo must ask for "a" only.
  {
    const sb = makeSandbox(async (cmd, args) => {
      if (cmd === "media_discard") return [1, 24];
      if (cmd === "media_restore") return args.name === "a";
      throw new Error("unexpected " + cmd);
    });
    await sb.discardNames(["a", "b"]);
    check("partial discard: failure notice shown", msgs(sb).includes("mmDeleteFailed"), true);
    const undo = sb.toasts.find((x) => x.action);
    check("partial discard: undo notice offered", !!undo, true);
    sb.toasts.length = 0;
    if (undo) await undo.action.onClick();
    check("partial undo: only the moved file is restored", restoredNames(sb), ["a"]);
    check("partial undo: no restore failure notice", msgs(sb).includes("mmRestoreFailed"), false);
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

  for (const p of problems) console.log("FAIL", p);
  console.log(problems.length ? `${problems.length} problem(s)` : "PASS");
  process.exit(problems.length ? 1 : 0);
})();
