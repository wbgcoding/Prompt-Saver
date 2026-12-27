// Expert menu: writing one setting, the dropdown, path and label registries, and applying flags and values live.
import { $, autoGrow, demoActive, errToast, flag, HEADER_PAD_Y, inputEl, invoke, optFlag, prompts, settings, failToast, t, txt, val } from "./core.js";
import { ALL_FLAG_KEYS, normScreenshotFormat, EXPERT_SELECTS, EXPERT_TABS, EXPERT_VALUES, FLAG_GATES, flagLabelKey, OPT_FLAG_KEYS, REC_QUALITY_BITRATE, STYLE_OPTS, TILE_STYLES } from "./expertConfig.js";
import { confirmDialog } from "./dialog.js";
import { fitAllTiles, fitBox, fitCache } from "./tiles.js";
import { refreshCustomThemes } from "./theme.js";
import { assignChainLock, chainLock, chainMode, setChainMode } from "./chain.js";
import { renderLibrary } from "./library.js";
import { refreshClipInbox } from "./journal.js";
import { applyBarToggleTips } from "./windowChrome.js";
import { setMediaDefaults } from "./media.js";
import { normCopySizeLevel, normRecFormat, VIDEO_FORMATS, videoFormatLabelKey } from "./floatShared.js";
import { reloadEverything } from "./settingsPanel.js";
import { renderExpert } from "./expertMenu.js";
import { syncRowReset } from "./expertMenuRows.js";
import { captureUi } from "./captureUi.js";
import { closeLangsModal, stopVoice, voiceByHotkey, voiceState } from "./dictation.js";
import { applySyncDir, assignCurrentDataDir, assignDefaultSyncDir, cameraDevicesCache, confirmSyncFolderChoice, currentDataDir, deferVoiceSupport, deviceOptions, refreshMics, defaultRecordingDir, defaultScreenshotDir, defaultSyncDir, micDevicesCache, ocrLangsCache, primeCaptureSettings, refreshDataDirLock, setDirText, syncBannerStack, voiceLangsCache, voiceSupport, whisperCatalogCache } from "./expertMenuLive.js";


// Write one ui_texts entry optimistically and put the previous value back when the store refuses
// it (a read-only data folder), so the dropdown, the CSS state and isRowChanged never show a
// value that was not kept. Resolves to whether the write stuck.
export async function persistUiText(key, value) {
  const texts = settings.ui_texts || {};
  const had = Object.prototype.hasOwnProperty.call(texts, key);
  const before = texts[key];
  settings.ui_texts = { ...texts, [key]: value };
  try {
    await invoke("set_ui_text", { key, value });
    return true;
  } catch (e) {
    const back = { ...(settings.ui_texts || {}) };
    if (had) back[key] = before; else delete back[key];
    settings.ui_texts = back;
    errToast(e);
    return false;
  }
}

// Build a simple string-enum dropdown backed by ui_texts (default when unset).
// `opts` is [[value, i18nLabelKey], …]. Used by expert enum params.
export function enumDropdown(key, labelKey, opts, def, gate, norm = (v) => v) {
  return {
    label: labelKey,
    gate,
    def, // "only changed" filter compares get() against this
    options: () => opts.map(([v, lk]) => [v, t(lk)]),
    get: () => norm(settings.ui_texts?.[key] || def),
    set: async (v) => {
      await persistUiText(key, v);
      applyValues();
    },
  };
}

const normCounterUnits = (v) => (v === "chars" || v === "words" ? v : "all");
const normPreviewSize = (v) => (["short", "medium", "long"].includes(v) ? v : "medium");

// Dropdowns like the settings' text-size / font selects.
export const EXPERT_DROPDOWNS = {
  // Live counter unit selection.
  counterUnits: enumDropdown("counterUnits", "valCounterUnits",
    [["all", "optAll"], ["chars", "lenChars"], ["words", "lenWords"]], "all", "lengthCounter", normCounterUnits),
  // How the text on a tile looks: one choice instead of seven switches. Several
  // styles combined cannot be kept by a single choice (see Settings::migrate).
  tileStyle: enumDropdown("tileStyle", "valTileStyle",
    [["plain", "optTileStylePlain"], ["bold", "optTileStyleBold"], ["uppercase", "optTileStyleUpper"], ["mono", "optTileStyleMono"], ["italic", "optTileStyleItalic"], ["shadow", "optTileStyleShadow"], ["compact", "optTileStyleCompact"], ["gradient", "optTileStyleGradient"]], "plain"),
  chainSeparator: enumDropdown("chainSeparator", "valChainSeparator",
    [["blank", "optChainSepBlank"], ["break", "optChainSepBreak"], ["space", "optChainSepSpace"], ["none", "optChainSepNone"]], "blank", "chainPrompts"),
  // How the self-filling date/time placeholders are written.
  dateStyle: enumDropdown("dateStyle", "valDateStyle", STYLE_OPTS, "short", "dynVars"),
  timeStyle: enumDropdown("timeStyle", "valTimeStyle", STYLE_OPTS, "short", "dynVars"),
  // Which key turns a press into a drag-out instead of the plain drag.
  dragOutModifier: enumDropdown("dragOutModifier", "valDragOutModifier",
    [["ctrl", "keyCtrl"], ["alt", "keyAlt"], ["shift", "keyShift"]], "alt", "dragOut"),
  // Mode a NEW rotating prompt starts with (each prompt can still switch its
  // own mode afterward in the editor).
  rotateDefaultMode: enumDropdown("rotateDefaultMode", "valRotateDefaultMode",
    [["order", "optRotateOrder"], ["random", "optRotateRandom"]], "order", "rotatingPrompts"),
  // The notation the picked colour is copied in.
  pickerFormat: enumDropdown("pickerFormat", "valPickerFormat",
    [["hex", "optFmtHex"], ["rgb", "optFmtRgb"], ["hsl", "optFmtHsl"]], "hex", "colorPicker"),
  // Which tool the screenshot editor opens with.
  snipEditDefaultTool: enumDropdown("snipEditDefaultTool", "valSnipEditDefaultTool",
    [["last", "optSnipToolLast"], ["hand", "snipToolHand"], ["crop", "snipToolCrop"], ["pen", "snipToolPen"], ["marker", "snipToolMarker"],
     ["arrow", "snipToolArrow"], ["text", "snipToolText"], ["step", "snipToolStep"]], "last", "screenshot"),
  // What the text tool draws behind its letters. A stored boolean from the former snipTextPlate
  // flag converts once on read (below).
  snipTextBack: {
    label: "valSnipTextBack",
    gate: "screenshot",
    def: "white",
    options: () => [["none", t("optSnipTextBackNone")], ["white", t("optSnipTextBackWhite")], ["plate", t("optSnipTextBackPlate")], ["outline", t("optSnipTextBackOutline")]],
    get: () => {
      const stored = settings.ui_texts?.snipTextBack;
      if (stored) return stored;
      return settings.ui_flags?.snipTextPlate === false ? "none" : "white";
    },
    set: async (v) => {
      await persistUiText("snipTextBack", v);
      applyValues();
    },
  },
  // Options are fetched once from ocr_languages() at startup and cached (ocrLangsCache, near the
  // OCR wiring below); "Automatic" is always first.
  ocrLang: {
    label: "valOcrLang",
    gate: "ocr",
    def: "auto",
    // The language dialog opens from the ocr-langs-open button below.
    options: () => [["auto", t("langAuto")], ...ocrLangsCache.map((l) => [l.tag, l.label])],
    get: () => settings.ui_texts?.ocrLang || "auto",
    set: async (v) => {
      await persistUiText("ocrLang", v);
    },
  },
  // Which microphone to capture for recAudioMic. Options come from
  // list_mic_devices() (micDevicesCache, read again whenever the menu opens); empty string = the system default capture device.
  recMicDevice: {
    label: "valRecMicDevice",
    gate: "recAudioMic",
    def: "",
    options: () => deviceOptions(t("langAuto"), micDevicesCache, settings.ui_texts?.recMicDevice, settings.ui_texts?.recMicDeviceName, "voiceMic"),
    get: () => settings.ui_texts?.recMicDevice || "",
    set: async (v) => {
      if (await persistUiText("recMicDevice", v)) refreshMics(); // keeps the name with the id
    },
  },
  // Which camera the camera window opens with. Options come from
  // navigator.mediaDevices.enumerateDevices() (cameraDevicesCache); listing never turns the
  // camera light on, only getUserMedia does, so the main window can populate it. Empty string =
  // the system default camera.
  cameraDevice: {
    label: "valCameraDevice",
    gate: "cameraRecord",
    def: "",
    options: () => deviceOptions(t("langAuto"), cameraDevicesCache, settings.ui_texts?.cameraDevice, settings.ui_texts?.cameraDeviceName, "valCameraDevice"),
    get: () => settings.ui_texts?.cameraDevice || "",
    set: async (v) => {
      if (!(await persistUiText("cameraDevice", v))) return;
      const name = cameraDevicesCache.find((d) => d.id === v)?.name;
      if (name) await persistUiText("cameraDeviceName", name);
    },
  },
  cameraResolution: enumDropdown("cameraResolution", "valCameraResolution",
    [["480", "optCameraRes480"], ["720", "optCameraRes720"], ["1080", "optCameraRes1080"]], "720", "cameraRecord"),
  // Three quality steps, default "high". Picking a step re-suggests the matching recBitrateKbps
  // default (REC_QUALITY_BITRATE) so the two controls stay in sync; the slider still accepts any
  // later override. "Lossless" leaves the slider alone, since a separate ffmpeg CRF-0 pass
  // produces it after recording stops.
  recQuality: {
    label: "valRecQuality",
    gate: "screenRecord",
    def: "high",
    options: () => [
      ["small", t("optRecQualitySmall")], ["high", t("optRecQualityHigh")], ["lossless", t("optRecQualityLossless")],
    ],
    get: () => settings.ui_texts?.recQuality || "high",
    set: async (v) => {
      if (!(await persistUiText("recQuality", v))) { applyValues(); return; }
      if (REC_QUALITY_BITRATE[v] != null) {
        const before = settings.ui_values?.recBitrateKbps;
        settings.ui_values = { ...(settings.ui_values || {}), recBitrateKbps: REC_QUALITY_BITRATE[v] };
        try {
          await invoke("set_ui_value", { key: "recBitrateKbps", value: REC_QUALITY_BITRATE[v] });
          // The bitrate slider sits in the same group: bring it (and its reset icon) along in place.
          document.querySelector('[data-setting-row="recBitrateKbps"]')?.resyncValue?.();
          syncRowReset("values", "recBitrateKbps");
        } catch (e) {
          const back = { ...(settings.ui_values || {}) };
          if (before === undefined) delete back.recBitrateKbps; else back.recBitrateKbps = before;
          settings.ui_values = back;
          errToast(e);
        }
      }
      applyValues();
    },
  },
  // MP4 is what the recorder writes; webm/gif come from an ffmpeg conversion pass after the
  // recording stops (convert_recording on the backend).
  recFormat: enumDropdown("recFormat", "valRecFormat",
    VIDEO_FORMATS.map((f) => [f, videoFormatLabelKey(f)]), "mp4", "screenRecord", normRecFormat),
  // "window" matches resolve_recording_settings' own fallback default exactly.
  recCanvasMode: enumDropdown("recCanvasMode", "valRecCanvasMode",
    [["all", "recCanvasAll"], ["monitor", "recCanvasMonitor"], ["window", "recCanvasWindow"]], "window", "screenRecord"),
  // Applies to every screenshot: the snip tool's save/save-as/save-to-folder paths and the video
  // editor's "export still frame". webp and bmp are always lossless (see encode_screenshot in
  // capture.rs); only jpeg has a quality, so snipSaveQuality only shows for jpeg.
  screenshotFormat: enumDropdown("screenshotFormat", "valScreenshotFormat",
    [["png", "optScreenshotFormatPng"], ["jpeg", "optScreenshotFormatJpeg"], ["webp", "optScreenshotFormatWebp"],
      ["bmp", "optScreenshotFormatBmp"]], "png", "screenshot", normScreenshotFormat),
  // Same pattern as ocrLang: fetched once from voice_languages() on first use (voiceLangsCache),
  // "Automatic" first, a trailing entry opens the shared language-pack dialog instead of being stored.
  voiceLang: {
    label: "valVoiceLang",
    gate: "voice",
    def: "auto",
    // Whisper reads "Automatic" as the app language (it recognizes in one fixed language per
    // session, not per phrase); the Windows engine picks from its installed speech packs.
    options: () => [["auto", t(settings.ui_texts?.voiceEngine === "whisper" ? "langSameAsApp" : "langAuto")], ...voiceLangsCache.map((l) => [l.tag, l.label])],
    get: () => settings.ui_texts?.voiceLang || "auto",
    set: async (v) => {
      await persistUiText("voiceLang", v);
    },
  },
  // Which engine turns speech into text: the local Whisper model or Windows' online recognition.
  // A fresh install starts on Whisper (the backend seeds it) and Windows only by choice; a value
  // that was never written belongs to an install from before and reads as Windows, so it keeps
  // working as it did. The Whisper entry is greyed out on a processor without AVX2
  // (whisperCatalogCache.supported), where Windows is the default.
  voiceEngine: {
    label: "voiceEngine",
    gate: "voice",
    get def() { return whisperCatalogCache?.supported === false ? "windows" : "whisper"; },
    options: () => [["windows", t("voiceEngineWindows")], ["whisper", t("voiceEngineWhisper")]],
    disabled: (v) => v === "whisper" && whisperCatalogCache?.supported === false,
    hint: () => (whisperCatalogCache?.supported === false ? t("voiceWhisperCpu") : ""),
    get: () => (settings.ui_texts?.voiceEngine === "whisper" ? "whisper" : "windows"),
    set: async (v) => {
      await persistUiText("voiceEngine", v === "whisper" ? "whisper" : "windows");
    },
  },
  // The microphone the local engine listens to (Windows' own engine always uses the default one).
  // Same device list as recMicDevice; the row only shows while the local engine is picked.
  voiceMic: {
    label: "voiceMic",
    gate: "voice",
    def: "",
    options: () => deviceOptions(t("voiceMicDefault"), micDevicesCache, settings.ui_texts?.voiceMic, settings.ui_texts?.voiceMicName, "voiceMic"),
    get: () => settings.ui_texts?.voiceMic || "",
    set: async (v) => {
      if (await persistUiText("voiceMic", v)) refreshMics();
    },
  },
  voiceInsert: enumDropdown("voiceInsert", "valVoiceInsert",
    [["caret", "voiceInsertCaret"], ["end", "voiceInsertEnd"]], "caret", "voice"),
  voiceHotkeyTarget: enumDropdown("voiceHotkeyTarget", "valVoiceHotkeyTarget",
    [["clipboard", "voiceHotkeyTargetClip"], ["paste", "voiceHotkeyTargetPaste"], ["input", "voiceHotkeyTargetInput"]], "clipboard", "voiceHotkey"),
  // Which edge the toast notifications rise from.
  toastPos: enumDropdown("toastPos", "valToastPos",
    [["bottom", "optToastBottom"], ["top", "optToastTop"]], "bottom"),
  // Text size of the "Copied!" confirmation on tiles and pills: a share of the
  // size that fits the tile or button.
  copySizeLevel: enumDropdown("copySizeLevel", "valCopySize",
    [["small", "optCopySizeSmall"], ["medium", "optCopySizeMedium"], ["large", "optCopySizeLarge"]], "large", undefined, normCopySizeLevel),
  // How much of a text attachment the editor preview reads (sizes in ATTACH_PREVIEW_KB).
  attachPreviewSize: enumDropdown("attachPreviewSize", "valAttachPreviewKb",
    [["short", "optPreviewShort"], ["medium", "optPreviewMedium"], ["long", "optPreviewLong"]], "medium", "attachTextPreview", normPreviewSize),
};

// Mirror each disabled flag onto a body class so CSS can hide the matching UI.
export function applyFlags() {
  const captureWasOff = document.body.classList.contains("noflag-captureTools");
  for (const key of ALL_FLAG_KEYS) {
    document.body.classList.toggle(`noflag-${key}`, !flag(key));
  }
  if (flag("captureTools")) {
    primeCaptureSettings();
    if (captureWasOff) captureUi?.syncRecordBtnFromStatus();
  } else if (!captureWasOff) {
    captureUi?.suspend();
    if (!$("ocr-langs-modal").classList.contains("hidden")) closeLangsModal();
  }
  // Opt-in (default-off) flags: a `flag-<key>` class appears only when enabled.
  for (const key of OPT_FLAG_KEYS) {
    document.body.classList.toggle(`flag-${key}`, optFlag(key));
  }
  document.body.classList.toggle("demo-active", demoActive());
  // Not a setting: a runtime fact from voice_support(). A Windows build
  // with no speech engine at all must hide the button regardless of the flag.
  document.body.classList.toggle("no-voice-engine", !voiceSupport.supported);
  if (flag("voice")) deferVoiceSupport(); // the button is visible: learn after the first paint whether it can work
  autoGrow(inputEl); // a flag flip shows or hides composer tool buttons
  refreshCustomThemes(); // The feature may have just been switched on or off
  // Flags that change .tile-name metrics via CSS have no apply* path, so a cached fit size from
  // before the toggle would linger until fitCache's own eviction. (The tile style refits itself
  // in applyValues.)
  fitCache.clear();
  if (chainMode && !flag("chainPrompts")) setChainMode(false); // killed in expert menu
  if (chainLock && !flag("chainLock")) { assignChainLock(false); $("chain-btn")?.classList.remove("chain-locked"); }
  applyValues();
  // An open library must follow a flag flip (the tag row appears/disappears).
  if (prompts.length && !$("library")?.classList.contains("hidden")) renderLibrary();
  refreshClipInbox(); // the copy history follows the watcher switch
  // A running dictation ends with its switch, one the hotkey started also with the hotkey's.
  if (voiceState !== "idle" && (!flag("voice") || (voiceByHotkey && !flag("voiceHotkey")))) stopVoice();
  applyBarToggleTips();
  syncBannerStack(); // demo mode is a flag-driven notice
}

// Apply every numeric tweak to its live target (CSS vars + JS constants).
export let _lastUiZoom = null; // last native-zoom factor pushed to the backend (throttle)
export let _lastTileStyle = null; // last tile style applied (refit only when it changes)
export function applyValues() {
  const root = document.documentElement.style;
  // The tile style restyles .tile-name (and, for compact, the tile padding), so a
  // change refits every tile against a freshly measured box.
  const tileStyle = txt("tileStyle") || "plain";
  for (const s of TILE_STYLES) document.body.classList.toggle(`tile-style-${s}`, s === tileStyle);
  if (tileStyle !== _lastTileStyle) {
    _lastTileStyle = tileStyle;
    fitCache.clear();
    fitBox.key = "";
    fitAllTiles();
  }
  root.setProperty("--lib-preview-lines", String(Math.round(val("libPreviewLines"))));
  // Appearance scales. UI scale drives the WebView's native zoom (robust); the rest
  // stay CSS `zoom` on their own elements (1 = unchanged). Only push the native zoom
  // when it actually changed: applyValues runs on every slider tick, and a redundant
  // IPC per tick would flood the backend while dragging an unrelated value.
  const uiZoomFactor = val("uiScale") / 100;
  if (uiZoomFactor !== _lastUiZoom) {
    _lastUiZoom = uiZoomFactor;
    invoke("set_ui_zoom", { factor: uiZoomFactor }).catch(() => {});
  }
  // Sizes exposed to CSS (favorites star, chain badge, tile geometry, header, snip).
  root.setProperty("--tile-radius", `${val("tileRadius")}px`);
  root.setProperty("--tile-border-w", `${val("tileBorderWidth")}px`);
  root.setProperty("--header-pad-y", `${HEADER_PAD_Y}px`);
  root.setProperty("--frosted-blur", `${val("frostedBlur")}px`);
  root.setProperty("--hover-lift", `${val("hoverLift")}px`);
  root.setProperty("--lib-width", `${val("libraryWidth")}px`);
  const dim = val("hoverDim");
  document.body.classList.toggle("hover-dim", dim > 0);
  root.setProperty("--hover-dim-opacity", String((100 - dim) / 100));
  document.body.classList.toggle("toast-top", settings.ui_texts?.toastPos === "top");
  const nameMax = val("nameMaxLen");
  for (const id of ["modal-name", "modal-caption", "view-modal-name"]) {
    const el = $(id);
    if (el) el.maxLength = nameMax;
  }
  setMediaDefaults({ volume: val("videoVolume"), muted: flag("videoMuted"), looped: optFlag("videoLoop") });
}

// True while set_data_dir copies the library; a second change request waits for it.
let dataDirMoving = false;
export const EXPERT_PATHS = {
  screenshotDir: {
    label: "valScreenshotDir",
    gate: "screenshot", // no folder picker when the screenshot tool is off
    def: () => defaultScreenshotDir,
    get: () => settings.ui_texts?.screenshotDir || defaultScreenshotDir,
    change: async () => {
      const dir = await invoke("pick_folder", { purpose: "screenshot" }).catch(() => null);
      if (!dir) return;
      await setDirText("screenshot", dir);
    },
    onReset: async () => {
      await setDirText("screenshot", "");
    },
  },
  // Same storage key as the video editor's "Export to…" folder picker (video.js
  // persistExportSettings/videoExportDir); this row only makes that preference visible and
  // resettable from the expert menu. Empty means "next to the source file".
  videoExportDir: {
    label: "valVideoExportDir",
    gate: "videoEditor",
    def: () => "",
    get: () => settings.ui_texts?.videoExportDir || "",
    change: async () => {
      const dir = await invoke("pick_folder", { purpose: "videoExport" }).catch(() => null);
      if (!dir) return;
      await setDirText("videoExport", dir);
    },
    onReset: async () => {
      await setDirText("videoExport", "");
    },
  },
  dataDir: {
    label: "valDataDir",
    get: () => currentDataDir,
    change: async (ev) => {
      // The click's own button, taken before any await (currentTarget is gone afterwards).
      const btn = ev?.currentTarget || null;
      if (dataDirMoving) return;
      const dir = await invoke("pick_folder", { purpose: "data" }).catch(() => null);
      if (!dir) return;
      if (!(await confirmSyncFolderChoice(dir))) return;
      let oldPath;
      // The copy can take a while: no second pick until this one ends, however it ends.
      dataDirMoving = true;
      if (btn) btn.disabled = true;
      try { oldPath = await invoke("set_data_dir", { dir }); } catch (e) { errToast(e); return; } finally {
        dataDirMoving = false;
        if (btn) btn.disabled = false;
      }
      // A respelled path of the folder in use is no move: the backend hands back the
      // same current folder, and then there is nothing to offer to delete.
      const nowDir = await invoke("current_data_dir").catch(() => dir);
      const moved = nowDir !== oldPath;
      assignCurrentDataDir(moved ? dir : oldPath);
      // The default sync folder lies inside the data folder.
      if (moved) assignDefaultSyncDir((await invoke("default_sync_dir").catch(() => "")) || "");
      // An adopted library replaces the one the window shows, and its vault starts locked.
      if (moved) await reloadEverything().catch((e) => errToast(e));
      renderExpert();
      refreshDataDirLock(); // the new folder may already carry another machine's fresh lock
      // Offer to delete the old data (default = keep). Message notes the restart.
      // Only after a complete copy: a folder that already held a library took nothing along.
      if (moved && oldPath && oldPath !== dir && (await invoke("old_data_deletable", { path: oldPath }).catch(() => false))) {
        const del = await confirmDialog({
          title: t("valDataDir"),
          message: t("dataDirConfirm"),
          confirmLabel: t("delete"),
          cancelLabel: t("dataDirKeep"),
        });
        if (del) {
          const removed = await invoke("delete_data_dir", { path: oldPath }).catch(() => false);
          if (!removed) failToast(t("dataDirCleanFailed"));
        }
      }
    },
  },
  syncDir: {
    label: "valSyncDir",
    gate: "promptSync",
    syncStats: true,
    def: () => defaultSyncDir,
    get: () => settings.ui_texts?.syncDir || defaultSyncDir,
    change: async () => {
      const dir = await invoke("pick_folder", { purpose: "sync" }).catch(() => null);
      if (!dir) return;
      await applySyncDir(dir);
    },
    // Back to the default folder is a folder change like any other, same question.
    onReset: () => applySyncDir(""),
  },
  // Target for the recording result window's plain "Save"/"Copy". The raw capture stays in
  // <data>/recordings until one of those moves it here (or the window closes unsaved and it is deleted).
  recordingDir: {
    label: "valRecordingDir",
    gate: "screenRecord",
    def: () => defaultRecordingDir,
    get: () => settings.ui_texts?.recordingDir || defaultRecordingDir,
    change: async () => {
      const dir = await invoke("pick_folder", { purpose: "recording" }).catch(() => null);
      if (!dir) return;
      await setDirText("recording", dir);
    },
    onReset: async () => {
      await setDirText("recording", "");
    },
    // The only path row that also shows how much space its folder holds, plus a cleanup button;
    // pathRow() renders both only when this is set.
    videoCleanup: true,
  },
};

// Translation-key lookup per setting kind: used by the expert-menu search.
export const EXPERT_LABEL_KEYS = {
  flags: (k) => flagLabelKey(k),
  values: (k) => EXPERT_VALUES[k].label,
  selects: (k) => EXPERT_SELECTS[k].label,
  dropdowns: (k) => EXPERT_DROPDOWNS[k].label,
  paths: (k) => EXPERT_PATHS[k].label,
};
// The def a given setting kind lives in: so its optional `gate` can be read.
export const EXPERT_DEFS = { values: EXPERT_VALUES, selects: EXPERT_SELECTS, dropdowns: EXPERT_DROPDOWNS, paths: EXPERT_PATHS };
// Flags that own gated rows. Only those change the menu's shape when toggled; the rest are
// body classes, and re-rendering the whole tab for them made the list flicker.
export const GATING_FLAGS = new Set(
  [
    ...Object.values(EXPERT_DEFS).flatMap((defs) => Object.values(defs).map((d) => d.gate)),
    ...Object.values(FLAG_GATES),
    ...EXPERT_TABS.flatMap((tab) => tab.groups.flatMap((g) => [g.gate, ...(g.actions || []).map((a) => a.gate)])),
  ].filter(Boolean).map((g) => g.replace(/^!/, ""))
);
