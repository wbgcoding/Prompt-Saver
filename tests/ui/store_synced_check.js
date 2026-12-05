// The folder sync imported something behind the main window (ui/main.js, the
// "store-synced" listener): the window has to refetch the state and redraw, or it
// keeps showing (and later saving back) what it fetched before the import.
//
// main.js is one big module with boot code, so the real source text of the listener
// body is extracted and run in a vm against a scripted backend.
// Run:  node tests/ui/store_synced_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const src = require(path.join(__dirname, "..", "ui_sources.js")).mainWindowSource().replace(/\r\n/g, "\n");
// A burst of announcements is debounced; the listener schedules `onStoreSynced`, whose body is
// what runs once the burst has settled.
const marker = "const onStoreSynced = ";
const start = src.indexOf(marker);
if (start === -1 || !/listen\("store-synced", \(\) => \{[^}]*setTimeout\(onStoreSynced, \d+\)/.test(src)) {
  console.log("FAIL: ui/main.js has no debounced store-synced listener");
  process.exit(1);
}
const fnStart = start + marker.length;
const braceStart = src.indexOf("{", fnStart);
let depth = 0;
let end = -1;
for (let i = braceStart; i < src.length; i++) {
  if (src[i] === "{") depth++;
  else if (src[i] === "}" && --depth === 0) { end = i + 1; break; }
}
const handlerSrc = src.slice(fnStart, end);

async function run(libraryHidden, captureChanged = false) {
  const calls = [];
  const sandbox = {
    renderGrid: async (skipFetch) => { calls.push(skipFetch ? "grid:cached" : "grid:fetch"); },
    renderLibrary: () => { calls.push("library"); },
    document: { body: { classList: { contains: () => captureChanged } } },
    flag: () => true,
    applyFlags: () => { calls.push("flags"); },
    renderExpert: () => { calls.push("expert"); },
    $: () => ({ classList: { contains: () => false } }),
    libraryEl: { classList: { contains: () => libraryHidden } },
  };
  vm.createContext(sandbox);
  const handler = vm.runInContext("(" + handlerSrc + ")", sandbox);
  await handler();
  return calls;
}

(async () => {
  const problems = [];
  const closed = await run(true);
  if (closed.join() !== "grid:fetch") problems.push("closed library: expected one fetching grid render, got " + closed.join());
  const open = await run(false);
  if (open.join() !== "grid:fetch,library") problems.push("open library: expected grid fetch then library render, got " + open.join());
  const captureChanged = await run(true, true);
  if (captureChanged.join() !== "grid:fetch,flags,expert") problems.push("capture flag change must update the body and open expert menu");
  if (problems.length) {
    problems.forEach((p) => console.log("FAIL: " + p));
    process.exit(1);
  }
  console.log("ok");
})();
