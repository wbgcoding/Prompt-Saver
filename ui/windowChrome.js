// Window chrome: language apply, bar toggles, the tile tooltip engine, clear buttons,
// the lightbox and the shortcuts modal.
import { $, ALL_SHORTCUT_SCOPES, applyBrand, CLEAR_SVG, drag, flag, inputEl, invoke, LANG, mediaBarLabels, settings, shortcutRows, shortcutSections, t, videoCache, withShortcut } from "./core.js";
import { TOOLTIP_DELAY_MS } from "./copyDefaults.js";
import { updateExamplesBanner } from "./views.js";
import { fitAllTiles } from "./tiles.js";
import { fillVarHighlighted } from "./promptVars.js";
import { placePopover } from "./popover.js";
import { buildShortcutRows, closeShortcutsOverlay, keysLabel, openShortcutsOverlay, SCOPE_TITLE_KEYS } from "./shortcuts.js";
import { renderHotkeysList } from "./hotkeys.js";
import { forgetPinned, forgetSearch, pinnedList, pinSearchOrWarn, recentList, recentRow, rememberSearch, unpinSearch } from "./recentSearches.js";

export function applyI18n() {
  document.documentElement.lang = LANG;
  applyBrand();
  document.querySelectorAll("[data-i18n]").forEach((el) => { el.textContent = t(el.dataset.i18n); });
  document.querySelectorAll("[data-i18n-ph]").forEach((el) => { el.placeholder = t(el.dataset.i18nPh); });
  // The placeholder stays short so the field keeps one line in a small window; the save
  // shortcut is built from the shortcut table and lives in the tooltip and accessible name.
  inputEl.placeholder = t("promptPhComposer");
  const composerTip = t("composerTip").replace("{keys}", () => keysLabel("mainCreate", LANG, t));
  inputEl.title = composerTip;
  inputEl.setAttribute("aria-label", composerTip);
  // A shortcut-bearing element gets its tooltip built from SHORTCUTS (base
  // description + key combo) instead of the plain translation.
  document.querySelectorAll("[data-i18n-title]").forEach((el) => {
    if (el.dataset.shortcut) withShortcut(el, el.dataset.shortcut);
    else el.title = t(el.dataset.i18nTitle);
  });
  document.querySelectorAll("[data-i18n-aria]").forEach((el) => { el.setAttribute("aria-label", t(el.dataset.i18nAria)); });
  // The maximize button's label flips between maximize and restore with the window state.
  document.querySelectorAll("[data-status-key]").forEach((el) => {
    el.textContent = t(el.dataset.statusKey).replace("{" + el.dataset.statusToken + "}", () => el.dataset.statusValue);
  });
  const winMax = document.getElementById("win-max");
  if (winMax) winMax.setAttribute("aria-label", t(document.body.classList.contains("win-maximized") ? "winRestore" : "winMaximize"));
  // Cached video tiles keep their media bar across a language switch; its button labels
  // are not markup, so data-i18n never reaches them. Walk videoCache itself: a tile from
  // an inactive view is cached but detached, so querySelectorAll would miss it.
  for (const { wrap } of videoCache.values()) {
    wrap.querySelector(".media-bar")?.setLabels?.(mediaBarLabels());
  }
  updateExamplesBanner(); // its label carries a live count, not a plain data-i18n string
  applyBarToggleTips();
}

// ---- Collapsible bars (header / composer) ----
export function applyBars() {
  const header = settings.show_header !== false;
  const composer = settings.show_composer !== false;
  document.body.classList.toggle("no-header", !header);
  document.body.classList.toggle("no-composer", !composer);
  $("show-top").classList.toggle("hidden", header);
  $("show-bottom").classList.toggle("hidden", composer);
  // The grid area changed size: re-fit the tile text.
  requestAnimationFrame(() => fitAllTiles());
}

export function setBars(header, composer) {
  settings.show_header = header;
  settings.show_composer = composer;
  invoke("set_bars", { header, composer }).catch(() => {});
  applyBars();
}

// Mentions the double-click shortcut in the two restore buttons' tooltip while
// barToggleBoth is on, reusing the expert-menu row's explanation text.
export function applyBarToggleTips() {
  const hint = flag("barToggleBoth") ? ` ${t("tipBarToggleBoth")}` : "";
  const keys = { "show-top": "showBarTop", "show-bottom": "showBarBottom" };
  for (const [id, key] of Object.entries(keys)) $(id).title = t(key) + hint;
}

// Themed tooltips: ONE shared popup for every hover hint (rich tile previews and the
// native `title` of any button/icon), so nothing falls back to the OS tooltip. A raw
// `title` is converted to `data-tip` on first hover and removed; tiles carry
// `data-tip-name`/`data-tip-body` for the richer layout.
export let tipEl = null;
export let tipCur = null;   // element the tooltip is currently anchored to
export let tipTimer = null;   // auto-hide (AFK) timer once a tip is shown
export const TOOLTIP_HIDE_MS = 15000; // how long a shown tooltip stays before it hides itself
export let tipShowTimer = null; // hover show-delay timer before a tip appears
export let tipPending = null;   // element whose tip is scheduled but not yet shown
export let tipExpired = null; // element whose tooltip timed out; suppressed until another is hovered
export let tipPtrX = 0, tipPtrY = 0; // last pointer position (a delayed tip places here)
export function clearTipShow() {
  if (tipShowTimer) { clearTimeout(tipShowTimer); tipShowTimer = null; }
  tipPending = null;
}
export function hideTileTip() {
  tipCur = null;
  clearTipShow();
  if (tipTimer) { clearTimeout(tipTimer); tipTimer = null; }
  tipEl?.classList.remove("show");
}
// Clear-X inside a text field or textarea; shows while the field holds text.
export function wireClear(el) {
  if (!el || el.dataset.clearWired || el.readOnly) return;
  const isTa = el.tagName === "TEXTAREA";
  if (!isTa) {
    const type = (el.getAttribute("type") || "text").toLowerCase();
    if (!["text", "search", "number", ""].includes(type)) return;
    if (el.classList.contains("grid-mini")) return; // too tiny for an X
    if (el.classList.contains("snip-edit-text-input")) return; // placed on the picture; a wrapper would stay in the corner
  }
  el.dataset.clearWired = "1";
  const wrap = document.createElement("span");
  wrap.className = "clear-wrap" + (isTa ? " clear-wrap-ta" : "");
  el.parentNode.insertBefore(wrap, el);
  wrap.appendChild(el);
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "clear-btn";
  btn.tabIndex = -1;
  btn.dataset.i18nAria = "clearField"; // applyI18n keeps it current across a language switch
  btn.setAttribute("aria-label", t("clearField"));
  btn.innerHTML = CLEAR_SVG;
  wrap.appendChild(btn);
  const upd = () => btn.classList.toggle("show", !!el.value);
  el.addEventListener("input", upd);
  // A value the app sets itself fires no input event.
  const native = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), "value");
  if (native?.set) {
    Object.defineProperty(el, "value", { configurable: true, get: () => native.get.call(el), set: (v) => { native.set.call(el, v); upd(); } });
  }
  btn.addEventListener("mousedown", (e) => e.preventDefault()); // keep focus
  btn.addEventListener("click", () => {
    el.value = "";
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.focus();
    upd();
  });
  upd();
}
// The small X inside a hotkey field removes the shortcut and nothing else. The generic
// clear X skips read-only inputs and every hotkey field is read-only, so this one is
// built by hand. It shows exactly while the field holds a shortcut (css:
// input:not(:placeholder-shown) ~ .clear-btn) and is keyboard-reachable because it is the
// only way to remove a hotkey.
export function hotkeyClearX(input, onClear, id) {
  const wrap = document.createElement("span");
  wrap.className = "clear-wrap hotkey-clear-wrap";
  input.parentNode.insertBefore(wrap, input);
  wrap.appendChild(input);
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "clear-btn";
  btn.tabIndex = 0;
  if (id) btn.id = id;
  btn.dataset.i18nAria = "hotkeyRemove";
  btn.setAttribute("aria-label", t("hotkeyRemove"));
  btn.innerHTML = CLEAR_SVG;
  btn.addEventListener("mousedown", (e) => e.preventDefault());
  btn.addEventListener("click", () => onClear());
  wrap.appendChild(btn);
  return btn;
}
// Wire every text/number input + textarea (idempotent): call again after any render
// that creates new fields (expert menu, dialogs, backups panel).
export function wireClearButtons(root = document) {
  const sel = "input:not([type=checkbox]):not([type=radio]):not([type=color]):not([type=range]), textarea";
  for (const el of root.querySelectorAll(sel)) wireClear(el);
}

export function wireTooltips() {
  tipEl = document.createElement("div");
  tipEl.className = "tile-tip";
  tipEl.setAttribute("role", "tooltip");
  tipEl.innerHTML = '<div class="tile-tip-name"></div><div class="tile-tip-body"></div><div class="tile-tip-hotkey"></div><div class="tile-tip-len"></div><div class="tile-tip-times"></div><div class="tile-tip-media"></div><div class="tile-tip-notes"></div><div class="tile-tip-rotate"></div><div class="tile-tip-hint"></div>';
  document.body.appendChild(tipEl);
  const nameEl = tipEl.querySelector(".tile-tip-name");
  const bodyEl = tipEl.querySelector(".tile-tip-body");
  const hotkeyEl = tipEl.querySelector(".tile-tip-hotkey");
  const lenEl = tipEl.querySelector(".tile-tip-len");
  const timesEl = tipEl.querySelector(".tile-tip-times");
  const mediaEl = tipEl.querySelector(".tile-tip-media");
  const notesEl = tipEl.querySelector(".tile-tip-notes");
  const rotateEl = tipEl.querySelector(".tile-tip-rotate");
  const hintEl = tipEl.querySelector(".tile-tip-hint");
  const OFF = 16, PAD = 12;
  const placeAt = (cx, cy) => {
    const r = tipEl.getBoundingClientRect();
    let x = cx + OFF;
    let y = cy + OFF;
    if (x + r.width + PAD > innerWidth) x = cx - OFF - r.width;
    if (y + r.height + PAD > innerHeight) y = cy - OFF - r.height;
    // The flip only guards the edge it checked: near a corner a wide tooltip can run off
    // the FAR edge, so clamp both bounds.
    tipEl.style.left = `${Math.max(PAD, Math.min(x, innerWidth - r.width - PAD))}px`;
    tipEl.style.top = `${Math.max(PAD, Math.min(y, innerHeight - r.height - PAD))}px`;
  };
  // Actually reveal the tip for `el` (called immediately or after the show-delay).
  const showNow = (el) => {
    const rich = !!el.dataset.tipName;
    const name = el.dataset.tipName || el.dataset.tip || "";
    if (!name) return;
    tipExpired = null;
    tipCur = el;
    // Plain (icon/label) tooltips get a compact single-line style; tiles get the
    // richer name + preview + hint box.
    tipEl.classList.toggle("plain", !rich);
    // Read for rich and plain tips: a library row's plain "Copy" tooltip carries these
    // two lines too.
    timesEl.textContent = el.dataset.tipTimes || "";
    mediaEl.textContent = el.dataset.tipMedia || "";
    hotkeyEl.textContent = el.dataset.tipHotkey || "";
    if (rich) {
      nameEl.textContent = name;
      fillVarHighlighted(bodyEl, el.dataset.tipBody || "");
      lenEl.textContent = el.dataset.tipLen || "";
      // textContent, so a note is shown as the literal text the user typed.
      notesEl.textContent = el.dataset.tipNotes || "";
      rotateEl.textContent = el.dataset.tipRotate || "";
      hintEl.textContent = el.dataset.tipHint ?? (t("tileTooltip") + (flag("autoPaste") ? " · " + t("autoPasteHint") : ""));
    } else {
      // Plain setting/icon tip: break "<lead sentence>. <details>" into two tidy
      // paragraphs (e.g. the "Expert menu: …" clause drops onto its own line).
      const sp = name.indexOf(". ");
      if (sp > 0 && sp < name.length - 2) {
        nameEl.textContent = name.slice(0, sp + 1);
        bodyEl.textContent = name.slice(sp + 2);
      } else {
        nameEl.textContent = name;
        bodyEl.textContent = "";
      }
      lenEl.textContent = "";
      notesEl.textContent = "";
      // Clear the rotate line (shared with the rich tile tip), or the last hovered tile's
      // "next entry" text would show under every plain tooltip.
      rotateEl.textContent = "";
      hintEl.textContent = "";
    }
    placeAt(tipPtrX, tipPtrY);
    tipEl.classList.add("show");
    // AFK cleanness: auto-hide after the timeout, then don't reshow on this same
    // element until the pointer visits a different one.
    tipTimer = setTimeout(() => { tipExpired = el; hideTileTip(); }, TOOLTIP_HIDE_MS);
  };
  document.addEventListener("pointerover", (e) => {
    if (drag) return; // no hover hints mid-drag
    const el = e.target.closest?.("[data-tip-name], [data-tip], [title]");
    // Minimize/maximize/close never get a hint: they are universally understood
    // and a tooltip right under the cursor there is only in the way.
    if (!el || el.closest(".win-controls")) { if (tipCur) hideTileTip(); clearTipShow(); return; }
    if (el.hasAttribute("title")) { el.dataset.tip = el.getAttribute("title"); el.removeAttribute("title"); }
    // Master switch, after the title is gone: a title left in place shows the hint of Windows.
    if (!flag("tooltipsEnabled")) { if (tipCur || tipPending) hideTileTip(); return; }
    const name = el.dataset.tipName || el.dataset.tip || "";
    if (!name) { hideTileTip(); return; }
    if (el === tipCur) return;     // already showing on this element
    if (el === tipPending) return; // already scheduled for this element
    if (el === tipExpired) return; // timed out here: hover elsewhere to reset
    // New target: drop any pending/showing tip, then (re)arm the show-delay so
    // casually sweeping the pointer across the window shows nothing.
    clearTipShow();
    if (tipCur && tipCur !== el) hideTileTip();
    tipPtrX = e.clientX; tipPtrY = e.clientY;
    tipPending = el;
    tipShowTimer = setTimeout(() => {
      tipShowTimer = null;
      if (tipPending === el) { tipPending = null; showNow(el); }
    }, TOOLTIP_DELAY_MS);
  });
  document.addEventListener("pointermove", (e) => {
    tipPtrX = e.clientX; tipPtrY = e.clientY;
    if (tipCur) placeAt(e.clientX, e.clientY);
  });
  document.addEventListener("pointerout", (e) => {
    if (tipPending && !tipPending.contains(e.relatedTarget)) clearTipShow();
    if (tipCur && !tipCur.contains(e.relatedTarget)) hideTileTip();
  });
  document.addEventListener("pointerdown", hideTileTip); // out of the way while clicking/dragging
}

// ---- Custom window controls (the native OS titlebar is disabled in
// tauri.conf.json, so minimize / maximize / close live in the header). close()
// fires the same CloseRequested event the native X did, so tray behaviour is kept.
export async function wireWindowControls() {
  const win = window.__TAURI__?.window?.getCurrentWindow?.();
  if (!win) return;
  const syncMax = async () => {
    try {
      const max = await win.isMaximized();
      document.body.classList.toggle("win-maximized", max);
      const b = $("win-max");
      if (b) b.setAttribute("aria-label", t(max ? "winRestore" : "winMaximize")); // no title: Windows would show it
    } catch (_) {}
  };
  $("win-min")?.addEventListener("click", () => { win.minimize().catch(() => {}); });
  $("win-max")?.addEventListener("click", async () => {
    try { await win.toggleMaximize(); } catch (_) {}
    syncMax();
  });
  $("win-close")?.addEventListener("click", () => { win.close().catch(() => {}); });
  try { await win.onResized(syncMax); } catch (_) {}
  syncMax();
}

// Themed recent-searches dropdown for a search field, replacing the browser's
// unstyled native autofill. The terms are the shared list in recentSearches.js, pinned
// searches first; picking a term re-runs the field's own search. A pinned row restores the
// whole search through opts.onPickPinned(entry) when given, else it sets the query only.
let searchSuggestSeq = 0;
export function wireSearchSuggest(input, opts = {}) {
  if (!input) return;
  input.setAttribute("autocomplete", "off");
  const pop = document.createElement("div");
  pop.className = "search-suggest hidden";
  const popId = `search-suggest-${++searchSuggestSeq}`;
  pop.id = popId;
  pop.setAttribute("role", "listbox");
  input.setAttribute("role", "combobox");
  input.setAttribute("aria-autocomplete", "list");
  input.setAttribute("aria-controls", popId);
  input.setAttribute("aria-expanded", "false");
  document.body.appendChild(pop);
  // Row highlighted by the arrow keys (-1 = none); the field keeps the focus throughout.
  let activeIdx = -1;
  const hide = () => {
    pop.classList.add("hidden");
    activeIdx = -1;
    input.setAttribute("aria-expanded", "false");
    input.removeAttribute("aria-activedescendant");
  };
  const isOpen = () => !pop.classList.contains("hidden");
  const setActive = (i) => {
    const rows = [...pop.querySelectorAll(".search-suggest-item")];
    activeIdx = rows.length ? Math.max(-1, Math.min(i, rows.length - 1)) : -1;
    rows.forEach((r, n) => {
      r.classList.toggle("active", n === activeIdx);
      r.setAttribute("aria-selected", n === activeIdx ? "true" : "false");
    });
    if (rows[activeIdx]) input.setAttribute("aria-activedescendant", rows[activeIdx].id);
    else input.removeAttribute("aria-activedescendant");
    rows[activeIdx]?.scrollIntoView({ block: "nearest" });
  };
  const pick = (term) => {
    input.value = term;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    rememberSearch(term);
    hide();
  };
  const pickPinned = (entry) => {
    if (opts.onPickPinned) { hide(); opts.onPickPinned(entry); return; }
    input.value = entry.query;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    hide(); // last: the input event opens the list
  };
  // The rows as shown, in order: {entry} for a pinned one, {term} for a recent one.
  let shown = [];
  const show = () => {
    activeIdx = -1;
    input.removeAttribute("aria-activedescendant");
    if (!flag("searchSuggest")) { hide(); return; }
    const q = input.value.trim().toLowerCase();
    const pins = pinnedList().filter((e) => !q || e.query.toLowerCase().includes(q) || e.tags.some((x) => x.includes(q)));
    const items = recentList().filter((x) => !q || x.toLowerCase().includes(q));
    pop.innerHTML = "";
    shown = [...pins.map((entry) => ({ entry })), ...items.map((term) => ({ term }))];
    if (!shown.length) { hide(); return; }
    for (const entry of pins) {
      pop.appendChild(recentRow(entry.query, {
        id: `${popId}-opt-${pop.children.length}`,
        pinned: true,
        entry,
        onPick: () => pickPinned(entry),
        onUnpin: (e) => { unpinSearch(e); show(); },
        onForget: () => {
          forgetPinned(entry);
          show();
        },
      }));
    }
    for (const term of items) {
      pop.appendChild(recentRow(term, {
        id: `${popId}-opt-${pop.children.length}`,
        onPick: pick,
        onPin: (x) => { pinSearchOrWarn({ query: x, tags: [], sort: "" }); show(); },
        onForget: (x) => {
          forgetSearch(x);
          show(); // re-render the shortened list, keeping the popup open
        },
      }));
    }
    const r = input.getBoundingClientRect();
    // Size to the terms (short), not the full search field: a full-width bar over a wide
    // library search looks oversized. At least 220px, at most the field.
    pop.style.width = "";
    pop.style.minWidth = `${Math.min(220, r.width)}px`;
    pop.style.maxWidth = `${r.width}px`;
    // Read on every open: a language switch renames the field, not the list.
    pop.setAttribute("aria-label", input.getAttribute("aria-label") || input.placeholder || "");
    input.setAttribute("aria-expanded", "true");
    placePopover(pop, r);
  };
  // Open on an explicit click/type, NOT on the focus the dialog may grab on open.
  input.addEventListener("pointerdown", show);
  input.addEventListener("input", show);
  input.addEventListener("keydown", (e) => {
    if (e.isComposing) return; // the IME owns its own keys
    const rows = isOpen() ? pop.querySelectorAll(".search-suggest-item") : [];
    if (rows.length && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
      e.preventDefault();
      setActive(e.key === "ArrowDown" ? (activeIdx + 1) % rows.length : (activeIdx <= 0 ? rows.length - 1 : activeIdx - 1));
    } else if (e.key === "Escape" && rows.length) {
      // Closes the list only; a second Escape reaches whatever the field's window does with it.
      e.preventDefault();
      e.stopPropagation();
      hide();
    } else if (e.key === "Delete" && e.shiftKey && activeIdx >= 0 && rows[activeIdx]) {
      e.preventDefault();
      const cur = shown[activeIdx];
      if (cur?.entry) forgetPinned(cur.entry); else forgetSearch(rows[activeIdx].dataset.term);
      const keep = activeIdx;
      show();
      setActive(keep);
    } else if (e.key === "Enter") {
      if (activeIdx >= 0 && rows[activeIdx]) {
        e.preventDefault();
        const cur = shown[activeIdx];
        if (cur?.entry) pickPinned(cur.entry); else pick(rows[activeIdx].dataset.term);
        return;
      }
      rememberSearch(input.value);
      hide();
    }
  });
  input.addEventListener("blur", () => { rememberSearch(input.value); setTimeout(hide, 120); });
}

// ---- Fullscreen media viewer (lightbox): click a preview to zoom (wheel) + pan
// (drag). Stays inside the app window; X / Escape / backdrop-click close it.
export let lbScale = 1, lbX = 0, lbY = 0, lbDrag = null;
export function lbMedia() {
  return $("lightbox-img").classList.contains("hidden") ? $("lightbox-video") : $("lightbox-img");
}
export function lbApply() {
  lbMedia().style.transform = `translate(${lbX}px, ${lbY}px) scale(${lbScale})`;
  $("lightbox-stage").classList.toggle("zoomed", lbScale > 1);
}
// Screen point -> the media's local CSS coordinates with the CURRENT scale divided out
// again, so it stays comparable to lbX/lbY (pre-scale units) at any zoom. Reads the live,
// transformed bounding rect.
export function lbToLocal(clientX, clientY) {
  const rect = lbMedia().getBoundingClientRect();
  return { x: (clientX - rect.left) / lbScale, y: (clientY - rect.top) / lbScale };
}
// Takes an element's hover text away, also after the first hover has moved it into data-tip.
export function clearTip(el) {
  el.removeAttribute("title");
  el.removeAttribute("data-tip");
}
export function openLightbox(src, isVideo) {
  if (!src) return;
  lbScale = 1; lbX = 0; lbY = 0;
  const img = $("lightbox-img"), vid = $("lightbox-video");
  img.classList.toggle("hidden", isVideo);
  vid.classList.toggle("hidden", !isVideo);
  if (isVideo) { vid.src = src; vid.play?.().catch(() => {}); }
  else { vid.pause?.(); vid.removeAttribute("src"); img.src = src; }
  lbApply();
  $("lightbox").classList.remove("hidden");
}
export function closeLightbox() {
  if ($("lightbox").classList.contains("hidden")) return;
  $("lightbox").classList.add("hidden");
  const vid = $("lightbox-video");
  vid.pause?.(); vid.removeAttribute("src");
  vid.load?.(); // drops the loaded media so the stream is released, not just hidden
  $("lightbox-img").removeAttribute("src");
}
export function wireLightbox() {
  const stage = $("lightbox-stage");
  let dragged = false; // the click that ends a drag must not close the viewer
  $("lightbox-close").addEventListener("click", closeLightbox);
  // Backdrop click closes only when not zoomed (a zoomed click may be a pan).
  stage.addEventListener("click", (e) => {
    if (dragged) { dragged = false; return; }
    if (lbScale === 1 && e.target === stage) closeLightbox();
  });
  stage.addEventListener("wheel", (e) => {
    e.preventDefault();
    // Keep the point under the cursor fixed instead of zooming to the media's centre:
    // read it before and after the scale change and slide the pan by the difference,
    // scaled back up. The pan is a CSS translate applied AFTER the scale, so it moves the
    // media in already-scaled screen pixels, not the pre-scale ones lbToLocal reads.
    const before = lbToLocal(e.clientX, e.clientY);
    const delta = e.deltaY || e.deltaX; // Shift+wheel and sideways swipes report only deltaX
    if (!delta) return;
    lbScale = Math.min(8, Math.max(1, lbScale * (delta < 0 ? 1.15 : 1 / 1.15)));
    if (lbScale < 1.001) lbScale = 1; // float drift after many notches must not leave 1.0000000000000002
    if (lbScale === 1) {
      lbX = 0; lbY = 0;
      endDrag(); // a held button would go on moving a picture that cannot be dragged back
    } else {
      lbApply(); // commit the new scale so the rect below reflects it
      const after = lbToLocal(e.clientX, e.clientY);
      lbX += (after.x - before.x) * lbScale;
      lbY += (after.y - before.y) * lbScale;
    }
    lbApply();
  }, { passive: false });
  stage.addEventListener("pointerdown", (e) => {
    dragged = false;
    if (lbScale <= 1 || e.target.closest(".lightbox-close")) return;
    lbDrag = { x: e.clientX, y: e.clientY };
    dragged = true;
    stage.classList.add("grabbing");
    stage.setPointerCapture?.(e.pointerId);
  });
  stage.addEventListener("pointermove", (e) => {
    if (!lbDrag) return;
    lbX += e.clientX - lbDrag.x;
    lbY += e.clientY - lbDrag.y;
    lbDrag.x = e.clientX; lbDrag.y = e.clientY;
    lbApply();
  });
  const endDrag = () => { lbDrag = null; stage.classList.remove("grabbing"); };
  stage.addEventListener("pointerup", endDrag);
  stage.addEventListener("pointercancel", endDrag);
}

// The "?" overview both editors open: the same modal shell as every other list modal,
// filled from SHORTCUTS. `withGlobal` adds the rebindable global/per-tile hotkey list on
// top (and the width it needs); the editors' "?" buttons open the plain key list.
// `allWindows` lists one titled section per window instead of one flat table.
export function openShortcutsModal(scope, { withGlobal = false, allWindows = false } = {}) {
  openShortcutsOverlay($("shortcuts-modal"));
  $("shortcuts-global").classList.toggle("hidden", !withGlobal);
  $("shortcuts-modal").querySelector(".modal").classList.toggle("modal-narrow", !withGlobal);
  if (withGlobal) {
    $("hotkeys-search").value = "";
    renderHotkeysList();
  }
  const list = $("shortcuts-modal-list");
  list.innerHTML = "";
  const addRows = (rows) => buildShortcutRows(list, rows);
  if (allWindows) {
    // The library has no keys of its own: its rows (if any) belong to the main window.
    const sections = [];
    for (const s of shortcutSections(Array.isArray(scope) ? scope : [scope])) {
      const key = s.scope === "library" ? "mainWindow" : s.scope;
      const into = sections.find((x) => x.key === key);
      if (into) into.rows.push(...s.rows);
      else sections.push({ key, rows: [...s.rows] });
    }
    for (const s of sections) {
      if (!s.rows.length) continue;
      const h = document.createElement("h3");
      h.className = "shortcuts-section-title";
      h.textContent = t(SCOPE_TITLE_KEYS[s.key]);
      list.appendChild(h);
      addRows(s.rows);
    }
  } else {
    addRows(shortcutRows(scope));
  }
}
// Every shortcut in one dialog: global hotkeys on top, the keys of each window below.
export function openAllShortcuts() {
  openShortcutsModal(ALL_SHORTCUT_SCOPES, { withGlobal: true, allWindows: true });
  $("hotkeys-search").focus();
}
export function closeShortcutsModal() {
  closeShortcutsOverlay($("shortcuts-modal"));
}

// A second click close to the first folds or unfolds both bars together, target state
// taken from the clicked button. A dblclick listener cannot do this: the first click
// hides the clicked button, so the second click lands on another element and dblclick
// never fires. Instead the first click arms one-shot capture listeners on the document
// for half a second; a click within 8 px is the second half of the double-click and
// applies the target to both bars. Its press is kept from reaching whatever sits under
// the pointer (a tile copies on pointer up, not on click), and so is the click itself.
let barToggleDisarm = null;
function armBarToggleBoth(first, target) {
  if (barToggleDisarm) barToggleDisarm();
  if (!flag("barToggleBoth")) return;
  let timer = 0;
  const near = (e) => Math.hypot(e.clientX - first.clientX, e.clientY - first.clientY) <= 8;
  const off = () => {
    document.removeEventListener("click", onSecond, true);
    document.removeEventListener("pointerdown", onPress, true);
    clearTimeout(timer);
    barToggleDisarm = null;
  };
  const onPress = (e) => {
    if (!near(e)) return;
    e.preventDefault();
    e.stopPropagation();
  };
  const onSecond = (e) => {
    off();
    if (!near(e)) return;
    e.preventDefault();
    e.stopPropagation();
    setBars(target, target);
  };
  document.addEventListener("click", onSecond, true);
  document.addEventListener("pointerdown", onPress, true);
  timer = setTimeout(off, 500);
  barToggleDisarm = off;
}

export function bindWindowChrome() {
  // Bring a hidden bar back. Hiding lives in the toolbar context menu.
  $("show-top").addEventListener("click", (e) => {
    setBars(true, settings.show_composer !== false);
    armBarToggleBoth(e, true);
  });
  $("show-bottom").addEventListener("click", (e) => {
    setBars(settings.show_header !== false, true);
    armBarToggleBoth(e, true);
  });
}
