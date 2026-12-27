// Folder window (ui/folder.js): pressing a member tile closes an open member menu. The tile's
// mousedown stops the event, so the document-level outside-click listener never sees it. And a
// member dragged out of the grid sends no page screen position: the backend reads the pointer.
// Runs the real extracted handlers in a node vm.
// Run:  node tests/ui/folder_member_menu_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const src = fs.readFileSync(path.join(__dirname, "..", "..", "ui", "folder.js"), "utf8").replace(/\r\n/g, "\n");
const marker = 'gridEl.addEventListener("mousedown", (e) => {';
const start = src.indexOf(marker);
if (start === -1) throw new Error("could not find the grid mousedown handler (source text changed?)");
let depth = 0, end = -1;
for (let i = src.indexOf("{", start); i < src.length; i++) {
  if (src[i] === "{") depth++;
  else if (src[i] === "}" && --depth === 0) { end = i + 1; break; }
}
const cls = new Set();
const sb = {
  memberMenu: { classList: { add: (c) => cls.add(c), remove: (c) => cls.delete(c), contains: (c) => cls.has(c) } },
  dragOutOn: false, dragOutMod: "altKey", memberDrag: null,
  gridEl: { addEventListener: (_t, f) => { sb.handler = f; } },
};
vm.createContext(sb);
vm.runInContext(src.slice(start, end) + ");", sb);
const tile = { dataset: { id: "p1" }, draggable: false };
const ev = { target: { closest: () => tile }, button: 0, screenX: 1, screenY: 1, stopPropagation() {} };
const problems = [];
sb.memberMenu.classList.remove("hidden");
sb.handler(ev);
if (!sb.memberMenu.classList.contains("hidden")) problems.push("a tile press left the member menu open");
// Drag released outside the grid.
const up = 'window.addEventListener("mouseup", async (e) => {\n  if (!memberDrag) return;';
const upStart = src.indexOf(up);
const upEnd = src.indexOf("\n});", upStart);
if (upStart === -1 || upEnd === -1) throw new Error("could not find the member drop handler (source text changed?)");
let sent = null;
const drop = {
  folderId: "f1", memberDrag: { id: "p1", el: { classList: { remove() {} } }, moved: true, out: false },
  popEl: { getBoundingClientRect: () => ({ left: 0, top: 0, right: 100, bottom: 100 }) },
  window: { addEventListener: (_t, f) => { drop.handler = f; } },
  copyMember() {}, closePopover: async () => {},
  invoke: (cmd, args) => { sent = { cmd, args }; return Promise.resolve(); },
};
vm.createContext(drop);
vm.runInContext(src.slice(upStart, upEnd) + "\n});", drop);

// "Take out" in the member menu: the call carries no page screen coordinates either.
let took = null;
const out = {
  folderId: "f1", FOLDER_BOX: 86, state: { scale: 1 }, window: { screenX: 2220, screenY: 0 },
  memberMenu: { dataset: { id: "p1" }, classList: { add() {} } },
  iconEl: { getBoundingClientRect: () => ({ left: 0, top: 0, width: 86, bottom: 97 }) },
  document: { getElementById: () => ({ addEventListener: (_t, f) => { out.handler = f; } }) },
  closePopover: async () => {},
  invoke: (cmd, args) => { took = { cmd, args }; return Promise.resolve(); },
};
vm.createContext(out);
const outAt = src.indexOf('document.getElementById("mm-out").addEventListener("click", async () => {');
vm.runInContext(src.slice(outAt, src.indexOf("\n});", outAt)) + "\n});", out);
const tookOut = out.handler().then(() => {
  if (!took || took.args.below !== true || "x" in took.args || "y" in took.args) {
    problems.push("the menu's take-out must leave the spot to the backend: " + JSON.stringify(took));
  }
});

const finished = require("../finish_guard.js")();
drop.handler({ clientX: 300, clientY: 300, screenX: 900, screenY: 900 }).then(() => {
  if (!sent || sent.cmd !== "remove_folder_member" || "x" in sent.args || "y" in sent.args) {
    problems.push("a dragged-out member must leave the drop point to the backend: " + JSON.stringify(sent));
  }
  return tookOut.then(report);
});
// The smallest folder (86x97 window, grid under the icon): the member menu uses the whole window.
function placeMemberMenu(winW, winH, x, y) {
  const at = src.indexOf('gridEl.addEventListener("contextmenu", (e) => {');
  const menu = {
    dataset: {}, style: {}, offsetWidth: 150, offsetHeight: 92, classList: { remove() {} },
  };
  const box = {
    memberMenu: menu, px: (n) => n + "px", window: { innerWidth: winW, innerHeight: winH },
    popEl: { getBoundingClientRect: () => ({ left: 0, top: winH / 2, right: winW, bottom: winH }) },
    gridEl: { addEventListener: (_t, f) => { box.handler = f; } },
  };
  vm.createContext(box);
  vm.runInContext(src.slice(at, src.indexOf("\n});", at)) + "\n});", box);
  box.handler({ target: { closest: () => tile }, clientX: x, clientY: y, preventDefault() {}, stopPropagation() {} });
  return { left: parseFloat(menu.style.left), top: parseFloat(menu.style.top) };
}
const tight = placeMemberMenu(86, 97, 60, 74);
if (tight.left !== 0 || tight.top < 0 || tight.top + 92 > 97) problems.push("the member menu leaves a small window: " + JSON.stringify(tight));
const roomy = placeMemberMenu(400, 400, 100, 210);
if (roomy.left !== 100 || roomy.top !== 210) problems.push("a roomy window keeps the menu at the pointer: " + JSON.stringify(roomy));
// Escape during a drag: the member stays, the later release does nothing.
{
  const at = src.indexOf('window.addEventListener("keydown", async (e) => {');
  let closed = false;
  const box = {
    memberDrag: { id: "p1", el: { classList: { remove() {} } }, moved: true, out: false },
    closePopover: () => { closed = true; },
    window: { addEventListener: (_t, f) => { box.handler = f; } },
  };
  vm.createContext(box);
  vm.runInContext(src.slice(at, src.indexOf("\n});", at)) + "\n});", box);
  box.handler({ key: "Escape" });
  if (!closed || box.memberDrag !== null) problems.push("Escape left the dragged member armed for removal");
}
// A picture that cannot be loaded gives way to the ordinary face with the name.
{
  const at = src.indexOf("function paintFace(el, p, withName) {");
  const make = () => ({
    children: [], style: { setProperty() {}, removeProperty() {} }, listeners: {},
    querySelector(sel) { return this.children.find((c) => "." + c.className === sel); },
    addEventListener(t, f) { this.listeners[t] = f; },
    appendChild(c) { c.parentNode = this; this.children.push(c); },
    set innerHTML(_v) { for (const c of this.children) c.parentNode = null; this.children = []; },
  });
  const box = { document: { createElement: make }, inkForColor: () => null, faceSrc: (p) => (p.show_image ? "gone.png" : ""),
    TILE: 72, state: { scale: 1 }, fitText: (label, w) => { label.fitted = w; } };
  vm.createContext(box);
  const fit = src.indexOf("function fitFaceName(");
  vm.runInContext(src.slice(fit < 0 ? at : fit, src.indexOf("\n}\n", at) + 2), box);
  const face = make();
  box.paintFace(face, { name: "Meeting notes", color: "", show_image: true }, true);
  face.children[0].listeners.error?.();
  const [shown] = face.children;
  if (face.children.length !== 1 || shown.className !== "face-text" || shown.textContent !== "Meeting notes") {
    problems.push("a missing picture leaves an empty member tile");
  }
  if (!shown.fitted) problems.push("the name behind a missing picture is not fitted to its tile");
}
function report() {
finished();
if (problems.length) {
  console.error("folder_member_menu_check: FAILED\n  " + problems.join("\n  "));
  process.exit(1);
}
console.log("folder_member_menu_check: ok");
}
