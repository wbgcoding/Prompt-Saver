// Every script under ui/ parses.
//
//   node tests/ui_syntax_check.js
//
// Plain "node --check file.js" passes a broken ES module in a package that is not marked as one,
// so a module is fed to the checker as a module and a classic script is compiled as one.
"use strict";
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { spawnSync } = require("child_process");

const UI = path.resolve(__dirname, "..", "ui");

// The parse error of `src`, or "" when it parses.
function syntaxError(src, name) {
  if (/^\s*(import\s*[\w{*"']|export[\s{*])/m.test(src)) {
    const r = spawnSync(process.execPath, ["--input-type=module", "--check"],
      { input: src, encoding: "utf8", windowsHide: true });
    return r.status === 0 ? "" : (r.stderr || String(r.error || "node --check failed")).trim();
  }
  try {
    new vm.Script(src, { filename: name });
    return "";
  } catch (e) {
    return String(e.stack || e).trim();
  }
}

const problems = [];
// The check itself must notice a broken file of either kind.
if (!syntaxError('import "./a.js";\nfunction (\n', "module-probe")) problems.push("a broken module passed");
if (!syntaxError("function (\n", "script-probe")) problems.push("a broken script passed");

const files = fs.readdirSync(UI, { recursive: true }).filter((f) => f.endsWith(".js")).sort();
if (!files.length) problems.push("no scripts found under ui/");
for (const f of files) {
  const err = syntaxError(fs.readFileSync(path.join(UI, f), "utf8").replace(/^\uFEFF/, ""), f);
  if (err) problems.push(`${f}: ${err}`);
}

if (problems.length) {
  console.error(problems.join("\n\n"));
  process.exit(1);
}
console.log(`ui_syntax_check: ${files.length} scripts parse`);
