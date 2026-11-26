// Right-click: the blanket context menu block lets text fields keep the native menu
// (cut, copy, paste) and still blocks everything else. Runs the real helper in a node vm and
// checks that every window script with the blanket block routes through it.
// Run:  node tests/ui/native_ctx_text_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const uiDir = path.join(__dirname, "..", "..", "ui");
const read = (n) => fs.readFileSync(path.join(uiDir, n), "utf8").replace(/\r\n/g, "\n");
const problems = [];
const src = read("floatShared.js");
const at = src.indexOf("export function blockNativeContextMenu(");
if (at === -1) throw new Error("could not find blockNativeContextMenu (source text changed?)");
let depth = 0, end = -1;
for (let i = src.indexOf("{", at); i < src.length; i++) {
  if (src[i] === "{") depth++;
  else if (src[i] === "}" && --depth === 0) { end = i + 1; break; }
}
const code = src.slice(at, end).replace("export function", "function");
// A target whose closest() answers for the text-field selector only.
const sb = { Element: class {} };
vm.createContext(sb);
vm.runInContext(code + "\nthis.fn = blockNativeContextMenu;", sb);
const target = (isText) => Object.assign(new sb.Element(), { closest: (sel) => (isText && /textarea/.test(sel) ? {} : null) });
const ev = (t) => ({ target: t, prevented: false, preventDefault() { this.prevented = true; } });
let e = ev(target(true)); sb.fn(e);
if (e.prevented) problems.push("a text field right-click was blocked");
e = ev(target(false)); sb.fn(e);
if (!e.prevented) problems.push("a tile right-click was not blocked");
e = ev(null); sb.fn(e);
if (!e.prevented) problems.push("a right-click without an element target was not blocked");

for (const f of ["main.js", "folder.js", "snip.js"]) {
  const s = read(f);
  if (/addEventListener\("contextmenu", \(e\) => e\.preventDefault\(\)\)/.test(s)) problems.push(`${f} still blocks every right-click`);
  if (!/addEventListener\("contextmenu", blockNativeContextMenu\)/.test(s)) problems.push(`${f} does not use blockNativeContextMenu`);
}
if (problems.length) { console.error(problems.join("\n")); process.exit(1); }
console.log("native context menu in text fields: ok");
