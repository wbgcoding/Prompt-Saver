// The taskbar and job list entry of a wrapped backup, restore or import (ui/core.js): a failure
// ends as "error", success and a password that is asked again end as "done".
// Run:  node tests/ui/busy_state_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const dir = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const src = fs.readFileSync(path.join(dir, "core.js"), "utf8").replace(/\r\n/g, "\n");
const start = src.indexOf("export async function withTaskbarBusy(");
const block = src.slice(start, src.indexOf("\n}\n", start) + 3).replace("export ", "");

const problems = [];
const finished = require("../finish_guard.js")();
(async () => {
  for (const [label, op, fail, expected] of [
    ["a finished backup", "backup", null, "done"],
    ["a failed backup", "backup", "disk full", "error"],
    ["a failed restore", "restore", "backup-password-store-failed", "error"],
    ["a failed import", "import", "not a backup file", "error"],
    ["a wrong import password", "import", "wrong password", "done"],
  ]) {
    const sent = [];
    const sb = { invoke: async (cmd, args) => { sent.push(args.state); } };
    vm.createContext(sb);
    vm.runInContext(block, sb);
    let thrown = null;
    try { await sb.withTaskbarBusy(op, async () => { if (fail) throw fail; return 1; }); } catch (e) { thrown = e; }
    if (sent.at(-1) !== expected) problems.push(`${label}: last state ${sent.at(-1)}, expected ${expected}`);
    if (thrown !== fail) problems.push(`${label}: the error must reach the caller unchanged`);
  }
  console.log(problems.length ? problems.map((p) => `FAIL ${p}`).join("\n") : "busy state check: ok");
  finished();
  process.exit(problems.length ? 1 : 0);
})();
