// A round colour dot that opens a palette popover: the one behaviour behind every dialog that
// picks a colour (prompt editor, view dialog, video overlay fields). The dot only shows the
// current colour; the swatches (built by buildSwatches or the caller) live in the popover.
//
// Two ways to host the palette:
//   attachColorDot(dot, pop)       a long-lived popover element that already holds the palette
//                                  (the editor and the view dialog keep their row element).
//   attachColorDotLazy(dot, build) a popover made on click and dropped on close, for dots that
//                                  are rebuilt with their panel (the video overlay fields).
//
// Only one palette is open at a time. It closes on a pick of a preset, on a click outside, on
// Escape (focus goes back to its dot), when a scroll moves its dot and when its dialog
// closes (closeColorDotPop). The shared custom-colour popup stays above it and does not count
// as "outside".
import { trapTabWithin } from "./floatShared.js";
import { placePopover } from "./popover.js";

let open = null; // { dot, pop, lazy, at } while a palette is showing
let wired = false;

// Paints the dot: a colour fills it, an empty value shows the struck-through "no colour" look.
export function paintColorDot(dot, hex) {
  if (!dot) return;
  dot.classList.toggle("none", !hex);
  dot.style.background = hex || "";
}

export function closeColorDotPop(restoreFocus = false) {
  if (!open) return;
  const { dot, pop, lazy } = open;
  open = null;
  dot.setAttribute("aria-expanded", "false");
  if (lazy) pop.remove();
  else pop.classList.add("hidden");
  if (restoreFocus && dot.isConnected) dot.focus();
}

function colorPopVisible() {
  return !!document.querySelector(".color-pop:not(.hidden)");
}

function wireOnce() {
  if (wired) return;
  wired = true;
  document.addEventListener("pointerdown", (e) => {
    if (!open) return;
    const target = e.target;
    if (!(target instanceof Element)) { closeColorDotPop(); return; }
    if (open.pop.contains(target) || open.dot.contains(target) || target.closest(".color-pop")) return;
    closeColorDotPop();
  }, true);
  // Capture phase: Escape and Tab belong to the palette while it is open, before the dialog's
  // own cascade (close the dialog, trap focus in it) sees them.
  document.addEventListener("keydown", (e) => {
    if (!open) return;
    if (e.key === "Escape") {
      // The custom-colour popup closes first; the palette waits for the next Escape.
      if (colorPopVisible()) return;
      e.preventDefault();
      e.stopPropagation();
      closeColorDotPop(true);
    } else if (e.key === "Tab" && !colorPopVisible()) {
      e.stopPropagation();
      trapTabWithin(open.pop, e);
    }
  }, true);
  window.addEventListener("resize", () => closeColorDotPop());
  // The palette hangs on the body, so a scroll that moves its dot would leave it beside nothing.
  // Anything else may scroll, like the timeline following the playhead.
  window.addEventListener("scroll", (e) => {
    if (!open || colorPopVisible()) return;
    if (e.target !== document && !e.target.contains?.(open.dot)) return;
    // The event of a scroll that ended before the palette opened arrives a frame later.
    const now = open.dot.getBoundingClientRect();
    if (Math.abs(now.left - open.at.left) < 1 && Math.abs(now.top - open.at.top) < 1) return;
    closeColorDotPop();
  }, true);
}

function show(dot, pop, lazy) {
  closeColorDotPop();
  wireOnce();
  if (!pop.isConnected) document.body.appendChild(pop);
  const at = dot.getBoundingClientRect();
  placePopover(pop, at, 6);
  open = { dot, pop, lazy, at };
  dot.setAttribute("aria-expanded", "true");
  // Keyboard users land on the chosen swatch, or the first one.
  const target = pop.querySelector(".swatch.sel") || pop.querySelector(".swatch");
  if (target) target.focus({ preventScroll: true });
}

function initDot(dot) {
  dot.setAttribute("aria-haspopup", "true");
  dot.setAttribute("aria-expanded", "false");
}

export function attachColorDot(dot, pop) {
  initDot(dot);
  pop.classList.add("color-dot-pop", "hidden");
  document.body.appendChild(pop);
  dot.addEventListener("click", () => {
    if (open && open.dot === dot) closeColorDotPop(true);
    else show(dot, pop, false);
  });
}

// build(container) fills the fresh popover with the palette.
export function attachColorDotLazy(dot, build) {
  initDot(dot);
  dot.addEventListener("click", () => {
    if (open && open.dot === dot) { closeColorDotPop(true); return; }
    const pop = document.createElement("div");
    pop.className = "color-dot-pop";
    build(pop);
    show(dot, pop, true);
  });
}
