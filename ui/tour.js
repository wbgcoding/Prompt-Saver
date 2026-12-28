// First-run welcome hints and the manual replay.
import { $, EXPERT_ACTIONS, t, toast } from "./core.js";
import { TOUR_STEPS } from "./tourContent.js";
import { trapTabWithin } from "./floatShared.js";
import { placePopover } from "./popover.js";
import { hideSettings } from "./settingsPanel.js";
import { saveUiState } from "./backups.js";

// ---- Welcome hints ----
// Three short hints (TOUR_STEPS), each a small popover next to the real control it talks
// about, with Next and Skip. The hints change no setting. Opened two ways:
//  - Automatically once, right after the example prompts are seeded on a genuinely
//    fresh install (maybeOpenFirstRunTour, called from init()'s reveal()).
//  - Manually via the expert menu's "tour-open" action, which stays available when the automatic open is off (EXPERT_ACTIONS).
// Finish and Skip both only mark the hints as seen.

export function bindTour() {
  $("tour-skip").addEventListener("click", tourSkip);
  $("tour-next").addEventListener("click", () => (tourStep >= tourSteps.length - 1 ? tourFinish() : tourGoto(tourStep + 1)));
  window.addEventListener("resize", () => {
    if (!$("tour-modal").classList.contains("hidden")) placeTourHint();
  });
}

export let tourStep = 0;
// The hints whose control is on screen right now, resolved at open.
let tourSteps = [];
let tourTarget = null;
let tourWatch = null; // follows a grid drawn again while the hints are open
let tourAside = null; // hides the hints while a dialog or panel covers their controls

// The dialogs and panels that lie over the window, the hints themselves left out.
const otherOverlays = () => [...document.querySelectorAll(".overlay")].filter((el) => el.id !== "tour-modal");
const overlayShown = (el) => !el.classList.contains("hidden");

// Settles once no dialog or panel is open: a recording started by its hotkey can bring its own
// dialog up while the start questions are still being answered.
export async function whenNoOverlay() {
  while (otherOverlays().some(overlayShown)) await new Promise((done) => setTimeout(done, 300));
}

// A dialog opened over the running hints goes first; they come back when it is closed. A
// confirmation is the exception: it is short, and the hints stay under it.
function stepAside() {
  const covered = otherOverlays().some((el) => el.id !== "confirm-modal" && overlayShown(el));
  if (covered === $("tour-modal").classList.contains("hidden")) return;
  $("tour-modal").classList.toggle("hidden", covered);
  if (!covered) renderTourStep();
}

function clearTourTarget() {
  if (tourTarget) tourTarget.classList.remove("tour-target");
  tourTarget = null;
}

function placeTourHint() {
  if (!tourTarget) return;
  if (!tourTarget.isConnected) {
    const again = document.querySelector(tourSteps[tourStep].target);
    if (!again) return;
    tourTarget = again;
    tourTarget.classList.add("tour-target");
  }
  const r = tourTarget.getBoundingClientRect();
  placePopover($("tour-pop"), { left: r.left, right: r.right, top: r.top, bottom: r.bottom }, 10);
}

export function renderTourStep() {
  clearTourTarget();
  // A control that went away since the hints were opened takes its hint along.
  while (tourSteps.length && !document.querySelector(tourSteps[tourStep].target)) {
    tourSteps.splice(tourStep, 1);
    tourStep = Math.max(0, Math.min(tourStep, tourSteps.length - 1));
  }
  if (!tourSteps.length) { closeTour(); return; }
  const step = tourSteps[tourStep];
  const isLast = tourStep === tourSteps.length - 1;
  tourTarget = document.querySelector(step.target);
  tourTarget.classList.add("tour-target");
  tourTarget.scrollIntoView?.({ block: "nearest" });
  $("tour-title").textContent = t(step.hintKey);
  $("tour-count").textContent = `${tourStep + 1} / ${tourSteps.length}`;
  $("tour-next").textContent = t(isLast ? "tourFinish" : "tourNext");
  placeTourHint();
  $("tour-next").focus({ preventScroll: true });
}

export function tourGoto(i) {
  tourStep = Math.max(0, Math.min(tourSteps.length - 1, i));
  renderTourStep();
}

// Keys while the hints are open: Tab stays inside the hint, Escape skips it (a short
// notice says where to reopen it), the arrows and Enter step through.
export function tourKeydown(e) {
  if ($("tour-modal").classList.contains("hidden")) return; // set aside for a dialog
  // A confirmation dialog on top owns every key while it is open --
  // otherwise Escape would close both it and the hints underneath on one press.
  if (!$("confirm-modal").classList.contains("hidden")) return;
  // The screenshot editor covers the hints and owns the keys until it closes.
  if (!$("snip-edit").classList.contains("hidden")) return;
  if (e.key === "Tab") { trapTabWithin($("tour-pop"), e); return; }
  if (e.key === "Escape") { e.preventDefault(); tourSkipWithNotice(); return; }
  if (e.key === "ArrowLeft") { e.preventDefault(); tourGoto(tourStep - 1); return; }
  if (e.key === "ArrowRight") { e.preventDefault(); tourGoto(tourStep + 1); return; }
  if (e.key === "Enter" && !e.target.closest("button")) {
    // A focused button already turns Enter into its own click; only steps in for
    // everything else.
    e.preventDefault();
    tourStep >= tourSteps.length - 1 ? tourFinish() : tourGoto(tourStep + 1);
  }
}

export async function openTour() {
  // A control that is switched off stays in the page but takes no room: no hint for it.
  tourSteps = TOUR_STEPS.filter((s) => document.querySelector(s.target)?.getClientRects().length > 0);
  if (!tourSteps.length) return;
  tourStep = 0;
  $("tour-modal").classList.remove("hidden");
  document.addEventListener("keydown", tourKeydown);
  tourWatch = new MutationObserver(placeTourHint);
  tourWatch.observe($("grid"), { childList: true });
  tourAside?.disconnect();
  tourAside = new MutationObserver(stepAside);
  for (const el of otherOverlays()) tourAside.observe(el, { attributes: true, attributeFilter: ["class"] });
  renderTourStep();
}

export function closeTour() {
  clearTourTarget();
  tourWatch?.disconnect();
  tourWatch = null;
  tourAside?.disconnect();
  tourAside = null;
  $("tour-modal").classList.add("hidden");
  document.removeEventListener("keydown", tourKeydown);
}

export async function tourSkip() {
  closeTour();
  await saveUiState("tourSeen", true); // Skip writes nothing else
}

// Escape skips at once; a short notice says where the hints can be opened again.
export async function tourSkipWithNotice() {
  await tourSkip();
  toast(t("tourSkippedToast"));
}

export async function tourFinish() {
  closeTour();
  await saveUiState("tourSeen", true);
}

export function wireTour() {
  // Closed first: the hints point at the main window, and closing hands the focus back before
  // the first hint takes it.
  EXPERT_ACTIONS["tour-open"] = () => { hideSettings(); return openTour(); };
}
