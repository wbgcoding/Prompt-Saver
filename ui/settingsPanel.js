// Settings dialog: export and import, data wipe, scale presets, settings apply and reload.
import { $, appVersion, armButton, assignSettings, COLORS, DISARM_MS, disarmButton, errText, errToast, flag, invoke, LANG, libraryEl, LOCK_SVG, modal, PASSWORD_MIN_CHARS, setLang, setLangSelect, setStatusText, settings, settingsEl, SIZE_MAX, SIZE_MIN, SIZE_STEP, failToast, t, TAKEOVER_SVG, toast, val, withTaskbarBusy } from "./core.js";
import { confirmSecretExport, renderLibrary } from "./library.js";
import { renderGrid, renderViews, seedExamplesIfNeeded } from "./views.js";
import { applyBars, applyI18n, wireClearButtons } from "./windowChrome.js";
import { applyTheme, applyTileStyle, fillThemeSelect, loadPalette, openThemeEditor, THEME_EDITOR_ENTRY } from "./theme.js";
import { fmtBytes } from "./floatShared.js";
import { confirmDialog, infoDialog } from "./dialog.js";
import { isHistoryTabOpen, renderJournal } from "./journal.js";
import { attachSelectPicker } from "./selectpop.js";
import { placePopover } from "./popover.js";
import { unroll } from "./motion.js";
import { FONT_LABELS, FONTS } from "./fonts.js";
import { fitAllTiles, fitCache } from "./tiles.js";
import { showSettingsPage } from "./expertMenu.js";
import { remapPaletteColors } from "./expertMenuControls.js";
import { applyFlags, applyValues } from "./expertMenuRegistry.js";
import { refreshSettingsLocked, refreshDataDirLock } from "./expertMenuLive.js";
import { collapsibleHead, maybeDupImportToast } from "./management.js";
import { clearBackupPwDraft, openBackups } from "./backups.js";
import { forgetBackupMonths } from "./backupList.js";
import { withDialog } from "./editor.js";
import { loadKeyLabels } from "./hotkeys.js";

export let deleteAllTimer = null;
export let resetSettingsTimer = null;

// Whatever had focus before the settings/expert panel opened, so closing it returns focus
// there.
export let settingsOpener = null;

// Hide the settings modal and reset the Updates status line to the version number, unless
// a real update is pending, so a transient "already newest version" message does not
// linger.
// The Import button's menu (from a file or from a folder).
export function closeImportMenu() {
  const pop = $("import-menu-pop");
  if (pop.classList.contains("hidden")) return;
  const hadFocus = pop.contains(document.activeElement);
  pop.classList.add("hidden");
  $("import-btn").setAttribute("aria-expanded", "false");
  if (hadFocus) $("import-btn").focus();
}
export function hideSettings() {
  settingsEl.classList.add("hidden");
  clearBackupPwDraft(); // an unsaved backup password never outlives the page
  forgetBackupMonths(); // the next visit starts with the newest month open
  closeImportMenu();
  const uv = $("update-version");
  if (uv && appVersion && !uv.classList.contains("update-avail")) setStatusText(uv, "versionInstalled", "v", appVersion);
  settingsOpener?.focus?.();
  settingsOpener = null;
}

// ---- Settings actions ----
// One Export button: the save dialog offers JSON, CSV and TXT and the picked extension is the
// format. The question about confidential entries comes after the pick, once the format is known.
export async function runExport() {
  try {
    const format = await withDialog(() => invoke("pick_export_file"));
    if (!format) return;
    const includeSecrets = await confirmSecretExport(null, format);
    if (includeSecrets === null) return;
    await invoke("export_prompts", { format, includeSecrets, picked: true });
  } catch (err) {
    if (String(err) !== "canceled") failToast(t("exportFailed"));
  }
}

// Like runExport but fed by the statistics dashboard's format select + button. No success
// toast: the save dialog closing is confirmation enough.
export async function runStatsExport(format) {
  try {
    const labels = {
      prompts: t("statsTxtPrompts"), daily: t("statsTxtDaily"), tools: t("statsTxtTools"),
      copies: t("statsTxtCopies"), uses: t("statsTxtUses"), never: t("statsTxtNever"),
    };
    await withDialog(() => invoke("export_stats", { format, labels }));
  } catch (err) {
    if (String(err) !== "canceled") failToast(t("exportFailed"));
  }
}

// Moves keyboard focus into a just-opened preview (its confirm button, or Cancel while confirm is
// disabled) and returns the function that hands focus back to where it was.
function focusPreview(confirmBtn, cancelBtn) {
  const opener = document.activeElement;
  (confirmBtn.disabled ? cancelBtn : confirmBtn).focus();
  return () => { if (opener?.isConnected) opener.focus(); };
}

// Shows what an import would do (new vs. skipped-as-duplicate) before it
// touches anything. Resolves the picked-file path if the user confirms, or
// null if they canceled anywhere along the way (no file picked, no items,
// or the preview itself dismissed).
export async function runImportPreview() {
  let preview;
  try {
    preview = await withDialog(() => invoke("preview_import"));
  } catch (err) {
    if (String(err) !== "canceled") failToast(t("importFailed"));
    return null;
  }
  if (!preview) return null;
  const newCount = preview.items.filter((i) => !i.duplicate).length;
  const dupCount = preview.items.length - newCount;
  $("import-preview-summary").textContent = t("importPreviewSummary")
    .replace("{new}", () => newCount).replace("{dup}", () => dupCount);
  const list = $("import-preview-list");
  list.innerHTML = "";
  for (const item of preview.items) {
    const row = document.createElement("div");
    row.className = "import-preview-row" + (item.duplicate ? " dup" : "");
    const name = document.createElement("span");
    name.className = "import-preview-name";
    name.textContent = item.name;
    row.appendChild(name);
    if (item.duplicate) {
      const badge = document.createElement("span");
      badge.className = "import-preview-badge";
      badge.textContent = t("importPreviewDuplicate");
      row.appendChild(badge);
    }
    list.appendChild(row);
  }
  const modal = $("import-preview-modal");
  const confirmBtn = $("import-preview-confirm");
  confirmBtn.disabled = newCount === 0;
  modal.classList.remove("hidden");
  const restoreFocus = focusPreview(confirmBtn, $("import-preview-cancel"));
  const confirmed = await new Promise((resolve) => {
    const done = (v) => {
      modal.classList.add("hidden");
      restoreFocus();
      confirmBtn.removeEventListener("click", onOk);
      $("import-preview-cancel").removeEventListener("click", onCancel);
      $("import-preview-close").removeEventListener("click", onCancel);
      resolve(v);
    };
    const onOk = () => done(true);
    const onCancel = () => done(false);
    confirmBtn.addEventListener("click", onOk);
    $("import-preview-cancel").addEventListener("click", onCancel);
    $("import-preview-close").addEventListener("click", onCancel);
  });
  return confirmed ? { path: preview.path, hash: preview.hash } : null;
}
// The toast after a prompt-file import: how many came in, and, when the file named links to
// files on other machines, that those links were cut (the same notice a backup restore gives).
function importedMessage(res) {
  let msg = t("imported").replace("{n}", Number(res.count).toLocaleString(LANG));
  if (res.network_links_removed) msg += " " + t("importNetworkLinksRemoved").replace("{n}", Number(res.network_links_removed).toLocaleString(LANG));
  return msg;
}
export async function runImport() {
  const picked = await runImportPreview();
  if (!picked) return;
  let res;
  try {
    // No withDialog: import_prompts re-reads the picked file and opens no native dialog
    // (preview_import does). hash is preview_import's digest of that file; import_prompts
    // refuses if the file changed since the preview.
    res = await withTaskbarBusy("import", () => invoke("import_prompts", { path: picked.path, hash: picked.hash }));
  } catch (err) {
    if (String(err) === "import-changed") failToast(t("importChanged"));
    else if (String(err) !== "canceled") failToast(t("importFailed"));
    return;
  }
  if (res != null) await showImported(res);
}

// The import adds prompts only; settings, views and layout stay untouched. A failed redraw
// after a stored import must not read as a failed import.
async function showImported(res) {
  try { await renderGrid(); } catch (e) { errToast(e); } // refreshes prompts AND settings
  toast(importedMessage(res));
  maybeDupImportToast(res.count);
}

// Maps the backend's plain skip-reason codes to their translated row badge.
export const IMPORT_FOLDER_REASON_KEY = {
  "too-large": "importFolderReasonTooLarge",
  "bad-encoding": "importFolderReasonBadEncoding",
  "read-error": "importFolderReasonReadError",
};

// Same review-then-confirm shape as runImportPreview, for a folder of .md/.txt files:
// every readable item starts checked (opt-out, since picking the folder means "these are
// the notes I want"), tags/size/a checkbox are shown, and an unreadable file is grayed
// out with the reason instead of dropped.
export async function runImportFolder() {
  let preview;
  try {
    preview = await withDialog(() => invoke("preview_import_folder", { title: t("importFolderTitle") }));
  } catch (err) {
    if (String(err) !== "canceled") failToast(t("importFolderFailed"));
    return;
  }
  if (!preview) return;
  const modal = $("import-folder-modal");
  const list = $("import-folder-list");
  const summary = $("import-folder-summary");
  const confirmBtn = $("import-folder-confirm");
  const checks = new Map(); // relPath -> checkbox, readable items only
  const updateSummary = () => {
    const n = [...checks.values()].filter((cb) => cb.checked).length;
    let text = t("importFolderSummary").replace("{n}", () => n).replace("{total}", preview.items.length);
    if (preview.truncated) text += " " + t("importFolderTruncated");
    summary.textContent = text;
    confirmBtn.disabled = n === 0;
  };
  list.innerHTML = "";
  for (const item of preview.items) {
    const row = document.createElement("div");
    row.className = "import-preview-row" + (item.readable ? "" : " dup");
    if (item.readable) {
      const cb = document.createElement("input");
      cb.type = "checkbox";
      cb.checked = true;
      cb.addEventListener("change", updateSummary);
      checks.set(item.rel_path, cb);
      row.appendChild(cb);
    }
    const name = document.createElement("span");
    name.className = "import-preview-name";
    name.textContent = item.name;
    row.appendChild(name);
    for (const tag of item.tags) {
      const tagBadge = document.createElement("span");
      tagBadge.className = "import-preview-badge";
      tagBadge.textContent = tag;
      row.appendChild(tagBadge);
    }
    const sizeBadge = document.createElement("span");
    sizeBadge.className = "import-preview-badge";
    sizeBadge.textContent = fmtBytes(item.size, LANG);
    row.appendChild(sizeBadge);
    if (!item.readable) {
      const reasonBadge = document.createElement("span");
      reasonBadge.className = "import-preview-badge";
      reasonBadge.textContent = t(IMPORT_FOLDER_REASON_KEY[item.skip_reason] || "importFolderReasonReadError");
      row.appendChild(reasonBadge);
    }
    list.appendChild(row);
  }
  updateSummary();
  modal.classList.remove("hidden");
  const restoreFocus = focusPreview(confirmBtn, $("import-folder-cancel"));
  const confirmed = await new Promise((resolve) => {
    const done = (v) => {
      modal.classList.add("hidden");
      restoreFocus();
      confirmBtn.removeEventListener("click", onOk);
      $("import-folder-cancel").removeEventListener("click", onCancel);
      $("import-folder-close").removeEventListener("click", onCancel);
      $("import-folder-select-all").removeEventListener("click", onAll);
      $("import-folder-select-none").removeEventListener("click", onNone);
      resolve(v);
    };
    const onOk = () => done(true);
    const onCancel = () => done(false);
    const onAll = () => { for (const cb of checks.values()) cb.checked = true; updateSummary(); };
    const onNone = () => { for (const cb of checks.values()) cb.checked = false; updateSummary(); };
    confirmBtn.addEventListener("click", onOk);
    $("import-folder-cancel").addEventListener("click", onCancel);
    $("import-folder-close").addEventListener("click", onCancel);
    $("import-folder-select-all").addEventListener("click", onAll);
    $("import-folder-select-none").addEventListener("click", onNone);
  });
  if (!confirmed) return;
  const relPaths = [...checks.entries()].filter(([, cb]) => cb.checked).map(([rel]) => rel);
  if (!relPaths.length) return;
  let res;
  try {
    res = await withTaskbarBusy("import", () => invoke("import_folder_files", { dir: preview.dir, relPaths }));
  } catch {
    failToast(t("importFolderFailed"));
    return;
  }
  if (res != null) await showImported(res);
}

// "Everything" backup: prompts + all settings in one JSON file.
export async function runExportAll() {
  // Without a backup password the file is sealed with a key every copy of the app knows: say
  // so before it is written, so nobody takes it for a protected file.
  const hasPw = await invoke("has_backup_password").catch(() => false);
  if (!hasPw) {
    const ok = await confirmDialog({ title: t("exportNoPwTitle"), message: t("exportNoPwInfo"), confirmLabel: t("exportNoPwGo") });
    if (!ok) return;
  }
  try {
    await withDialog(() => invoke("export_all"));
  } catch (err) {
    if (String(err) !== "canceled") failToast(t("exportFailed"));
  }
}

// Export meant for another PC or a fresh Windows: the file must carry a password, or anyone with
// the app could open it. Without a backup password one is asked for first (an empty answer asks
// again) and stored as the backup password, then the normal export runs.
export async function runExportForOtherPc() {
  const hasPw = await invoke("has_backup_password").catch(() => false);
  if (!hasPw) {
    let pw;
    for (;;) {
      pw = await confirmDialog({
        title: t("backupOtherPcPwTitle"), message: t("backupOtherPcPwBody"), confirmLabel: t("backupOtherPcPwGo"),
        icon: LOCK_SVG, danger: false,
        input: {
          placeholder: t("backupPasswordLabel"), minLength: PASSWORD_MIN_CHARS, hint: t("pwMinHint"),
          confirm: { placeholder: t("pwConfirmPh"), mismatchHint: t("pwMismatchHint") },
        },
      });
      if (pw === null) return; // dismissed
      if (pw) break;
    }
    try { await invoke("set_backup_password", { password: pw, confirm: pw }); } catch (e) { errToast(e); return; }
    clearBackupPwDraft();
  }
  try {
    await withDialog(() => invoke("export_all"));
  } catch (err) {
    if (String(err) !== "canceled") failToast(t("exportFailed"));
  }
}

export async function runImportAll() {
  const path = await withDialog(() => invoke("pick_backup_file")).catch(() => null);
  if (!path) return;
  // Both checkboxes preselected; the dialog refuses zero checked.
  const ok = await confirmDialog({
    title: t("backupImport"), message: t("importAllConfirm"), confirmLabel: t("backupImport"),
    checkboxes: [
      { key: "data", label: t("backupRestoreData"), checked: true },
      { key: "settings", label: t("backupRestoreSettings"), checked: true },
    ],
  });
  if (!ok) return;
  const dataOn = $("confirm-cb-data").checked;
  const settingsOn = $("confirm-cb-settings").checked;
  const scope = dataOn && settingsOn ? "all" : dataOn ? "data" : "settings";
  // The file stays picked while the password is retried, so a typo does not send
  // the user back through the file picker.
  let password = null;
  let asked = false;
  let tooLong = ""; // the refusal of an over-long entry, shown in place of "wrong password"
  let res = null;
  for (;;) {
    try {
      res = await withTaskbarBusy("import", () => invoke("import_all", { path, password, scope }));
      break;
    } catch (err) {
      const m = String(err);
      if (!/password/i.test(m)) {
        await infoDialog(t("importFailed"), errText(err)); // the reason, not just "failed"
        return;
      }
      tooLong = m.startsWith("password too long") ? errText(err) : "";
      password = await confirmDialog({
        title: t("backupPwTitle"),
        message: tooLong || (asked ? t("backupPwWrong") : t("backupPwBody")),
        confirmLabel: t("backupRestore"),
        cancelLabel: t("cancel"),
        icon: LOCK_SVG,
        input: { placeholder: t("backupPasswordLabel") },
        danger: false,
      });
      asked = true;
      if (password === null) return; // dismissed
    }
  }
  // The restore went through. A failure while redrawing is its own problem and must not read
  // as a failed import (or ask for a password and import the file again).
  try { await reloadEverything(); } catch (err) { errToast(err); }
  let msg = t("importAllDone").replace("{f}", () => res.name).replace("{n}", Number(res.count).toLocaleString(LANG));
  // A hotkey the restore could not keep is named, never silently dropped.
  if (res.dropped_hotkeys) msg += "\n" + t("importHotkeysDropped").replace("{n}", Number(res.dropped_hotkeys).toLocaleString(LANG));
  // The file's own backup password is a foreign-machine DPAPI blob and was
  // discarded: say so, or a following export silently ships unprotected.
  if (res.backup_pw_dropped) msg += "\n" + t("importBackupPwKept");
  // Confidential entries left in the trash were sealed with the vault key this import replaced.
  if (res.vault_mismatch) msg += "\n" + t("importVaultMismatch");
  // Links to files on other machines are never restored; the count tells the user why a file is gone.
  if (res.network_links_removed) msg += "\n" + t("importNetworkLinksRemoved").replace("{n}", Number(res.network_links_removed).toLocaleString(LANG));
  await infoDialog(t("backupImport"), msg);
}

// Portable start with an installed copy's store present: offer to adopt it. Runs after
// the window is up so the dialog has theme and language. Returns whether a dialog showed:
// the first-run tour must not open over this more urgent prompt; it retries next launch
// since tourSeen was not written.
export async function offerTakeover() {
  const offer = await invoke("takeover_offer").catch(() => null);
  if (!offer) return false;
  const countText = offer.prompts != null ? t("takeoverPromptCount").replace("{n}", () => offer.prompts) : t("takeoverCountUnknown");
  const details = `${fmtBytes(offer.size, LANG)}, ${countText}`;
  const adopt = await confirmDialog({
    title: t("takeoverTitle"),
    message: t("takeoverBody").replace("{path}", () => offer.path).replace("{details}", () => details).replace("{skip}", t("takeoverSkip")),
    confirmLabel: t("takeoverAdopt"),
    cancelLabel: t("takeoverSkip"),
    icon: TAKEOVER_SVG,
    danger: false,
    checkboxes: [{ key: "remember", label: t("takeoverRemember"), checked: false }],
    checkboxesOptional: true,
  });
  // Read regardless of how the dialog closed (Adopt, Skip, Escape or a background click
  // leave the checkbox state behind). The box starts unticked: only an explicit tick
  // settles the folder, otherwise it is offered again next launch.
  const remember = $("confirm-cb-remember")?.checked === true;
  let kept;
  try {
    kept = await invoke("takeover_apply", { adopt, remember });
  } catch (e) {
    errToast(e);
    return true;
  }
  if (adopt) {
    await reloadEverything();
    // A dialog, not a toast: deleting the old folder would lose these files.
    if (kept) {
      await infoDialog(t("takeoverTitle"), t(kept.backupsOnly ? "takeoverBackupsKept" : "takeoverFilesKept").replace("{path}", () => kept.path));
      return true;
    }
    const newDir = await invoke("current_data_dir").catch(() => null);
    if (newDir) {
      toast(t("takeoverDoneBody").replace("{path}", () => newDir), { label: t("backupOpenFolder"), onClick: () => invoke("open_storage_folder", { path: newDir }).catch((e) => errToast(e)) }, "", null, 8000);
    }
  }
  return true;
}

// Delete all DATA (prompts, versions, copy history, clip inbox): settings kept.
export async function deleteData() {
  const btn = $("delete-data");
  if (!armButton(btn, t("deleteDataConfirm"))) {
    clearTimeout(deleteAllTimer);
    deleteAllTimer = setTimeout(() => disarmButton(btn, t("deleteData")), DISARM_MS);
    return;
  }
  clearTimeout(deleteAllTimer);
  disarmButton(btn, t("deleteData"));
  if (!(await maybeBackupBeforeWipe("delete"))) return;
  try {
    await invoke("delete_all_data");
  } catch (e) {
    // The in-memory store is already cleared either way (see reloadEverything
    // below): this means some ON-DISK table could not be, so the user must
    // still be told rather than believe the wipe fully succeeded.
    errToast(e);
  }
  await reloadEverything(); // in place: a page reload repaints the whole window
}

// Takes a safety backup before a destructive reset/delete.
// Resolves true when the wipe may go on: no backup wanted, the backup made, or the user chose to
// continue without one after it failed (Cancel is the default).
export async function maybeBackupBeforeWipe(kind) {
  try {
    await invoke("create_backup", { keep: Math.round(val("backupKeep")) });
    return true;
  } catch (err) {
    const message = t(kind === "reset" ? "backupFailedReset" : "backupFailedDelete").replace("{error}", () => errText(err));
    return confirmDialog({
      title: t("backupFailedTitle"),
      message,
      confirmLabel: t(kind === "reset" ? "resetSettings" : "deleteData"),
      focusCancel: true,
    });
  }
}

// Reset all SETTINGS to defaults (theme, views, toggles, expert values): prompts kept.
export async function resetSettings() {
  const btn = $("reset-settings");
  if (!armButton(btn, t("resetSettingsConfirm"))) {
    clearTimeout(resetSettingsTimer);
    resetSettingsTimer = setTimeout(() => disarmButton(btn, t("resetSettings")), DISARM_MS);
    return;
  }
  clearTimeout(resetSettingsTimer);
  disarmButton(btn, t("resetSettings"));
  if (!(await maybeBackupBeforeWipe("reset"))) return;
  const oldHues = COLORS.slice(1);
  try {
    await invoke("reset_settings");
  } catch (e) {
    errToast(e);
  }
  await reloadEverything(); // in place: a page reload repaints the whole window
  // The prompts stay while an own palette goes: their colours follow the default one.
  if (await remapPaletteColors(oldHues)) {
    renderViews();
    await renderGrid(true);
  }
}

// A boolean ui flag behind a settings switch: write it at once, and when the store refuses,
// put the switch and the stored flag back so the panel never shows what was not saved.
export async function persistFlagSwitch(box, key) {
  const enabled = box.checked;
  const before = settings.ui_flags || {};
  const had = Object.prototype.hasOwnProperty.call(before, key);
  const previous = before[key];
  settings.ui_flags = { ...before, [key]: enabled };
  try {
    await invoke("set_ui_flag", { key, enabled });
  } catch (err) {
    const flags = { ...(settings.ui_flags || {}) };
    if (had) flags[key] = previous; else delete flags[key];
    settings.ui_flags = flags;
    box.checked = !enabled;
    errToast(err);
  }
}

// Always-on-top: the header pin and the settings switch stay in sync; the pin tints itself
// (accent) while active. A refused call puts both back.
function paintOnTop(on) {
  $("opt-ontop").checked = on;
  $("pin-top").classList.toggle("active", on);
  $("pin-top").setAttribute("aria-pressed", String(on));
}
export async function setOnTop(on) {
  const before = settings.always_on_top;
  settings.always_on_top = on;
  paintOnTop(on);
  try {
    await invoke("set_always_on_top", { enabled: on });
  } catch (err) {
    settings.always_on_top = before;
    paintOnTop(!!before);
    errToast(err);
  }
}

// Prompt-tile font + size. A refused write puts the previous style back, selects included.
export async function tileStyleChanged() {
  const before = { font: settings.tile_font, size: settings.tile_size };
  settings.tile_font = $("tile-font").value;
  settings.tile_size = Number($("tile-size").value); // 0 = auto-fit
  applyTileStyle();
  try {
    await invoke("set_tile_style", { font: settings.tile_font, size: settings.tile_size });
  } catch (err) {
    settings.tile_font = before.font;
    settings.tile_size = before.size;
    $("tile-font").value = settings.tile_font || "system";
    $("tile-size").value = String(normSize(Number(settings.tile_size ?? 0)));
    applyTileStyle();
    errToast(err);
  }
  await renderGrid(true); // re-render so auto-fit (or fixed size) applies cleanly
}

// Interface size select: a refused write restores the stored value and the select before the rescale.
export const scaleChanged = (key) => async (e) => {
  const v = Number(e.target.value);
  const before = settings.ui_values || {};
  const had = Object.prototype.hasOwnProperty.call(before, key);
  const previous = before[key];
  settings.ui_values = { ...before, [key]: v };
  try {
    await invoke("set_ui_value", { key, value: v });
  } catch (err) {
    const values = { ...(settings.ui_values || {}) };
    if (had) values[key] = previous; else delete values[key];
    settings.ui_values = values;
    fillScaleSelect(e.target.id, key);
    errToast(err);
  }
  applyValues();
};

export function bindSettingsPanel() {
  $("gear").addEventListener("click", () => {
    settingsOpener = document.activeElement;
    settingsEl.classList.remove("hidden");
    showSettingsPage("main"); // always open on the main page
  });

  $("settings-close").addEventListener("click", hideSettings);
  // pointerdown (not click): selecting text that ends outside an input must not close.
  settingsEl.addEventListener("pointerdown", (e) => { if (e.target === settingsEl) hideSettings(); });

  $("opt-minimize").addEventListener("change", async (e) => {
    const box = e.target;
    const before = settings.minimize_to_tray;
    settings.minimize_to_tray = box.checked;
    try {
      await invoke("set_ui_flag", { key: "minimizeOnClose", enabled: box.checked });
    } catch (err) {
      settings.minimize_to_tray = before;
      box.checked = !box.checked;
      errToast(err);
    }
  });
  // Master tooltip switch (default on): off = no hover tooltips anywhere.
  $("opt-tooltips").addEventListener("change", (e) => persistFlagSwitch(e.target, "tooltipsEnabled"));
  // Recording copies from other apps is switched in the expert menu and in the copy history tab.
  $("opt-autostart").addEventListener("change", async (e) => {
    try {
      await invoke("set_autostart", { enabled: e.target.checked });
      settings.autostart = e.target.checked;
    } catch (err) {
      e.target.checked = !e.target.checked;
      errToast(err);
    }
    syncStartMinRow(true); // a failed call flips the box back and re-hides the row
  });
  $("opt-startmin").addEventListener("change", async (e) => {
    try {
      await invoke("set_start_minimized", { enabled: e.target.checked });
      settings.start_minimized = e.target.checked;
    } catch (err) {
      e.target.checked = !e.target.checked;
      errToast(err);
    }
  });
  $("opt-ontop").addEventListener("change", (e) => setOnTop(e.target.checked));
  $("pin-top").addEventListener("click", () => setOnTop(!settings.always_on_top));

  $("import-btn").addEventListener("click", () => {
    const pop = $("import-menu-pop");
    if (!pop.classList.contains("hidden")) { closeImportMenu(); return; }
    placePopover(pop, $("import-btn").getBoundingClientRect());
    $("import-btn").setAttribute("aria-expanded", "true");
    pop.querySelector("button")?.focus();
  });
  // Capture phase: any menu item closes the menu first, then runs its own listener.
  $("import-menu-pop").addEventListener("click", (e) => { if (e.target.closest("button")) closeImportMenu(); }, true);
  document.addEventListener("pointerdown", (e) => {
    const pop = $("import-menu-pop");
    if (pop.classList.contains("hidden")) return;
    if (pop.contains(e.target) || $("import-btn").contains(e.target)) return;
    closeImportMenu();
  });
  $("import-file-btn").addEventListener("click", runImport);
  $("import-folder-btn").addEventListener("click", runImportFolder);
  $("export-btn").addEventListener("click", () => runExport());
  // The two irreversible buttons sit in a folded section, closed until the user opens it.
  const dangerSec = document.querySelector(".settings-sec-danger");
  const dangerHead = collapsibleHead(t("settingsSecDanger"), dangerSec.querySelector(".settings-btn-row"), "dangerZoneOpen", false);
  dangerHead.firstElementChild.dataset.i18n = "settingsSecDanger";
  dangerSec.querySelector(".settings-sec-title").replaceWith(dangerHead);
  $("reset-settings").addEventListener("click", resetSettings);
  $("delete-data").addEventListener("click", deleteData);
  $("settings-backup-btn").addEventListener("click", openBackups);

  const themeSelect = $("theme-select");
  themeSelect.addEventListener("change", async () => {
    if (themeSelect.value === THEME_EDITOR_ENTRY) { fillThemeSelect(); openThemeEditor(); return; }
    const prevTheme = settings.theme;
    settings.theme = themeSelect.value; // applyTheme reads the custom overrides from it
    try {
      applyTheme(await invoke("set_theme", { theme: themeSelect.value }));
    } catch (err) {
      // A refused write: keep showing the theme that is really stored.
      settings.theme = prevTheme;
      fillThemeSelect();
      errToast(err);
    }
  });

  // Language: persist, then re-render every translated string in place;
  // no restart, no reload.
  $("lang-select").addEventListener("change", async (e) => {
    try {
      await invoke("set_language", { lang: e.target.value });
    } catch (err) {
      setLangSelect(); // the stored language stays; show it again
      errToast(err);
      return;
    }
    await setLang(e.target.value);
    applyI18n();
    // Re-fill the JS-built selects, then restore their current values.
    fillSizeSelects();
    fillScaleSelect("ui-scale", "uiScale"); // the percent style follows the language
    fillFontSelects();
    fillThemeSelect(); // the custom-theme separator is a translated label too
    $("tile-font").value = settings.tile_font || "system";
    $("tile-size").value = String(normSize(Number(settings.tile_size ?? 0)));
    await renderGrid(); // fresh state: tooltips + a renamed default view
    if (!libraryEl.classList.contains("hidden")) renderLibrary();
    if (isHistoryTabOpen()) renderJournal();
  });

  $("tile-font").addEventListener("change", tileStyleChanged);
  $("tile-size").addEventListener("change", tileStyleChanged);
  // Every dropdown uses the same popup style (scrollbar only when needed).
  attachSelectPicker($("tile-size"));

  attachSelectPicker($("tile-font"));

  attachSelectPicker($("theme-select"));
  attachSelectPicker($("lang-select"));


  // Interface size: a percentage-preset select mirroring the expert scale.
  fillScaleSelect("ui-scale", "uiScale");
  $("ui-scale").addEventListener("change", scaleChanged("uiScale"));
  attachSelectPicker($("ui-scale"));
}

// Fill a UI size select with percentage presets (plus the current value if it
// was fine-tuned in the expert menu), then select the current value.
export const SCALE_PRESETS = [75, 90, 100, 110, 125, 150];
export function fillScaleSelect(id, key) {
  const sel = $(id);
  if (!sel) return;
  const cur = Math.round(val(key));
  sel.innerHTML = "";
  let pct;
  try { pct = new Intl.NumberFormat(LANG, { style: "percent" }); } catch { pct = new Intl.NumberFormat("en", { style: "percent" }); }
  for (const p of [...new Set([...SCALE_PRESETS, cur])].sort((a, b) => a - b)) {
    const o = document.createElement("option");
    o.value = String(p);
    o.textContent = pct.format(p / 100); // the language's own percent style ("100 %", "%100")
    sel.appendChild(o);
  }
  sel.value = String(cur);
}

// Fill both text-size selects: special options + 10..40 in steps of 2.
export function fillSizeSelects() {
  const fill = (sel, specials) => {
    sel.innerHTML = "";
    const add = (value, label) => {
      const o = document.createElement("option");
      o.value = value;
      o.textContent = label;
      sel.appendChild(o);
    };
    for (const [value, key] of specials) add(value, t(key));
    for (let s = SIZE_MIN; s <= SIZE_MAX; s += SIZE_STEP) add(String(s), s);
  };
  fill($("tile-size"), [["0", "langAuto"]]);
  fill(modal.sizeSel, [["0", "styleDefault"], ["1", "langAuto"]]);
  fill(modal.captionSize, [["0", "styleDefault"], ["1", "langAuto"]]);
}

// Fill both font selects from the shared catalog; every entry carries its own
// font family so the popup can preview it.
export function fillFontSelects() {
  const fill = (sel, withDefault) => {
    sel.innerHTML = "";
    if (withDefault) {
      const o = document.createElement("option");
      o.value = "";
      o.textContent = t("styleDefault");
      sel.appendChild(o);
    }
    for (const [key, stack] of Object.entries(FONTS)) {
      const o = document.createElement("option");
      o.value = key;
      o.textContent =
        FONT_LABELS[key] ?? t(key === "script" ? "fontScript" : "fontSystem");
      o.style.fontFamily = stack;
      sel.appendChild(o);
    }
  };
  fill($("tile-font"), false);
  fill(modal.fontSel, true);
}

// Snap stored sizes such as 13, 15, 18 and 22 onto the 10..40 grid.
export const normSize = (v) =>
  v <= 1 ? v : Math.min(SIZE_MAX, Math.max(SIZE_MIN, Math.round(v / 2) * 2));

// ---- Init ----
// Re-read settings from the backend and apply the global, order-sensitive parts
// (palette, language, sizing, theme). Shared by init() and reloadEverything() so a
// new global settings value only needs adding here, not in both places.
export async function applySettingsCore() {
  assignSettings(await invoke("get_settings"));
  loadPalette();
  await Promise.all([setLang(settings.language), loadKeyLabels()]);
  applyI18n();
  fillSizeSelects();
  fillFontSelects();
  applyTheme(await invoke("current_theme").catch(() => settings.theme));
}

// The rest of applying loaded settings: flags, toolbar, the grid itself and the
// settings-dialog controls. Split from applySettingsCore() because init() has to
// wire event handlers in between; reloadEverything() calls both back to back.
export async function applySettingsUi() {
  applyFlags();
  applyBars();
  await renderGrid();
  syncSettingsControls();
}

// Push the loaded settings into the settings-dialog controls.
// "Start in the background" only means something while autostart is on. The
// stored choice stays untouched while the row is hidden. "folds" is for the user's own switch;
// while the dialog is filled the row is simply there or not.
export function syncStartMinRow(folds = false) {
  const row = $("opt-startmin").closest(".field");
  const shows = $("opt-autostart").checked;
  if (folds) unroll(row, shows);
  else row.classList.toggle("hidden", !shows);
}
// The autostart entry as Windows sees it (the entry exists, is ours and Task Manager has not
// disabled it). Runs beside the synchronous sync below and never calls it again.
async function refreshAutostartEffective() {
  try {
    const effective = (await invoke("autostart_effective")) === true;
    if (!effective && settings.autostart === true) settings.autostart = false;
    $("opt-autostart").checked = effective;
    syncStartMinRow();
  } catch (err) { /* keep what the stored setting showed */ }
}
export function syncSettingsControls() {
    fillThemeSelect();
    setLangSelect();
    $("opt-minimize").checked = settings.minimize_to_tray === true;
    $("opt-tooltips").checked = flag("tooltipsEnabled");
    $("opt-autostart").checked = settings.autostart === true;
    $("opt-startmin").checked = settings.start_minimized === true;
    syncStartMinRow();
    refreshAutostartEffective();
    $("opt-ontop").checked = settings.always_on_top === true;
    $("pin-top").classList.toggle("active", settings.always_on_top === true);
    $("pin-top").setAttribute("aria-pressed", String(settings.always_on_top === true));
    $("opt-autoupdate").checked = settings.auto_update !== false;
    fillScaleSelect("ui-scale", "uiScale");
    $("tile-font").value = settings.tile_font || "system";
    $("tile-size").value = String(normSize(Number(settings.tile_size ?? 0)));
    applyTileStyle();
}

// Re-read the store and re-apply everything a full import replaced (theme, language,
// flags, views, prompts, controls). Reloading the page would do the same but repaints
// the whole window, which reads as a flicker.
export async function reloadEverything() {
  await refreshSettingsLocked(); // reset_settings/import_all may have just cleared the lock
  await refreshDataDirLock(); // and the unreadable-prompts banner
  await applySettingsCore();
  await applySettingsUi(); // renderGrid() WITH the fetch: the prompts were replaced too
  // A wipe (delete_all_data) leaves the library empty, so the backend reseeds the
  // examples here; adopt/reset leave it non-empty, so this stays a no-op for them.
  const seeded = await seedExamplesIfNeeded();
  if (seeded && seeded.length) await renderGrid();
  wireClearButtons();
  fitCache.clear();
  fitAllTiles();
}
