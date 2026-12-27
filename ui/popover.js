// ONE placement rule for every popover, dropdown and context menu in the main window:
// below the anchor when it fits, above it when it does not, always clamped into the
// window on both axes (a popover past an edge is unreachable). Call it AFTER the content
// is built: the size has to be measurable.
//
// Main-window only: floating.js/folder.js run in small frameless windows that can be
// smaller than their own popover, so they clamp against the SCREEN
// (screen.availLeft/availWidth/...) with their own four-way flip logic. media.js's volume
// popup is a small fixed-size slider pinned by CSS to its button and flipped by one class
// toggle; it needs no clamping.
const POP_PAD = 6; // minimum gap between a popover and the window edge (px)

// A menu travels through a clip that ends at its anchor, so a shadow of its own would end in a
// straight edge there. A sibling of its resting size draws it instead (styles: .roll-shadow).
const rollShadows = new WeakMap(); // popover -> its shadow
const followed = new WeakSet(); // parents watched for popovers that leave or move

function sizeShadow(el) {
  const shadow = rollShadows.get(el);
  if (!shadow || !el.offsetWidth) return; // closed: the way out keeps the size it had
  shadow.style.width = `${el.offsetWidth}px`;
  shadow.style.height = `${el.offsetHeight}px`;
}

// Popups rebuild their content while they are open.
const sizes = typeof ResizeObserver === "function"
  ? new ResizeObserver((entries) => { for (const { target } of entries) sizeShadow(target); })
  : null;

function follow(parent) {
  if (followed.has(parent) || typeof MutationObserver !== "function") return;
  followed.add(parent);
  new MutationObserver(() => {
    for (const shadow of parent.querySelectorAll(":scope > .roll-shadow")) {
      if (shadow.rollFor.parentNode !== parent) shadow.remove();
      else if (shadow.rollFor.nextSibling !== shadow) shadow.rollFor.after(shadow);
    }
  }).observe(parent, { childList: true });
}

function rollShadow(el) {
  // The tour card leaves with its whole layer and keeps its own shadow. The other guard is for
  // checks that stand in only part of a page.
  if (el.id === "tour-pop" || typeof el.after !== "function" || !el.parentNode) return;
  let shadow = rollShadows.get(el);
  if (!shadow) {
    shadow = document.createElement("div");
    shadow.className = "roll-shadow";
    shadow.setAttribute("aria-hidden", "true");
    shadow.rollFor = el;
    rollShadows.set(el, shadow);
    sizes?.observe(el, { box: "border-box" });
  }
  // The same layer as the popover: right behind it in the document, nothing gets between the two,
  // and an outer shadow paints nothing over the box it belongs to.
  const { borderRadius, zIndex } = getComputedStyle(el);
  el.classList.add("roll-shadowed");
  el.style.setProperty("--roll-radius", borderRadius);
  shadow.classList.toggle("up", el.style.getPropertyValue("--roll-up") === "1");
  Object.assign(shadow.style, { left: el.style.left, top: el.style.top, zIndex, borderRadius });
  if (el.nextSibling !== shadow) el.after(shadow);
  follow(el.parentNode);
  sizeShadow(el);
}

const edges = new WeakMap(); // popover -> the edge it keeps: the lower one when it stands above its control

export function placePopover(el, rect, gap = 4) {
  el.classList.add("pop-motion"); // before it shows, so the entrance has its transition
  el.classList.remove("hidden"); // a hidden element has no box to measure
  el.style.maxHeight = "";
  el.classList.remove("pop-clamped");
  const w = el.offsetWidth;
  const h = el.offsetHeight;
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const below = vh - rect.bottom - gap - POP_PAD;
  const above = rect.top - gap - POP_PAD;
  let top;
  let room;
  if (h <= below || below >= above) { top = rect.bottom + gap; room = below; }
  else { top = rect.top - gap - Math.min(h, above); room = above; }
  // Too tall for either side: keep it inside and let it scroll rather than cut it.
  // Everything below uses the height it will ACTUALLY have: clamping with the unshrunk
  // height would drag a tall popover to the top of the window and over its anchor.
  let shown = h;
  // A menu opened at a point (a right-click) has no anchor to keep uncovered, so one that
  // fits the window at all is moved up to fit, the way every system menu is, instead of
  // being squeezed into a scroller with its last entries out of sight.
  const atPoint = rect.top === rect.bottom;
  if (h > room && !(atPoint && h <= vh - 2 * POP_PAD)) {
    shown = Math.max(80, Math.min(room, vh - 2 * POP_PAD));
    el.style.maxHeight = `${shown}px`;
    el.classList.add("pop-clamped");
    if (top < POP_PAD) top = POP_PAD;
  }
  const left = Math.max(POP_PAD, Math.min(rect.left, vw - w - POP_PAD));
  top = Math.max(POP_PAD, Math.min(top, vh - shown - POP_PAD));
  el.style.left = `${left}px`;
  el.style.top = `${top}px`;
  // The styles unroll it away from its anchor: upwards when most of it stands above.
  const up = top + shown / 2 < (rect.top + (rect.bottom ?? rect.top)) / 2;
  el.style.setProperty?.("--roll-up", up ? "1" : "0");
  edges.set(el, up ? top + shown : top);
  rollShadow(el);
}

// For an open popover whose content got taller or shorter: it stays at its control, one that
// stands above keeps its lower edge, and it scrolls once the room on that side is used up.
export function refitPopover(el) {
  const edge = edges.get(el);
  if (edge === undefined || el.classList.contains("hidden")) return;
  const up = el.style.getPropertyValue("--roll-up") === "1";
  const scroll = el.scrollTop;
  el.style.maxHeight = "";
  el.classList.remove("pop-clamped");
  const room = up ? edge - POP_PAD : window.innerHeight - edge - POP_PAD;
  let shown = el.offsetHeight;
  if (shown > room) {
    shown = Math.max(80, room);
    el.style.maxHeight = `${shown}px`;
    el.classList.add("pop-clamped");
    el.scrollTop = scroll;
  }
  el.style.top = `${Math.max(POP_PAD, Math.min(up ? edge - shown : edge, window.innerHeight - shown - POP_PAD))}px`;
  rollShadow(el);
}

// Dialogs grow out of whatever opened them and return there: the styles read that point from
// --origin-x/--origin-y, given here relative to the box that moves.
function setOrigin(el, x, y, box, lo = 0, hi = 100) {
  if (!(box.width > 0 && box.height > 0)) return;
  const pct = (offset, size) => `${Math.min(hi, Math.max(lo, (offset / size) * 100))}%`;
  el.style.setProperty?.("--origin-x", pct(x - box.left, box.width));
  el.style.setProperty?.("--origin-y", pct(y - box.top, box.height));
}

// Cursor-anchored variant (context menus): the click point is the anchor.
export const placePopoverAt = (el, x, y) =>
  placePopover(el, { left: x, right: x, top: y, bottom: y });

// How long a press or key activation still counts as what opened a dialog.
const TRIGGER_FRESH_MS = 1500;

// A dialog is opened from many places, so the styles' origin is filled in here once for all of
// them: the last press or keyboard activation. A dialog nothing pointed at grows from its middle.
function watchDialogs() {
  let trigger = null;
  const remember = (x, y) => { trigger = { x, y, at: performance.now() }; };
  document.addEventListener("pointerdown", (e) => remember(e.clientX, e.clientY), true);
  document.addEventListener("keydown", (e) => {
    const r = (e.key === "Enter" || e.key === " ") && document.activeElement?.getBoundingClientRect?.();
    if (r) remember(r.left + r.width / 2, r.top + r.height / 2);
    else trigger = null; // a shortcut has no place on screen
  }, true);
  const opened = new MutationObserver((changes) => {
    for (const { target, oldValue } of changes) {
      if (!/(^| )hidden( |$)/.test(oldValue || "") || target.classList.contains("hidden")) continue;
      const box = target.querySelector(":scope > .modal");
      if (!box) continue;
      box.style.removeProperty("--origin-x");
      box.style.removeProperty("--origin-y");
      if (trigger && performance.now() - trigger.at < TRIGGER_FRESH_MS) {
        setOrigin(box, trigger.x, trigger.y, box.getBoundingClientRect(), -50, 150);
      }
    }
  });
  for (const overlay of document.querySelectorAll(".overlay")) {
    opened.observe(overlay, { attributeFilter: ["class"], attributeOldValue: true });
  }
  // While the window is hidden nothing moves, so no half-run exit is waiting when it returns.
  const still = () => document.documentElement.classList.toggle("motion-off", document.hidden);
  document.addEventListener("visibilitychange", still);
  still();
}

// Guarded: the module is also loaded by checks that stand in only part of a page.
if (typeof MutationObserver === "function" && globalThis.document?.documentElement?.classList && document.querySelectorAll) {
  watchDialogs();
}
