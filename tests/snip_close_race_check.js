// Screenshot editor close question vs. a new capture (ui/snipEditor.js): a capture that
// arrives while the user's own Save / Don't save / Cancel question is open joins that run, but
// the run must then behave like a replacing close, so the old edited image never lands on the
// clipboard after the new shot. Runs the real extracted source in a node vm.
// Run:  node tests/snip_close_race_check.js
const vm = require("vm");
const CTX_SHIM = require("./snip_ctx_shim.js");
const src = require("./ui_sources.js").mainWindowSource().replace(/\r\n/g, "\n");

function extractBlock(marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find ${marker} (source text changed?)`);
  // A marker that ends in the opening brace of the body may hold braces of its own (a destructured parameter).
  const braceStart = marker.endsWith("{") ? start + marker.length - 1 : src.indexOf("{", start);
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

function sandbox() {
  const sb = {
    log: [],
    answer: null,
    SE: { actions: { saveAs: async () => "C:\\x.png", saveToFolder: async () => "C:\\x.png" }, autoSaves: () => false, rev: 1, savedRev: 0 },
    t: (k) => k,
    setTimeout: (f) => setImmediate(f),
    $: () => ({ value: "png" }),
    snipEditFinishTextIfOpen() {},
    snipEditDirty: () => true,
    snipEditExportBlob: () => Promise.resolve({ size: 1, type: "image/png" }),
    snipEditDefaultFormat: () => "png",
    snipEditSyncDirty() {},
    snipEditApply: async (after, opts) => { sb.log.push("apply"); sb.applyOpts = opts; },
    snipEditCancel: () => { sb.log.push("cancel"); },
    answers: [],
    confirmDialog: () => new Promise((res) => { sb.answer = res; sb.answers.push(res); }),
  };
  vm.createContext(sb);
  vm.runInContext(CTX_SHIM, sb);
  const decl = "  let snipCloseRun = null;";
  const declStart = src.indexOf(decl);
  if (declStart === -1) throw new Error("could not find the close-run state (source text changed?)");
  const end = src.indexOf('$("snip-edit-close").addEventListener', declStart);
  if (end === -1) throw new Error("could not find the end of the close logic (source text changed?)");
  vm.runInContext(src.slice(declStart, end), sb);
  return sb;
}

const tick = () => new Promise((r) => setImmediate(r));

const finished = require("./finish_guard.js")();
(async () => {
  // A user close, then a capture during the question, answered Save: the old image is not applied.
  {
    const sb = sandbox();
    const user = sb.snipEditRequestClose();
    await tick();
    const capture = sb.snipEditRequestClose({ replacing: true });
    await tick();
    sb.answer(true);
    check("save: user close resolves true", await user, true);
    check("save: capture close resolves true", await capture, true);
    check("save: closes as a replacement, no clipboard apply", sb.log, ["cancel"]);
    // The flag must not leak into the next close.
    const again = sb.snipEditRequestClose();
    await tick();
    sb.answer("alt");
    await again;
    check("a later user close applies again", sb.log, ["cancel", "apply"]);
  }
  // Same with Don't save.
  {
    const sb = sandbox();
    const user = sb.snipEditRequestClose();
    await tick();
    const capture = sb.snipEditRequestClose({ replacing: true });
    await tick();
    sb.answer("alt");
    await user; await capture;
    check("dont save: closes as a replacement", sb.log, ["cancel"]);
  }
  // Cancel stays a cancel for both.
  {
    const sb = sandbox();
    const user = sb.snipEditRequestClose();
    await tick();
    const capture = sb.snipEditRequestClose({ replacing: true });
    await tick();
    sb.answer(false);
    check("cancel: user close false", await user, false);
    check("cancel: capture close false", await capture, false);
    check("cancel: nothing closed", sb.log, []);
  }
  // Untouched paths: a lone user close applies, a lone replacing close cancels.
  {
    const sb = sandbox();
    const user = sb.snipEditRequestClose();
    await tick();
    sb.answer("alt");
    await user;
    check("lone user close applies", sb.log, ["apply"]);
  }
  {
    const sb = sandbox();
    const cap = sb.snipEditRequestClose({ replacing: true });
    await tick();
    sb.answer("alt");
    await cap;
    check("lone replacing close cancels", sb.log, ["cancel"]);
  }
  // A stale run from an earlier session is dropped when a session opens, so the next close asks
  // again instead of joining a run whose question nobody can answer any more.
  {
    const sb = sandbox();
    const stale = sb.snipEditRequestClose();
    await tick();
    check("drop: the stale run is waiting", sb.answers.length, 1);
    check("drop: the function exists", typeof sb.snipEditDropCloseRun, "function");
    if (typeof sb.snipEditDropCloseRun === "function") {
      sb.snipEditDropCloseRun();
      const fresh = sb.snipEditRequestClose();
      await tick();
      check("drop: a new close starts its own run", fresh !== stale, true);
      check("drop: and asks again", sb.answers.length, 2);
      sb.answer("alt");
      await fresh;
      check("drop: the new run completes on its own", sb.log, ["apply"]);
      sb.answers[0](false);
      await stale;
    }
  }
  // The old run finishing later must not clear a newer run or its replacing flag.
  {
    const sb = sandbox();
    const old = sb.snipEditRequestClose();
    await tick();
    if (typeof sb.snipEditDropCloseRun === "function") {
      sb.snipEditDropCloseRun();
      const newer = sb.snipEditRequestClose({ replacing: true });
      await tick();
      sb.answers[0](false); // the old run ends now
      await old;
      await tick();
      const joined = sb.snipEditRequestClose();
      check("old finally: a newer run is still the one joined", joined === newer, true);
      sb.answers[1]("alt");
      await newer;
      check("old finally: the newer run keeps its replacing flag", sb.log, ["cancel"]);
    } else {
      check("old finally: drop function exists", false, true);
    }
  }
  // Save of an auto-saved shot: the picture that was just saved is handed on, so the close does not
  // encode it a second time for the clipboard.
  {
    const sb = sandbox();
    sb.SE.autoSaves = () => true;
    const blob = { size: 7 };
    sb.snipEditExportBlob = () => Promise.resolve(blob);
    const run = sb.snipEditRequestClose();
    await tick();
    sb.answer(true);
    check("auto save: the close resolves true", await run, true);
    const done = sb.applyOpts && sb.applyOpts.done;
    check("auto save: the saved picture goes on to the close", [done && done.blob === blob, done && done.rev], [true, 1]);
    check("auto save: the file is not written twice", sb.applyOpts && sb.applyOpts.writeFile, false);
  }
  // Work done while the file is being written is not in the file: the editor stays open with it.
  for (const auto of [true, false]) {
    for (const during of ["edit", "drag"]) {
      const sb = sandbox();
      sb.SE.autoSaves = () => auto;
      let finishSave;
      const slow = () => new Promise((res) => { finishSave = () => res("C:\\x.png"); });
      sb.SE.actions = { saveToFolder: slow, saveAs: slow };
      const run = sb.snipEditRequestClose();
      await tick();
      sb.answer(true);
      await tick(); await tick();
      if (during === "edit") sb.SE.rev++; else sb.SE.drag = { kind: "draw" };
      finishSave();
      const label = `${auto ? "auto save" : "save as"}, ${during} during the save`;
      check(`${label}: not closed`, [await run, sb.log], [false, []]);
      check(`${label}: the saved revision is remembered`, sb.SE.savedRev, 1);
    }
  }
  // A close whose edit is still being encoded when a new capture lands: the old edit goes to the old
  // shot's file under the old stem, never to the new shot's, and its clipboard copy is dropped.
  {
    const make = () => {
      const calls = { save: [], copy: [], del: [] };
      const sb = {
        calls,
        SE: { ops: [{ tool: "rect" }], rev: 1, tool: "rect", onClose: null },
        t: (k) => k,
        toast() {},
        errToast() {},
        optFlag: () => true,
        Promise,
        snipEditFinishTextIfOpen() {},
        snipEditClose() {},
        snipCopyImage: (img) => { calls.copy.push(img.tag); return Promise.resolve(); },
        invokeImage: async (name, img, args) => { calls.save.push({ name, tag: img.tag, stem: args.stem, replace: args.replace }); return args.replace; },
        invoke: async (name, args) => { calls.del.push({ name, path: args.path }); },
        snipEditExportBlob: () => new Promise((res) => { sb.release = () => res({ tag: "old-edit" }); }),
      };
      vm.createContext(sb);
      vm.runInContext(CTX_SHIM, sb);
      vm.runInContext('let pendingSnipPath = "C:\\\\shots\\\\old.png"; let pendingSnipStem = "Screenshot-old"; let snipCaptureGen = 1;', sb);
      for (const marker of [
        "async function snipEditApply(after, { writeFile = true, done: ready = null } = {}) {",
        "async function saveSnipToFolder(image, shot = { oldPath: pendingSnipPath, stem: pendingSnipStem, gen: snipCaptureGen }) {",
        "async function onSnipShotClose(editedBytes, { writeFile = true } = {}) {",
      ]) vm.runInContext(extractBlock(marker), sb);
      sb.SE.onClose = sb.onSnipShotClose;
      return sb;
    };
    // Without a new capture the edit replaces its own file and reaches the clipboard.
    {
      const sb = make();
      const apply = sb.snipEditApply(undefined, { writeFile: true });
      await tick();
      sb.release();
      await apply;
      check("quiet close: saved over its own file", sb.calls.save, [{ name: "save_screenshot_now", tag: "old-edit", stem: "Screenshot-old", replace: "C:\\shots\\old.png" }]);
      check("quiet close: copied to the clipboard", sb.calls.copy, ["old-edit"]);
    }
    // A capture lands before the encode resolves.
    {
      const sb = make();
      const apply = sb.snipEditApply(undefined, { writeFile: true });
      await tick();
      vm.runInContext('snipCaptureGen++; pendingSnipPath = "C:\\\\shots\\\\new.png"; pendingSnipStem = "Screenshot-new";', sb);
      sb.release();
      await apply;
      check("racing capture: the old edit replaces the old file under the old stem", sb.calls.save, [{ name: "save_screenshot_now", tag: "old-edit", stem: "Screenshot-old", replace: "C:\\shots\\old.png" }]);
      check("racing capture: the stale edit never reaches the clipboard", sb.calls.copy, []);
      check("racing capture: the new shot keeps its own path", vm.runInContext("pendingSnipPath", sb), "C:\\shots\\new.png");
      check("racing capture: nothing deleted", sb.calls.del, []);
    }
  }
  // Every annotation undone and Done before the next live copy: the clipboard still holds the
  // annotated picture, so the close copies the clean one. No file is written for it.
  {
    const make = () => {
      const calls = { save: [], copy: [], close: [] };
      const sb = {
        calls,
        SE: { active: true, ops: [], rev: 0, tool: "rect", onClose: null, drag: null, textEdit: null, showRaw: false },
        t: (k) => k,
        toast() {},
        errToast() {},
        optFlag: () => true,
        Promise,
        snipLiveCopyGen: 0,
        SNIP_LIVE_COPY_MS: 1,
        snipEditFinishTextIfOpen() {},
        snipEditClose() {},
        snipCopyImage: (img, transient) => { calls.copy.push([img.tag, transient]); return Promise.resolve(); },
        invokeImage: async (name, img) => { calls.save.push(img.tag); return "C:\\x.png"; },
        invoke: async () => {},
        snipEditExportBlob: () => Promise.resolve({ tag: sb.SE.ops.length ? "annotated" : "clean" }),
      };
      vm.createContext(sb);
      vm.runInContext(CTX_SHIM, sb);
      vm.runInContext('let pendingSnipPath = "C:\\\\shots\\\\old.png"; let pendingSnipStem = "Screenshot-old"; let snipCaptureGen = 1;', sb);
      for (const marker of [
        "async function snipEditLiveCopy() {",
        "async function snipEditApply(after, { writeFile = true, done: ready = null } = {}) {",
        "async function saveSnipToFolder(image, shot = { oldPath: pendingSnipPath, stem: pendingSnipStem, gen: snipCaptureGen }) {",
        "async function onSnipShotClose(editedBytes, { writeFile = true } = {}) {",
      ]) vm.runInContext(extractBlock(marker), sb);
      sb.SE.onClose = (bytes, opts) => { calls.close.push(opts); return sb.onSnipShotClose(bytes, opts); };
      return sb;
    };
    {
      const sb = make();
      sb.SE.ops = [{ tool: "rect" }];
      await sb.snipEditLiveCopy();
      sb.SE.ops = [];
      await sb.snipEditApply();
      await tick();
      check("undo all: the clean picture replaces the annotated copy", sb.calls.copy, [["annotated", true], ["clean", false]]);
      check("undo all: no file written", sb.calls.save, []);
      check("undo all: the opener hears nothing was edited", sb.calls.close, [{ writeFile: false, edited: false }]);
    }
    {
      const sb = make();
      await sb.snipEditApply();
      await tick();
      check("no stroke: nothing copied", sb.calls.copy, []);
      check("no stroke: no file written", sb.calls.save, []);
    }
  }
  finished();
  if (problems.length) {
    console.error("FAIL\n" + problems.join("\n"));
    process.exit(1);
  }
  console.log("snip close race check ok");
})();
