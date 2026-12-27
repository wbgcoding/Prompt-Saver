// Expert menu: live backend state, the data folder lock, the banner stack and the folder rows.
import { $, COLORS, demoActive, errText, errToast, flag, ICON_WARN, invoke, LANG, listen, noticeToast, setStatusText, settings, t } from "./core.js";
import { findDevice } from "./deviceMatch.js";
import { confirmDialog, infoDialog } from "./dialog.js";
import { errMessage } from "./errors.js";
import { fmtBytes } from "./floatShared.js";
import { openCaptureManager } from "./captureUi.js";
import { renderExpert } from "./expertMenu.js";
import { applyFlags, EXPERT_PATHS, persistUiText } from "./expertMenuRegistry.js";
import { rowResetBtn, withTip } from "./expertMenuRows.js";

// A `--demo` / `--demo-off` start that was refused leaves the app in the other mode; the page
// asks once on boot and says why. The reason text comes from the shared error map.
export async function showDemoLaunchNotice() {
  const notice = await invoke("take_demo_launch_notice").catch(() => null);
  if (!notice) return;
  const [direction, code] = notice;
  const text = t(direction === "off" ? "demoSwitchOffFailed" : "demoSwitchOnFailed");
  noticeToast(text.replace("{reason}", () => errMessage(code, t)));
}

// The boot ask, plus the live one: a second launch with a demo argument that the running app
// refused reaches this window while it is open.
export function watchDemoLaunchNotice() {
  showDemoLaunchNotice();
  listen("demo-launch-notice", () => showDemoLaunchNotice());
}

// Folder-path options (expert): current path + a Change (folder picker) and,
// where applicable, a reset-to-default button.
export let currentDataDir = "";
export function assignCurrentDataDir(v) { currentDataDir = v; }
export let defaultScreenshotDir = "";
export let defaultSyncDir = "";
export function assignDefaultSyncDir(v) { defaultSyncDir = v; }
export let defaultRecordingDir = "";
export let ocrLangsCache = []; // [{tag, label}], fetched once at startup (init())
export function assignOcrLangsCache(v) { ocrLangsCache = v; }
export let micDevicesCache = []; // [{id, name}], fetched on first use (ensureVoiceInfo)
export function assignMicDevicesCache(v) { micDevicesCache = v; }
export let cameraDevicesCache = []; // [{id, name}], only entries with an id
// Unnamed cameras are numbered; an entry without id could not be chosen and is left out.
function cameraEntries(list) {
  return (Array.isArray(list) ? list : []).filter((d) => d?.id).map((d, i) => ({
    id: d.id, name: d.name || t("cameraDeviceN").replace("{n}", () => String(i + 1)),
  }));
}
function storedCameras() {
  try { return cameraEntries(JSON.parse(settings.ui_texts?.cameraDeviceList || "[]")); }
  catch { return []; }
}
// The camera window has access to the devices, so its list wins and is kept for later starts.
function takeCameraList(list) {
  const cameras = cameraEntries(list);
  if (!cameras.length) return;
  // The chosen camera under a new id is found by its name; one that is not connected stays chosen.
  const texts = settings.ui_texts || {};
  const wanted = texts.cameraDevice || "";
  const known = texts.cameraDeviceName || storedCameras().find((d) => d.id === wanted)?.name || "";
  const match = findDevice(cameras, wanted, known);
  // A match only without the Windows number may be a twin of the chosen one: nothing is stored.
  const found = match && (match.id === wanted || match.name === known) ? match : null;
  if (found && found.id !== wanted) persistUiText("cameraDevice", found.id);
  const name = found?.name || known;
  if (wanted && name && name !== texts.cameraDeviceName) persistUiText("cameraDeviceName", name);
  cameraDevicesCache = cameras;
  const json = JSON.stringify(list.map((d) => ({ id: d.id, name: d.name })));
  if (json !== settings.ui_texts?.cameraDeviceList) persistUiText("cameraDeviceList", json);
  if (!$("settings-expert").classList.contains("hidden")) renderExpert();
}
let captureSettingsPrimed = false;
export function primeCaptureSettings() {
  if (captureSettingsPrimed) return;
  captureSettingsPrimed = true;
  invoke("default_screenshot_dir").then((d) => { defaultScreenshotDir = d || ""; }).catch(() => {});
  function notifyRecordingSweep(count, bytes) {
    if (flag("captureTools") && count > 0) {
      noticeToast(t("recSweepDone").replace("{n}", String(count)).replace("{v}", fmtBytes(bytes, LANG)));
    }
  }
  invoke("take_recording_sweep_notice").then((result) => notifyRecordingSweep(result?.[0], result?.[1])).catch(() => {});
  listen("recording-sweep-done", (e) => notifyRecordingSweep(e.payload?.count, e.payload?.bytes));
  invoke("default_recording_dir").then((d) => { defaultRecordingDir = d || ""; }).catch(() => {});
  invoke("ocr_languages").then((langs) => { assignOcrLangsCache(langs || []); }).catch(() => {});
  // Device enumeration supplies the expert dropdown without opening a camera stream. Without a
  // grant it has no ids, and the list the camera window reported last stays.
  cameraDevicesCache = storedCameras();
  listen("camera-devices", (e) => takeCameraList(e.payload));
  navigator.mediaDevices?.enumerateDevices?.().then((devs) => {
    const own = cameraEntries(devs.filter((d) => d.kind === "videoinput")
      .map((d) => ({ id: d.deviceId, name: d.label })));
    if (own.length) cameraDevicesCache = own;
  }).catch(() => {});
}
// Whether ffmpeg was found (see ffmpeg_status: never probed on app start, only the first time
// a control that needs it renders, i.e. the recQuality/recFormat expert rows).
// null = not checked yet.
export let ffmpegAvailable = null; // null = unknown/unchecked, true/false = confirmed present/absent
export let ffmpegChecking = false; // separate in-flight guard -- a slow probe must not render as "confirmed missing"
export function ensureFfmpegStatusChecked() {
  if (ffmpegAvailable !== null || ffmpegChecking) return;
  ffmpegChecking = true;
  invoke("ffmpeg_status")
    .then((p) => { ffmpegAvailable = !!p; ffmpegChecking = false; renderExpert(); })
    // A failed probe (the call itself erroring, not "ffmpeg missing") leaves this null rather than
    // latching false, so the next render retries. It does not re-render itself: that would start
    // the probe again at once, an endless loop of failing calls.
    .catch(() => { ffmpegAvailable = null; ffmpegChecking = false; });
}
export let whisperCatalogCache = null; // whisper_catalog()'s answer, fetched on first use (ensureVoiceInfo) and on every open of the model manager
export function assignWhisperCatalogCache(v) { whisperCatalogCache = v; }
export let voiceLangsCache = []; // [{tag, label}], fetched on first use (ensureVoiceInfo)
export function assignVoiceLangsCache(v) { voiceLangsCache = v; }
// voice_support()'s answer, optimistic before it resolves (this app is
// Windows-only, so an unsupported machine is the rare case, not the default).
export let voiceSupport = { supported: true, engine: "", langs: [], needs_online: false };
export function assignVoiceSupport(v) { voiceSupport = v; }
// Voice and microphone facts the expert menu and the dictation popover list. Not asked at boot:
// the device enumeration runs on the main thread and the catalog lists the model folder, for
// dialogs that may never open. The first caller that needs them starts the fetch; later callers
// share it, and an open expert menu repaints once the answers are in.
let voiceInfoPromise = null;
const MIC_KEYS = ["voiceMic", "recMicDevice"];
// The connected microphones, and the choices the backend found again by name. A choice made here
// while the answer was on its way is the newer one and stays.
let micGen = 0;
async function fetchMics() {
  const gen = ++micGen;
  const asked = MIC_KEYS.map((k) => settings.ui_texts?.[k] || "");
  const [devs, rows] = await Promise.all([
    invoke("list_mic_devices").catch(() => null),
    invoke("refresh_mic_choices").catch(() => null),
  ]);
  if (gen !== micGen) return false;
  const before = JSON.stringify([micDevicesCache, settings.ui_texts]);
  if (devs) assignMicDevicesCache(devs);
  MIC_KEYS.forEach((key, i) => {
    if (!rows || (settings.ui_texts?.[key] || "") !== asked[i]) return;
    for (const k of [key, key + "Name"]) if (k in rows) settings.ui_texts = { ...settings.ui_texts, [k]: rows[k] };
  });
  return JSON.stringify([micDevicesCache, settings.ui_texts]) !== before;
}
// A headset can come and go while the app runs: the list is read again whenever a menu that shows
// it opens, and while it is open. Resolves to whether anything changed.
export function refreshMics() {
  return voiceInfoReady ? fetchMics() : ensureVoiceInfo().then(() => true);
}
// The entries of a device dropdown. A chosen device that is not connected keeps its place.
export function deviceOptions(first, devices, id, name, kind) {
  const list = devices.map((d) => [d.id, d.name]);
  if (id && !devices.some((d) => d.id === id)) {
    list.unshift([id, t("deviceMissing").replace("{name}", () => name || t(kind))]);
  }
  return [["", first], ...list];
}
export let voiceInfoReady = false;
export function ensureVoiceInfo() {
  if (voiceInfoPromise) return voiceInfoPromise;
  const settle = (call, apply) => invoke(call).then(apply).catch(() => {});
  voiceInfoPromise = Promise.all([
    fetchMics(),
    settle("whisper_catalog", (cat) => { assignWhisperCatalogCache(cat); }),
    settle("voice_languages", (langs) => { assignVoiceLangsCache(langs || []); }),
    ensureVoiceSupport(),
  ]).then(() => {
    voiceInfoReady = true;
    if ($("settings-expert").classList.contains("hidden")) return;
    // The repaint replaces every row; a row a settings search just flashed keeps its flash.
    const flashed = [...document.querySelectorAll("#settings-expert .settings-search-hit")].map((el) => el.dataset.settingRow);
    renderExpert();
    for (const key of flashed) {
      const el = document.querySelector(`#settings-expert [data-setting-row="${key}"]`);
      if (!el) continue;
      el.classList.add("settings-search-hit");
      setTimeout(() => el.classList.remove("settings-search-hit"), 1200);
    }
  });
  return voiceInfoPromise;
}
// Re-applies the flags once voice_support() resolves, so no-voice-engine reflects reality (the
// optimistic default above assumes support until this says otherwise). Needed as soon as the
// voice button is visible, so it also runs on its own after the first paint while voice is on.
let voiceSupportPromise = null;
export function ensureVoiceSupport() {
  if (voiceSupportPromise) return voiceSupportPromise;
  voiceSupportPromise = invoke("voice_support")
    .then((s) => { if (s) { assignVoiceSupport(s); applyFlags(); } })
    .catch(() => {});
  return voiceSupportPromise;
}
export function deferVoiceSupport() {
  if (voiceSupportPromise) return;
  const run = () => { ensureVoiceSupport(); };
  if (typeof requestIdleCallback === "function") requestIdleCallback(run, { timeout: 3000 });
  else setTimeout(run, 1500);
}
// Whether the backend still manages to seal everything it writes. Read once at startup and
// pushed by the "store-unsealed" event if it changes; assumed true until the backend says
// otherwise, so a failed call never invents a warning.
export let storeSealed = true;
export function assignStoreSealed(v) { storeSealed = v; }
// Whether the settings row on disk was present but unreadable at the last load (query error,
// decrypt failure, corrupt JSON). Unlike storeSealed it only changes through reset/import,
// which reload the whole window, so refreshSettingsLocked() is called from there instead of a
// push event. Assumed false until the backend says otherwise.
export let settingsLocked = false;
export async function refreshSettingsLocked() {
  settingsLocked = (await invoke("settings_locked").catch(() => false)) === true;
  if (!$("settings-expert").classList.contains("hidden")) renderExpert();
}
// Whether the last settings write reached disk. Like storeSealed it can flip mid-session, so
// the live state comes from the "persist-failed" event rather than a poll.
export let settingsWriteFailed = false;
export function assignSettingsWriteFailed(v) { settingsWriteFailed = v; }

// Which kinds of data the database refused to take ("prompts", "trash", "settings", or
// "database" when it could not be opened at launch). The data stays in memory, so the banner
// stays up for as long as any kind is listed: a toast alone is missed, and the loss only shows
// at the next start.
export let persistFailures = [];
export function assignPersistFailures(list) {
  persistFailures = Array.isArray(list) ? list.filter((k) => typeof k === "string") : [];
  renderPersistBanner();
}
export function persistFailureAdd(kind) {
  if (!persistFailures.includes(kind)) assignPersistFailures([...persistFailures, kind]);
  else renderPersistBanner();
}
export function persistFailureClear(kind) {
  assignPersistFailures(persistFailures.filter((k) => k !== kind));
}
export function renderPersistBanner() {
  const banner = $("persist-failed-banner");
  if (!banner) { syncBannerStack(); return; }
  const text = $("persist-failed-text");
  const key = persistFailures.includes("database") ? "persistBannerOpen" : "persistBannerWrite";
  if (text) { text.dataset.i18n = key; text.textContent = t(key); }
  banner.classList.toggle("hidden", persistFailures.length === 0);
  syncBannerStack();
}


// ---- Data folder lock -----------------------------------------------------
// Whether another machine's fresh lock on the data folder makes this process read-only, and
// which machine. Asked at load and after set_data_dir points at a new folder; a change in
// between (a takeover after a long sleep) arrives as "data-dir-lock-changed".
const writableDataDirStatus = { readOnly: false, otherHost: null, unreachableDir: null, newerDatabase: false };
export let dataDirLockStatus = writableDataDirStatus;
export async function refreshDataDirLock() {
  dataDirLockStatus = (await invoke("data_dir_lock_status").catch(() => null)) || writableDataDirStatus;
  renderDataDirReadOnlyBanner();
  renderPromptsLockedBanner(await invoke("prompts_lock_status").catch(() => null));
  if (!$("settings-expert").classList.contains("hidden")) renderExpert();
}
// Prompts the last load could not read. Without a count the database did not open at all, which
// the failed-write banner already says.
export function renderPromptsLockedBanner(status) {
  const banner = $("prompts-locked-banner");
  if (!banner) return;
  const n = status && status.promptsLocked ? status.unreadableRows : 0;
  if (n) setStatusText($("prompts-locked-text"), n === 1 ? "promptsLockedMsgOne" : "promptsLockedMsg", "n", n);
  banner.classList.toggle("hidden", !n);
  syncBannerStack();
}
// The persistent line in the window itself, not only the expert-menu notice below: a user who
// never opens the expert menu still has to know their edits are not being saved.
export function renderDataDirReadOnlyBanner() {
  // A custom folder that could not be reached at start: told for the whole session, since
  // the edits made meanwhile land in the default folder.
  const lost = $("data-dir-unreachable-banner");
  if (lost) {
    const dir = dataDirLockStatus.unreachableDir;
    if (dir) setStatusText($("data-dir-unreachable-text"), "dataDirUnreachableBanner", "dir", dir);
    lost.classList.toggle("hidden", !dir);
  }
  const banner = $("data-dir-readonly-banner");
  if (!banner) { syncBannerStack(); return; }
  if (!dataDirLockStatus.readOnly) { banner.classList.add("hidden"); syncBannerStack(); return; }
  const key = dataDirLockStatus.newerDatabase ? "errNewerDatabase" : "dataDirReadOnlyBanner";
  setStatusText($("data-dir-readonly-text"), key, "host", dataDirLockStatus.otherHost || "?");
  banner.classList.remove("hidden");
  syncBannerStack();
}

// One slot above the grid for every notice: only the most important active one
// shows, a counter beside it steps through the rest. Highest priority first.
export const BANNER_PRIORITY = ["persist-failed-banner", "data-dir-unreachable-banner", "data-dir-readonly-banner", "prompts-locked-banner", "demo-mode-banner", "grid-overflow", "examples-banner"];
export let bannerFront = 0; // which of the active notices is showing (index, wraps)
export let bannerActiveKey = ""; // joined ids of the active set the index belongs to
export function bannerIsActive(id) {
  if (id === "demo-mode-banner") return demoActive();
  const el = $(id);
  return !!el && !el.classList.contains("hidden");
}
export function syncBannerStack() {
  const more = $("banner-more");
  if (!more) return;
  const active = BANNER_PRIORITY.filter(bannerIsActive);
  const key = active.join(",");
  if (key !== bannerActiveKey) { bannerActiveKey = key; bannerFront = 0; }
  const n = active.length;
  const front = n ? active[bannerFront % n] : "";
  for (const id of BANNER_PRIORITY) $(id)?.classList.toggle("banner-stacked", id !== front);
  more.classList.toggle("hidden", n < 2);
  if (n > 1) {
    more.textContent = t("bannerMore").replace("{n}", String(n - 1));
    more.setAttribute("aria-label", t("bannerMoreAria"));
  }
}
// Told once per session: the folder's sync risk does not change on its own mid-session
// (changing the folder does, which confirmSyncFolderChoice below warns about).
export let dataDirSyncWarnedThisSession = false;
export async function warnDataDirSyncFolder() {
  if (dataDirSyncWarnedThisSession) return;
  dataDirSyncWarnedThisSession = true;
  const provider = await invoke("current_data_dir_sync_hint").catch(() => null);
  if (!provider) return;
  await infoDialog(t("dataDirSyncTitle"), t("dataDirSyncMsg").replace("{provider}", () => provider), ICON_WARN);
}
// Asked right before committing to a newly picked data folder.
// Returns true when the folder is fine as-is or the user chose to use it anyway;
// false cancels the change before set_data_dir is ever called.
export async function confirmSyncFolderChoice(dir) {
  const provider = await invoke("path_sync_folder_hint", { path: dir }).catch(() => null);
  if (!provider) return true;
  return await confirmDialog({
    title: t("dataDirSyncTitle"),
    message: t("dataDirSyncMsg").replace("{provider}", () => provider),
    confirmLabel: t("dataDirSyncContinue"),
    cancelLabel: t("cancel"),
    icon: ICON_WARN,
  });
}

// A capture folder the backend refused is shown as the old one again: the row only changes
// once the command took the new path.
export async function setDirText(kind, path) {
  const key = kind + "Dir";
  const texts = settings.ui_texts || {};
  const had = Object.prototype.hasOwnProperty.call(texts, key);
  const before = texts[key];
  settings.ui_texts = { ...texts, [key]: path };
  try {
    await invoke("set_dir", { kind, path });
  } catch (e) {
    const back = { ...(settings.ui_texts || {}) };
    if (had) back[key] = before; else delete back[key];
    settings.ui_texts = back;
    errToast(e);
  }
  renderExpert();
}

// A colour through the shared colorpop.js picker (never a native <input type=color>). Unlike
// the accent palette above, each is one stored hex string in ui_texts, so it stays out of the
// generic EXPERT_DEFS/isRowChanged machinery, like `palette`.
export const EXPERT_COLORS = {
  // Read by the backend when a region recording starts (see show_rec_outline).
  recOutlineColor: { label: "valRecOutlineColor", def: "#2563eb", gate: "recOutline" },
  // `def` is a function here because the screenshot editor's fallback (COLORS[1]) tracks the
  // user's custom palette; a fixed hex would stop following a recoloured palette. colorRow()
  // below resolves a function `def` before use.
  snipDefaultColor: { label: "valSnipDefaultColor", def: () => COLORS[1] || "#ef4444", gate: "screenshot" },
};

// {count, bytes} of the folder in videoFolderInfoDir for the recordingDir readout, fetched again
// on every folder change. Falsy means "not fetched yet"; pathRow() shows a loading placeholder until refreshVideoFolderInfo() resolves.
export let videoFolderInfo = null;
export let videoFolderInfoDir = null;
export let videoFolderGen = 0;
export function forgetVideoFolderInfo() { videoFolderInfoDir = null; }
export function refreshVideoFolderInfo(dir) {
  videoFolderInfoDir = dir;
  videoFolderInfo = null; // the numbers on screen belong to the folder just left
  const gen = ++videoFolderGen;
  invoke("video_folder_stats", { dir })
    .then(([count, bytes]) => { if (gen === videoFolderGen) { videoFolderInfo = { count, bytes }; renderExpert(); } })
    .catch((err) => { if (gen === videoFolderGen) { videoFolderInfo = { error: errText(err) }; renderExpert(); } });
}

// Switching the Markdown-sync folder. The files in the old folder stay unless the user says
// otherwise, so the question comes first and its answer rides along as an explicit
// instruction: the backend never deletes a folder by itself, and only removes files this app
// wrote (a stranger's file in there stops the whole delete and is reported).
// What stands in the way of deleting the old sync folder: the backend names the foreign files
// as "sync-foreign-files:<names>|<how many more>"; any other refusal is a mapped error code.
function syncKeptWhat(e) {
  const m = /^sync-foreign-files:([\s\S]*)\|(\d+)$/.exec(String(e));
  if (!m) return errText(e);
  return Number(m[2]) > 0 ? `${m[1]} (+${m[2]})` : m[1];
}

export async function applySyncDir(dir) {
  const next = dir || "";
  if ((settings.ui_texts?.syncDir || "") === next) return;
  const info = await invoke("sync_dir_info").catch(() => null);
  let deleteOld = false;
  if (info && info.ours > 0) {
    const answer = await confirmDialog({
      title: t("syncOldDirTitle"),
      message: t("syncOldDirMsg").replace("{path}", () => info.path).replace("{n}", () => info.ours),
      confirmLabel: t("syncOldDirDelete"),
      altLabel: t("syncOldDirKeep"),
      cancelLabel: t("cancel"),
    });
    if (answer === false) return; // cancelled: the folder is not switched at all
    deleteOld = answer === true;
  }
  const previous = settings.ui_texts?.syncDir || "";
  settings.ui_texts = { ...(settings.ui_texts || {}), syncDir: next };
  renderExpert();
  try {
    await invoke("set_sync_dir", { dir: next, deleteOld });
  } catch (e) {
    // "dir-not-picked" and "save-failed" mean the backend kept the old folder, so the folder
    // shown here goes back to it. Any other error means the switch went through and only
    // the old-folder delete was refused, which the "old folder kept" dialog below covers.
    if (String(e) === "dir-not-picked" || String(e) === "save-failed") {
      settings.ui_texts = { ...(settings.ui_texts || {}), syncDir: previous };
      renderExpert();
      errToast(e);
      refreshSyncStatus(true);
      return;
    }
    // Without a delete asked for, what is left to fail is writing the new folder: say
    // so as a notice. The "old folder kept" dialog below is about a refused delete.
    if (!deleteOld) {
      errToast(e);
      refreshSyncStatus(true);
      return;
    }
    // The switch itself went through; only the delete refused. Name what is left
    // in the old folder and why nothing there was touched.
    await infoDialog(
      t("syncOldDirTitle"),
      t("syncOldDirKept").replace("{path}", () => info?.path || "").replace("{what}", () => syncKeptWhat(e)),
    );
  }
  refreshSyncStatus(true);
}

// Live state of the Markdown sync, shown under its folder row: when the folder was last read,
// how many files it held, and why it is paused if it is. Fetched at most once per expert-menu
// render, so a second render while the answer is on its way starts no second round trip.
export let syncStatus = null;
export let syncStatusPending = false;
// Asked-at-all, not answered: a command that fails (or answers with nothing) must
// leave the row saying so, never start the next request from the redraw its own
// answer triggers. That would be an endless render loop, not a retry.
export let syncStatusAsked = false;
export function refreshSyncStatus(force) {
  if (syncStatusPending || (syncStatusAsked && !force)) return;
  syncStatusPending = true;
  syncStatusAsked = true;
  invoke("sync_status")
    .then((s) => { syncStatus = s || null; })
    .catch(() => { syncStatus = null; })
    .finally(() => { syncStatusPending = false; renderExpert(); });
}

// The state of the sync folder in one sentence.
export function syncStatusText(s) {
  if (!s) return t("syncStatsLoading");
  if (s.paused) return t("syncStatsPaused").replace("{why}", () => s.reason || t("syncStatsNoFolder"));
  if (s.restore_stuck) return t("syncStatsRestoreStuck");
  return t("syncStatsLine").replace("{when}", () => syncAgoText(s.last_ok)).replace("{n}", () => s.files);
}

// "just now" / "3 min ago" / a plain time for anything older, from a unix second.
export function syncAgoText(unixSecs) {
  if (!unixSecs) return t("syncStatsNever");
  const mins = Math.max(0, Math.round((Date.now() / 1000 - unixSecs) / 60));
  if (mins < 1) return t("syncStatsJustNow");
  if (mins < 60) return t("syncStatsMinsAgo").replace("{n}", () => mins);
  const when = new Date(unixSecs * 1000);
  const today = when.toDateString() === new Date().toDateString();
  return today
    ? when.toLocaleTimeString(LANG, { hour: "2-digit", minute: "2-digit" })
    : when.toLocaleString(LANG, { dateStyle: "short", timeStyle: "short" });
}

export function pathRow(key) {
  const cfg = EXPERT_PATHS[key];
  const row = document.createElement("div");
  row.className = "field value-field path-field";
  row.dataset.settingRow = key; // the jump-to-setting hook global search scrolls to and flashes
  const head = document.createElement("div");
  head.className = "value-head";
  const span = document.createElement("span");
  span.textContent = t(cfg.label);
  const out = document.createElement("span");
  out.className = "value-out path-out";
  const cur = cfg.get() || t("pathDefault");
  out.textContent = cur;
  out.title = cur;
  head.append(span, out);
  const btns = document.createElement("div");
  btns.className = "path-btns";
  const change = document.createElement("button");
  change.type = "button";
  change.className = "ghost-btn";
  change.textContent = t("pathChange");
  change.addEventListener("click", cfg.change);
  btns.appendChild(change);
  const resetBtn = rowResetBtn("paths", key);
  if (resetBtn) btns.appendChild(resetBtn);
  row.append(head, btns);
  if (cfg.videoCleanup) {
    const dir = cfg.get();
    if (dir !== videoFolderInfoDir) refreshVideoFolderInfo(dir);
    const info = document.createElement("div");
    info.className = "path-video-stats";
    const text = document.createElement("span");
    text.textContent = !videoFolderInfo ? t("videoFolderStatsLoading") : videoFolderInfo.error
      || t("videoFolderStatsLine").replace("{n}", () => videoFolderInfo.count).replace("{size}", fmtBytes(videoFolderInfo.bytes, LANG));
    const cleanBtn = document.createElement("button");
    cleanBtn.type = "button";
    cleanBtn.className = "ghost-btn";
    cleanBtn.textContent = t("manageRecordingsItem");
    cleanBtn.addEventListener("click", () => openCaptureManager("recordings"));
    info.append(text, cleanBtn);
    row.appendChild(info);
  }
  if (key === "screenshotDir") {
    const info = document.createElement("div");
    info.className = "path-shot-manage";
    const manageBtn = document.createElement("button");
    manageBtn.type = "button";
    manageBtn.className = "ghost-btn";
    manageBtn.textContent = t("manageScreenshotsItem");
    manageBtn.addEventListener("click", () => openCaptureManager("screenshots"));
    info.appendChild(manageBtn);
    row.appendChild(info);
  }
  if (cfg.syncStats) {
    refreshSyncStatus();
    const info = document.createElement("div");
    info.className = "path-sync-stats";
    info.setAttribute("role", "status");
    const line = document.createElement("span");
    line.textContent = syncStatusText(syncStatus);
    info.appendChild(line);
    row.appendChild(info);
  }
  return withTip(row, key);
}

export function assignFfmpegAvailable(v) { ffmpegAvailable = v; }
export function assignBannerFront(v) { bannerFront = v; }
export function assignSyncStatusAsked(v) { syncStatusAsked = v; }
