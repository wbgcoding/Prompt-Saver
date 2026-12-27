// Voice dictation and the OCR and speech language packs.
import { $, autoGrow, EMPTY_VALUE, errText, errToast, EXPERT_ACTIONS, flag, hideRestoringFocus, hideToast, inputEl, invoke, LANG, listen, modal, modalState, OCR_LANG_NOTICE_MS, rememberOpener, settings, failToast, t, toast, txt, val, VOICE_LANG_NOTICE_MS } from "./core.js";
import { confirmDialog } from "./dialog.js";
import { fmtCopyTime } from "./journal.js";
import { copyTextChecked, fmtBytes } from "./floatShared.js";
import { applyFlags } from "./expertMenuRegistry.js";
import { dropdownRow, flagRow, valueRow } from "./expertMenuRows.js";
import { assignOcrLangsCache, assignVoiceLangsCache, ensureVoiceInfo, refreshMics, voiceInfoReady, whisperCatalogCache } from "./expertMenuLive.js";
import { placePopover, refitPopover } from "./popover.js";
import { recordToolUsage } from "./management.js";
import { lowRamText, openWhisperModels, wireWhisperModels } from "./whisperModels.js";
import { autoPasteNow } from "./tiles.js";
import { jumpToExpertSetting } from "./expertMenuControls.js";
import { applyVoiceCommands } from "./voice.js";
import { modalSession } from "./editorKernel.js";
import { renderRotateAutoBtn, renderRotateEntries, rotationUiOn } from "./editorRotate.js";
import { focusModalText } from "./editorMd.js";
import { closeModal, confirmDiscardIfDirty } from "./editorSession.js";
import { setFill, unroll, unrollAll } from "./motion.js";

// ---- OCR + voice language pack management, one shared dialog ----
// #ocr-langs-modal serves both OCR and voice dictation packs: same markup and flow
// (Windows-reported capability list, elevated listing/install), pointed at different Tauri
// commands and settings keys. `kind` ("ocr" | "speech") selects which. *_capabilities()
// lists every capability Windows knows about (installed and not) with size and version,
// unlike ocrLangsCache/voiceLangsCache, which hold only the installed set used to pick a
// recognition language.
export const LANG_CMDS = {
  ocr: {
    capabilities: "ocr_capabilities", elevate: "ocr_capabilities_elevate",
    elevatedResult: "ocr_capabilities_elevated_result",
    install: "ocr_install_language", installResult: "ocr_install_result",
    languages: "ocr_languages",
  },
  speech: {
    capabilities: "speech_capabilities", elevate: "speech_capabilities_elevate",
    elevatedResult: "speech_capabilities_elevated_result",
    install: "speech_install_language", installResult: "speech_install_result",
    languages: "voice_languages",
  },
};
// Per-kind dialog state, so switching which dialog is open never loses the other's in-flight
// scan or install polls.
export const LANG_DIALOG = {
  // installing: the names whose elevated install was launched and has not reported back. It
  // outlives the dialog (only the pollers stop on close), so a reopened dialog still knows the
  // row is busy. installChain marks the one live poller per name. lateInstall: names whose poll
  // gave up while the install may still be running; a reopen polls them again.
  ocr: { cache: [], checked: 0, installTimers: {}, installPending: {}, installErrors: {}, installing: new Set(), lateInstall: new Set(), installChain: {}, elevTimer: null, elevRunning: false, elevLeft: 60 },
  speech: { cache: [], checked: 0, installTimers: {}, installPending: {}, installErrors: {}, installing: new Set(), lateInstall: new Set(), installChain: {}, elevTimer: null, elevRunning: false, elevLeft: 60 },
};
export let langDialogKind = "ocr"; // which kind #ocr-langs-modal currently displays
export function openLangsModal(kind) {
  langDialogKind = kind;
  // The same text names the button that opens the dialog; the heading drops its ellipsis.
  $("ocr-langs-title").textContent = t(kind === "speech" ? "voiceLangsManage" : "ocrLangsManage").replace(/…$/, "");
  // The speech dialog has no intro line; the OCR one explains the admin prompt.
  const hint = $("ocr-langs-hint");
  hint.textContent = kind === "speech" ? "" : t("ocrLangsHint");
  hint.classList.toggle("hidden", kind === "speech");
  // Filled with the list: while loading or after an error the other kind's time must not stay.
  $("ocr-langs-checked").textContent = "";
  rememberOpener($("ocr-langs-modal"));
  $("ocr-langs-modal").classList.remove("hidden", "under-editor");
  const st = LANG_DIALOG[kind];
  // A scan started on a previous open (or from the elevation retry button) may still be running
  // server-side; resume polling it instead of doing nothing until the user re-elevates.
  if (st.elevRunning) { renderLangsLoading(kind); pollElevatedCaps(kind); }
  else loadLangCaps(kind, false);
  // Installs started before the dialog was closed keep running as OS processes; pick their
  // result polling back up.
  for (const name of st.installing) pollLangInstall(kind, name);
  for (const name of st.lateInstall) {
    st.lateInstall.delete(name);
    delete st.installErrors[name];
    pollLangInstall(kind, name);
  }
}
export function closeLangsModal() {
  hideRestoringFocus($("ocr-langs-modal"));
  const st = LANG_DIALOG[langDialogKind];
  // Installs and an elevated scan are OS processes and keep running; only the polling loop (and
  // the DOM it repaints) stops while nobody is looking. elevRunning stays set so reopening
  // resumes.
  for (const id of Object.values(st.installTimers)) clearTimeout(id);
  st.installTimers = {};
  st.installChain = {};
  if (st.elevTimer) { clearTimeout(st.elevTimer); st.elevTimer = null; }
  st.elevChain = (st.elevChain || 0) + 1; // a tick still awaiting its result must not re-arm
}
export async function loadLangCaps(kind, force) {
  const st = LANG_DIALOG[kind];
  if (!st.cache.length || force) renderLangsLoading(kind);
  try {
    st.cache = await invoke(LANG_CMDS[kind].capabilities, { force: !!force });
    st.checked = Math.floor(Date.now() / 1000);
  } catch (e) {
    // Listing is meant to need no elevated rights, but some Windows builds require it even for
    // this read-only query: an inline reason (plus a retry) beats a blank dialog or a generic
    // toast. Any failure comes back as "code|raw text" (the backend does not classify by
    // HResult/message text, which varies by machine and locale), so the raw PowerShell/DISM
    // reason can still be shown.
    const s = String(e);
    if (s.startsWith("ocr-caps-need-elevation")) {
      renderLangsRetry(kind, t("ocrLangsNeedElevation"), s.slice(s.indexOf("|") + 1));
    } else errToast(e);
    return;
  }
  renderLangsBody(kind);
}
// Runs the capability listing through the UAC prompt on machines that refuse it to a normal
// user. Same shape as an install: explain first, launch, then poll the result the elevated
// process writes.
export async function startElevatedCapsScan(kind) {
  const ok = await confirmDialog({
    title: t("ocrElevateTitle"),
    message: t("ocrCapsElevateInfo"),
    confirmLabel: t("ocrLangsElevateBtn"),
    danger: false,
  });
  if (!ok) return;
  const st = LANG_DIALOG[kind];
  renderLangsLoading(kind);
  try {
    await invoke(LANG_CMDS[kind].elevate);
  } catch (e) {
    // A launch failure also gets the notice+retry pair, not a dead end, except when the account
    // cannot elevate at all: that gets its own explanation with no retry button, since trying
    // again can never succeed.
    const err = String(e);
    if (err === "ocr-elevate-no-rights") {
      renderLangsRetry(kind, `${t("capNeedsAdmin")} ${t("capNeedsAdminWhat")}`, null, true);
    } else {
      renderLangsRetry(kind, err === "ocr-elevate-cancelled" ? t("ocrElevateCancelled") : errText(e));
    }
    return;
  }
  st.elevRunning = true;
  st.elevLeft = 60;
  pollElevatedCaps(kind);
}
// Polls the elevated process's result file a few seconds apart. Re-entrant: it can be called
// again after the dialog was closed and reopened without losing the two-minute budget already
// spent (elevLeft lives on LANG_DIALOG, not in a closure local).
export function pollElevatedCaps(kind) {
  const st = LANG_DIALOG[kind];
  // One live chain per kind: closing the dialog or starting another chain makes this one stale.
  const chain = st.elevChain = (st.elevChain || 0) + 1;
  if (st.elevTimer) { clearTimeout(st.elevTimer); st.elevTimer = null; }
  const tick = async () => {
    st.elevTimer = null;
    let res;
    try { res = await invoke(LANG_CMDS[kind].elevatedResult); }
    catch (e) {
      if (st.elevChain !== chain) return;
      st.elevRunning = false; renderLangsRetry(kind, errText(e)); return;
    }
    if (res != null) {
      // The backend deleted its result file when it handed the list over, so a chain that went
      // stale meanwhile (dialog closed, another chain started) still keeps it, retires every
      // other chain and repaints; dropping it would leave the next poll waiting for nothing.
      st.elevChain++;
      if (st.elevTimer) { clearTimeout(st.elevTimer); st.elevTimer = null; }
      st.elevRunning = false;
      st.cache = res;
      st.checked = Math.floor(Date.now() / 1000);
      renderLangsBody(kind);
      return;
    }
    if (st.elevChain !== chain) return;
    if (--st.elevLeft <= 0) { st.elevRunning = false; renderLangsRetry(kind, t("ocrLangsNeedElevation")); return; }
    st.elevTimer = setTimeout(tick, 2000);
  };
  st.elevTimer = setTimeout(tick, 2000);
}
export function renderLangsLoading(kind) {
  if (langDialogKind !== kind) return;
  const body = $("ocr-langs-body");
  body.innerHTML = "";
  const loading = document.createElement("div");
  loading.className = "hint";
  loading.textContent = t("ocrLangsScanning");
  body.appendChild(loading);
}
// Notice text and its retry button are always built together, so a failure (launch or the
// two-minute poll timeout) never leaves the user with text only and no way to retry.
// `details` is the raw PowerShell/DISM text behind a translated reason like `message`, shown
// collapsed so it does not crowd out the instruction. `noRetry` drops the button: set when the
// account can never elevate and another attempt cannot succeed.
export function renderLangsRetry(kind, message, details, noRetry) {
  if (langDialogKind !== kind) return;
  const body = $("ocr-langs-body");
  body.innerHTML = "";
  const note = document.createElement("div");
  note.className = "hint";
  note.textContent = message;
  body.appendChild(note);
  if (details && details.trim()) {
    const disc = document.createElement("details");
    disc.className = "lang-error-details";
    const summary = document.createElement("summary");
    summary.textContent = t("ocrLangsErrorDetails");
    disc.appendChild(summary);
    const pre = document.createElement("div");
    pre.className = "lang-error-details-text";
    pre.textContent = details.trim();
    disc.appendChild(pre);
    body.appendChild(disc);
  }
  if (noRetry) return;
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "ghost-btn";
  btn.textContent = t("ocrLangsElevateBtn");
  btn.addEventListener("click", () => startElevatedCapsScan(kind));
  body.appendChild(btn);
}
export function renderLangsBody(kind) {
  if (langDialogKind !== kind) return; // a stale async result for a dialog that moved on
  const st = LANG_DIALOG[kind];
  const body = $("ocr-langs-body");
  body.innerHTML = "";
  for (const cap of st.cache) body.appendChild(langRow(kind, cap));
  $("ocr-langs-checked").textContent = st.checked
    ? t("ocrLangsLastChecked").replace("{t}", fmtCopyTime(st.checked))
    : t("ocrLangsNeverChecked");
}
export function langRow(kind, cap) {
  const st = LANG_DIALOG[kind];
  const row = document.createElement("div");
  row.className = "clip-row ocr-lang-row lang-row";
  const main = document.createElement("div");
  main.className = "lang-row-main";
  const name = document.createElement("div");
  name.className = "lang-row-name";
  name.textContent = cap.label;
  const sub = document.createElement("div");
  sub.className = "lang-row-sub";
  sub.textContent = `${cap.tag} · ${cap.version || EMPTY_VALUE}`;
  main.append(name, sub);
  const installed = cap.state === "Installed";
  const size = installed ? cap.install_size : cap.download_size;
  const sizeEl = document.createElement("div");
  sizeEl.className = "lang-row-size";
  // Windows does not always report a size; never guess one, show the dash.
  sizeEl.textContent = size == null ? EMPTY_VALUE : fmtBytes(size, LANG);
  const actions = document.createElement("div");
  actions.className = "clip-actions";
  row.append(main, sizeEl);
  // A missing pack shows no status text: its download button takes that right-hand slot.
  if (installed) {
    const chip = document.createElement("span");
    chip.className = "lang-row-chip installed";
    chip.textContent = t("ocrLangsInstalled");
    row.appendChild(chip);
  }
  row.appendChild(actions);
  if (installed) {
    const check = document.createElement("span");
    check.className = "ocr-lang-check";
    check.textContent = "✓";
    check.title = t("ocrLangsInstalled");
    actions.appendChild(check);
    return row;
  }
  const note = st.installErrors[cap.name];
  if (note) {
    const hint = document.createElement("span");
    hint.className = "ocr-lang-note";
    // "no-rights" is the account-can-never-elevate case with its own text below; any other string
    // is the backend's reason (a real install failure); `true` is the calm "you declined the
    // rights prompt" case.
    hint.textContent =
      note === "no-rights" ? `${t("capNeedsAdmin")} ${t("capNeedsAdminWhat")}` : typeof note === "string" ? note : t("ocrElevateCancelled");
    actions.appendChild(hint);
  }
  if (note === "no-rights") return row; // a retry can never succeed here -- no download button
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "ghost-btn";
  const busy = st.installing.has(cap.name) || !!st.installTimers[cap.name] || !!st.installPending[cap.name];
  btn.disabled = busy;
  // The size sits inside the button label on purpose, so nobody starts a download blind.
  btn.textContent = busy
    ? t("ocrLangsInstalling")
    : t("ocrLangsDownloadBtn").replace("{size}", () => cap.download_size == null ? EMPTY_VALUE : fmtBytes(cap.download_size, LANG));
  btn.addEventListener("click", () => startLangInstall(kind, cap));
  actions.appendChild(btn);
  return row;
}
// Every path that can lead to an elevated install goes through here first: explain the
// language, its size and that Windows will ask for admin rights once, before that prompt
// appears.
export async function startLangInstall(kind, cap) {
  const st = LANG_DIALOG[kind];
  const size = cap.download_size == null ? EMPTY_VALUE : fmtBytes(cap.download_size, LANG);
  const ok = await confirmDialog({
    title: t("ocrElevateTitle"),
    message: t("ocrElevateInfo").replace("{lang}", () => cap.label).replace("{size}", () => size),
    confirmLabel: t("ocrElevateInstall"),
    danger: false,
  });
  if (!ok) return;
  delete st.installErrors[cap.name];
  // Marks the row busy for the whole gap, including the elevated install() call (which blocks
  // until the user answers the UAC prompt). Set synchronously before any await, so a second
  // click on the still-enabled button cannot start a second concurrent elevated install.
  st.installPending[cap.name] = true;
  renderLangsBody(kind);
  try {
    await invoke(LANG_CMDS[kind].install, { name: cap.name });
  } catch (e) {
    delete st.installPending[cap.name];
    // A declined UAC prompt is not an error: a calm inline note on the row, the row stays "not
    // installed". An account that cannot elevate gets its own note and no download button.
    const err = String(e);
    if (err === "ocr-elevate-no-rights") st.installErrors[cap.name] = "no-rights";
    else if (err === "ocr-elevate-cancelled") st.installErrors[cap.name] = true;
    else errToast(e);
    // Every branch above deleted installPending; the row rendered disabled ("Installing...")
    // before the await must be repainted whichever branch ran, or the button stays disabled until
    // the dialog is reopened.
    renderLangsBody(kind);
    return;
  }
  delete st.installPending[cap.name];
  // Arm the poller (marks the row busy) before repainting, or the render sees an empty
  // installTimers[cap.name] and shows an enabled Download button, and a second click starts a
  // second UAC-elevated install.
  pollLangInstall(kind, cap.name);
  renderLangsBody(kind);
}
// *_install_language() resolves once the elevated process has launched, not finished; poll
// the result file ourselves, a few seconds apart, until it stops being null. A result file
// that never becomes readable (corrupt, or wiped under the install) would look like "still
// running" forever, so the polling has a limit: ~10 minutes is generous even for a large
// language pack on a slow connection, so hitting it is always a real stuck state.
export const MAX_LANG_INSTALL_POLLS = 200;
// Clear both caches so a new pack is selectable immediately, no restart.
export async function refreshLangCaches(kind) {
  invoke(LANG_CMDS[kind].languages).then((langs) => {
    if (kind === "speech") assignVoiceLangsCache(langs || []); else assignOcrLangsCache(langs || []);
  }).catch(() => {});
  await loadLangCaps(kind, true); // force -- also drops the backend's own cache
}
export function pollLangInstall(kind, name) {
  const st = LANG_DIALOG[kind];
  if (st.installTimers[name]) return;
  st.installing.add(name);
  const chain = {};
  st.installChain[name] = chain;
  let attempts = 0;
  // setTimeout re-armed after each result, not setInterval: the callback awaits an invoke, and
  // a reply slower than the 3s tick would overlap itself.
  const tick = async () => {
    attempts++;
    let res;
    try { res = await invoke(LANG_CMDS[kind].installResult, { name }); } catch (_) { res = undefined; }
    // The dialog was closed (and maybe reopened with a fresh poller) while that answer was on its
    // way: this chain is stale and must not re-arm itself. A terminal answer is still handled,
    // since the backend already deleted the result and dropped its nonce.
    const stale = st.installChain[name] !== chain;
    if (res == null) {
      if (stale) return;
      if (attempts >= MAX_LANG_INSTALL_POLLS) {
        delete st.installTimers[name];
        delete st.installChain[name];
        st.installing.delete(name);
        st.installErrors[name] = t("ocrInstallResultTimeout");
        // The install may finish later and nobody reads its result then: refresh now, and poll
        // again on the next open.
        st.lateInstall.add(name);
        refreshLangCaches(kind);
        renderLangsBody(kind);
        return;
      }
      st.installTimers[name] = setTimeout(tick, 3000); // still running (or a transient probe failure)
      return;
    }
    // A poller started by a reopen in the meantime has nothing left to wait for.
    clearTimeout(st.installTimers[name]);
    delete st.installTimers[name];
    delete st.installChain[name];
    st.installing.delete(name);
    if (res.ok) {
      await refreshLangCaches(kind);
      return;
    }
    // A real failure (e.g. Windows Home or policy blocked): the reason belongs in the row. The
    // backend's internal keys are translated here; anything else is a raw Windows exception
    // message, shown as Windows worded it.
    st.installErrors[name] = res.error === "install-result-unreadable" ? t("ocrInstallResultUnreadable") : (res.error || true);
    renderLangsBody(kind);
  };
  st.installTimers[name] = setTimeout(tick, 3000);
}
// Thin OCR-flavoured wrapper so the expert-action entry below keeps working.
export function openOcrLangsModal() { if (flag("captureTools")) openLangsModal("ocr"); }
export function openVoiceLangsModal() { openLangsModal("speech"); }

// "ocr-no-language" and "voice-no-language" always have the same fix: open this dialog. Used
// at every call site that would otherwise show them as a bare errToast().
export function ocrErrToast(err) {
  if (String(err) === "ocr-no-language") {
    failToast(t("ocrNoLanguageMsg"), { label: t("ocrLangsManage"), onClick: openOcrLangsModal });
    return;
  }
  errToast(err);
}

// ---- Voice dictation session control ----
export let voiceSessionId = null;
export let voiceToken = 0; // frontend-chosen, sent to voice_start and echoed on every event -- the only identity events are matched on
export let voiceState = "idle"; // idle | arming | listening
export let voiceTargetEl = null;
export let voiceActiveBtn = null;
export let voiceInterim = null; // {start, len} inside voiceTargetEl.value, or null
export let voiceSuppressInput = false; // true while a programmatic .value write is in flight
export let voiceResolvedLang = ""; // BCP-47 tag voice_start actually recognized with, for command post-processing
export let voiceArmCancelled = false; // stopVoice() was called before voice_start's invoke() resolved
export let voiceByHotkey = false; // the running session was started by the global hotkey
// The just-ended session's target, for one late voice-text that WinRT's unordered
// ResultGenerated/Completed handlers let land after voice-stopped: delivered instead of
// dropped, but only within the grace window and only to its own target, never adopted by a
// session started in the meantime. Internal timing, not an expert setting.
export let voicePrev = null; // {token, el, caret, lang, hotkey, endedAt, interim, modalSession} | null
// The editor session (see editorKernel) the live voice session started in. The editor's text field
// is one element reused by every prompt, so a phrase that arrives after the editor closed and
// another prompt opened must not land in it.
let voiceModalSession = 0;
function voiceFieldStale(el, session) {
  return el === modal.text && session !== modalSession;
}
// Forget a pending late phrase for this field (the editor opens another prompt in it).
export function dropLateVoice(el) {
  if (voicePrev && voicePrev.el === el) voicePrev = null;
}
export const VOICE_LATE_GRACE_MS = 3000;

// The two-letter code voice.js's command tables are keyed by, derived from the BCP-47 tag
// voice_start resolved to, not the UI display language (a German UI may have only an English
// speech pack). Falls back to the UI language before a session has resolved one (the hotkey
// path's first partial can race ahead of it).
export function voiceLangCode() {
  return (voiceResolvedLang || LANG).slice(0, 2).toLowerCase();
}
export function voiceButtonsAll() { return [$("voice-btn"), modal.voiceBtn].filter(Boolean); }
export function setVoiceBtnState(activeBtn, cls) {
  for (const b of voiceButtonsAll()) {
    b.classList.remove("is-arming", "is-listening");
    b.setAttribute("aria-pressed", "false");
    b.title = t("voiceBtnTip");
  }
  if (!activeBtn || !cls) return;
  activeBtn.classList.add(cls);
  if (cls === "is-listening") {
    activeBtn.setAttribute("aria-pressed", "true");
    activeBtn.title = t("voiceStopTitle");
  }
}
// The button stays in its "arming" state (so a fast double-click cannot start a second
// session) until the first backend event proves the session is alive.
export function resolveVoiceArming() {
  if (voiceState === "arming") {
    voiceState = "listening";
    setVoiceBtnState(voiceActiveBtn, "is-listening");
  }
}
export function endVoiceUi() {
  if (voiceTargetEl) {
    const held = voiceTargetEl === modal.text && modalState?.covered;
    const partAt = voiceInterim ? voiceInterimAt(held ? held.text : voiceTargetEl.value, voiceInterim) : -1;
    voicePrev = {
      token: voiceToken,
      el: voiceTargetEl,
      caret: (held ? held.caret : voiceTargetEl.selectionEnd) ?? null,
      // The live partial still sitting in the field: the final text of this session replaces it
      // instead of landing next to it.
      interim: partAt >= 0 ? { start: partAt, len: voiceInterim.len, text: voiceInterim.text, joiner: voiceInterim.joiner } : null,
      lang: voiceResolvedLang,
      hotkey: voiceTargetEl === voiceHotkeyBuffer,
      endedAt: Date.now(),
      modalSession: voiceModalSession,
    };
  }
  voiceState = "idle";
  voiceByHotkey = false;
  voiceSessionId = null;
  voiceTargetEl = null;
  voiceInterim = null;
  voiceResolvedLang = "";
  resetVoiceDot();
  hideVoiceLoad();
  setVoiceBtnState(null, null);
  voiceActiveBtn = null;
}
export async function startVoice(target, btn) {
  if (voiceState !== "idle" || !target) return;
  voiceState = "arming";
  voiceTargetEl = target;
  voiceModalSession = modalSession;
  voiceActiveBtn = btn;
  voiceInterim = null;
  resetVoiceDot();
  voiceArmCancelled = false;
  voiceToken = (voiceToken % 1e9) + 1;
  setVoiceBtnState(btn, "is-arming");
  const myToken = voiceToken;
  let res;
  try {
    res = await invoke("voice_start", {
      lang: txt("voiceLang") || "auto",
      autoStopSec: flag("voiceAutoStop") ? Math.round(val("voiceAutoStopSec")) : 0,
      maxSec: Math.round(val("voiceMaxMin")) * 60,
      interim: flag("voiceInterim"),
      token: voiceToken,
    });
  } catch (e) {
    endVoiceUi();
    routeVoiceError(e);
    return;
  }
  recordToolUsage("dictation");
  const { id, lang } = res;
  // A cancel during this call (voice_start's spawn_blocking round trip is not instant) must
  // stop the session it just learned the id of; stopVoice() itself had nothing to send.
  if (voiceArmCancelled) {
    voiceArmCancelled = false;
    invoke("voice_stop", { id }).catch(() => {});
    // Reset the UI only if no backend event has already adopted this session (see
    // voiceEventIsMine); if one has, its own listener owns the reset.
    if (voiceSessionId === null && voiceState === "arming") endVoiceUi();
    return;
  }
  // A session that ended (or was replaced) before this reply was processed has nothing to
  // adopt: a dead id stored while idle would never be overwritten, and the next stop would go
  // to it.
  if (voiceState === "idle" || myToken !== voiceToken) return;
  if (voiceSessionId === null) voiceSessionId = id;
  voiceResolvedLang = lang || voiceResolvedLang;
}
export async function stopVoice() {
  if (voiceState !== "idle" && voiceSessionId === null) {
    // Nothing to send yet: voice_start has not resolved with an id (a first partial may already
    // have flipped the state to listening). Mark the cancel and let startVoice() finish the job
    // when it does.
    voiceArmCancelled = true;
    return;
  }
  if (!voiceSessionId) return;
  try { await invoke("voice_stop", { id: voiceSessionId }); } catch (_) {}
  // The UI resets from the voice-stopped event the backend always sends back, not here, so the
  // button never claims "off" before the session (and its mic) has finished.
}
// Resolves once the running session has ended and its last phrase is in place: true, or false
// after limitMs. The local engine hands that phrase over before voice-stopped; the Windows
// recognizer may send it just after, so it gets a short moment more.
export async function voiceFinished(limitMs) {
  const until = Date.now() + limitMs;
  const token = voiceToken;
  const tick = () => new Promise((r) => setTimeout(r, 50));
  while (voiceState !== "idle" && voiceToken === token) {
    if (Date.now() >= until) return false;
    await tick();
  }
  if (txt("voiceEngine") !== "whisper") {
    const late = Date.now() + 500;
    while (voicePrev?.token === token && Date.now() < late) await tick();
  }
  return true;
}
// True if a token-tagged backend event belongs to the session currently starting or running.
// voiceToken is chosen by the frontend and sent to voice_start, so it is known before any
// event can arrive (unlike the backend-assigned id). The two WinRT handlers (ResultGenerated,
// Completed) are not ordered against each other, so a session that reported voice-stopped can
// still deliver one more voice-text; its token no longer matches here and it falls to
// deliverLateVoiceText instead of being misattributed to a session now starting.
export function voiceEventIsMine(payload) {
  return voiceState !== "idle" && !!payload && payload.token === voiceToken;
}
// A late voice-text for the session endVoiceUi just closed out (see voicePrev): delivered to
// its own target within VOICE_LATE_GRACE_MS instead of dropped, and never touching
// voiceState/voiceSessionId/the buttons, since no live session is left.
export function deliverLateVoiceText(payload) {
  const prev = voicePrev;
  if (!prev || !payload || payload.token !== prev.token) return;
  if (Date.now() - prev.endedAt >= VOICE_LATE_GRACE_MS) return;
  voicePrev = null;
  const text = payload.text || "";
  if (!text) return;
  const processed = applyVoiceCommands(text, {
    punct: flag("voicePunct"),
    autoCaps: flag("voiceAutoCaps"),
    lang: (prev.lang || LANG).slice(0, 2).toLowerCase(),
    engine: txt("voiceEngine"),
  });
  if (prev.hotkey) {
    // The buffer was held back because it still carried the live partial of this phrase: the
    // final text takes the partial's place and goes out once.
    const held = voiceHotkeyHold;
    const part = prev.interim;
    if (held && part && held.text.substr(part.start, part.len) === part.text) {
      clearTimeout(held.timer);
      voiceHotkeyHold = null;
      const lead = part.joiner && held.text.slice(part.start - 1, part.start) === part.joiner ? 1 : 0;
      const head = held.text.slice(0, part.start - lead);
      const add = (lead ? voiceJoiner(head, processed) : "") + processed;
      deliverVoiceHotkeyText(head + add + held.text.slice(part.start + part.len));
      return;
    }
    // The clipboard holds one text: the late sentence goes out behind what the session already
    // sent, not over it. Paste and the input field append by themselves.
    const before = (txt("voiceHotkeyTarget") || "clipboard") === "clipboard" ? prev.sent || "" : "";
    if (before && held) {
      clearTimeout(held.timer);
      voiceHotkeyHold = null;
    } else flushVoiceHotkeyHold();
    deliverVoiceHotkeyText(before + voiceJoiner(before, processed) + processed);
    return;
  }
  const el = prev.el;
  if (!el || voiceFieldStale(el, prev.modalSession)) return;
  const held = el === modal.text && modalState?.covered;
  if (held) { holdCoveredVoice(held, prev.interim, processed); return; }
  if (!voiceFieldTakes(el)) return;
  const before = el.value;
  const part = prev.interim;
  if (part && el.value.substr(part.start, part.len) === part.text) {
    // Still exactly the partial the session left behind: swap it for the final text.
    const lead = part.joiner && el.value.slice(part.start - 1, part.start) === part.joiner ? 1 : 0;
    const head = el.value.slice(0, part.start - lead);
    const add = (lead ? voiceJoiner(head, processed) : "") + processed;
    el.value = head + add + el.value.slice(part.start + part.len);
    el.selectionStart = el.selectionEnd = head.length + add.length;
    el.dispatchEvent(new Event("input", { bubbles: true }));
  } else {
    const atEnd = txt("voiceInsert") === "end";
    const at = atEnd ? el.value.length : (prev.caret ?? el.value.length);
    insertLateVoiceText(el, processed, at);
  }
  carryVoiceIntoRotation(el, before, processed);
}
// Rotation switched on during a dictation hides the editor field while its last phrase is still
// on the way: the field keeps taking it and hands it on to entry 1.
function voiceFieldTakes(el) {
  return !el.classList.contains("hidden") || (el === modal.text && rotationUiOn());
}
function carryVoiceIntoRotation(el, before, text) {
  if (el !== modal.text || !rotationUiOn()) return;
  const entries = modalState.rotateEntries;
  entries[0] = entries[0] === before ? el.value : entries[0] + voiceJoiner(entries[0], text) + text; // edited meanwhile: append
  renderRotateEntries();
  renderRotateAutoBtn();
}
export function wireVoiceButton(btn, targetFn) {
  if (!btn) return;
  btn.addEventListener("click", () => {
    if (voiceState !== "idle") { stopVoice(); return; }
    startVoice(targetFn(), btn);
  });
  btn.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    if (voiceState !== "idle") return;
    // A second right-click on the same button closes the menu again, also one still on its way.
    if (voicePopAnchor === btn) closeVoicePop(); else openVoicePop(btn);
  });
}

// ---- Quick voice settings (right-click on a mic button) ----
// A second view of the existing voice settings (same rows, same storage as the expert menu).
export const voicePop = document.createElement("div");
let voicePopAnchor = null; // the button the menu belongs to; null while it is closed
// The editor lies above the settings page, so it is left first, unsaved text asked about.
async function openVoiceSettings() {
  closeVoicePop();
  if (!modal.root.classList.contains("hidden")) {
    if (!(await confirmDiscardIfDirty())) return;
    if (modalState) closeModal(); // saving from the question has closed it already
  }
  jumpToExpertSetting("voiceEngine", "dropdowns");
}
export function closeVoicePop() {
  voicePopAnchor = null;
  voicePop.classList.add("hidden");
  // A fold still running ends now: inside a closed menu a row is simply set.
  for (const { el, open } of voicePopParts()) unroll(el, open);
}
// What a setting shows and hides in the quick menu, each part with what holds now.
function voicePopParts() {
  const whisper = txt("voiceEngine") === "whisper";
  return [
    ['[data-setting-row="voiceMic"]', whisper],
    [".voice-pop-models", whisper],
    ['[data-setting-row="whisperGpu"]', whisper],
    ['[data-setting-row="voiceAutoStopSec"]', flag("voiceAutoStop")],
  ].map(([part, open]) => ({ el: voicePop.querySelector(part), open })).filter(({ el }) => el);
}
// Folds the parts that no longer match their setting.
function foldVoicePop() {
  const stale = voicePopParts().filter(({ el, open }) => el.classList.contains("hidden") === open);
  if (!stale.length) return;
  unrollAll(stale);
  refitPopover(voicePop);
}
// Fills the menu with its rows. The rows' reset buttons redraw the menu itself (not the expert
// menu), so the control shows the default and the button hides at once.
function fillVoicePop() {
  voicePop.innerHTML = "";
  const title = document.createElement("div");
  title.className = "voice-pop-title";
  title.textContent = t("voicePopTitle");
  // The local engine's own controls: the model manager button right of the engine choice and the
  // microphone row below it (both only while the local engine is picked, as in the expert menu).
  const models = document.createElement("button");
  models.type = "button";
  models.className = "ghost-btn voice-pop-models";
  models.textContent = t("whisperModelsShort");
  models.title = t("whisperModels");
  models.addEventListener("click", () => { closeVoicePop(); openWhisperModels(); });
  const engineRow = dropdownRow("voiceEngine", rebuildVoicePop);
  const engineSelect = engineRow.querySelector("select");
  const engineLine = document.createElement("div");
  engineLine.className = "voice-pop-engine-line";
  engineSelect.replaceWith(engineLine);
  engineLine.append(engineSelect, models);
  // Gear in the corner: closes the quick menu and opens the full expert menu on the voice settings.
  const gear = document.createElement("button");
  gear.type = "button";
  gear.className = "icon-btn voice-pop-gear";
  gear.title = t("voicePopAllSettings");
  gear.setAttribute("aria-label", t("voicePopAllSettings"));
  gear.innerHTML = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path fill="currentColor" d="M19.14 12.94a7.49 7.49 0 0 0 0-1.88l2.03-1.58a.5.5 0 0 0 .12-.64l-1.92-3.32a.5.5 0 0 0-.6-.22l-2.39.96a7.3 7.3 0 0 0-1.62-.94l-.36-2.54a.5.5 0 0 0-.5-.42h-3.84a.5.5 0 0 0-.5.42l-.36 2.54c-.59.24-1.13.56-1.62.94l-2.39-.96a.5.5 0 0 0-.6.22L2.6 8.84a.5.5 0 0 0 .12.64l2.03 1.58a7.49 7.49 0 0 0 0 1.88l-2.03 1.58a.5.5 0 0 0-.12.64l1.92 3.32c.14.24.42.32.66.22l2.39-.96c.49.38 1.03.7 1.62.94l.36 2.54c.04.24.25.42.5.42h3.84c.25 0 .46-.18.5-.42l.36-2.54c.59-.24 1.13-.56 1.62-.94l2.39.96c.24.1.52.02.66-.22l1.92-3.32a.5.5 0 0 0-.12-.64l-2.03-1.58ZM12 15.5A3.5 3.5 0 1 1 12 8.5a3.5 3.5 0 0 1 0 7Z"/></svg>';
  gear.addEventListener("click", openVoiceSettings);
  const head = document.createElement("div");
  head.className = "voice-pop-head";
  head.append(title, gear);
  voicePop.append(
    head,
    engineRow, dropdownRow("voiceMic", rebuildVoicePop),
    flagRow("whisperGpu", rebuildVoicePop),
    flagRow("voiceAutoStop", rebuildVoicePop), valueRow("voiceAutoStopSec", rebuildVoicePop),
    flagRow("voicePunct", rebuildVoicePop),
  );
  for (const { el, open } of voicePopParts()) el.classList.toggle("hidden", !open);
}
// Redraws the rows in place after a reset: same anchor, same position, scroll kept, and the
// focus goes back to the control of the row it was in.
function rebuildVoicePop() {
  if (voicePop.classList.contains("hidden")) return;
  const active = voicePop.contains(document.activeElement) ? document.activeElement : null;
  const key = active?.closest("[data-setting-row]")?.dataset.settingRow;
  const scroll = voicePop.scrollTop;
  const shown = voicePopParts().map(({ el }) => getComputedStyle(el).display !== "none");
  fillVoicePop();
  // A part that comes or goes with this redraw still folds: the new one starts as the old one stood.
  const parts = voicePopParts();
  parts.forEach(({ el }, i) => el.classList.toggle("hidden", !shown[i]));
  unrollAll(parts);
  refitPopover(voicePop);
  voicePop.scrollTop = scroll;
  if (key) {
    const row = [...voicePop.querySelectorAll("[data-setting-row]")].find((r) => r.dataset.settingRow === key);
    row?.querySelector("select, input")?.focus({ preventScroll: true });
  }
}
function openVoicePop(anchorEl) {
  if (!flag("voice")) return;
  voicePopAnchor = anchorEl;
  // The popover's dropdowns need the device and language lists: open it once they are in.
  if (!voiceInfoReady) {
    ensureVoiceInfo().then(() => { if (voicePopAnchor === anchorEl) openVoicePop(anchorEl); });
    return;
  }
  fillVoicePop();
  placePopover(voicePop, anchorEl.getBoundingClientRect());
  voicePop.querySelector("select")?.focus({ preventScroll: true });
  refreshVoicePopMics();
}
// A microphone plugged in since the last time shows up in the open menu; an open list is left alone.
async function refreshVoicePopMics() {
  if (!(await refreshMics()) || document.querySelector(".select-pop:not(.hidden)")) return;
  rebuildVoicePop();
}
export async function openVoiceOnlineConsent() {
  const ok = await confirmDialog({
    title: t("voiceOnlineTitle"),
    message: t("voiceOnlineInfo"),
    confirmLabel: t("voiceOnlineAllow"),
    danger: false,
  });
  if (!ok) return;
  try { await invoke("voice_enable_online_speech"); } catch (e) { errToast(e); return; }
  settings.ui_flags = { ...(settings.ui_flags || {}), voiceOnlineOk: true };
  applyFlags();
}
// `err` is a rejected voice_start (a code string) or the whole voice-error payload
// ({ code, mic }), which the nothing-heard message needs for the device name.
export function routeVoiceError(err) {
  const payload = err && typeof err === "object" ? err : {};
  const code = String(err && typeof err === "object" ? payload.code : err);
  // The user stopped the session while it was still starting: nothing went wrong, nothing to say.
  if (code === "cancelled") return;
  // No error toast: the fix is always the same, so the first click just opens the dialog that
  // offers it (the OCR button does the same).
  if (code === "voice-no-language") { openVoiceLangsModal(); return; }
  // voice-privacy-off is the same missing consent voice-online-required guards against (a
  // Windows registry value), so the same dialog fixes it.
  if (code === "voice-online-required" || code === "voice-privacy-off") { openVoiceOnlineConsent(); return; }
  if (code === "voice-denied") {
    failToast(t("voiceDeniedMsg"), { label: t("voiceOpenPrivacy"), onClick: () => invoke("open_privacy_mic").catch(() => {}) });
    return;
  }
  if (code === "voice-nothing-heard") {
    // The one failure with a likely cure outside the app: name the device Windows records from
    // and offer its sound settings. Without any default microphone the message is the
    // microphone-unavailable one.
    const msg = payload.mic ? t("voiceErrNothingHeard").replace("{mic}", () => payload.mic) : t("voiceErrMic");
    failToast(msg, { label: t("voiceOpenSoundSettings"), onClick: () => invoke("open_sound_settings").catch((e) => errToast(e)) });
    return;
  }
  // A model too big for this PC's memory: the same text the manager shows, with the GB it needs.
  // The code carries the GB the loaded model needs ("voice-whisper-ram:6"): a fallback model may
  // have been the one that failed, so the chosen model's catalog entry is only the last resort.
  const ram = /^voice-whisper-ram(?::(\d+))?$/.exec(code);
  if (ram) {
    const need = Number(ram[1]) || whisperCatalogCache?.models.find((m) => m.id === settings.ui_texts?.whisperModel)?.min_ram_gb;
    failToast(need ? lowRamText(need) : t("voiceWhisperLoad"), { label: t("whisperModelsTitle"), onClick: () => openWhisperModels() });
    return;
  }
  const key = {
    "voice-busy": "voiceErrBusy",
    "voice-failed": "voiceErrFailed",
    "voice-whisper-no-model": "voiceWhisperNoModel",
    "voice-whisper-cpu": "voiceWhisperCpu",
    "voice-whisper-load": "voiceWhisperLoad",
    "voice-whisper-damaged": "voiceWhisperDamaged",
    "voice-whisper-custom-missing": "voiceWhisperCustomMissing",
    "voice-network": "voiceErrNetwork",
    "voice-mic": "voiceErrMic",
    "voice-audio": "voiceErrAudio",
    "voice-no-topic": "voiceErrNoTopic",
  }[code];
  // The first use of the local engine has no model yet: the models window opens at once, with
  // the recommendation for this PC marked, instead of a notice that only points to it.
  if (code === "voice-whisper-no-model") { openWhisperModels(); return; }
  // Other model trouble is fixed in the same window, so its messages open it.
  const modelFix = ["voice-whisper-load", "voice-whisper-damaged", "voice-whisper-custom-missing"].includes(code);
  if (key && modelFix) failToast(t(key), { label: t("whisperModelsTitle"), onClick: () => openWhisperModels() });
  else if (key) failToast(t(key)); else errToast(code);
}
// Joins a new recognized chunk onto the target: one space, except right after a newline or an
// opening bracket, and never a second space next to one already there.
export function voiceJoiner(before, text = "") {
  if (!before || /\s$/.test(before)) return "";
  // The new text joins by itself: a line break, a closing mark, a hyphen or a slash in front.
  if (/^[\n\t]/.test(text) || /^[.,;:!?)%\]\u007D…](?![\p{L}\p{N}])/u.test(text) || /^[。、！？：；，．）」』】》”»]/.test(text)) return "";
  if (/^\/|^-$|^-(?![\s\p{N}])/u.test(text)) return "";
  // A plain quotation mark closes when an open one stands before it.
  const quoteOpen = (before.split('"').length - 1) % 2 === 1;
  if (quoteOpen && (text.startsWith('"') || before.endsWith('"'))) return "";
  // An opening mark, or a hyphen or slash stuck to its word, takes what follows.
  if (/[(\[\u007B¿¡„«（「『【《]$/.test(before) || /(^|\S)[-\/]$/.test(before)) return "";
  // Chinese and Japanese are written without blanks.
  const cjk = "[\\p{Script=Han}\\p{Script=Hiragana}\\p{Script=Katakana}ー々。、！？：；，．（）「」『』]";
  if (new RegExp(cjk + "\"?[.,;:!?]?$", "u").test(before) && new RegExp("^(?:[(\"]|" + cjk + ")", "u").test(text)) return "";
  return " ";
}
// Where the live partial sits in `value` now: at its own start when the user changed nothing in
// front of it, else as far from the end as it was (the user typed before it); -1 when its text is
// no longer there as it was written (the user edited the partial itself).
export function voiceInterimAt(value, part) {
  if (value.substr(part.start, part.len) === part.text) return part.start;
  const shifted = value.length - part.after - part.len;
  if (shifted >= 0 && value.substr(shifted, part.len) === part.text) return shifted;
  return -1;
}
// A phrase that arrives while a lock covers the editor (ui/editorLock.js) goes into the text held
// there, in place of its live partial, and shows up after unlocking.
export function holdCoveredVoice(held, part, text) {
  const partAt = part ? voiceInterimAt(held.text, part) : -1;
  if (!text && partAt < 0) return;
  // The blank put in front of the partial is chosen again for the text that replaces it.
  const lead = partAt >= 0 && part.joiner && held.text.slice(partAt - 1, partAt) === part.joiner ? 1 : 0;
  const start = partAt >= 0 ? partAt - lead : txt("voiceInsert") === "end" ? held.text.length : (held.caret ?? held.text.length);
  const add = (partAt >= 0 && !lead ? "" : text && voiceJoiner(held.text.slice(0, start), text)) + text;
  const before = held.text;
  held.text = before.slice(0, start) + add + before.slice(start + (partAt >= 0 ? part.len + lead : 0));
  held.caret = start + add.length;
  // A rotating prompt: entry 1 is what the field shows.
  if (held.entries?.length) held.entries[0] = held.entries[0] === before ? held.text : held.entries[0] + voiceJoiner(held.entries[0], text) + text;
}
// interim: true for a live voice-partial update (replaced by the next update or the final
// result), false for the committed voice-text. The marker (voiceInterim) makes a partial
// replaceable in place instead of piling up duplicate text; it is tracked per target element.
// Once the user types or moves the cursor (see voiceWatchDiscard) the cursor is theirs: the
// partial is still replaced, but only while its text is unchanged, and the cursor stays where
// the user put it. A partial the user edited stays as plain text.
export function insertVoiceText(text, interim) {
  const el = voiceTargetEl;
  if (!el || voiceFieldStale(el, voiceModalSession)) return; // its field disappeared mid-session
  const held = el === modal.text && modalState?.covered;
  if (held) {
    // Only a finished phrase is kept: a live partial would have nowhere to show.
    if (!interim) { holdCoveredVoice(held, voiceInterim, text); voiceInterim = null; }
    return;
  }
  if (!voiceFieldTakes(el)) return;
  const value = el.value;
  const part = voiceInterim;
  const partAt = part ? voiceInterimAt(value, part) : -1;
  const userActed = !!part && part.userActed;
  let start, replaceLen;
  if (partAt >= 0) {
    // The blank put in front of the partial is chosen again for the text that replaces it.
    const lead = part.joiner && value.slice(partAt - 1, partAt) === part.joiner ? 1 : 0;
    start = partAt - lead;
    replaceLen = part.len + lead;
  } else {
    const atEnd = txt("voiceInsert") === "end";
    start = atEnd ? value.length : (el.selectionStart ?? value.length);
    replaceLen = 0;
  }
  const joiner = (partAt >= 0 && start === partAt) || !text ? "" : voiceJoiner(value.slice(0, start), text);
  const newValue = value.slice(0, start) + joiner + text + value.slice(start + replaceLen);
  const newStart = start + joiner.length;
  // The user's cursor moves with the text around it: behind the replaced span it shifts by the
  // change in length, inside it it goes to the span's new end.
  const shift = (pos) => (pos >= start + replaceLen ? pos + newValue.length - value.length : pos > start ? newStart + text.length : pos);
  const keepCaret = partAt >= 0 && userActed;
  const selStart = el.selectionStart ?? value.length;
  const selEnd = el.selectionEnd ?? value.length;
  voiceSuppressInput = true;
  el.value = newValue;
  if (keepCaret) {
    el.selectionStart = shift(selStart);
    el.selectionEnd = shift(selEnd);
  } else {
    el.selectionStart = el.selectionEnd = newStart + text.length;
  }
  el.dispatchEvent(new Event("input", { bubbles: true }));
  voiceSuppressInput = false;
  // An empty partial ends its phrase with nothing to show: no span is left to replace.
  voiceInterim = interim && text
    ? { start: newStart, len: text.length, text, joiner, after: newValue.length - newStart - text.length, userActed: keepCaret }
    : null;
  carryVoiceIntoRotation(el, value, text);
}
// Sibling of insertVoiceText for deliverLateVoiceText's one-shot delivery; it does not touch
// voiceInterim/voiceSuppressInput, since no live session is left to track.
export function insertLateVoiceText(el, text, at) {
  const value = el.value;
  const joiner = voiceJoiner(value.slice(0, at), text);
  el.value = value.slice(0, at) + joiner + text + value.slice(at);
  el.selectionStart = el.selectionEnd = at + joiner.length + text.length;
  el.dispatchEvent(new Event("input", { bubbles: true }));
}
// The cursor is the recognizer's until the user visibly acts on the field; from then on a later
// result keeps the cursor where the user put it. The live partial itself is still replaced by
// its phrase's next result while its text is unchanged: left as plain text, it would stand next
// to that result and the phrase would appear twice.
export function voiceWatchDiscard(el) {
  if (!el) return;
  const discard = () => {
    if (!voiceInterim || voiceTargetEl !== el) return;
    if (voiceInterimAt(el.value, voiceInterim) < 0) voiceInterim = null; // the user edited the partial: it is theirs now
    else voiceInterim.userActed = true;
  };
  el.addEventListener("input", () => { if (!voiceSuppressInput) discard(); });
  el.addEventListener("click", discard);
  el.addEventListener("keydown", (e) => {
    if (["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown"].includes(e.key)) discard();
  });
}
// ---- The working dots: where the recognized text will land ----
// From the moment a phrase is handed over to be recognized until its text arrives, a small grey
// ".", "..", "..." in the field's own font, as if typed there, marks the spot. Nothing else
// shows there while the engine works (the live preview is optional and only covers a phrase
// still being spoken).
let voiceDotEl = null;
let voiceDotWaiting = 0; // phrases handed over whose text (or empty result) has not come yet
const MIRROR_PROPS = [
  "fontFamily", "fontSize", "fontWeight", "fontStyle", "fontVariant", "letterSpacing", "wordSpacing",
  "textTransform", "textIndent", "tabSize", "lineHeight", "direction", "wordBreak",
  "paddingTop", "paddingRight", "paddingBottom", "paddingLeft",
];
// The position of the gap before character `index` of a textarea or input, relative to the top
// left of its padding box with the scroll offset not yet taken off: the text up to the gap is
// laid out in a hidden copy with the same font, padding, width and wrapping, followed by a marker.
export function caretPoint(el, index) {
  const cs = getComputedStyle(el);
  const mirror = document.createElement("div");
  const st = mirror.style;
  for (const p of MIRROR_PROPS) st[p] = cs[p];
  const pad = parseFloat(cs.paddingLeft) + parseFloat(cs.paddingRight);
  st.boxSizing = "content-box";
  st.width = Math.max(0, el.clientWidth - pad) + "px";
  st.position = "absolute";
  st.visibility = "hidden";
  st.left = "-9999px";
  st.top = "0";
  st.border = "0";
  st.whiteSpace = el.tagName === "TEXTAREA" ? "pre-wrap" : "pre";
  st.overflowWrap = "break-word";
  mirror.textContent = el.value.slice(0, index);
  const mark = document.createElement("span");
  mark.textContent = "\u200b";
  mirror.appendChild(mark);
  document.body.appendChild(mirror);
  // A zero-height inline box sits on the line's baseline, so its offsetTop is the baseline.
  const base = document.createElement("span");
  base.style.cssText = "display:inline-block;width:0;height:0";
  mirror.appendChild(base);
  const point = { x: mark.offsetLeft, y: mark.offsetTop, h: mark.offsetHeight, base: base.offsetTop };
  mirror.remove();
  return point;
}
// Where the next recognized text goes in `el`: at the cursor or at the end, as insertVoiceText does.
function voiceLandingIndex(el) {
  return txt("voiceInsert") === "end" ? el.value.length : (el.selectionStart ?? el.value.length);
}
// A desktop grab (screenshot, colour picker, recording picker) is under way while the app window stays
// on screen: the dots must not be in the picture. The backend says when it starts and ends; the
// time limit keeps a lost end message from silencing the dots for good.
const GRAB_MAX_MS = 3000;
let voiceDotGrabUntil = 0;
const voiceDotGrabbing = () => Date.now() < voiceDotGrabUntil;
export function setVoiceDotGrab(on) {
  voiceDotGrabUntil = on ? Date.now() + GRAB_MAX_MS : 0;
  if (on) hideVoiceDot();
  else if (voiceDotWaiting > 0 && !voiceInterim) placeVoiceDot();
  placeVoiceLoad();
}
// The field whose placeholder the dots currently cover, so it can be given back on every way out.
let voiceDotField = null;
export function hideVoiceDot() {
  if (voiceDotEl) voiceDotEl.remove();
  voiceDotEl = null;
  if (voiceDotField) voiceDotField.classList.remove("voice-dots-field");
  voiceDotField = null;
}
// Puts the dots (making them if needed) exactly where the next typed character would appear:
// same left edge and same baseline as the text, in the field's font a little smaller. They are
// clamped inside the field at its right edge. Hides them when the field cannot show them: no
// visible field (the hotkey buffer), or the spot scrolled out of it.
export function placeVoiceDot() {
  const el = voiceTargetEl;
  if (voiceDotGrabbing() || !el || !el.isConnected || el.closest(".hidden") || !el.getClientRects().length) { hideVoiceDot(); return; }
  const box = el.getBoundingClientRect();
  const pt = caretPoint(el, voiceLandingIndex(el));
  const x = box.left + el.clientLeft + pt.x - el.scrollLeft;
  const y = box.top + el.clientTop + pt.y - el.scrollTop;
  if (y < box.top || y + pt.h > box.bottom) { hideVoiceDot(); return; }
  if (!voiceDotEl) {
    voiceDotEl = document.createElement("div");
    voiceDotEl.className = "voice-dot";
    voiceDotEl.setAttribute("aria-hidden", "true");
    // The widest state, invisible, so the clamp at the right edge does not jump with the cycle.
    const size = document.createElement("span");
    size.className = "voice-dot-size";
    size.textContent = "...";
    const base = document.createElement("span");
    base.className = "voice-dot-base";
    voiceDotEl.append(size, base);
    document.body.appendChild(voiceDotEl);
  }
  if (voiceDotField !== el) {
    if (voiceDotField) voiceDotField.classList.remove("voice-dots-field");
    voiceDotField = el;
    el.classList.add("voice-dots-field");
  }
  const cs = getComputedStyle(el);
  for (const p of ["fontFamily", "fontWeight", "fontStyle", "letterSpacing"]) voiceDotEl.style[p] = cs[p];
  voiceDotEl.style.fontSize = (parseFloat(cs.fontSize) || 14) * 0.9 + "px";
  const inner = box.left + el.clientLeft;
  const left = Math.max(inner, Math.min(x, inner + el.clientWidth - voiceDotEl.firstChild.offsetWidth));
  voiceDotEl.style.left = left + "px";
  voiceDotEl.style.top = "0px";
  // Shift so the dots' baseline lands on the text baseline of the landing line.
  const own = voiceDotEl.lastChild.getBoundingClientRect().top;
  voiceDotEl.style.top = (box.top + el.clientTop + pt.base - el.scrollTop - own) + "px";
}
// A phrase was handed over to the engine: its text is on its way.
export function voicePhraseHandedOver() {
  voiceDotWaiting++;
  // A shown live preview already marks the spot.
  if (!voiceInterim) placeVoiceDot();
}
// A phrase's result came (text, or an empty result): the dot stays while more are on their way.
export function voicePhraseResolved() {
  if (voiceDotWaiting > 0) voiceDotWaiting--;
  if (voiceDotWaiting > 0 && !voiceInterim) placeVoiceDot();
  else hideVoiceDot();
}
export function resetVoiceDot() {
  voiceDotWaiting = 0;
  hideVoiceDot();
}
// The local engine loads its model when a dictation starts and it is not in memory yet; that can
// take several seconds. A small bar above the field says how far it is, until the first text
// arrives or the load ends. A model already in memory sends no progress, so nothing shows then.
let voiceLoadEl = null;
let voiceLoadPct = null;
const VOICE_LOAD_GAP = 6;
export function hideVoiceLoad() {
  voiceLoadPct = null;
  if (voiceLoadEl) voiceLoadEl.remove();
  voiceLoadEl = null;
}
// Sits right above the field the text will land in (below it when there is no room above).
// Nothing shows for a field that is not on screen (the hotkey buffer) or during a desktop grab.
export function placeVoiceLoad() {
  const el = voiceTargetEl;
  if (voiceLoadPct === null || voiceDotGrabbing() || !el || !el.isConnected || el.closest(".hidden") || !el.getClientRects().length) {
    if (voiceLoadEl) voiceLoadEl.remove();
    voiceLoadEl = null;
    return;
  }
  if (!voiceLoadEl) {
    voiceLoadEl = document.createElement("div");
    voiceLoadEl.className = "voice-load";
    voiceLoadEl.setAttribute("role", "progressbar");
    voiceLoadEl.setAttribute("aria-valuemin", "0");
    voiceLoadEl.setAttribute("aria-valuemax", "100");
    const text = document.createElement("span");
    text.className = "voice-load-text";
    const track = document.createElement("span");
    track.className = "whisper-progress-track";
    const fill = document.createElement("span");
    fill.className = "whisper-progress-fill";
    track.appendChild(fill);
    voiceLoadEl.append(text, track);
    document.body.appendChild(voiceLoadEl);
  }
  const label = t("voiceLoadingModel").replace("{n}", String(voiceLoadPct));
  voiceLoadEl.setAttribute("aria-valuenow", String(voiceLoadPct));
  voiceLoadEl.setAttribute("aria-label", label);
  voiceLoadEl.firstChild.textContent = label;
  setFill(voiceLoadEl.lastChild.firstChild, voiceLoadPct);
  const box = el.getBoundingClientRect();
  voiceLoadEl.style.width = Math.min(box.width, 280) + "px";
  const h = voiceLoadEl.offsetHeight;
  const above = box.top - h - VOICE_LOAD_GAP;
  voiceLoadEl.style.left = Math.max(0, Math.min(box.left, innerWidth - voiceLoadEl.offsetWidth)) + "px";
  voiceLoadEl.style.top = (above >= 0 ? above : box.bottom + VOICE_LOAD_GAP) + "px";
}
// The loading progress of this session (0 to 99, then 100 when the engine is ready).
export function setVoiceLoadPct(pct) {
  if (!Number.isFinite(pct) || pct >= 100) { hideVoiceLoad(); return; }
  voiceLoadPct = Math.max(voiceLoadPct ?? 0, Math.max(0, Math.round(pct)));
  placeVoiceLoad();
}
// The global dictation hotkey has no visible field (the window is never brought forward), so
// it targets this detached textarea. It is never added to the DOM but rides the same
// insertVoiceText/voiceJoiner pipeline as the two visible buttons.
export const voiceHotkeyBuffer = document.createElement("textarea");
// A hotkey session that stopped while its buffer still held a live partial: the final text
// for that phrase can arrive just after voice-stopped, so delivery waits for it (up to
// VOICE_LATE_GRACE_MS) instead of sending the partial and then the final as a second text.
let voiceHotkeyHold = null; // {text, timer} | null
export function flushVoiceHotkeyHold() {
  const held = voiceHotkeyHold;
  if (!held) return;
  voiceHotkeyHold = null;
  clearTimeout(held.timer);
  deliverVoiceHotkeyText(held.text);
}
export function holdVoiceHotkeyText(text) {
  flushVoiceHotkeyHold();
  voiceHotkeyHold = { text, timer: setTimeout(flushVoiceHotkeyHold, VOICE_LATE_GRACE_MS) };
}
export async function deliverVoiceHotkeyText(text) {
  if (!text.trim()) return;
  const target = txt("voiceHotkeyTarget") || "clipboard";
  if (target === "input") {
    inputEl.value = inputEl.value ? `${inputEl.value}\n${text}` : text;
    autoGrow(inputEl);
    // The composer reacts to input events (save button state), so tell it the text changed.
    inputEl.dispatchEvent(new Event("input", { bubbles: true }));
    return;
  }
  // Clipboard and paste both copy first; paste then adds the paste-into-previous-app step a
  // prompt hotkey already uses.
  try { await copyTextChecked(invoke, text); } catch (e) { errToast(e); return; }
  if (target === "paste") await autoPasteNow(null);
  else toast(t("copied"));
}

// Language packs are shared with dictation, so the speech notice also works with capture off.
function langUpdateNotice(due, manageKey, openManage, snoozeCmd, ackCmd, ms) {
  if (!due?.length) return;
  const msg = due.length === 1
    ? t("ocrLangUpdateOne").replace("{lang}", () => due[0].label)
    : t("ocrLangUpdateMany").replace("{n}", String(due.length));
  const later = { label: t("later"), onClick: () => { hideToast(); invoke(snoozeCmd).catch(() => {}); } };
  // Opening the manage dialog and "Later" both answer the notice; a toast that simply times out
  // does not, so the update is announced again on the next start.
  const manage = { label: t(manageKey), onClick: () => { invoke(ackCmd).catch(() => {}); openManage(); } };
  toast(msg, manage, "", [later], ms);
}

export function bindDictation() {
  listen("ocr-lang-update-due", (e) => {
    if (flag("captureTools")) langUpdateNotice(e.payload, "ocrLangsManage", openOcrLangsModal, "ocr_lang_snooze", "ocr_lang_ack", OCR_LANG_NOTICE_MS);
  });
  listen("voice-lang-update-due", (e) => langUpdateNotice(e.payload, "voiceLangsManage", openVoiceLangsModal, "voice_lang_snooze", "voice_lang_ack", VOICE_LANG_NOTICE_MS));
  voicePop.className = "ctx voice-pop hidden";
  voicePop.setAttribute("role", "dialog");
  voicePop.setAttribute("aria-label", t("voicePopTitle"));
  document.body.appendChild(voicePop);
  voicePop.addEventListener("change", (e) => {
    if (e.target.closest('[data-setting-row="voiceAutoStop"]')) foldVoicePop();
  });
  // A refused write turns a switch back: the rows that hang on it follow.
  document.addEventListener("flag-written", (e) => { if (e.detail.key === "voiceAutoStop") foldVoicePop(); });
  navigator.mediaDevices?.addEventListener?.("devicechange", () => {
    if (!voicePop.classList.contains("hidden")) refreshVoicePopMics();
  });
  // Voice dictation: the two buttons (composer, edit dialog) share one wiring helper and one
  // event pipeline (see the section above).
  wireVoiceButton($("voice-btn"), () => inputEl);
  // The Markdown preview hides the text field, and a hidden target takes no text.
  wireVoiceButton(modal.voiceBtn, () => { focusModalText(); return modal.text; });
  voiceWatchDiscard(inputEl);
  voiceWatchDiscard(modal.text);
  listen("voice-partial", (e) => {
    const payload = e.payload || {};
    if (!voiceEventIsMine(payload)) return; // a late partial is ignored, not delivered
    resolveVoiceArming();
    if (payload.text) hideVoiceLoad();
    // An empty partial is a sign of life (the local engine sends one when the microphone
    // opens) or, after a phrase was handed over, that the phrase held no text.
    if (!payload.text && voiceDotWaiting > 0) voicePhraseResolved();
    else if (payload.text) hideVoiceDot();
    // It inserts nothing, not even a joining space, unless it clears a live partial.
    if (!payload.text && !voiceInterim) return;
    insertVoiceText(payload.text || "", true);
  });
  listen("voice-phrase-end", (e) => {
    const payload = e.payload || {};
    if (!voiceEventIsMine(payload)) return;
    voicePhraseHandedOver();
  });
  listen("voice-text", (e) => {
    const payload = e.payload || {};
    if (!voiceEventIsMine(payload)) { deliverLateVoiceText(payload); return; }
    resolveVoiceArming();
    hideVoiceLoad();
    const processed = applyVoiceCommands(payload.text || "", { punct: flag("voicePunct"), autoCaps: flag("voiceAutoCaps"), lang: voiceLangCode(), engine: txt("voiceEngine") });
    insertVoiceText(processed, false);
    voicePhraseResolved();
  });
  listen("voice-loading", (e) => {
    const payload = e.payload || {};
    if (!voiceEventIsMine(payload)) return;
    resolveVoiceArming();
    setVoiceLoadPct(Number(payload.pct));
  });
  listen("capture-grab", (e) => setVoiceDotGrab(!!e.payload));
  // The dot follows its spot when the field scrolls or resizes, or the cursor moves.
  const refreshVoiceDot = () => { if (voiceDotEl) placeVoiceDot(); if (voiceLoadEl) placeVoiceLoad(); };
  window.addEventListener("resize", refreshVoiceDot);
  document.addEventListener("scroll", refreshVoiceDot, true);
  document.addEventListener("keyup", refreshVoiceDot, true);
  document.addEventListener("click", refreshVoiceDot, true);
  // The end of a session, from voice-stopped or from the voice-error that precedes it: resets
  // the UI and hands a hotkey session's text on (an ended-with-error session may already hold some).
  const finishVoiceSession = () => {
    const wasHotkey = voiceTargetEl === voiceHotkeyBuffer;
    const finalText = wasHotkey ? voiceHotkeyBuffer.value : "";
    const hadPartial = wasHotkey && voiceInterim !== null;
    endVoiceUi();
    if (wasHotkey) {
      if (voicePrev) voicePrev.sent = finalText;
      if (hadPartial) holdVoiceHotkeyText(finalText);
      else deliverVoiceHotkeyText(finalText);
    }
  };
  listen("voice-stopped", (e) => {
    const payload = e.payload || {};
    if (!voiceEventIsMine(payload)) return;
    finishVoiceSession();
  });
  listen("voice-error", (e) => {
    const payload = e.payload || {};
    if (!voiceEventIsMine(payload)) return;
    finishVoiceSession();
    routeVoiceError(payload);
  });
  // The global hotkey toggled a session ON (toggling OFF is handled on the Rust side).
  listen("voice-hotkey-toggle", () => {
    if (voiceState !== "idle") return;
    // The flushed hold already carried the old session's partial: its late final must not
    // type the phrase a second time.
    const hadHold = !!voiceHotkeyHold;
    flushVoiceHotkeyHold();
    if (hadHold && voicePrev?.hotkey) voicePrev = null;
    voiceHotkeyBuffer.value = "";
    voiceByHotkey = true;
    startVoice(voiceHotkeyBuffer, null);
  });
  $("ocr-langs-close-x").addEventListener("click", closeLangsModal);
  $("ocr-langs-modal").addEventListener("pointerdown", (e) => { if (e.target === $("ocr-langs-modal")) closeLangsModal(); });
  $("ocr-langs-recheck").addEventListener("click", () => loadLangCaps(langDialogKind, true));
}

export function wireDictation() {
  EXPERT_ACTIONS["ocr-langs-open"] = openOcrLangsModal;
  EXPERT_ACTIONS["voice-langs-open"] = openVoiceLangsModal;
  EXPERT_ACTIONS["whisper-models-open"] = openWhisperModels;
  wireWhisperModels();
}
