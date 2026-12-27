// Floating pill (ui/floating.js): the right-click menu never moves the button. The window grows
// past the pill and is kept inside its screen; on close the pill goes back to where it was, also
// after a drag, a size button or a close before the backend has answered.
// Runs the real extracted menu code in a node vm against a stand-in for the window commands.
// Run:  node tests/ui/float_menu_spot_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const src = fs.readFileSync(path.join(__dirname, "..", "..", "ui", "floating.js"), "utf8").replace(/\r\n/g, "\n");
const cut = (from, to) => {
  const start = src.indexOf(from);
  const end = src.indexOf(to, start);
  if (start === -1 || end === -1) throw new Error(`could not find "${from}" (source text changed?)`);
  return src.slice(start, end);
};
const code = cut("function lockPillBox(", 'window.addEventListener("contextmenu"')
  + cut('for (const btn of menu.querySelectorAll("[data-scale]"))', 'document.getElementById("menu-close")');

const later = () => new Promise((r) => setTimeout(r, 5));
const MAIN = { x: 0, y: 0, w: 1920, h: 1040 };
const LEFT = { x: -1920, y: 0, w: 1920, h: 1040 };

// The backend keeps a clamped window inside the work area under the centre of its current box and
// answers with the corner it set.
function make(works, spot) {
  const win = { x: spot[0], y: spot[1], w: 100, h: 40 };
  const clicks = [];
  const cl = () => ({ add() {}, remove() {} });
  const fit = (v, lo, hi) => (hi < lo ? lo : Math.min(Math.max(v, lo), hi));
  const holds = (a, x, y) => x >= a.x && x < a.x + a.w && y >= a.y && y < a.y + a.h;
  const home = works.find((a) => holds(a, win.x + win.w / 2, win.y + win.h / 2)) || works[0];
  const sb = {
    menuOpen: false, resizing: null, promptId: "p1", scale: 1, fixedSize: null,
    mediaBar: { classList: cl() }, resizeEl: { style: {} },
    pill: { style: { setProperty() {}, removeProperty() {} } },
    document: { body: { classList: cl() } },
    menu: {
      classList: cl(), offsetWidth: 230, offsetHeight: 200,
      querySelectorAll: () => [{ dataset: { scale: "1.5" }, addEventListener: (_, f) => clicks.push(f) }],
    },
    screen: { availLeft: home.x, availTop: home.y, availWidth: home.w, availHeight: home.h },
    window: { devicePixelRatio: 1, get innerWidth() { return win.w; }, get innerHeight() { return win.h; } },
    appWin: { outerPosition: async () => ({ x: win.x, y: win.y }) },
    markSelectedSize() {}, updateCaptionScale() {}, ensureVideoPlaying() {},
    invoke: async (cmd, a) => {
      await later();
      if (cmd !== "set_float_bounds") return null;
      let { x, y } = a;
      if (a.clamp) {
        const cx = win.x + win.w / 2, cy = win.y + win.h / 2;
        const area = works.find((w) => holds(w, cx, cy)) || works[0];
        x = fit(x, area.x, area.x + area.w - a.width);
        y = fit(y, area.y, area.y + area.h - a.height);
      }
      Object.assign(win, { x, y, w: a.width, h: a.height });
      return [x, y];
    },
  };
  sb.pillBox = () => ({ w: 100 * sb.scale, h: 40 * sb.scale });
  vm.createContext(sb);
  vm.runInContext(code, sb);
  return {
    win,
    open: async () => { await sb.openMenu(); },
    settle: async () => { await later(); await later(); },
    close: async () => { await sb.closeMenu(); await later(); await later(); },
    openNow: () => { sb.openMenu(); },
    closeNow: () => { sb.closeMenu(); },
    isOpen: () => sb.menuOpen,
    size: async () => { await clicks[0](); await later(); await later(); },
    drag: (dx, dy) => { win.x += dx; win.y += dy; },
  };
}

const problems = [];
const at = (m, want, text) => {
  if (Math.abs(m.win.x - want[0]) > 0.001 || Math.abs(m.win.y - want[1]) > 0.001) {
    problems.push(`${text}: button at ${m.win.x},${m.win.y}, expected ${want.join()}`);
  }
};

const finished = require("../finish_guard.js")();
(async () => {
  const cases = [
    ["left edge", [MAIN], [10, 300]],
    ["right edge", [MAIN], [1810, 300]],
    ["left edge with a screen to the left", [MAIN, LEFT], [10, 300]],
    ["right edge of a left neighbour", [MAIN, LEFT], [-110, 300]],
    ["outer left edge of a left neighbour", [MAIN, LEFT], [-1910, 300]],
    ["menu beside a low button", [{ x: 0, y: 0, w: 1920, h: 220 }], [500, 175]],
  ];
  for (const [name, works, spot] of cases) {
    const m = make(works, spot);
    await m.open();
    await m.settle();
    await m.close();
    at(m, spot, `open and close at the ${name}`);
  }

  let m = make([MAIN], [10, 300]);
  await m.open();
  await m.close();
  at(m, [10, 300], "closed before the window command answered");

  m = make([MAIN], [400, 300]);
  await m.open();
  await m.settle();
  m.drag(200, 50);
  await m.close();
  at(m, [600, 350], "dragged with the menu open");

  m = make([MAIN], [400, 300]);
  await m.open();
  await m.settle();
  m.drag(200, 50);
  await m.size();
  await m.close();
  at(m, [600, 350], "dragged, size button, close");

  m = make([MAIN], [10, 300]);
  await m.open();
  await m.settle();
  await m.size();
  await m.close();
  at(m, [10, 300], "size button at the left edge");

  m = make([MAIN], [10, 300]);
  await m.open();
  await m.settle();
  m.drag(500, 0);
  await m.size();
  await m.close();
  at(m, [510, 300], "dragged away from the edge, size button, close");

  // A right-click while the closing menu still shrinks the window must not open over it.
  m = make([MAIN], [400, 300]);
  await m.open();
  await m.settle();
  m.closeNow();
  m.openNow();
  await m.settle();
  await m.settle();
  if (m.isOpen()) problems.push("a right-click during the close left a menu open over the pill-sized window");
  if (m.win.w !== 100 || m.win.h !== 40) problems.push(`the window is ${m.win.w}x${m.win.h} after the close, expected 100x40`);
  await m.open();
  if (!m.isOpen()) problems.push("the menu no longer opens after a close");
  await m.close();

  finished();
  if (problems.length) {
    console.error("float_menu_spot_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("float_menu_spot_check: ok");
})().catch((e) => { console.error(e); process.exit(1); });
