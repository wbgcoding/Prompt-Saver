// Grid folders: folder tiles, the folder popup, drag in and out.
import { assignDrag, assignFolderArm, assignMemberDrag, assignSettings, convertFileSrc, ctxEl, drag, DRAG_THRESHOLD, errToast, flag, folderArm, gridEl, ICON_EDIT, IMG_WAIT, inkShadow, invoke, memberDrag, openColorPop, prompts, readableInk, settings, t, TILE_FOLDER_ZONE } from "./core.js";
import { confirmDialog } from "./dialog.js";
import { activeView, layoutOf, openMiniMenu, renderGrid, writeState } from "./views.js";
import { recordToolUsage } from "./management.js";
import { autoPasteDouble, autoPasteNow, cellAt, endDragVisuals, fitTilesShared, hasImage, imageOf, missingFiles, setHoverCell, showCopied, tileMedia, tileTypeIcon } from "./tiles.js";
import { FOLDER_SVG } from "./floatShared.js";
import { fontStack } from "./fonts.js";
import { placePopover } from "./popover.js";
import { chainMode, toggleChainPick } from "./chain.js";
import { dialogTokens, peekRotatedText } from "./promptVars.js";
import { activateTile, copyOnCooldown, copyTextWithVars, maybeCloseOnCopy, recordCopy } from "./copyFlow.js";
import { copyResolved, isArchived } from "./library.js";
import { openTileCtx } from "./gridMenus.js";

const TILE_FOLDER_COLS = 3; // most columns of the open grid-folder popover
const TILE_FOLDER_GAP = 6; // gap between member tiles, matches .tile-folder-grid
const TILE_FOLDER_HOVER_MS = 300; // dwell time over a folder before a dragged prompt drops in

// ---- Grid folders: several prompts collapsed into one cell ----
// Ships ON. A member has no layout entry of its own while it sits in a folder, so
// switching the feature off shows every prompt as its own tile again; the folders stay
// stored and come back with it.
export const tileFoldersOn = () => flag("folders");
export const tileFolderList = () => (tileFoldersOn() ? settings.tile_folders || [] : []);
export const foldersOfView = (viewId) => tileFolderList().filter((f) => f.view_id === viewId);
export const folderById = (id) => tileFolderList().find((f) => f.id === id);
// One pass over the prompts however many members the folder lists.
export function folderMembers(f) {
  const ids = f.members || [];
  if (!ids.length) return [];
  const want = new Set(ids);
  const found = new Map();
  for (const p of prompts) {
    if (!want.has(p.id)) continue;
    found.set(p.id, p);
    if (found.size === want.size) break;
  }
  return ids.map((id) => found.get(id)).filter(Boolean);
}
export const folderTitle = (f) => f.name || t("tileFolderDefaultName");

// One write per change: name, colour, cell and members always travel together, so
// the grid never shows a half-moved folder.
export async function saveFolder(f, patch) {
  try {
    assignSettings(await writeState(() => invoke("save_tile_folder", {
      id: f.id || "",
      name: patch.name ?? f.name ?? "",
      color: patch.color ?? f.color ?? "",
      viewId: f.view_id,
      cell: patch.cell ?? f.cell ?? [0, 0],
      members: patch.members ?? f.members ?? [],
    })));
  } catch (e) {
    errToast(e);
    return false;
  }
  return true;
}

// Prompts of the open view that can still join a new folder as its second member:
// placed on the grid (a tile of their own), not archived, not in a folder yet.
export function folderCandidates(firstId) {
  const view = activeView();
  const layout = layoutOf(view);
  const taken = new Set(foldersOfView(view.id).flatMap((f) => f.members || []));
  return prompts.filter(
    (p) => p.id !== firstId && layout[p.id] && !taken.has(p.id) && !(flag("archiveTag") && isArchived(p))
  );
}

// Two tiles dropped on each other become a folder on the target's cell. With a single
// member, `pickSecond` (async, resolves a prompt id or null) supplies the second one
// after the name was asked; null from it cancels like the name prompt does.
export async function newTileFolder(memberIds, cell, pickSecond = null) {
  const name = await confirmDialog({
    title: t("tileFolderNew"),
    message: t("tileFolderNameMsg"),
    confirmLabel: t("save"),
    input: { type: "text", value: t("tileFolderDefaultName"), placeholder: t("tileFolderNamePh") },
    danger: false,
  });
  if (name === null) return; // cancelled: nothing moves, the tiles stay as they were
  let members = memberIds;
  if (members.length < 2) {
    const second = pickSecond ? await pickSecond() : null;
    if (!second) return;
    members = [...members, second];
  }
  const view = activeView();
  const ok = await saveFolder(
    { id: "", view_id: view.id },
    { name: String(name).trim(), cell, members }
  );
  if (ok) {
    recordToolUsage("folder_create");
    await renderGrid(true);
  }
}

export async function renameTileFolder(f) {
  const name = await confirmDialog({
    title: t("tileFolderRename"),
    message: t("tileFolderNameMsg"),
    confirmLabel: t("save"),
    input: { type: "text", value: f.name, placeholder: t("tileFolderNamePh") },
    danger: false,
  });
  if (name === null || String(name).trim() === f.name) return;
  // Sync or the CLI may have changed or dissolved the folder while the dialog was open.
  const now = folderById(f.id);
  if (!now) { await renderGrid(true); return; }
  if (await saveFolder(now, { name: String(name).trim() })) await renderGrid(true);
}

export let folderColorTimer = null;
export function pickTileFolderColor(f, anchor) {
  openColorPop(anchor, f.color || "", (hex) => {
    const live = folderById(f.id);
    if (!live) return;
    live.color = hex;
    // The free picker's SV field fires this on every drag frame; a full renderGrid per
    // frame would rebuild every tile. Paint just this folder tile live, as
    // buildFolderTile does.
    const tile = gridEl.querySelector(`.folder-tile[data-folder-id="${CSS.escape(f.id)}"]`);
    if (tile) {
      tile.classList.toggle("tinted", !!hex);
      tile.style.background = hex;
      tile.style.borderColor = hex;
      tile.style.color = hex ? readableInk(hex) : "";
      if (hex) tile.style.setProperty("--ink-shadow", inkShadow(hex));
      else tile.style.removeProperty("--ink-shadow");
    }
    clearTimeout(folderColorTimer);
    // Re-read the folder on write: the settings object was replaced in between.
    folderColorTimer = setTimeout(async () => {
      const now = folderById(f.id);
      if (!now) return;
      // A redraw since the pick may have rebuilt the tile in the old colour. A refused write
      // already toasted: refetch, to show the colour the store kept, not the painted one.
      if (await saveFolder(now, { color: hex })) await renderGrid(true);
      else await renderGrid();
    }, 300);
  });
}

export async function dissolveTileFolder(f) {
  const ok = await confirmDialog({
    title: t("tileFolderDissolve"),
    message: t("tileFolderDissolveMsg").replace("{name}", () => folderTitle(f)),
    confirmLabel: t("tileFolderDissolve"),
  });
  if (!ok) return;
  try {
    assignSettings(await writeState(() => invoke("delete_tile_folder", { id: f.id })));
  } catch (e) {
    errToast(e);
    return;
  }
  closeTileFolderPop();
  await renderGrid(true);
}

// Take one member out and put it on `cell`. The second-to-last one leaving dissolves
// the folder: the backend's invariant, so there is no special case here.
export async function takeOutOfFolder(id, cell) {
  try {
    assignSettings(await writeState(() => invoke("take_out_of_tile_folder", { id, cell })));
  } catch (e) {
    errToast(e);
    return false;
  }
  closeTileFolderPop();
  await renderGrid(true);
  return true;
}

// One mini card of the folder preview: the member's colour or image, its name as a caption.
export function folderMiniCard(p) {
  const card = document.createElement("span");
  card.className = "folder-card";
  const img = p.color ? "" : imageOf(p);
  if (p.color) {
    card.style.background = p.color;
    card.style.color = readableInk(p.color);
    card.style.setProperty("--ink-shadow", inkShadow(p.color));
  } else if (img) {
    card.classList.add("folder-card-img");
    const im = document.createElement("img");
    im.src = img;
    im.draggable = false;
    im.alt = "";
    card.appendChild(im);
  } else {
    card.classList.add("folder-card-plain");
    if (!p.locked && hasImage(p)) card.dataset[IMG_WAIT] = p.id; // swapped once the picture lands
  }
  if (!img) {
    const label = document.createElement("span");
    label.className = "folder-card-name";
    label.textContent = p.name || "";
    card.appendChild(label);
  }
  return card;
}

// A folder cell: a grid of mini cards (2x2 up to four members, 3x3 up to nine, eight plus a
// "+N" cell beyond that), a small count badge in the corner and the folder name as caption.
export function buildFolderTile(f) {
  const tile = document.createElement("div");
  tile.className = "tile folder-tile";
  tile.dataset.folderId = f.id;
  tile.dataset.flip = f.id;
  if (f.color) {
    tile.classList.add("tinted");
    tile.style.background = f.color;
    tile.style.borderColor = f.color;
    tile.style.color = readableInk(f.color);
    tile.style.setProperty("--ink-shadow", inkShadow(f.color));
  }
  const mini = document.createElement("span");
  mini.className = "folder-mini";
  const members = folderMembers(f);
  mini.setAttribute("role", "img");
  mini.setAttribute("aria-label", t("tileFolderCount").replace("{n}", String(members.length)));
  const n = members.length;
  const side = n <= 4 ? 2 : 3;
  const cards = document.createElement("span");
  cards.className = "folder-cards";
  cards.dataset.side = String(side);
  // Two members sit in one row of two; every other count fills a square of side x side.
  cards.dataset.rows = String(n <= 2 ? 1 : side);
  for (const p of members.slice(0, n > 9 ? 8 : 9)) cards.appendChild(folderMiniCard(p));
  if (n > 9) {
    const more = document.createElement("span");
    more.className = "folder-card folder-card-more";
    const label = document.createElement("span");
    label.className = "folder-card-name";
    label.textContent = "+" + (n - 8);
    more.appendChild(label);
    cards.appendChild(more);
  }
  mini.appendChild(cards);
  const badge = document.createElement("span");
  badge.className = "folder-count-badge";
  badge.textContent = String(n);
  tile.appendChild(badge);
  tile.appendChild(mini);
  const name = document.createElement("span");
  // NOT .tile-name: that class is what the auto-fitter scales, and a folder label at
  // prompt size is unreadable.
  name.className = "folder-title";
  name.textContent = folderTitle(f);
  tile.appendChild(name);
  tile.dataset.tipName = folderTitle(f);
  tile.dataset.tipBody = members.map((p) => p.name).join(", ");
  tile.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    e.stopPropagation();
    openMiniMenu([
      { label: t("tileFolderRename"), run: () => renameTileFolder(f) },
      { label: t("tileFolderColor"), run: () => pickTileFolderColor(f, tile) },
      { label: t("tileFolderDissolve"), icon: FOLDER_SVG, danger: true, run: () => dissolveTileFolder(f) },
    ], e.clientX, e.clientY);
  });
  // Same drag machine as a tile: only what a press means differs (open, not copy).
  tile.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    assignDrag({ folderId: f.id, startX: e.clientX, startY: e.clientY, moved: false, el: tile });
  });
  return tile;
}

// ---- Folder popover: the members, opened by a click on the folder ----
export const tileFolderPop = document.createElement("div");

export let tileFolderPopId = null;

// Dims the grid behind an open folder. A press on it closes the folder through the
// outside-press handler in main.js; while a member is being dragged out it lets the
// pointer through (class member-dragging) so the cell under the cursor is reachable.
export const tileFolderBackdrop = document.createElement("div");

// Gives the folder layers their pointer back once a member drag is over, however it ended.
export function endMemberDragLayers() {
  tileFolderBackdrop.classList.remove("member-dragging");
  tileFolderPop.classList.remove("member-dragging");
}

export function closeTileFolderPop() {
  // The focus goes back to the folder's tile instead of the page start.
  const back = tileFolderPop.contains(document.activeElement)
    && gridEl.querySelector(`.folder-tile[data-folder-id="${CSS.escape(tileFolderPopId || "")}"]`);
  tileFolderPop.classList.add("hidden");
  tileFolderBackdrop.classList.add("hidden");
  if (back) {
    back.tabIndex = -1;
    back.focus({ preventScroll: true });
  }
  tileFolderPopId = null;
  // Closing while a member is held (Escape) cancels the drag: the release takes nothing out.
  if (memberDrag) {
    memberDrag.ghost?.remove();
    memberDrag.el.classList.remove("dragging");
    assignMemberDrag(null);
    endDragVisuals();
  }
  endMemberDragLayers();
}

const CLOSE_ICON =
  '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path fill="currentColor" d="M6.4 5 12 10.6 17.6 5 19 6.4 13.4 12 19 17.6 17.6 19 12 13.4 6.4 19 5 17.6 10.6 12 5 6.4Z"/></svg>';

// The grid was redrawn: an open folder shows its members as they are now, or closes with its tile.
export function refreshTileFolderPop() {
  const id = tileFolderPopId;
  if (!id || memberDrag) return;
  const anchor = gridEl.querySelector(`.folder-tile[data-folder-id="${CSS.escape(id)}"]`);
  const f = folderById(id);
  if (!anchor || !f) { closeTileFolderPop(); return; }
  const held = tileFolderPop.contains(document.activeElement) ? document.activeElement.dataset.id : "";
  tileFolderPopId = null;
  openTileFolderPop(f, anchor);
  if (held) tileFolderPop.querySelector(`.folder-member-tile[data-id="${CSS.escape(held)}"]`)?.focus({ preventScroll: true });
}

function folderPopButton(icon, label, run) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "icon-btn tile-folder-pop-btn";
  b.title = label;
  b.setAttribute("aria-label", label);
  b.innerHTML = icon;
  b.addEventListener("click", (ev) => { ev.stopPropagation(); run(); });
  return b;
}

// Puts the picture on a member of the open folder, at once or when it arrives later.
export function showMemberImage(btn, p, src) {
  delete btn.dataset[IMG_WAIT];
  btn.classList.add("has-image");
  btn.style.background = btn.style.borderColor = p.color || "";
  btn.style.color = "";
  const img = document.createElement("img");
  img.className = "tile-img";
  img.src = src;
  img.draggable = false;
  btn.prepend(img);
}

export function openTileFolderPop(pressed, anchor) {
  if (tileFolderPopId === pressed.id) { closeTileFolderPop(); return; }
  // A redraw during the press replaced both the folder object and the pressed tile.
  const f = folderById(pressed.id);
  if (f && !anchor.isConnected) anchor = gridEl.querySelector(`.folder-tile[data-folder-id="${CSS.escape(f.id)}"]`);
  if (!f || !anchor) return;
  tileFolderPop.innerHTML = "";
  tileFolderPopId = f.id;
  const head = document.createElement("div");
  head.className = "tile-folder-pop-head";
  const title = document.createElement("span");
  title.className = "tile-folder-pop-title";
  title.textContent = folderTitle(f);
  tileFolderPop.setAttribute("aria-label", title.textContent);
  head.appendChild(title);
  head.appendChild(folderPopButton(ICON_EDIT, t("tileFolderRename"), () => { closeTileFolderPop(); renameTileFolder(f); }));
  head.appendChild(folderPopButton(CLOSE_ICON, t("close"), closeTileFolderPop));
  tileFolderPop.appendChild(head);
  const grid = document.createElement("div");
  grid.className = "tile-folder-grid";
  // Members are as big as a tile in the grid (the folder cell itself), shrunk only
  // as far as the window needs to fit the columns side by side.
  const members = folderMembers(f);
  const cell = anchor.getBoundingClientRect();
  const cols = Math.max(1, Math.min(TILE_FOLDER_COLS, members.length));
  const rows = Math.ceil(members.length / cols);
  const room = window.innerWidth * 0.96 - 18 - (cols - 1) * TILE_FOLDER_GAP;
  // The title row is 36px, the popover's padding and border 18px; the height budget keeps
  // every row inside the window so the popover never has to scroll.
  const roomH = window.innerHeight * 0.92 - 36 - 18 - (rows - 1) * TILE_FOLDER_GAP;
  const scale = Math.min(1, room / (cols * cell.width), roomH / (rows * cell.height));
  const memberW = Math.max(60, Math.floor(cell.width * scale));
  const memberH = Math.max(40, Math.floor(cell.height * scale));
  grid.style.gridTemplateColumns = `repeat(${cols}, ${memberW}px)`;
  grid.style.setProperty("--member-w", `${memberW}px`);
  grid.style.setProperty("--member-h", `${memberH}px`);
  for (const p of members) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "folder-member-tile";
    btn.dataset.id = p.id;
    btn.title = p.name;
    // Same content as a real grid tile (buildTile): image/gif thumb, type badge, tinted
    // background, so a folder never shows less than the grid underneath. Interactive bits
    // (select checkbox, tile menu, video player) stay out: this button has its own
    // click/drag/context-menu handling.
    const { kind, has, stored, showPath, showKind } = tileMedia(p);
    const showable = p.show_image && (stored || showKind === "image" || showKind === "gif");
    if (p.show_image && has && !stored) btn.dataset[IMG_WAIT] = p.id;
    if (showable) showMemberImage(btn, p, stored || convertFileSrc(showPath));
    else if (p.color) {
      btn.style.background = p.color;
      btn.style.borderColor = p.color;
      btn.style.color = readableInk(p.color);
      btn.style.setProperty("--ink-shadow", inkShadow(p.color));
    }
    const label = document.createElement("span");
    label.className = "tile-name";
    label.textContent = p.name;
    // Same per-prompt font overrides as the grid tile (0 = follow settings,
    // 1 = auto-fit, else a fixed size that fitTilesShared leaves alone).
    if (p.font) label.style.fontFamily = fontStack(p.font, "");
    if (p.font_size === 1) {
      btn.dataset.fitMode = "auto";
    } else if (p.font_size > 1) {
      label.style.fontSize = `${p.font_size}px`;
      btn.dataset.fitMode = "fixed";
    }
    btn.appendChild(label);
    const typeIcon = tileTypeIcon(p, kind);
    if (typeIcon && flag("typeBadges")) {
      const badge = document.createElement("span");
      badge.className = "tile-type";
      badge.innerHTML = typeIcon;
      btn.appendChild(badge);
    }
    // Same missing-file banner as the grid tile, so a folder never hides a broken prompt.
    if (p.file_path || p.icon_path) {
      const err = document.createElement("span");
      err.className = "tile-error";
      err.textContent = t("fileMissing");
      btn.appendChild(err);
      if (missingFiles.has(p.id)) btn.classList.add("file-missing");
    }
    // Same rules as a grid tile: the menu can be switched off, a second right-click opens the editor.
    if (flag("tileMenu")) {
      btn.addEventListener("contextmenu", (ev) => {
        ev.preventDefault();
        ev.stopPropagation();
        // The menu key fires this without a pointer (button 0): open at the tile and hand
        // the focus to the menu, as the grid's own keyboard menu does.
        const fromKey = ev.button !== 2;
        const r = btn.getBoundingClientRect();
        openTileCtx(p.id, fromKey ? r.left + r.width / 2 : ev.clientX, fromKey ? r.top + r.height / 2 : ev.clientY, ev.isTrusted);
        if (fromKey && !ctxEl.classList.contains("hidden")) ctxEl.querySelector("button:not(.hidden):not(:disabled)")?.focus();
      });
    }
    // Press and pull onto a cell to take the prompt out of the folder again.
    btn.addEventListener("pointerdown", (ev) => {
      if (ev.button !== 0) return;
      assignMemberDrag({ id: p.id, startX: ev.clientX, startY: ev.clientY, moved: false, el: btn });
    });
    // Enter or Space on a focused member: the click has no pointer behind it (detail 0) and
    // follows the auto-paste setting like Enter on a tile; the pointer path copies on release.
    btn.addEventListener("click", (ev) => {
      if (ev.detail !== 0) return;
      activateTile(p.id, flag("autoPaste"), btn);
    });
    grid.appendChild(btn);
  }
  tileFolderPop.appendChild(grid);
  tileFolderBackdrop.classList.remove("hidden");
  const anchorRect = anchor.getBoundingClientRect();
  placePopover(tileFolderPop, anchorRect);
  // Beside the folder there is not always room for every row. The grid is dimmed behind
  // the popover anyway, so it may open over its own folder instead of scrolling.
  if (tileFolderPop.classList.contains("pop-clamped")) {
    placePopover(tileFolderPop, { left: anchorRect.left, right: anchorRect.left, top: anchorRect.top, bottom: anchorRect.top });
  }
  // Same text sizing rule as the grid: auto-fit when the grid auto-fits or the
  // prompt asks for it, the box being the member tile minus its border and padding.
  const globalAuto = Number(settings.tile_size) === 0;
  // The same air around the text as on a grid tile (fitAllTiles in tiles.js).
  const airX = 2 * Math.round(memberW * 0.04);
  const airY = memberH >= 80 ? 2 * 16 : 2 * 4;
  // One shared box for all members (they have the same size): the grid rule of
  // fitTilesShared then applies here too (one shared size, one line when it is cheap).
  const fitTiles = [];
  let boxW = Infinity;
  let boxH = Infinity;
  for (const btn of grid.children) {
    if (!globalAuto && btn.dataset.fitMode !== "auto") continue;
    const cs = getComputedStyle(btn);
    // clientWidth/Height already leave out the border; floor because scrollWidth/Height
    // are integers and a fractional box can fail its own <= check.
    boxW = Math.min(boxW, Math.floor(btn.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight) - airX));
    boxH = Math.min(boxH, Math.floor(btn.clientHeight - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom) - airY));
    fitTiles.push(btn);
  }
  if (fitTiles.length && boxW > 0 && boxH > 0) fitTilesShared(fitTiles, boxW, boxH);
}

// A small pill at the bottom of the window while a dragged tile hovers another tile's centre
// without Shift: it names the key a new folder needs.
let folderHintEl = null;
function showFolderHint(on) {
  if (!on && !folderHintEl) return;
  if (!folderHintEl) {
    folderHintEl = document.createElement("div");
    folderHintEl.className = "folder-drag-hint";
    folderHintEl.setAttribute("aria-hidden", "true");
    document.body.appendChild(folderHintEl);
  }
  if (on) folderHintEl.textContent = t("folderDragHint");
  folderHintEl.classList.toggle("show", on);
}

export function disarmFolder() {
  showFolderHint(false);
  if (!folderArm) return;
  clearTimeout(folderArm.timer);
  folderArm.el.classList.remove("folder-arm", "folder-arming");
  folderArm.el.style.removeProperty("--arm-ms");
  assignFolderArm(null);
}
export function armFolderDrop(e) {
  if (!tileFoldersOn() || !drag || drag.folderId) return disarmFolder();
  const host = cellAt(e.clientX, e.clientY)?.firstElementChild;
  // By id too: a redraw during the drag gives the dragged prompt a new tile.
  if (!host || host === drag.el || (host.dataset.id && host.dataset.id === drag.id)) return disarmFolder();
  const r = host.getBoundingClientRect();
  const zone = TILE_FOLDER_ZONE / 100;
  const inside =
    Math.abs(e.clientX - (r.left + r.width / 2)) <= (r.width * zone) / 2 &&
    Math.abs(e.clientY - (r.top + r.height / 2)) <= (r.height * zone) / 2;
  if (!inside) return disarmFolder();
  // A new folder needs Shift; dropping onto an existing folder tile works without a key, and a
  // plain drop elsewhere just swaps the tiles.
  if (!host.dataset.folderId && !e.shiftKey) {
    disarmFolder();
    if (host.dataset.id) showFolderHint(true);
    return;
  }
  showFolderHint(false);
  if (folderArm && folderArm.el === host) return;
  disarmFolder();
  const arm = { el: host, armed: false, timer: 0 };
  const wait = TILE_FOLDER_HOVER_MS;
  // Show the wait instead of making the user guess it: a ring fills over exactly the
  // dwell time, then the target flips to the armed scrim, so a drag that is only passing
  // through does not look broken.
  host.style.setProperty("--arm-ms", `${wait}ms`);
  host.classList.add("folder-arming");
  arm.timer = setTimeout(() => {
    host.classList.remove("folder-arming");
    host.classList.add("folder-arm");
    arm.armed = true;
  }, wait);
  assignFolderArm(arm);
}

// A drop in an armed centre: join that folder, or make one out of the two tiles.
export async function dropIntoFolder(id, host, cell) {
  const f = host.dataset.folderId ? folderById(host.dataset.folderId) : null;
  if (f) {
    if (f.members.includes(id)) return;
    if (await saveFolder(f, { members: [...f.members, id] })) await renderGrid(true);
    return;
  }
  if (!host.dataset.id) return;
  await newTileFolder([host.dataset.id, id], [Number(cell.dataset.col), Number(cell.dataset.row)]);
}

// `settings.floating` maps every pinned prompt to its pill position, and the backend
// treats exactly that entry as "pinned". The grid only asks whether an entry exists, so
// after a pin/unpin the cached copy is updated at once from what the backend reports;
// waiting for the next full state fetch would leave the context menu offering the
// opposite of what a click does. The placeholder position is replaced by the real one on
// that fetch and never sent back.
export function cacheFloatingState(id, pinned) {
  if (!settings.floating) settings.floating = {};
  if (pinned) settings.floating[id] = settings.floating[id] || { x: 0, y: 0 };
  else delete settings.floating[id];
}

// A plain press on a folder member copies, exactly like the tile it stands for.
async function copyFolderMember(p, el) {
  if (!p) return;
  const id = p.id;
  if (chainMode) { await toggleChainPick(p); return; } // pick (asks vars), don't copy
  if (dialogTokens(p, await peekRotatedText(p)).length) {
    // Cooldown first, like a plain copy: a copy that just happened must not ask again.
    if (copyOnCooldown(id)) return;
    await copyTextWithVars(p, el);
    return;
  }
  if (autoPasteDouble(id)) { await autoPasteNow(el); return; } // 2nd fast click pastes
  if (copyOnCooldown(id)) return;
  if (await copyResolved(p)) {
    showCopied(el);
    recordCopy(id);
    maybeCloseOnCopy();
  }
}

export function wireGridFolders() {
  tileFolderBackdrop.className = "tile-folder-backdrop hidden";
  document.body.appendChild(tileFolderBackdrop);
  tileFolderPop.className = "ctx tile-folder-pop hidden";
  tileFolderPop.setAttribute("role", "dialog"); // buttons and a tile grid, not menu items
  document.body.appendChild(tileFolderPop);
  // A member held over its own open folder is not over the cell underneath.
  const overPop = (e) => {
    const r = tileFolderPop.getBoundingClientRect();
    return e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
  };
  window.addEventListener("pointermove", (e) => {
    if (!memberDrag) return;
    if (!memberDrag.moved) {
      if (Math.abs(e.clientX - memberDrag.startX) < DRAG_THRESHOLD &&
          Math.abs(e.clientY - memberDrag.startY) < DRAG_THRESHOLD) return;
      memberDrag.moved = true;
      tileFolderBackdrop.classList.add("member-dragging");
      tileFolderPop.classList.add("member-dragging");
      memberDrag.el.classList.add("dragging");
      document.body.classList.add("drag-active");
      // A live ghost under the cursor, as in a tile drag: without it pulling a member out
      // shows nothing moving and reads as "not working".
      const r = memberDrag.el.getBoundingClientRect();
      memberDrag.offX = memberDrag.startX - r.left;
      memberDrag.offY = memberDrag.startY - r.top;
      const ghost = memberDrag.el.cloneNode(true);
      ghost.classList.add("drag-ghost");
      ghost.classList.remove("dragging");
      ghost.style.width = `${r.width}px`;
      ghost.style.height = `${r.height}px`;
      document.body.appendChild(ghost);
      memberDrag.ghost = ghost;
    }
    memberDrag.ghost.style.transform =
      `translate(${e.clientX - memberDrag.offX}px, ${e.clientY - memberDrag.offY}px)`;
    setHoverCell(overPop(e) ? null : cellAt(e.clientX, e.clientY));
  });
  window.addEventListener("pointerup", async (e) => {
    if (!memberDrag) return;
    const d = memberDrag;
    assignMemberDrag(null);
    d.ghost?.remove();
    d.el.classList.remove("dragging");
    endDragVisuals();
    const p = prompts.find((x) => x.id === d.id);
    if (!d.moved) {
      await copyFolderMember(p, d.el);
      return;
    }
    // Looked up while the layers still let the pointer through, released right after.
    const cell = overPop(e) ? null : cellAt(e.clientX, e.clientY);
    endMemberDragLayers();
    if (!cell) return;
    await takeOutOfFolder(d.id, [Number(cell.dataset.col), Number(cell.dataset.row)]);
  });
}
