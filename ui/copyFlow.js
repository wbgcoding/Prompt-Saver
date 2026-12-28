// Copying a prompt: usage log, variable paste, keyboard focus ring and
// close-on-copy.
import { $, ctxEl, errToast, flag, gridEl, invoke, KB_FOCUS_FADE_MS, optFlag, prompts, t, toast, val } from "./core.js";
import { COOLDOWN_MS } from "./copyDefaults.js";
import { copyTextChecked, playCopySound } from "./floatShared.js";
import { dialogTokens, peekRotatedText, resolveVars, varsWindowPending } from "./promptVars.js";
import { activeView, layoutOf, miniMenu } from "./views.js";
import { afterChainPicks, chainLock, chainMode, chainSel, onChainClick, setChainLock, setChainMode, toggleChainPick } from "./chain.js";
import { autoPasteNow, showCopied } from "./tiles.js";
import { copyResolved, readyForCopy } from "./library.js";
import { recordToolUsage } from "./management.js";
import { folderById, openTileFolderPop } from "./gridFolders.js";

// Record a copy for the history/usage journal (the backend honours the privacy flag).
// Every successful copy path ends here, so this is the one place that may start the
// cooldown.
export const recordCopy = (id) => {
  markCopied(id);
  if (optFlag("copySound")) playCopySound(val("copySoundVolume"));
  return invoke("record_copy", { id }).catch(() => {});
};

// Per-prompt copy throttle: block re-copying the SAME prompt within the cooldown
// (expert value, 0 = off). Other prompts are never blocked, so a wrong pick can
// be corrected instantly. Returns true if this copy should be skipped.
// The check is pure: a copy that never happened (the placeholder dialog was cancelled)
// must not lock the prompt out for the whole cooldown.
export const copyTimes = new Map();
export const COPY_TIMES_CAP = 256; // sweep entries past the cooldown once the map grows
export function copyOnCooldown(id) {
  const last = copyTimes.get(id);
  return !!last && Date.now() - last < COOLDOWN_MS;
}
// Start the cooldown for a prompt that really was copied.
export function markCopied(id) {
  const now = Date.now();
  if (copyTimes.size >= COPY_TIMES_CAP) {
    for (const [k, t0] of copyTimes) if (now - t0 >= COOLDOWN_MS) copyTimes.delete(k);
  }
  copyTimes.set(id, now);
}

// Peek the entry a rotating prompt would copy, fill its placeholders, hand the text
// to `copyFn` and advance the rotation only when that copy really happened (a
// cancelled placeholder window or a failed copy burns no entry; a failed peek falls
// back to the stored text and must not be followed by a commit). `afterResolve` runs
// right after the placeholders are answered, cancelled or not. Resolves to copyFn's
// result, false when cancelled. A confidential prompt first goes through the same vault
// re-check as every other copy (readyForCopy) unless the caller already did (`vaultChecked`);
// `beforeAsk` is passed on for a password question or a locked notice while the window is hidden.
// Rotating prompts being copied right now: a second activation (double press, hotkey during a
// click) would peek the same entry and then advance the rotation twice, skipping an entry that
// was never copied, so it is dropped while the first one runs.
const rotatingInFlight = new Set();
export async function peekResolveCommit(p, copyFn, opts) {
  if (!opts?.vaultChecked) {
    p = await readyForCopy(p, opts?.beforeAsk);
    if (!p) return false;
  }
  const afterResolve = opts?.afterResolve;
  const resolve = opts?.resolve ?? ((raw) => resolveVars(raw, { secret: !!p.secret, beforeAsk: opts?.beforeAsk }));
  const rotating = (p.variants || []).length > 0;
  if (rotating) {
    if (rotatingInFlight.has(p.id)) return false;
    rotatingInFlight.add(p.id);
  }
  try {
    const peek = rotating ? await invoke("rotation_peek", { id: p.id }).catch(() => null) : null;
    const rawText = peek ? peek.text : p.text;
    const text = await resolve(rawText);
    afterResolve?.();
    if (text === null || text === false) return false;
    const ok = await copyFn(text);
    if (ok && rotating && peek) { invoke("rotation_commit", { id: p.id, served: peek.index }).catch(() => {}); recordToolUsage("rotation_advance"); }
    return ok;
  } finally {
    if (rotating) rotatingInFlight.delete(p.id);
  }
}

// Copy a text prompt after filling its placeholders. `paste` is only set by
// activations that mean "paste" (Enter on a focused tile, a prompt hotkey with the
// paste option on); a plain click copies and nothing else, exactly like a prompt
// without variables.
export let varsPasteRequested = false;
// The prompt whose fill-in window was opened here: only a press on that same prompt is the second
// half of a double click; another prompt, or a window a hotkey or the tray opened, does not take it.
let varsPendingId = null;
// The tile answers a copy. One without a tile in the open view (copied from the library, say) gets
// the plain notice, unless the user is working in another program.
function tellCopied(el) {
  if (el) showCopied(el);
  else if (globalThis.document?.hasFocus()) toast(t("copied"));
}
export async function copyTextWithVars(p, el, paste = false) {
  // The placeholder window is already up for an earlier press of this prompt: this one is the
  // second half of a double click. It must not start another question, it only
  // upgrades the pending copy to a paste.
  if (varsWindowPending && varsPendingId === p.id) { varsPasteRequested = true; return; }
  varsPasteRequested = false;
  varsPendingId = p.id;
  let pasteAfter = paste;
  let ok;
  try {
    ok = await peekResolveCommit(
      p,
      (text) => copyTextChecked(invoke, text, { secret: !!p.secret }).then(() => true, (e) => { errToast(e); return false; }),
      {
        afterResolve: () => {
          pasteAfter = paste || (varsPasteRequested && flag("autoPaste"));
          varsPasteRequested = false;
        },
      },
    );
  } finally {
    if (varsPendingId === p.id) varsPendingId = null;
  }
  if (ok) {
    tellCopied(el);
    recordCopy(p.id);
    if (pasteAfter) await autoPasteNow(el);
    maybeCloseOnCopy();
  }
}

// ---- Keyboard navigation: arrow keys move a focus ring across the grid,
// Enter/Space copies the focused tile.
export let kbFocus = null;
export let kbFadeTimer = null;
// The ring also walks grid-folder cells; their key is "folder:<id>", a prompt's is its id.
const FOLDER_KEY = "folder:";
const kbKeyOf = (el) => el.dataset.id || (el.dataset.folderId ? FOLDER_KEY + el.dataset.folderId : "");
const kbElOf = (key) => gridEl.querySelector(key.startsWith(FOLDER_KEY)
  ? `.folder-tile[data-folder-id="${CSS.escape(key.slice(FOLDER_KEY.length))}"]`
  : `.tile[data-id="${CSS.escape(key)}"]`);
export function focusTile(id) {
  clearTimeout(kbFadeTimer);
  kbFocus = id;
  for (const el of gridEl.querySelectorAll(".tile")) {
    el.classList.toggle("kb-focus", kbKeyOf(el) === id);
    if (kbKeyOf(el) === id) el.setAttribute("aria-current", "true"); else el.removeAttribute("aria-current");
  }
  // The ring is visual only; the live region makes a screen reader say which tile it sits on.
  const target = kbElOf(id);
  const live = document.getElementById("grid-live");
  if (live) live.textContent = target?.getAttribute("aria-label") || target?.dataset.tipName || "";
  for (const el of gridEl.querySelectorAll(".tile.kb-leaving")) el.classList.remove("kb-leaving");
  target?.scrollIntoView({ block: "nearest" });
}
// A redraw replaces the tiles: the ring goes onto the new one, or away with a tile that is gone.
export function redrawKbFocus() {
  if (!kbFocus) return;
  const el = kbElOf(kbFocus);
  if (!el) { clearKbFocus(); return; }
  el.classList.add("kb-focus");
  el.setAttribute("aria-current", "true");
}
// Clears the focus ring. `fade` smoothly transitions it out (used on window blur).
export function clearKbFocus(fade) {
  const el = kbFocus ? kbElOf(kbFocus) : null;
  kbFocus = null;
  for (const tile of gridEl.querySelectorAll(".tile.kb-focus")) { tile.classList.remove("kb-focus"); tile.removeAttribute("aria-current"); }
  const live = document.getElementById("grid-live");
  if (live) live.textContent = "";
  if (fade && el) {
    el.classList.add("kb-leaving");
    setTimeout(() => el.classList.remove("kb-leaving"), 520);
  }
}

// The cells the arrow keys walk: the layout the grid shows plus the grid-folder cells, read from
// the drawn cells.
export function kbNavMap() {
  const layout = { ...layoutOf(activeView()) };
  // A placed prompt that is not drawn (an archived one keeps its cell) cannot hold the focus ring.
  const drawn = new Set([...gridEl.querySelectorAll(".tile")].map((el) => el.dataset.id));
  for (const id of Object.keys(layout)) if (!drawn.has(id)) delete layout[id];
  for (const el of gridEl.querySelectorAll(".folder-tile")) {
    const cell = el.closest(".cell");
    if (cell) layout[FOLDER_KEY + el.dataset.folderId] = [Number(cell.dataset.col), Number(cell.dataset.row)];
  }
  return layout;
}
// Enter on the ring: a folder cell opens its popover and hands the focus to the first member.
export function activateKbFocus(key) {
  if (!key.startsWith(FOLDER_KEY)) return activateTile(key);
  const f = folderById(key.slice(FOLDER_KEY.length));
  const el = kbElOf(key);
  if (!f || !el) return;
  openTileFolderPop(f, el);
  document.querySelector(".tile-folder-pop:not(.hidden) .folder-member-tile, .tile-folder-pop:not(.hidden) button")?.focus();
}
// Menu key / Shift+F10 on the ring: ask the focused cell for its own menu (the same handler a
// right-click reaches, so a switched-off tile menu stays off) and move the focus into it.
export function openKbMenu(key) {
  const el = kbElOf(key);
  if (!el) return;
  const r = el.getBoundingClientRect();
  el.dispatchEvent(new MouseEvent("contextmenu", {
    bubbles: true, cancelable: true, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2,
  }));
  const menu = [ctxEl, miniMenu].find((m) => !m.classList.contains("hidden"));
  menu?.querySelector("button:not(.hidden):not(:disabled)")?.focus();
}
export function moveKbFocus(dc, dr) {
  const layout = kbNavMap();
  const cells = Object.entries(layout);
  if (!cells.length) return;
  if (!kbFocus || !layout[kbFocus]) { focusTile(cells[0][0]); return; }
  const [cc, cr] = layout[kbFocus];
  let best = null;
  let bestD = Infinity;
  for (const [id, [col, row]] of cells) {
    if (id === kbFocus) continue;
    const inDir = (dc > 0 && col > cc) || (dc < 0 && col < cc) || (dr > 0 && row > cr) || (dr < 0 && row < cr);
    if (!inDir) continue;
    // Prefer the same row/column: penalise the off-axis distance heavily.
    const d = dc ? Math.abs(col - cc) + Math.abs(row - cr) * 4 : Math.abs(row - cr) + Math.abs(col - cc) * 4;
    if (d < bestD) { bestD = d; best = id; }
  }
  if (best) focusTile(best);
}
// A copy swallowed by the cooldown would give no feedback; a quick shake on the tile says
// "that did nothing".
export function blockedByCooldown(id, el) {
  if (!copyOnCooldown(id)) return false;
  if (el) {
    el.classList.add("cooldown-blocked");
    setTimeout(() => el.classList.remove("cooldown-blocked"), 250);
  }
  return true;
}
// Enter and Space belong to a focused control (button, select, link, ...), not to the focus ring.
function controlOwnsActivateKey(target) {
  return !!target?.closest?.("button, select, a, summary, [role=button], [tabindex]");
}
// One activation path for "copy this prompt now": Enter on a focused tile and a
// prompt hotkey both land here, so usage recording, chain semantics and
// placeholder filling behave identically. `paste` decides whether the copy is also
// pushed into the last app: Enter follows the auto-paste setting, a hotkey follows
// its own option. `from` is the element to answer on when it is not a grid tile, `beforeAsk`
// runs before a password question for a caller whose window may be hidden.
export async function activateTile(id, paste = flag("autoPaste"), from = null, beforeAsk) {
  const p = prompts.find((x) => x.id === id);
  if (!p) return;
  const el = from || gridEl.querySelector(`.tile[data-id="${CSS.escape(id)}"]`);
  if (chainMode) { await toggleChainPick(p, beforeAsk); return; }
  if (blockedByCooldown(id, el)) return;
  if (dialogTokens(p, await peekRotatedText(p)).length) {
    await copyTextWithVars(p, el, paste);
  } else if (await copyResolved(p, null, beforeAsk)) {
    tellCopied(el);
    recordCopy(id);
    if (paste) await autoPasteNow(el);
    maybeCloseOnCopy();
  }
}

// A prompt was triggered from outside the grid: its global hotkey or a tray
// quick-copy entry. Placeholders that still need typing are asked for in a
// small window of their own, so the app the user is working in stays in front;
// everything else copies (and optionally pastes) without ever showing up.
export async function onPromptHotkey(id, paste) {
  const p = prompts.find((x) => x.id === id);
  if (!p) return;
  const showWindow = () => invoke("focus_main_window").catch(() => {});
  if (dialogTokens(p, await peekRotatedText(p)).length) {
    // Chain mode is an in-window gesture: a hotkey then still goes through the grid.
    if (!chainMode) { await copyOutsideApp(p, paste); return; }
    await showWindow();
  }
  // A locked prompt shows no placeholders; its password is asked in the main window.
  await activateTile(id, paste, null, showWindow);
}

// The hotkey/tray copy of a prompt with manual placeholders: ask in the standalone
// window, then finish the copy exactly like every other path does.
export async function copyOutsideApp(p, paste) {
  if (copyOnCooldown(p.id)) return;
  const ok = await peekResolveCommit(
    p,
    (text) => copyTextChecked(invoke, text, { secret: !!p.secret }).then(() => true, (e) => { errToast(e); return false; }),
    {
      afterResolve: () => { varsPasteRequested = false; }, // a second press only upgrades copies started in the window
      beforeAsk: () => invoke("focus_main_window").catch(() => {}), // a vault password is asked in the main window
    },
  );
  if (ok) {
    recordCopy(p.id);
    if (paste) await autoPasteNow(null);
    maybeCloseOnCopy();
  }
}
// Expert opt: hide the window to the tray right after a prompt copy.
export function maybeCloseOnCopy() {
  if (!optFlag("hideWindowOnCopy")) return;
  try { window.__TAURI__?.window?.getCurrentWindow?.()?.hide?.().catch?.(() => {}); } catch { /* no-op */ }
}

export function bindCopyFlow() {
  // Chain mode: combine several text buttons into one clipboard copy. A single
  // click toggles it.
  $("chain-btn").addEventListener("click", onChainClick);
  // A paste inside this window ends chain mode (unless latched); the clipboard
  // already holds the chain. A paste in another program is not seen here, so the
  // chain simply stays until the chain button ends it. A password pasted into a dialog is not
  // a paste of the chain.
  document.addEventListener("keydown", (e) => {
    if (chainMode && !chainLock && (e.ctrlKey || e.metaKey) && (e.key === "v" || e.key === "V") && !e.target?.closest?.("#confirm-modal")) setChainMode(false);
  });
  // Arrow keys move a focus ring across grid tiles; Enter/Space copies.
  const NAV = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
  document.addEventListener("keydown", (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.target?.closest?.("input, textarea, [contenteditable]")) return;
    if (document.querySelector(".overlay:not(.hidden)")) return; // a dialog is open
    if (e.target?.closest?.(".tile-folder-pop")) return; // inside an open folder the keys are its own
    if ((e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) && kbFocus) { e.preventDefault(); openKbMenu(kbFocus); return; }
    if (NAV[e.key]) { e.preventDefault(); moveKbFocus(...NAV[e.key]); }
    else if (e.key === "Enter" || e.key === " ") {
      // A closed grid folder hands the focus to its tile: the key opens it again.
      const folder = e.target?.classList?.contains("folder-tile") ? FOLDER_KEY + e.target.dataset.folderId : "";
      const target = folder || (!controlOwnsActivateKey(e.target) && kbFocus);
      if (target) { e.preventDefault(); activateKbFocus(target); }
    }
  });
  // Hold Shift during keyboard navigation to arm chaining on the fly: it switches
  // on while Shift is down and off again when released: unless a prompt was picked
  // into the chain during the hold, in which case it latches "always on" so the
  // user can keep building the chain from there.
  let shiftChain = false;
  const kbBlocked = (e) => e.target.closest("input, textarea, [contenteditable]") || document.querySelector(".overlay:not(.hidden)");
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Shift" || e.repeat || shiftChain || chainMode) return;
    // Only while the focus ring is in use: Shift+Tab or Shift+wheel elsewhere is not chaining.
    if (!kbFocus || !flag("chainPrompts") || kbBlocked(e)) return;
    shiftChain = true;
    setChainMode(true);
  });
  const endShiftChain = () => {
    if (!shiftChain) return;
    shiftChain = false;
    // A pick that still asks for its placeholders decides first.
    afterChainPicks(() => {
      if (shiftChain || !chainMode) return;
      if (!chainSel.length) { setChainMode(false); return; }
      if (flag("chainLock")) setChainLock(); // picked something → keep the chain alive
    });
  };
  document.addEventListener("keyup", (e) => { if (e.key === "Shift") endShiftChain(); });
  // The keyup never arrives when the window loses focus while Shift is held
  // (Alt+Tab, a system dialog), which would leave the chain stuck on.
  window.addEventListener("blur", endShiftChain);
}

export function wireCopyFlow() {
  // The keyboard focus ring fades a short while after the window loses focus, so a
  // left-behind highlight doesn't linger over other apps (the delay is
  // KB_FOCUS_FADE_MS; the fade-out itself is a smooth 480ms CSS transition).
  window.addEventListener("blur", () => {
    if (!kbFocus) return;
    clearTimeout(kbFadeTimer);
    kbFadeTimer = setTimeout(() => clearKbFocus(true), KB_FOCUS_FADE_MS);
  });
  window.addEventListener("focus", () => { clearTimeout(kbFadeTimer); });
}
