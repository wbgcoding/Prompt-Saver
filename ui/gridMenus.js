// Tile context menu, views popup, move-to-folder popup and the toolbar menu.
import { openCaptureVideoEditor, openCaptureFileInEditor } from "./captureUi.js";
import { $, assignSettings, ctxEl, errToast, flag, invoke, libraryEl, optFlag, prompts, settings, t, TB_CHECK, toast } from "./core.js";
import { chainMode, isTextPrompt, startChainWith } from "./chain.js";
import { batchErrorToast, ensureArchiveTagName, invalidateLibrarySearch, isArchived, toggleFavoritePrompt, trashPromptWithUndo } from "./library.js";
import { cacheFloatingState, closeTileFolderPop, folderById, folderCandidates, foldersOfView, folderTitle, newTileFolder, saveFolder, tileFoldersOn } from "./gridFolders.js";
import { mediaKind } from "./media.js";
import { placePopover, placePopoverAt } from "./popover.js";
import { activeView, layoutOf, renderGrid, renderViews, viewRowBase, writeState } from "./views.js";
import { tagKey } from "./tags.js";
import { FLAG_LABELS, OPT_FLAG_KEYS, OPT_FLAG_LABELS } from "./expertConfig.js";
import { applyFlags } from "./expertMenuRegistry.js";
import { duplicatePrompt, editPrompt } from "./editor.js";
import { activateTile } from "./copyFlow.js";
import { recordToolUsage } from "./management.js";
import { prettyAccel, promptHotkeysOn, toggleRotateAutoDirect } from "./hotkeys.js";
import { setBars } from "./windowChrome.js";
import { glideLibrary } from "./libraryList.js";

export let ctxId = null;

// ---- Context menu ----
// A second right-click on the same tile within this window skips the menu and opens the
// editor. The menu opens under the cursor, so that second click usually lands on the menu
// itself; both paths go through openTileCtx. Only real mouse clicks count: the Menu key
// sends a synthetic contextmenu, and pressing it twice must not open the editor.
export const CTX_DOUBLE_MS = 400;
let lastCtxId = null;
let lastCtxAt = 0;
export function openTileCtx(id, x, y, trusted = true, now = performance.now()) {
  if (!trusted) {
    lastCtxId = null;
    openCtx(id, x, y);
    return;
  }
  if (id && id === lastCtxId && now - lastCtxAt <= CTX_DOUBLE_MS) {
    lastCtxId = null;
    closeCtx();
    // The editor opens under an open folder's layer: a member edited from there leaves it first.
    closeTileFolderPop();
    editPrompt(id);
    return;
  }
  lastCtxId = id;
  lastCtxAt = now;
  openCtx(id, x, y);
}
export function openCtx(id, x, y) {
  ctxId = id;
  const cp = prompts.find((x) => x.id === id);
  // Copy only, like a plain tile click. The prompt's own hotkey, when it has one and
  // prompt hotkeys are on, sits right-aligned beside it.
  const kbd = ctxEl.querySelector('[data-act="copy"] .ctx-kbd');
  const hotkeyText = cp?.hotkey && promptHotkeysOn() ? prettyAccel(cp.hotkey) : "";
  kbd.textContent = hotkeyText;
  kbd.classList.toggle("hidden", !hotkeyText);
  const favBtn = ctxEl.querySelector('[data-act="favorite"]');
  favBtn.querySelector(".ctx-label").textContent = t(cp?.favorite ? "favoriteRemove" : "favoriteAdd");
  // Starting a chain here only makes sense for a text prompt while no chain runs.
  ctxEl.querySelector('[data-act="chain"]').classList.toggle("hidden", !(isTextPrompt(cp) && flag("chainPrompts") && flag("chainQuickStart") && !chainMode));
  // Hide the floating-button action when that feature is switched off; otherwise
  // name the actual effect of a click instead of a state-less "toggle".
  const pinBtn = ctxEl.querySelector('[data-act="pin"]');
  pinBtn.classList.toggle("hidden", !flag("floating"));
  const pinned = !!settings.floating?.[id];
  pinBtn.querySelector(".ctx-label").textContent = t(pinned ? "removeFloating" : "showFloating");
  // Archive: hidden unless the feature is on; the label names the action, not a state.
  const archiveBtn = ctxEl.querySelector('[data-act="archive"]');
  archiveBtn.classList.toggle("hidden", !flag("archiveTag"));
  const archivedNow = isArchived(cp || {});
  archiveBtn.querySelector(".ctx-label").textContent = t(archivedNow ? "unarchiveAction" : "archiveAction");
  // With other views to go to, hiding lives in the "Move to..." popover next to placing; with
  // only this view it stays a direct row.
  ctxEl.querySelector('[data-act="hide"]').classList.toggle("hidden", otherViewsOf().length > 0);
  ctxEl.querySelector('[data-act="moveTo"]').classList.toggle("hidden", !moveTargetsAvailable(id));
  // Only visible when this prompt actually rotates and both auto gates are on:
  // grey-and-disabled would still be a control the user cannot act on.
  const rmenuBtn = ctxEl.querySelector('[data-act="rotateAutoMenu"]');
  ctxEl.querySelector('[data-act="editVideo"]').classList.toggle("hidden", !(flag("captureTools") && flag("videoEditor") && cp?.file_path && mediaKind(cp.file_path) === "video"));
  ctxEl.querySelector('[data-act="editImage"]').classList.toggle("hidden", !(flag("captureTools") && flag("screenshot") && cp?.file_path && ["image", "gif"].includes(mediaKind(cp.file_path))));
  const rotateMenuEligible = !!cp && (cp.variants || []).length > 0 && flag("rotatingPrompts") && flag("rotateAuto");
  rmenuBtn.classList.toggle("hidden", !rotateMenuEligible);
  if (rotateMenuEligible) {
    const on = !!cp.rotate_auto;
    rmenuBtn.setAttribute("aria-checked", String(on));
    rmenuBtn.classList.toggle("checked", on);
    rmenuBtn.querySelector(".tb-check").innerHTML = on ? TB_CHECK : "";
  }
  // A separator only stays while at least one entry between it and the previous
  // separator is shown.
  let groupShown = false;
  for (const el of ctxEl.children) {
    if (el.classList.contains("ctx-sep")) { el.classList.toggle("hidden", !groupShown); groupShown = false; }
    else if (!el.classList.contains("hidden")) groupShown = true;
  }
  placePopoverAt(ctxEl, x, y);
}
export function closeCtx() {
  ctxEl.classList.add("hidden");
  ctxId = null;
}

// Remove from the active view's grid; the prompt stays available in the library.
export async function hideInActiveView(id) {
  const view = activeView();
  // Membership and cell leave together: dropping only the cell would keep the
  // prompt a member, so it would show as overflow and come back on a resize.
  try {
    assignSettings(await writeState(() => invoke("batch_prompts", { ids: [id], action: "removeView", color: null, favorite: null, viewId: view.id })));
  } catch (e) { errToast(e); return; }
  await renderGrid(true);
  refreshOpenLibrary();
}
// The tile menu also opens from a library row: a change made there shows in the open list at once.
function refreshOpenLibrary() {
  if (!libraryEl.classList.contains("hidden")) glideLibrary({ keepPlace: true });
}

// ---- "Move to..." popover: one list with a Views section (hide here, place the prompt on or move it
// to other views) and a Folders section (join a folder in this view, or start a new one; the
// keyboard path of dragging a tile onto an armed cell) ----
export const movePop = document.createElement("div");

const HIDE_ICON =
  '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12Z"/><circle cx="12" cy="12" r="3"/><path d="M4 4l16 16"/></svg>';

export function closeMovePop() {
  movePop.classList.add("hidden");
}
// Other views the prompt could go to; with none, hiding stays a direct row in the tile menu.
const otherViewsOf = () => settings.views.filter((v) => v.id !== settings.active_view);
// A folder needs two prompts: "New folder" is only offered while another one can join
// (favorites' free-form layout has no cell to replace, so none there either).
const canStartFolder = (id) => !!layoutOf(activeView())[id] && folderCandidates(id).length > 0;
// Whether the Folders section has a row for this prompt.
const hasFolderRows = (id) => tileFoldersOn() && (canStartFolder(id) || foldersOfView(activeView().id).length > 0);
// The tile menu offers "Move to..." whenever either section has something in it.
export const moveTargetsAvailable = (id) => otherViewsOf().length > 0 || hasFolderRows(id);

function renderViewsSection(id) {
  const hide = document.createElement("button");
  hide.type = "button";
  hide.className = "has-icon move-pop-hide";
  hide.setAttribute("role", "menuitem");
  const hideIcon = document.createElement("span");
  hideIcon.className = "menu-icon";
  hideIcon.setAttribute("aria-hidden", "true");
  hideIcon.innerHTML = HIDE_ICON;
  const hideLabel = document.createElement("span");
  hideLabel.className = "ctx-label";
  hideLabel.textContent = t("hideInView");
  hide.append(hideIcon, hideLabel);
  hide.addEventListener("click", () => { closeMovePop(); hideInActiveView(id); });
  movePop.appendChild(hide);
  const sep = document.createElement("div");
  sep.className = "ctx-sep";
  sep.setAttribute("role", "separator");
  movePop.appendChild(sep);
  const multi = optFlag("multiViewPrompt");
  const head = document.createElement("div");
  head.className = "pop-head";
  head.textContent = t(multi ? "alsoShowIn" : "moveHeadViews");
  movePop.appendChild(head);
  for (const v of settings.views) {
    if (v.id === settings.active_view) continue; // already here: that's why the menu was opened
    if (!multi) {
      // One placement per prompt: placing it elsewhere means moving it there.
      const move = viewRowBase(v, false);
      move.classList.add("view-move-row");
      move.setAttribute("role", "menuitem");
      move.addEventListener("click", async () => {
        try {
          assignSettings(await writeState(() => invoke("batch_prompts", { ids: [id], action: "moveView", color: null, favorite: null, viewId: v.id, fromViewId: settings.active_view })));
        } catch (e) { batchErrorToast(e); return; }
        closeMovePop();
        await renderGrid(true);
        refreshOpenLibrary();
        toast(t("movedToView").replace("{view}", () => v.name));
      });
      movePop.appendChild(move);
      continue;
    }
    const on = (v.members || []).includes(id); // members decide belonging, never the layout
    const row = viewRowBase(v, on);
    row.setAttribute("role", "menuitemcheckbox");
    row.setAttribute("aria-checked", String(on));
    row.addEventListener("click", async () => {
      try {
        assignSettings(await writeState(() => invoke("batch_prompts", { ids: [id], action: on ? "removeView" : "addView", color: null, favorite: null, viewId: v.id })));
      } catch (e) { batchErrorToast(e); return; }
      refreshOpenLibrary();
      const at = [...movePop.querySelectorAll('[role="menuitemcheckbox"]')].indexOf(row);
      renderMovePop(id);
      // Ticking several views in a row works from the keyboard too.
      movePop.querySelectorAll('[role="menuitemcheckbox"]')[at]?.focus();
    });
    movePop.appendChild(row);
  }
}
export function renderMovePop(id) {
  movePop.innerHTML = "";
  if (otherViewsOf().length) renderViewsSection(id);
  if (hasFolderRows(id)) renderFoldersSection(id);
}
export function openMovePop(id, rect) {
  renderMovePop(id);
  placePopover(movePop, rect);
}

// ---- The "pick a second prompt" list that follows "New folder" (the Folders section of the
// Move to popover is renderFoldersSection below) ----
export const moveToFolderPop = document.createElement("div");

let secondPicked = null; // resolver of the open "pick a second prompt" list
export function closeMoveToFolderPop() {
  moveToFolderPop.classList.add("hidden");
  // Closing the list any way but a pick (outside click, Escape) answers "nobody".
  const pending = secondPicked;
  secondPicked = null;
  if (pending) pending(null);
}
// The same popover, refilled with the prompts a new folder can take as its second
// member. Resolves the chosen id, or null when the list was dismissed.
function pickSecondPrompt(firstId, rect) {
  closeMoveToFolderPop();
  moveToFolderPop.innerHTML = "";
  const head = document.createElement("div");
  head.className = "pop-head";
  head.textContent = t("tileFolderPickSecond");
  moveToFolderPop.appendChild(head);
  return new Promise((resolve) => {
    for (const p of folderCandidates(firstId)) {
      const row = document.createElement("button");
      row.type = "button";
      row.setAttribute("role", "menuitem");
      row.textContent = p.name;
      row.addEventListener("click", () => {
        secondPicked = null;
        closeMoveToFolderPop();
        resolve(p.id);
      });
      moveToFolderPop.appendChild(row);
    }
    secondPicked = resolve;
    placePopover(moveToFolderPop, rect);
    moveToFolderPop.querySelector("button")?.focus();
  });
}
function renderFoldersSection(id) {
  if (movePop.firstElementChild) {
    const sep = document.createElement("div");
    sep.className = "ctx-sep";
    sep.setAttribute("role", "separator");
    movePop.appendChild(sep);
  }
  const head = document.createElement("div");
  head.className = "pop-head";
  head.textContent = t("moveHeadFolders");
  movePop.appendChild(head);
  if (canStartFolder(id)) {
    const cell = layoutOf(activeView())[id];
    const newRow = document.createElement("button");
    newRow.type = "button";
    newRow.className = "move-folder-row";
    newRow.setAttribute("role", "menuitem");
    newRow.textContent = t("tileFolderNew");
    newRow.addEventListener("click", async () => {
      const rect = movePop.getBoundingClientRect();
      closeMovePop();
      await newTileFolder([id], cell, () => pickSecondPrompt(id, rect));
    });
    movePop.appendChild(newRow);
  }
  for (const f of foldersOfView(activeView().id)) {
    const row = document.createElement("button");
    row.type = "button";
    row.className = "move-folder-row";
    row.setAttribute("role", "menuitem");
    row.textContent = folderTitle(f);
    row.disabled = f.members.includes(id);
    row.addEventListener("click", async () => {
      if (row.disabled) return;
      closeMovePop();
      // The list may be older than the folder: sync or the CLI can change it while it is open.
      const now = folderById(f.id);
      if (!now) { await renderGrid(true); return; }
      if (await saveFolder(now, { members: [...now.members.filter((m) => m !== id), id] })) {
        await renderGrid(true);
        toast(t("movedToFolderToast").replace("{folder}", () => folderTitle(f)));
      }
    });
    movePop.appendChild(row);
  }
}

// ---- Right-click toolbar menu: show or hide header buttons. Whole features (views, quick grid, clipboard watcher, chaining) are switched in the expert menu, never here. ----
export const TOOLBAR_TOOLS = ["showLibrary", "barToggles", "showLogo", "showTitle"];
// Shorter names than the expert menu rows: this menu already belongs to the bar.
const TOOL_LABELS = { showLibrary: "library" };
// Little glyph shown beside each tool name so the menu reads at a glance.
export const tbIcon = (d, fill) => `<svg viewBox="0 0 24 24" width="15" height="15" aria-hidden="true"><path ${fill ? 'fill="currentColor"' : 'fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"'} d="${d}"/></svg>`;
// Tool-menu icons mirror the real toolbar buttons (library and journal match 1:1).
export const TOOL_ICONS = {
  showLibrary: tbIcon("M4 6h2v2H4V6Zm4 0h12v2H8V6ZM4 11h2v2H4v-2Zm4 0h12v2H8v-2ZM4 16h2v2H4v-2Zm4 0h12v2H8v-2Z", true),
  barToggles: tbIcon("M6 9l6 6 6-6"),
  showLogo: tbIcon("M4 5h16v14H4zM7 15l3.5-3.5 3 3 2.5-2.5 2 2M8.6 10a1.4 1.4 0 1 1-2.8 0 1.4 1.4 0 0 1 2.8 0"),
  showTitle: tbIcon("M6 7V5h12v2M12 5v14M9 19h6"),
};
export const toolbarMenu = document.createElement("div");

export const toolFlagOn = (key) => (OPT_FLAG_KEYS.includes(key) ? optFlag(key) : flag(key));
export function buildToolbarMenu() {
  // A rebuild drops the focused button: the one at the same place takes the focus again.
  const at = [...toolbarMenu.querySelectorAll("button")].indexOf(document.activeElement);
  toolbarMenu.innerHTML = "";
  const head = document.createElement("div");
  head.className = "toolbar-menu-head";
  head.textContent = t("toolbarMenuTitle");
  toolbarMenu.appendChild(head);
  for (const key of TOOLBAR_TOOLS) {
    const on = toolFlagOn(key);
    const b = document.createElement("button");
    b.type = "button";
    b.className = "toolbar-item" + (on ? " on" : "");
    b.role = "menuitemcheckbox";
    b.setAttribute("aria-checked", String(on));
    const check = document.createElement("span");
    check.className = "tb-check";
    check.innerHTML = on ? TB_CHECK : "";
    const icon = document.createElement("span");
    icon.className = "tb-icon";
    icon.innerHTML = TOOL_ICONS[key] || "";
    const label = document.createElement("span");
    label.textContent = t(TOOL_LABELS[key] || FLAG_LABELS[key] || OPT_FLAG_LABELS[key]);
    b.append(check, icon, label);
    b.addEventListener("click", async () => {
      const next = !toolFlagOn(key);
      settings.ui_flags = { ...(settings.ui_flags || {}), [key]: next };
      await invoke("set_ui_flag", { key, enabled: next }).catch((e) => {
        // A refused write: the menu keeps showing what is really stored.
        settings.ui_flags = { ...(settings.ui_flags || {}), [key]: !next };
        errToast(e);
      });
      applyFlags();
      renderViews();
      buildToolbarMenu(); // reflect the new state, keep the menu open
    });
    toolbarMenu.appendChild(b);
  }
  // Hiding a bar is not a header button: both rows live here, and a bar comes back
  // through its small restore button.
  if (flag("barToggles")) {
    const sep = document.createElement("div");
    sep.className = "ctx-sep";
    sep.setAttribute("role", "separator");
    toolbarMenu.appendChild(sep);
    const hideRows = [
      ["hideTopBar", () => setBars(false, settings.show_composer !== false)],
      ["hideBarBottom", () => setBars(settings.show_header !== false, false)],
    ];
    for (const [labelKey, hide] of hideRows) {
      const row = document.createElement("button");
      row.type = "button";
      row.className = "toolbar-item";
      row.setAttribute("role", "menuitem");
      const slot = document.createElement("span");
      slot.className = "tb-check";
      const label = document.createElement("span");
      label.textContent = t(labelKey);
      row.append(slot, label);
      row.addEventListener("click", () => {
        closeToolbarMenu();
        hide();
      });
      toolbarMenu.appendChild(row);
    }
  }
  if (at >= 0) toolbarMenu.querySelectorAll("button")[at]?.focus({ preventScroll: true });
}
export function openToolbarMenu(x, y) {
  buildToolbarMenu();
  placePopoverAt(toolbarMenu, x, y);
}
export function closeToolbarMenu() { toolbarMenu.classList.add("hidden"); }

export function bindGridMenus() {
  ctxEl.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (ctxId) openTileCtx(ctxId, e.clientX, e.clientY, e.isTrusted);
  });
  ctxEl.addEventListener("click", async (e) => {
    const btn = e.target.closest("button");
    const act = btn?.dataset.act;
    if (!act || !ctxId) return;
    const id = ctxId;
    if (act === "delete") {
      closeCtx();
      closeTileFolderPop(); // an open folder would go on showing the deleted prompt
      const ctxPrompt = prompts.find((x) => x.id === id);
      if (!(await trashPromptWithUndo(id, ctxPrompt?.name))) return;
      await renderGrid();
      refreshOpenLibrary();
      return;
    }
    if (act === "moveTo") {
      // Anchored on the clicked row: the whole menu can reach the window bottom,
      // which would leave no room below it and push the list to the top corner.
      const rect = btn.getBoundingClientRect();
      closeCtx();
      openMovePop(id, rect);
      return;
    }
    closeCtx();
    // These open a dialog or editor, which sits under an open folder's layer (keyboard path;
    // a mouse press on the menu has already closed the folder).
    if (act === "edit" || act === "duplicate" || act === "editImage" || act === "editVideo") closeTileFolderPop();
    if (act === "copy") {
      await activateTile(id, false); // copy only, even with auto-paste on
    } else if (act === "favorite") {
      const p = prompts.find((x) => x.id === id);
      if (p) await toggleFavoritePrompt(p);
    } else if (act === "chain") {
      const p = prompts.find((x) => x.id === id);
      if (p) await startChainWith(p);
    } else if (act === "edit") {
      await editPrompt(id);
    } else if (act === "editVideo") {
      const p = prompts.find((x) => x.id === id);
      if (flag("captureTools") && p?.file_path) {
        await openCaptureVideoEditor({ srcPath: p.file_path })
          .then(() => recordToolUsage("video_editor"))
          .catch((e) => errToast(e));
      }
    } else if (act === "editImage") {
      const p = prompts.find((x) => x.id === id);
      if (p?.file_path) await openCaptureFileInEditor(p.file_path);
    } else if (act === "duplicate") {
      await duplicatePrompt(id);
    } else if (act === "hide") {
      await hideInActiveView(id);
    } else if (act === "pin") {
      // The command answers with the state it actually left the prompt in: take that
      // instead of assuming the click flipped the label that was just on screen.
      await invoke("toggle_floating", { id })
        .then((pinned) => cacheFloatingState(id, pinned))
        .catch((e) => errToast(e));
    } else if (act === "rotateAutoMenu") {
      await toggleRotateAutoDirect(id);
    } else if (act === "archive") {
      if (!prompts.some((x) => x.id === id)) return;
      const tag = await ensureArchiveTagName();
      const key = tagKey(tag);
      // Looked up each time: a refresh replaces the prompt objects while a command is awaited.
      const promptNow = () => prompts.find((x) => x.id === id);
      const already = (promptNow()?.tags || []).some((x) => tagKey(x) === key);
      try {
        assignSettings(await writeState(() => invoke("batch_prompts", {
          ids: [id], action: already ? "tag-remove" : "tag-add",
          color: null, favorite: null, viewId: null, tag,
        })));
      } catch (e) { errToast(e); return; }
      const p = promptNow();
      if (p) {
        const others = (p.tags || []).filter((x) => tagKey(x) !== key);
        p.tags = already ? others : [...others, tag];
      }
      invalidateLibrarySearch();
      await renderGrid(true);
      if (!libraryEl.classList.contains("hidden")) glideLibrary({ keepPlace: true });
    }
  });

  // Right-click anywhere in the header actions, on the gear or on the brand area →
  // toggle which top-bar tools show, or hide the top bar.
  for (const el of [document.querySelector(".header-actions"), $("gear"), document.querySelector(".brand")]) {
    el?.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      e.stopPropagation();
      openToolbarMenu(e.clientX, e.clientY);
    });
  }
}

export function wireGridMenus() {
  movePop.className = "ctx move-pop hidden";
  movePop.setAttribute("role", "menu");
  document.body.appendChild(movePop);
  moveToFolderPop.className = "ctx move-to-folder-pop hidden";
  moveToFolderPop.setAttribute("role", "menu");
  document.body.appendChild(moveToFolderPop);
  toolbarMenu.className = "ctx toolbar-menu hidden";
  toolbarMenu.setAttribute("role", "menu");
  document.body.appendChild(toolbarMenu);
}
