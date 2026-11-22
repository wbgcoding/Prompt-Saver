// Screenshot editor (ui/snipEditor.js), real extracted source in a node vm:
//   1. The live clipboard copy encodes asynchronously (toBlob) and drops a result that went stale:
//      an edit or the close that arrives while the image is still being encoded must not let that
//      copy reach the clipboard (a live copy never lands after the copy made on close).
// Run:  node tests/ui/snip_cancel_check.js      Exit: 0 = clean, 1 = problems.
const vm = require("vm");
const src = require("../ui_sources.js").mainWindowSource().replace(/\r\n/g, "\n");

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

// ---- 1. live copy -------------------------------------------------------------------------
function liveSandbox() {
  const timers = [];
  const sb = {
    SE: { active: true, drag: null, textEdit: null, showRaw: false, rev: 0, mode: "" },
    calls: [], timers,
    setTimeout: (fn) => { timers.push(fn); return timers.length; },
    clearTimeout: (id) => { if (id) timers[id - 1] = null; },
    errToast() {},
    snipEditSyncDirty() {},
    invoke: (cmd, args) => { sb.calls.push({ cmd, args }); return Promise.resolve(); },
    // An export canvas whose toBlob answers later, like a real encode, and a FileReader to match.
    snipEditExportCanvas: () => ({ toBlob: (cb) => setTimeout(() => cb({ size: 1 }), 20) }),
    snipEditExportDataUrl: () => "data:image/png;base64,SYNC",
    FileReader: class {
      readAsDataURL() { setTimeout(() => { this.result = "data:image/png;base64,AAAA"; this.onload(); }, 1); }
    },
    Promise, Error,
  };
  vm.createContext(sb);
  vm.runInContext("let snipCopyChain = Promise.resolve();" + extractBlock("function snipCopyImage(dataUrl, transient) {"), sb);
  const from = src.indexOf("  const SNIP_LIVE_COPY_MS");
  const to = src.indexOf("  function snipEditNoteChange()");
  if (from === -1 || to === -1) throw new Error("could not find the live copy state (source text changed?)");
  vm.runInContext(src.slice(from, to), sb);
  vm.runInContext(extractBlock("function snipEditNoteChange() {"), sb);
  vm.runInContext(extractBlock("async function snipEditLiveCopy() {"), sb);
  if (src.includes("function snipEditExportDataUrlAsync(")) vm.runInContext(extractBlock("function snipEditExportDataUrlAsync("), sb);
  return sb;
}

async function liveCopyChecks() {
  // The encode result reaches the clipboard as a png data URL, transient.
  {
    const sb = liveSandbox();
    await vm.runInContext("snipEditLiveCopy()", sb);
    check("one live copy", sb.calls.length, 1);
    const a = sb.calls[0] && sb.calls[0].args;
    check("a png data URL is copied", typeof (a && a.dataUrl) === "string" && a.dataUrl.startsWith("data:image/png;base64,"), true);
    check("the live copy is transient", a && a.transient, true);
  }
  // An edit during the encode: the stale result is dropped, the new timer makes the one copy.
  {
    const sb = liveSandbox();
    const run = vm.runInContext("snipEditLiveCopy()", sb);
    await sleep(5);
    vm.runInContext("snipEditNoteChange()", sb);
    await run;
    check("a copy encoded before a newer edit is dropped", sb.calls.length, 0);
    const pending = sb.timers.filter(Boolean);
    check("the edit armed one new live copy", pending.length, 1);
    await pending[0]();
    check("exactly one copy after the edit's own timer", sb.calls.length, 1);
  }
  // The close during the encode: nothing is copied at all.
  {
    const sb = liveSandbox();
    const run = vm.runInContext("snipEditLiveCopy()", sb);
    await sleep(5);
    sb.SE.active = false;
    vm.runInContext("snipEditCancelLiveCopy()", sb);
    await run;
    check("a close during the encode leaves the clipboard alone", sb.calls.length, 0);
  }
}

(async () => {
  try {
    await liveCopyChecks();
  } catch (e) {
    problems.push(String((e && e.stack) || e));
  }
  if (problems.length) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log("snip_cancel_check: ok");
})();
