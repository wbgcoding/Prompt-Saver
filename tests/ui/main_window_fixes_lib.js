// Shared helpers of the main-window fix checks (the sections live in main_window_fixes_*.js,
// run in order by main_window_fixes_check.js).
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const uiDir = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const read = (name) => fs.readFileSync(path.join(uiDir, name), "utf8").replace(/\r\n/g, "\n");
// The editor is split into several modules; its checks read the parts as one text, in source order.
const readEditor = () => ["editorKernel.js", "editorFields.js", "editorDraft.js", "editorSession.js", "editorVault.js", "editorMd.js", "editorHistory.js", "editorFile.js", "editorRotate.js", "editorBind.js", "editor.js"]
  .map((n) => read(n)).join("\n");
// The library is split into several modules; its checks read the parts as one text, in source order.
const readLibrary = () => ["libraryKernel.js", "libraryThumbs.js", "libraryFilters.js", "librarySearch.js", "libraryList.js", "libraryBatch.js", "libraryCopy.js", "libraryBind.js"]
  .map((n) => read(n)).join("\n").replace(/^import .*$/gm, "");
// The expert menu is split into several modules; its checks read them as one text.
const readExpert = () => ["expertMenu.js", "expertMenuRegistry.js", "expertMenuRows.js", "expertMenuLive.js", "expertMenuControls.js"]
  .filter((n) => fs.existsSync(path.join(uiDir, n))).map(read).join("\n");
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
const later = (fn) => { pending.push(fn().catch((e) => problems.push(String(e.message || e)))); };
const section = (fn) => { try { fn(); } catch (e) { problems.push(String(e.message || e)); } };
const run = (code, sandbox) => { vm.createContext(sandbox); vm.runInContext(code, sandbox); return sandbox; };

module.exports = { read, readEditor, readLibrary, readExpert, extractBlock, problems, check, pending, later, section, run };
