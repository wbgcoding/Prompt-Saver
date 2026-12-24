// Floating pill (ui/floating.js): a plain click on the resize ring starts no resize, so no
// hand-dragged size gets stored; a press that leaves the drag threshold does.
// Runs the real extracted handlers in a node vm.
// Run:  node tests/ui/float_resize_press_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const src = fs.readFileSync(path.join(__dirname, "..", "..", "ui", "floating.js"), "utf8").replace(/\r\n/g, "\n");
const start = src.indexOf("// Grab the stadium ring to resize.");
const end = src.indexOf("// Refresh pill when the prompt is edited", start);
if (start === -1 || end === -1) throw new Error("could not find the ring handlers (source text changed?)");

function make(menuOpen) {
  const calls = [];
  const handlers = {};
  const cl = () => ({ add() {}, remove() {}, contains: () => true });
  const sb = {
    calls, handlers,
    DRAG_THRESHOLD: 5, resizing: null, menuOpen, menuState: null, promptId: "p1",
    rzCatch: { style: {}, addEventListener: (n, f) => { handlers["ring-" + n] = f; } },
    window: { addEventListener: (n, f) => { handlers[n] = f; } },
    pill: { classList: cl(), style: {}, getBoundingClientRect: () => ({ left: 0, top: 0, width: 100, height: 40 }) },
    menu: { classList: cl() }, document: { body: { classList: cl() } }, videoEl: { classList: cl() },
    rzDir: () => ({ dx: 1, dy: 0 }), rzCursor: () => "ew-resize",
    resetResizeOverlay() {}, pauseByApp() {}, scheduleResizeStep() {}, stepResize() {},
    closeMenu: () => { calls.push("close_menu"); },
    endResize: () => { calls.push("end"); },
    invoke: (cmd) => { calls.push(cmd); return Promise.resolve(true); },
  };
  vm.createContext(sb);
  vm.runInContext(src.slice(start, end), sb);
  return sb;
}

const press = { button: 0, screenX: 100, screenY: 100, preventDefault() {}, stopPropagation() {} };
const problems = [];
const check = (ok, text) => { if (!ok) problems.push(text); };

let m = make(false);
m.handlers["ring-mousedown"](press);
m.handlers.mousemove({ buttons: 1, screenX: 102, screenY: 101 });
m.handlers.mouseup({});
check(!m.calls.includes("float_resize_start") && !m.calls.includes("end"), "a click on the ring started a resize");

m = make(true);
m.handlers["ring-mousedown"](press);
m.handlers.mouseup({});
check(m.calls.join() === "close_menu", `a click on the ring with the menu open only closes it (got ${m.calls.join()})`);

m = make(false);
m.handlers["ring-mousedown"](press);
m.handlers.mousemove({ buttons: 1, screenX: 110, screenY: 100 });
m.handlers.mouseup({});
check(m.calls.join() === "float_resize_start,end", `a drag past the threshold resizes (got ${m.calls.join()})`);

m = make(false);
m.handlers["ring-mousedown"](press);
m.handlers.mousemove({ buttons: 0, screenX: 130, screenY: 100 });
m.handlers.mousemove({ buttons: 1, screenX: 160, screenY: 100 });
check(!m.calls.includes("float_resize_start"), "a press whose release was swallowed still resizes");

if (problems.length) {
  console.error("float_resize_press_check: FAILED\n  " + problems.join("\n  "));
  process.exit(1);
}
console.log("float_resize_press_check: ok");
