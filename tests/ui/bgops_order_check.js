// Background jobs badge (ui/bgOps.js, real extracted source): when two list_bg_ops calls are
// in flight (last progress tick + done event) and the older answer lands last, that stale
// "running" answer must not overwrite the newer one, or the badge keeps a finished job.
// Run:  node tests/ui/bgops_order_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const uiDir = path.join(__dirname, "..", "..", "ui");
const src = fs.readFileSync(path.join(uiDir, "bgOps.js"), "utf8").replace(/\r\n/g, "\n");
const start = src.indexOf("export const bgOpsToasted");
const end = src.indexOf("export function wireBgOps");
if (start < 0 || end < 0) { console.error("bgops_order_check: source markers not found"); process.exit(1); }
const code = src.slice(start, end).replace(/^export /gm, "");

function fakeEl() {
  const cls = new Set();
  return {
    textContent: "",
    classList: {
      toggle: (c, on) => { if (on === undefined ? !cls.has(c) : on) cls.add(c); else cls.delete(c); },
      contains: (c) => cls.has(c),
    },
  };
}

const finished = require("../finish_guard.js")();
async function main() {
  const els = {};
  const replies = [];
  const sandbox = {
    $: (id) => (els[id] ||= fakeEl()),
    invoke: () => new Promise((r) => replies.push(r)),
    t: (k) => k, toast() {}, failToast() {}, errToast() {}, bgKindNoun: () => "x",
    bgOpsPop: { classList: { contains: () => true } },
    renderBgOpsPop() {},
  };
  vm.createContext(sandbox);
  vm.runInContext(code + "\nthis.refreshBgOps = refreshBgOps;", sandbox);
  const problems = [];
  const running = [{ id: "export-1", kind: "export", state: "running", started_at_ms: 1 }];
  const done = [{ id: "export-1", kind: "export", state: "done", started_at_ms: 1 }];
  const first = sandbox.refreshBgOps();   // older call
  const second = sandbox.refreshBgOps();  // newer call
  replies[1](done);                       // the newer answer lands first
  await second;
  replies[0](running);                    // the stale one lands last
  await first;
  if (!els["bg-ops-btn"].classList.contains("hidden")) problems.push("a stale running answer showed the badge again after the job finished");
  if (els["bg-ops-badge"].textContent !== "0") problems.push(`badge count ${els["bg-ops-badge"].textContent}, expected 0`);
  // The popover opens with an answer that was overtaken by the end of the job.
  {
    const late = [], drawn = [];
    let click = null, hidden = true;
    const button = fakeEl();
    button.addEventListener = (_, fn) => { click = fn; };
    button.getBoundingClientRect = () => ({});
    const wire = src.slice(end, src.indexOf("  // push_bg_op (Rust) broadcasts", end)).replace(/^export /, "") + "\n}";
    const sb = {
      $: (id) => (id === "bg-ops-btn" ? button : fakeEl()),
      invoke: () => new Promise((r) => late.push(r)),
      t: (k) => k, toast() {}, failToast() {}, errToast() {}, bgKindNoun: () => "x", closeBgOpsPop() {}, placePopover() {},
      document: { body: { appendChild() {} }, addEventListener() {} },
      bgOpsPop: { classList: { contains: () => hidden, remove: () => { hidden = false; } } },
      renderBgOpsPop: (ops) => drawn.push(ops[0].state),
    };
    vm.createContext(sb);
    vm.runInContext(code + wire + "\nthis.refreshBgOps = refreshBgOps; wireBgOps();", sb);
    const opening = click();
    const ended = sb.refreshBgOps();
    late[1](done);
    await ended;
    late[0](running);
    await opening;
    if (late[2]) late[2](done);
    await new Promise((r) => setTimeout(r, 0));
    if (drawn.at(-1) !== "done") problems.push(`the opened list ends on "${drawn.at(-1)}" for a finished job`);
  }
  // A failed job says so, unless the window that shows its failure is in front.
  const told = [];
  sandbox.toast = sandbox.failToast = (m) => told.push(m);
  sandbox.t = (k) => (k === "bgJobFailed" ? "failed:{name}" : k);
  sandbox.bgKindNoun = (kind) => kind;
  const report = async (kind, state, at) => {
    const call = sandbox.refreshBgOps();
    replies.at(-1)([{ id: kind, kind, state, started_at_ms: at }]);
    await call;
  };
  await report("export", "running", 10);
  await report("export", "error", 10);
  await report("export", "error", 10);
  if (told.join() !== "failed:export") problems.push(`a failed export told ${JSON.stringify(told)}`);
  told.length = 0;
  sandbox.$("rec-modal").classList.toggle("hidden", false);
  await report("convert", "error", 20);
  if (told.join() !== "") problems.push("a failed conversion under its open result dialog was told twice");
  sandbox.$("rec-modal").classList.toggle("hidden", true);
  await report("convert", "error", 21);
  if (told.join() !== "failed:convert") problems.push(`a failed conversion without its dialog told ${JSON.stringify(told)}`);
  told.length = 0;
  await report("backup", "error", 30);
  if (told.length) problems.push("a backup is told by its own window, not twice");
  // A job the user stopped is neither announced as finished nor shown at 100 %.
  await report("export", "running", 40);
  const stopped = sandbox.refreshBgOps();
  replies.at(-1)([{ id: "export", kind: "export", state: "done", cancelled: true, target: "x", started_at_ms: 40 }]);
  await stopped;
  if (told.length) problems.push(`a cancelled export told ${JSON.stringify(told)}`);
  {
    const paint = src.slice(src.indexOf("function paintBgOpPct"), src.indexOf("export function renderBgOpsPop"));
    const sb = { EMPTY_VALUE: "-", t: () => "{pct}" };
    vm.createContext(sb);
    const pct = { textContent: "", setAttribute() {} };
    vm.runInContext(paint + "\nthis.paint = paintBgOpPct;", sb);
    sb.paint(pct, { state: "done", cancelled: true });
    if (pct.textContent !== "-") problems.push(`a cancelled job reads "${pct.textContent}"`);
  }
  finished();
  if (problems.length) {
    console.error("bgops_order_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("bgops_order_check: ok");
}
main().catch((e) => { console.error(e); process.exit(1); });
