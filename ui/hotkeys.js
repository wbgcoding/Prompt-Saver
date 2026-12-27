// Hotkey recording and the hotkey list.
import { $, errToast, EXPERT_ACTIONS, flag, flagState, invoke, modal, modalState, prompts, settings, failToast, t, toast } from "./core.js";
import { hotkeyClearX, openAllShortcuts } from "./windowChrome.js";
import { showSettingsPage } from "./expertMenu.js";
import { writeState } from "./views.js";

// The backend parser knows unshifted key names only, while e.key is the character the layout
// produced (Shift+1 gives "!", AltGr+Q gives "@"). Punctuation keys are named by the Windows
// virtual-key the browser reports (the key the backend registers); e.code is the fallback.
const OEM_BY_VK = {
  186: "Semicolon", 187: "Equal", 188: "Comma", 189: "Minus", 190: "Period", 191: "Slash",
  192: "Backquote", 219: "BracketLeft", 220: "Backslash", 221: "BracketRight", 222: "Quote",
};
const OEM_CODES = new Set(Object.values(OEM_BY_VK));
// The unshifted key name for a non-letter character key, or "" when the event holds no better name.
function physicalKeyName(e) {
  const code = e.code || "";
  if (/^Digit\d$/.test(code)) return code.slice(5);
  if (OEM_BY_VK[e.keyCode]) return OEM_BY_VK[e.keyCode];
  if (OEM_CODES.has(code)) return code;
  // A letter key under a layout whose letters are not A-Z: the character is no usable key name.
  if (e.keyCode >= 65 && e.keyCode <= 90) return String.fromCharCode(e.keyCode);
  return "";
}

// Build a Tauri accelerator ("CommandOrControl+Shift+P") from a keydown event.
// Returns null unless at least one modifier plus a real key was pressed.
export function accelFromEvent(e) {
  if (["Control", "Alt", "AltGraph", "Shift", "Meta"].includes(e.key)) return null; // AltGr reports its own name
  const mods = [];
  if (e.ctrlKey) mods.push("CommandOrControl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");
  if (!mods.length) return null;
  let key = e.key;
  // The number pad has key codes of its own (with Num Lock off it sends the navigation keys, whose
  // names are longer than one character).
  if (/^Numpad/.test(e.code || "") && key.length === 1) key = e.code;
  else if (key === " ") key = "Space";
  else if (key.startsWith("Arrow")) key = key.slice(5);
  // An accent key reports "Dead" instead of a character.
  else if (key === "Dead") key = physicalKeyName(e) || key;
  // A typed "+" would be split apart by the "+" separator and refused by the backend parser, which
  // names the plus key "Equal" (the same key as "=", Windows VK_OEM_PLUS). Some layouts put the
  // plus on a digit key, so the pressed key decides.
  else if (key === "+") key = physicalKeyName(e) || "Equal";
  else if (key.length === 1) key = /^[A-Za-z]$/.test(key) ? key.toUpperCase() : physicalKeyName(e) || key.toUpperCase();
  return [...mods, key].join("+");
}

// Turn a stored Tauri accelerator ("CommandOrControl+Shift+P") into a readable,
// localized label ("Strg + Umschalt + P"). Display only: the raw accelerator is
// what stays saved and registered.
export const MOD_LABELS = {
  CommandOrControl: () => t("keyCtrl"), Control: () => t("keyCtrl"),
  Shift: () => t("keyShift"),
  Alt: () => t("keyAlt"), Option: () => t("keyAlt"),
  Super: () => "Win", Meta: () => "Win", Command: () => "Win", Cmd: () => "Win",
};
// Key names the backend parser spells out that read better as the character on the key.
const KEY_LABELS = {
  Equal: "=", NumpadAdd: "Num +", NumpadSubtract: "Num -", NumpadMultiply: "Num *", NumpadDivide: "Num /",
  NumpadDecimal: "Num ,", ...Object.fromEntries(Array.from({ length: 10 }, (_, n) => [`Numpad${n}`, `Num ${n}`])), Semicolon: ";", Comma: ",", Minus: "-", Period: ".", Slash: "/",
  Backquote: "`", BracketLeft: "[", Backslash: "\\", BracketRight: "]", Quote: "'",
};
// The character each punctuation key carries on the active keyboard layout, by key name. Empty until
// loaded, and a key missing here falls back to the US sign above.
let layoutLabels = {};
export async function loadKeyLabels() {
  try {
    const read = (await invoke("key_labels")) || {};
    layoutLabels = Object.fromEntries(Object.entries(read).map(([name, char]) => {
      const up = char.toUpperCase();
      return [name, up.length === char.length ? up : char]; // "ß" has no single capital
    }));
  } catch (_) { /* the last known names stay */ }
}
// Named keys the UI languages spell out (the same strings the shortcut overview uses).
const KEY_NAME_IDS = { Space: "keySpace", Up: "keyUp", Down: "keyDown", Left: "keyLeft", Right: "keyRight", Home: "keyHome", End: "keyEnd" };
export function prettyAccel(accel) {
  if (!accel) return "";
  return accel.split("+").map((p) => (MOD_LABELS[p] ? MOD_LABELS[p]() : KEY_NAME_IDS[p] ? t(KEY_NAME_IDS[p]) : layoutLabels[p] || KEY_LABELS[p] || p)).join(" + ");
}

// ---- Per-prompt hotkey (editor row) ----
// The capture field mirrors the global-hotkey setting: click it, press a combo. The
// binding is stored with the prompt and only reaches the OS on save, so a cancelled
// edit changes nothing.
export const promptHotkeysOn = () => flag("promptHotkeys");

// The backend answers a rejected accelerator with a code so the reason can be shown in
// the app language; anything else passes through. "save-failed" is not a hotkey code
// (update_prompt's generic write failure) but reaches this mapper from the popup rows, so
// it gets the same friendly text as the editor's save path.
export const HOTKEY_ERRORS = {
  "hotkey-invalid": "promptHotkeyInvalid",
  "hotkey-taken": "promptHotkeyTaken",
  "hotkey-system": "promptHotkeySystem",
  "hotkey-conflict": "promptHotkeyConflict",
};
export const hotkeyMessage = (err) =>
  HOTKEY_ERRORS[err] ? t(HOTKEY_ERRORS[err]) : err === "save-failed" ? t("persistFailed") : t("hotkeyFail");

// Show an inline reason and drop the capture; empty text clears the message again.
// Whatever the reason, the full list of what is already bound is one click away through
// the same button: naming the owner is not enough when the fix is to open that other
// binding.
export function showHotkeyError(msg) {
  modal.hotkeyErr.textContent = msg || "";
  modal.hotkeyErr.classList.toggle("hidden", !msg);
  const showAll = $("modal-hotkey-showall");
  if (showAll) showAll.classList.toggle("hidden", !msg);
}

// What a hotkey without its own choice inherits: named on the row, so "Default"
// never leaves the user guessing which of the two it means.
export const hotkeyPasteDefault = () => (flag("promptHotkeyPaste") ? t("promptHotkeyPaste") : t("promptHotkeyCopy"));

export function renderPromptHotkey() {
  const accel = modalState?.hotkey || "";
  const pretty = prettyAccel(accel);
  modal.hotkeyInput.value = pretty;
  modal.hotkeyBadge.textContent = pretty;
  modal.hotkeyBadge.classList.toggle("hidden", !pretty);
  const sel = modal.hotkeyAction;
  if (sel) {
    sel.value = modalState?.hotkeyPaste || "";
    // The inherited mode is spelled out on the default entry, and the whole row is
    // pointless without a binding to act on.
    const def = sel.querySelector('option[value=""]');
    if (def) def.textContent = t("promptHotkeyActionDefault").replace("{mode}", () => hotkeyPasteDefault());
    modal.hotkeyActionRow.classList.toggle("hidden", !accel);
  }
  showHotkeyError("");
}

// Which combinations are already spoken for: the app hotkey and every OTHER prompt.
// Compared on the raw accelerator, normalized the way the backend does it.
export const accelKey = (a) => String(a || "").trim().toLowerCase()
  .split("+").map((s) => s.trim()).filter(Boolean)
  .map((s) => (["commandorcontrol", "commandorctrl", "cmdorctrl", "cmdorcontrol", "control"].includes(s) ? "ctrl"
    : ["command", "cmd", "meta", "win"].includes(s) ? "super"
      : s === "option" ? "alt" : s))
  .sort().join("+");

// A voice or recording slot holds its combination only while its feature is on, the same
// gates the backend arms by (active_voice_hotkey, active_rec_hotkey).
export const hotkeySlotOn = (slot) => (slot === "voice" ? flag("voice") && flagState("voiceHotkey")
  : flag("captureTools") && flag("screenRecord") && flag(slot === "recStop" ? "recStopHotkey" : "recPauseHotkey"));

// Who already holds this combination inside the app: the app hotkey, another
// prompt, or nobody. Naming the owner is the difference between "taken" and a
// message the user can act on. `excludeId` is the prompt (if any) THIS field
// belongs to, so its own current binding never reads back as "already taken". `slot` does the
// same for a global field ("app", "voice", "recStop" or "recPause"): that slot is skipped.
export function hotkeyOwner(accel, excludeId = null, slot = null) {
  const key = accelKey(accel);
  if (!key) return null;
  if (slot !== "app" && accelKey(settings.hotkey) === key) return { app: true };
  if (slot !== "voice" && hotkeySlotOn("voice") && accelKey(settings.voice_hotkey) === key) return { voice: true };
  if (slot !== "recStop" && hotkeySlotOn("recStop") && accelKey(settings.rec_stop_hotkey) === key) return { recStop: true };
  if (slot !== "recPause" && hotkeySlotOn("recPause") && accelKey(settings.rec_pause_hotkey) === key) return { recPause: true };
  const p = promptHotkeysOn() && prompts.find((x) => x.id !== excludeId && accelKey(x.hotkey) === key);
  return p ? { name: p.name } : null;
}
export const hotkeyTakenMsg = (owner) =>
  owner.app ? t("promptHotkeyTakenApp")
    : owner.voice ? t("promptHotkeyTakenVoice")
    : owner.recStop ? t("promptHotkeyTakenRecStop")
    : owner.recPause ? t("promptHotkeyTakenRecPause")
    : t("promptHotkeyTakenBy").replace("{name}", () => owner.name);

// The character a Ctrl+Alt combination takes away from AltGr typing, or "".
const altGrChar = (accel) => invoke("altgr_char", { hotkey: accel }).then((c) => c || "").catch(() => "");

// Switching a feature on hands its combination to it: whoever loses one is named.
export function tellShadowedHotkeys(key) {
  const lost = [];
  if (key === "voice" || key === "voiceHotkey") {
    const owner = hotkeySlotOn("voice") && hotkeyOwner(settings.voice_hotkey, null, "voice");
    if (owner?.app) lost.push(`${t("voiceHotkeyLabel")}: ${hotkeyTakenMsg(owner)}`);
  }
  if (["voice", "voiceHotkey", "promptHotkeys", "captureTools", "screenRecord", "recStopHotkey", "recPauseHotkey"].includes(key) && promptHotkeysOn()) {
    for (const p of prompts) {
      const owner = p.hotkey ? hotkeyOwner(p.hotkey, p.id) : null;
      if (owner && !("name" in owner)) lost.push(`${p.name}: ${hotkeyTakenMsg(owner)}`);
    }
  }
  if (lost.length) failToast(lost.slice(0, 3).join("\n"));
}

// Combinations another program holds: named once the window is on screen, not again until they change.
let heldTold = "";
let heldTimer = 0;
export async function tellHeldHotkeys() {
  const held = await invoke("held_hotkeys").catch(() => null);
  if (!held) return;
  if (held.length && document.hidden) { document.addEventListener("visibilitychange", tellHeldHotkeys, { once: true }); return; }
  const now = held.join("\n");
  if (now === heldTold) return;
  heldTold = now;
  if (held.length) failToast(t("hotkeysHeld").replace("{keys}", () => held.map(prettyAccel).join(", ")));
}
// Storing a refused combination puts the previous one back a moment later: only what stays is named.
export function heldHotkeysChanged() {
  clearTimeout(heldTimer);
  heldTimer = setTimeout(tellHeldHotkeys, 1500);
}

// Global hotkeys have to be off while a field is capturing: Windows hands a
// registered combination to the owning process, not to the focused window, so the
// key press would never reach the field: the prompt behind it would simply be
// copied, with no error to show for it.
export let hotkeyCaptureOn = false;
export function hotkeyCapture(on) {
  if (on === hotkeyCaptureOn) return;
  hotkeyCaptureOn = on;
  invoke("set_hotkey_capture", { active: on }).catch(() => {});
}
// Storing a hotkey re-arms the whole set, so a field that still has the focus has
// to take them back off straight away.
export function reassertHotkeyCapture() {
  if (!hotkeyCaptureOn) return;
  hotkeyCaptureOn = false;
  hotkeyCapture(true);
}

// ONE reusable hotkey-recording field, wired onto `input`: click, press a combo. A
// client-side pre-check (hotkeyOwner) gives instant feedback; the BACKEND re-checks
// before anything is kept (only it knows the system blocklist and can ask Windows who
// owns the combination), so a refusal leaves the previous binding as it was.
// id: the prompt this field belongs to (null for the global hotkey), or a function
// returning it fresh each time (a field reused across prompts, the singleton editor).
// errEl: element for an inline error message; omitted falls back to a toast.
// current: () => the accel to restore the field to after a refused capture.
// onCommit(accel): persists (or, in the editor, only stages) the change; throws the
// backend's rejection code on failure and returns the accel actually stored (may differ
// from the request: update_prompt's late OS-conflict check). Returning `null` aborts
// silently and leaves the field untouched: the editor does this when the user moved to
// another prompt during the await, so a stale answer never overwrites a different
// prompt's row.
export function bindHotkeyField(input, { id = null, slot = null, errEl = null, showAllEl = null, current, onCommit }) {
  const resolveId = () => (typeof id === "function" ? id() : id);
  const showErr = (msg) => {
    if (errEl) { errEl.textContent = msg || ""; errEl.classList.toggle("hidden", !msg); }
    else if (msg) failToast(msg);
    if (showAllEl) showAllEl.classList.toggle("hidden", !msg);
  };
  // A commit is a round trip (check_hotkey, maybe update_prompt); a second keypress
  // before it resolves could finish out of order and clobber the newer result.
  let busy = false;
  input.addEventListener("focus", () => hotkeyCapture(true));
  input.addEventListener("blur", () => hotkeyCapture(false));
  input.addEventListener("keydown", async (e) => {
    if (e.key === "Tab" || e.key === "Escape") return; // let focus leave the field
    e.preventDefault();
    if (e.repeat) return; // a held combination is saved once
    // A modifier pressed to start a combo is not a combo yet: wait for the real key.
    if (["Control", "Alt", "AltGraph", "Shift", "Meta"].includes(e.key)) return;
    if (busy) return;
    // With a modifier held, Backspace/Delete is a key to bind, not the clear gesture.
    const clearing = (e.key === "Backspace" || e.key === "Delete") && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey;
    let accel = "";
    if (!clearing) {
      accel = accelFromEvent(e);
      if (!accel) { showErr(t("promptHotkeyInvalid")); return; }
      const owner = hotkeyOwner(accel, resolveId(), slot);
      if (owner) { showErr(hotkeyTakenMsg(owner)); return; }
    }
    showErr("");
    busy = true;
    try {
      const stored = await onCommit(accel);
      if (stored === null) return; // aborted silently
      input.value = prettyAccel(stored);
      const taken = stored && await altGrChar(stored);
      if (taken) showErr(t("hotkeyAltGr").replace("{char}", () => taken));
    } catch (err) {
      input.value = prettyAccel(current());
      showErr(hotkeyMessage(String(err)));
    } finally {
      busy = false;
      // A store re-arms every binding, even when it then fails on another one; the
      // field still has the focus, so the hotkeys have to come off again either way.
      reassertHotkeyCapture();
    }
  });
}

export function setPromptHotkey(accel) {
  if (!modalState) return;
  modalState.hotkey = accel;
  if (!accel) modalState.hotkeyPaste = ""; // no binding, no action to choose
  renderPromptHotkey();
}

// ---- "All hotkeys": global + every per-prompt hotkey, each row live ----

// The ONE place that persists the global hotkey, shared by the Settings field and the
// popup's global row so they never disagree.
export async function commitGlobalHotkey(accel) {
  await invoke("set_hotkey", { slot: "app", combo: accel });
  settings.hotkey = accel;
  if (accel) toast(t("hotkeySet"));
  renderHotkeysList(); // a no-op while the popup is closed
  return accel;
}
// The dictation hotkey has its own field because the voiceHotkey expert flag gates it.
export async function commitVoiceHotkey(accel) {
  await invoke("set_hotkey", { slot: "voice", combo: accel });
  settings.voice_hotkey = accel;
  if (accel) toast(t("hotkeySet"));
  renderHotkeysList(); // a no-op while the popup is closed
  return accel;
}
// The recording stop hotkey: only registered while a recording runs (see rearm_hotkeys on
// the backend), so a successful commit can still show as blocked later through the bar's
// warning icon.
export async function commitRecStopHotkey(accel) {
  await invoke("set_hotkey", { slot: "recStop", combo: accel });
  settings.rec_stop_hotkey = accel;
  if (accel) toast(t("hotkeySet"));
  return accel;
}
export async function commitRecPauseHotkey(accel) {
  await invoke("set_hotkey", { slot: "recPause", combo: accel });
  settings.rec_pause_hotkey = accel;
  if (accel) toast(t("hotkeySet"));
  return accel;
}

// Unlike the editor (which stages a hotkey until Save), a popup row has no save step: it
// writes through update_prompt. Only the shortcut is sent, every missing field keeps what is
// stored, so a change made elsewhere since this window loaded the prompt stays. check_hotkey
// runs first so a live OS conflict shows immediately instead of only at update_prompt's late
// rearm.
export async function commitPromptHotkeyDirect(id, accel) {
  if (!prompts.some((x) => x.id === id)) throw "save-failed";
  if (accel) await invoke("check_hotkey", { hotkey: accel, id });
  const saved = await writeState(() => invoke("update_prompt", { id, hotkey: accel }));
  if (!saved) throw "save-failed";
  // Looked up after the write: a refresh meanwhile replaces the prompt objects.
  const p = prompts.find((x) => x.id === id);
  if (p) {
    p.hotkey = saved.hotkey;
    p.hotkey_paste = saved.hotkey_paste;
  }
  // The editor open on this prompt stages its own copy; without this its Save would write the
  // old shortcut back over the one just set here.
  if (modalState?.id === id) {
    modalState.hotkey = saved.hotkey || "";
    modalState.hotkeyPaste = saved.hotkey_paste || "";
    renderPromptHotkey();
  }
  if (accel && !saved.hotkey) failToast(t("promptHotkeyFail")); // OS refused between check and save
  renderHotkeysList();
  return saved.hotkey;
}

// Tile-menu checkmark entry: writes the switch and nothing else, like
// commitPromptHotkeyDirect. Turning it off also ends a session running right now instead
// of waiting for the next paste to notice.
export async function toggleRotateAutoDirect(id) {
  const p = prompts.find((x) => x.id === id);
  if (!p) return;
  const nextAuto = !p.rotate_auto;
  try {
    const saved = await writeState(() => invoke("update_prompt", { id, rotateAuto: nextAuto }));
    if (!saved) throw "save-failed";
    const now = prompts.find((x) => x.id === id);
    if (now) now.rotate_auto = saved.rotate_auto;
    if (!saved.rotate_auto) await invoke("rotation_end_auto", { id }).catch(() => {});
  } catch (err) {
    errToast(err);
  }
}

// One entry per row kind: how to read its current value and how to commit a new one.
// "prompt" rows carry their own id (for the lookup and to exclude themselves from
// hotkeyOwner's conflict check); the other three share the null-id bucket.
export const HOTKEYS_LIST_KINDS = {
  global: { slot: "app", current: () => settings.hotkey, onCommit: commitGlobalHotkey },
  prompt: {
    current: (id) => prompts.find((x) => x.id === id)?.hotkey || "",
    onCommit: (accel, id) => commitPromptHotkeyDirect(id, accel),
  },
  voice: { slot: "voice", current: () => settings.voice_hotkey, onCommit: commitVoiceHotkey },
  recStop: { slot: "recStop", current: () => settings.rec_stop_hotkey, onCommit: commitRecStopHotkey },
  recPause: { slot: "recPause", current: () => settings.rec_pause_hotkey, onCommit: commitRecPauseHotkey },
};
export function renderHotkeysList() {
  const box = $("hotkeys-list");
  if (!box || $("shortcuts-global").classList.contains("hidden")) return;
  const q = ($("hotkeys-search").value || "").trim().toLowerCase();
  const rows = [{ kind: "global", id: null, name: t("hotkeysGlobalRow"), accel: settings.hotkey }]
    .concat(promptHotkeysOn() ? prompts.filter((p) => p.hotkey).map((p) => ({ kind: "prompt", id: p.id, name: p.name, accel: p.hotkey })) : [])
    .concat(hotkeySlotOn("voice") ? [{ kind: "voice", id: null, name: t("voiceHotkeyLabel"), accel: settings.voice_hotkey }] : [])
    .concat(hotkeySlotOn("recStop") ? [{ kind: "recStop", id: null, name: t("recStopHotkeyLabel"), accel: settings.rec_stop_hotkey }] : [])
    .concat(hotkeySlotOn("recPause") ? [{ kind: "recPause", id: null, name: t("recPauseHotkeyLabel"), accel: settings.rec_pause_hotkey }] : []);
  const hit = (r) => !q || r.name.toLowerCase().includes(q) || prettyAccel(r.accel).toLowerCase().includes(q);
  const filtered = rows.filter(hit);
  // Rebuilding removes the focused row input without a blur, so the capture switch would stay
  // on and every global hotkey stay unregistered; end it here instead.
  // The row that had the focus gets it back on its new input (a commit rebuilds the list under
  // the user's hands), which also takes the capture switch up again like a click would.
  const focused = box.contains(document.activeElement) ? document.activeElement.closest(".hotkeys-row")?.querySelector("input")?.dataset.hkRow : null;
  if (box.contains(document.activeElement)) hotkeyCapture(false);
  box.innerHTML = "";
  if (!filtered.length) {
    const empty = document.createElement("p");
    empty.className = "hotkeys-empty";
    empty.textContent = t("hotkeysNoMatch");
    box.appendChild(empty);
    return;
  }
  for (const r of filtered) {
    const kindDef = HOTKEYS_LIST_KINDS[r.kind];
    const row = document.createElement("div");
    row.className = "hotkeys-row";
    if (r.kind === "recStop" || r.kind === "recPause") row.dataset.captureControl = "";
    const name = document.createElement("span");
    name.className = "hotkeys-row-name" + (r.kind === "global" ? " hotkeys-row-global" : "");
    name.textContent = r.name;
    const input = document.createElement("input");
    input.className = "modal-input";
    input.type = "text";
    input.readOnly = true;
    input.placeholder = t("hotkeyPh");
    input.value = prettyAccel(r.accel);
    input.dataset.hkRow = `${r.kind}:${r.id ?? ""}`;
    row.append(name, input);
    box.appendChild(row);
    bindHotkeyField(input, {
      id: r.id,
      slot: kindDef.slot,
      current: () => kindDef.current(r.id),
      onCommit: (accel) => kindDef.onCommit(accel, r.id),
    });
    hotkeyClearX(input, async () => {
      try { input.value = prettyAccel(await kindDef.onCommit("", r.id)); }
      catch (err) { failToast(hotkeyMessage(String(err))); }
    });
    if (focused && input.dataset.hkRow === focused) input.focus();
  }
}

export function bindHotkeys() {
  $("hotkey-list-btn").addEventListener("click", openAllShortcuts);
  EXPERT_ACTIONS["voice-hotkey-set"] = () => {
    showSettingsPage("main");
    openAllShortcuts();
  };
  $("hotkeys-search").addEventListener("input", renderHotkeysList);
}
