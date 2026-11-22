// Independent startup and refetch reads run side by side instead of one after another.
// The real functions are cut out of their source files and run in a node vm with a counting fake
// invoke (every call resolves after a delay and the highest number of calls in flight is kept):
//   - loadJournal (ui/journal.js): recent_copies + clip_inbox_list, 2 in flight; one failing call
//     still leaves the other's data.
// Run:  node tests/ui/boot_parallel_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

// The checkout may carry CRLF endings; the cuts below look for LF.
const read = (name) => fs.readFileSync(path.join(__dirname, "..", "..", "ui", name), "utf8").replace(/\r\n/g, "\n");
const problems = [];
const check = (label, actual, expected) => {
  const a = JSON.stringify(actual), e = JSON.stringify(expected);
  if (a !== e) problems.push(`${label}: got ${a}, expected ${e}`);
};

// Cuts a top-level declaration (from its first line to the closing "}" at column 0).
function cut(src, startRe) {
  const m = startRe.exec(src);
  if (!m) throw new Error("not found: " + startRe);
  const end = src.indexOf("\n}\n", m.index);
  if (end < 0) throw new Error("no end: " + startRe);
  return src.slice(m.index, end + 3);
}

// A fake invoke that resolves after delay ms, counts the calls in flight and keeps the maximum.
function counter(delay, answers = {}, failing = []) {
  const state = { inflight: 0, max: 0, calls: [] };
  state.invoke = (cmd) => {
    state.calls.push(cmd);
    state.inflight++;
    state.max = Math.max(state.max, state.inflight);
    return new Promise((resolve, reject) => {
      setTimeout(() => {
        state.inflight--;
        if (failing.includes(cmd)) reject(new Error("fail " + cmd));
        else resolve(cmd in answers ? answers[cmd] : null);
      }, delay);
    });
  };
  return state;
}

async function journal() {
  const src = read("journal.js").replace(/^export /gm, "");
  const body = "let journalLoadSeq = 0;\n" + cut(src, /^async function loadJournal\(/m);
  const run = async (failing) => {
    const c = counter(40, { recent_copies: [{ id: 1 }], clip_inbox_list: [{ id: 2 }] }, failing);
    const ctx = {
      invoke: c.invoke,
      flag: () => false,
      val: () => 50,
      JOURNAL_ROWS_MAX: 200,
      journalLog: null,
      journalInbox: null,
      clipStored: -1,
      renderJournal() { ctx.rendered = (ctx.rendered || 0) + 1; },
    };
    vm.createContext(ctx);
    vm.runInContext(body + "\nthis.loadJournal = loadJournal;", ctx);
    await ctx.loadJournal();
    return { c, ctx };
  };
  const ok = await run([]);
  check("journal: both reads are in flight at once", ok.c.max, 2);
  check("journal: results land and render", [ok.ctx.journalLog, ok.ctx.journalInbox, ok.ctx.clipStored, ok.ctx.rendered], [[{ id: 1 }], [{ id: 2 }], 1, 1]);
  const lostLog = await run(["recent_copies"]);
  check("journal: a failed log read keeps the inbox", [lostLog.ctx.journalLog, lostLog.ctx.journalInbox], [[], [{ id: 2 }]]);
  const lostInbox = await run(["clip_inbox_list"]);
  check("journal: a failed inbox read keeps the log", [lostInbox.ctx.journalLog, lostInbox.ctx.journalInbox], [[{ id: 1 }], []]);
}

(async () => {
  await journal();
  if (problems.length) {
    console.log(`${problems.length} problem(s):`);
    for (const p of problems) console.log(" - " + p);
    process.exit(1);
  }
  console.log("boot_parallel_check: OK");
})().catch((e) => { console.log("crashed: " + (e && e.stack || e)); process.exit(1); });
