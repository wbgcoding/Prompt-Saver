// Library, grid and editor behaviour around the keyboard, tags, the chain and local search
// (real extracted source of ui/*.js in node vms).
// Run:  node tests/ui/library_keyboard_check.js      Exit: 0 = clean, 1 = problems.
// UI_CHECK_DIR points it at another copy of ui/.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const UI = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const read = (rel) => fs.readFileSync(path.join(UI, rel), "utf8").replace(/\r\n/g, "\n");

// The text from `marker` to the end of the brace block that follows its parameter list.
function extractBlock(src, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find (source text changed?): ${marker}`);
  let i = src.indexOf("(", start), depth = 0;
  for (; i < src.length; i++) {
    if (src[i] === "(") depth++;
    else if (src[i] === ")" && --depth === 0) break;
  }
  for (i = src.indexOf("{", i), depth = 0; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) break;
  }
  return src.slice(start, i + 1);
}
// A top-level function of a UI file, without its export keyword.
const fn = (file, name) => {
  const src = read(file);
  const marker = [`async function ${name}(`, `function ${name}(`].find((m) => src.includes(m));
  if (!marker) throw new Error(`no function ${name} in ${file}`);
  return extractBlock(src, marker);
};
// Runs the code in a fresh context over `globals` and hands back the context.
const load = (globals, code) => {
  const sandbox = vm.createContext(globals);
  vm.runInContext(code, sandbox);
  return sandbox;
};

const problems = [];
const check = (ok, msg) => { if (!ok) problems.push(msg); };
const cases = [];
const test = (name, run) => cases.push({ name, run });
setImmediate(async () => {
  for (const c of cases) {
    try { await c.run(); } catch (e) { problems.push(`${c.name}: ${e.stack || e}`); }
  }
  if (problems.length) {
    console.error("library_keyboard_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("library_keyboard_check: ok");
});

// ---- A tag's length is counted in characters, as the backend counts it
test("tag length in characters", () => {
  const sb = load({
    modalState: { tags: [] }, TAG_MAX_LEN: 60, tagKey: (s) => s.toLowerCase(),
    allTags: () => [], renderTagChips() {},
  }, fn("tags.js", "addTagToModal"));
  const emoji = "\u{1F600}".repeat(31); // 31 characters, 62 UTF-16 units
  check(sb.addTagToModal(emoji) === true, "a tag of 31 emoji is added");
  check(sb.modalState.tags[0] === emoji, "it is stored unchanged");
  check(sb.addTagToModal("a".repeat(61)) === false, "61 characters are still refused");
});
