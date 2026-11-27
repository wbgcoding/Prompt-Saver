// Main-window fixes (ui/main.js, library.js, core.js, ...): each section runs the real
// extracted source of the function in a vm, or reads the one source line that carries the fix.
// UI_CHECK_DIR points the test at another copy of ui/ (to prove it fails on older code).
// Run:  node tests/ui/main_window_fixes_check.js      Exit: 0 = clean, 1 = problems.
const { problems, pending } = require("./main_window_fixes_lib.js");

require("./main_window_fixes_grid.js");
require("./main_window_fixes_expert.js");
require("./main_window_fixes_labels.js");
require("./main_window_fixes_flows.js");

let guard;
const timedOut = new Promise((resolve) => { guard = setTimeout(() => { problems.push("an async check never finished"); resolve(); }, 3000); });
Promise.race([Promise.all(pending), timedOut]).then(() => {
  clearTimeout(guard);
  if (problems.length) {
    console.error("FAIL");
    for (const p of problems) console.error("  - " + p);
    process.exit(1);
  }
  console.log("main window fixes: ok");
});
