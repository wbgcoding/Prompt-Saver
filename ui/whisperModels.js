// The Whisper model manager (#whisper-models-modal): a header with the processor and memory picture
// and the graphics memory picture, then one card per model with its size, the recommendation for this PC,
// and the download, use and delete actions. Downloads run one after the other from a queue the backend
// keeps; the window shows it (a running card with a progress bar, waiting cards with their place) and
// can queue every missing model at once. The user's own model files sit in the same list. The first
// model also turns the local engine on (the backend does that and reports it).
import { $, assignSettings, errText, errToast, flagState, hideRestoringFocus, invoke, LANG, listen, rememberOpener, settings, failToast, t, toast } from "./core.js";
import { APP_NAME } from "./brand.js";
import { confirmDialog } from "./dialog.js";
import { sizeUnit } from "./floatShared.js";
import { renderExpert } from "./expertMenu.js";
import { flagRow } from "./expertMenuRows.js";
import { persistUiText } from "./expertMenuRegistry.js";
import { assignWhisperCatalogCache } from "./expertMenuLive.js";
import { fadeSince, setFill } from "./motion.js";

// Codes the backend refuses with that already read well on their own (mapped in errors.js).
const OWN_MESSAGE = new Set(["whisper-damaged", "whisper-busy", "whisper-model-in-use"]);
const CANCELLED = "cancelled";

let catalog = null; // whisper_catalog() as last loaded
let queue = { current: null, queued: [] }; // the download line: the model coming in now and the ones waiting
const progress = { id: "", done: 0, total: 0 }; // the running download's bytes
let cancelling = false; // a cancel of the running download is on its way
let shownRunning = ""; // the model the cards last drew a progress bar for
const swapped = new Map(); // model id -> when its button and its bar last changed places
let picking = false; // the file dialog is open
let moving = false; // the model files are being moved to another folder
let dirInfo = null; // whisper_dir_status() as last read
let loadFailed = false;
let gpu = null; // whisper_gpu_snapshot() as last read; null until the first answer
let hostInfo = null; // whisper_host_snapshot(), the same
let pollBusy = false;
let pollTimer = 0;
const POLL_MS = 2000;

// Sizes read in decimal units, like the catalog labels ("574 MB", "1.6 GB"), so the numbers agree.
const decimalText = (value, digits) => new Intl.NumberFormat(LANG, { minimumFractionDigits: digits, maximumFractionDigits: digits }).format(value);
const mb = (bytes) => (bytes >= 1e9 ? `${decimalText(bytes / 1e9, 1)} ${sizeUnit("GB", LANG)}` : `${decimalText(Math.round(bytes / 1e6), 0)} ${sizeUnit("MB", LANG)}`);
// Graphics memory is counted the way Windows shows it (1 GB = 1024 MB).
const GIB = 1024 ** 3;
const gb = (bytes) => decimalText(bytes / GIB, 1);

// A model the installed memory cannot hold: it can be downloaded but not used. An unknown
// amount (0) never blocks, the same rule the backend applies.
export function lowRam(model, profile) {
  const have = profile?.ram_gb || 0;
  return have > 0 && have < (model.min_ram_gb || 0);
}
export const lowRamText = (gb) => t("whisperLowRam").replace("{gb}", () => String(gb));

// "Small · 190 MB · good accuracy": the first part names the model, the rest describes it.
function splitLabel(text) {
  const at = text.indexOf(" · ");
  return at < 0 ? { name: text, sub: "" } : { name: text.slice(0, at), sub: text.slice(at + 3) };
}

// The model a dictation session would load: the chosen one, else the recommended one, else
// any that is downloaded (the same order the backend uses).
export function activeWhisperModel(cat, chosen) {
  if (!cat) return "";
  const have = (id) => cat.models.some((m) => m.id === id && m.downloaded);
  const fits = (id) => have(id) && !lowRam(cat.models.find((m) => m.id === id), cat.profile);
  return [chosen, cat.recommended].find((id) => id && fits(id)) || cat.models.find((m) => m.downloaded)?.id || "";
}

async function loadCatalog() {
  try {
    catalog = await invoke("whisper_catalog");
    assignWhisperCatalogCache(catalog);
    dirInfo = await invoke("whisper_dir_status").catch(() => dirInfo);
    loadFailed = false;
  } catch (e) {
    loadFailed = true;
    errToast(e);
  }
}

function button(label, onClick, { disabled = false } = {}) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "ghost-btn";
  b.textContent = label;
  b.disabled = disabled;
  b.addEventListener("click", onClick);
  return b;
}

// Takes the download button's place: a hidden copy of it gives the bar the same width and height,
// so the row does not move. The figures sit above the bar, cancel beside it.
function progressEl(m) {
  const wrap = document.createElement("div");
  wrap.className = "whisper-progress in-place";
  const slot = document.createElement("div");
  slot.className = "whisper-progress-slot";
  const sizer = button(t("whisperDownload"), () => {});
  sizer.classList.add("whisper-progress-sizer");
  sizer.tabIndex = -1;
  sizer.setAttribute("aria-hidden", "true");
  const bar = document.createElement("div");
  bar.className = "whisper-progress-track";
  bar.setAttribute("role", "progressbar");
  bar.setAttribute("aria-valuemin", "0");
  bar.setAttribute("aria-valuemax", "100");
  bar.setAttribute("aria-label", modelName(m));
  const fill = document.createElement("div");
  fill.className = "whisper-progress-fill";
  bar.appendChild(fill);
  const text = document.createElement("span");
  text.className = "whisper-progress-text";
  const cancel = button(t("cancel"), () => cancelDownload(m.id));
  cancel.classList.add("whisper-progress-cancel");
  slot.append(sizer, bar, text);
  wrap.append(cancel, slot);
  return wrap;
}

// The button and the bar fade into each other when a download starts, ends or is cancelled.
function fadeSwapped(body) {
  for (const [id, since] of swapped) {
    const card = [...body.children].find((c) => c.dataset.model === id);
    const sizer = card?.querySelector(".whisper-progress-sizer");
    if (sizer) {
      fadeSince(sizer, since, { opacity: 1, visibility: "visible" }, { opacity: 0, visibility: "visible" });
      fadeSince(card.querySelector(".whisper-progress-track"), since, { opacity: 0 }, { opacity: 1 });
    } else {
      fadeSince(card?.querySelector(".whisper-card-actions"), since, { opacity: 0 }, { opacity: 1 });
    }
  }
}

function paintProgress() {
  const wrap = document.querySelector("#whisper-models-body .whisper-progress");
  if (!wrap) return;
  const total = progress.total || 0;
  const pct = total > 0 ? Math.min(100, Math.floor((progress.done / total) * 100)) : 0;
  wrap.querySelector(".whisper-progress-track").setAttribute("aria-valuenow", String(pct));
  setFill(wrap.querySelector(".whisper-progress-fill"), pct);
  wrap.querySelector(".whisper-progress-text").textContent = total > 0
    ? `${mb(progress.done)} / ${mb(total)}`
    : "";
  wrap.querySelector(".whisper-progress-cancel").disabled = cancelling;
}

function modelCard(m, active) {
  const row = document.createElement("div");
  row.className = "clip-row whisper-card" + (m.id === active ? " is-active" : "");
  row.dataset.model = m.id;
  const main = document.createElement("div");
  main.className = "whisper-card-main";
  const { name, sub } = m.custom
    ? { name: m.name, sub: t("whisperCustomSub").replace("{size}", () => mb(m.bytes)) }
    : splitLabel(t(m.label_key));
  const title = document.createElement("div");
  title.className = "lang-row-name whisper-card-name";
  title.textContent = name;
  main.appendChild(title);
  if (sub) {
    const subEl = document.createElement("div");
    subEl.className = "lang-row-sub";
    subEl.textContent = sub;
    main.appendChild(subEl);
  }
  if (catalog.recommended === m.id) {
    const badge = document.createElement("span");
    badge.className = "whisper-badge";
    badge.textContent = t("whisperRecommended");
    title.appendChild(badge);
  }
  // The exact file name (selectable) and a link to the model's page on the host.
  const meta = document.createElement("div");
  meta.className = "whisper-card-meta";
  const file = document.createElement("code");
  file.className = "whisper-card-file";
  file.textContent = m.file;
  if (m.custom) file.title = m.file;
  meta.appendChild(file);
  if (!m.custom) {
    const page = document.createElement("button");
    page.type = "button";
    page.className = "whisper-card-link";
    page.textContent = t("whisperDownloadPage");
    page.addEventListener("click", () => invoke("open_repo", { page: "whisper-model", model: m.id }).catch((e) => errToast(e)));
    meta.appendChild(page);
  }
  main.appendChild(meta);
  const tooBig = lowRam(m, catalog.profile);
  if (m.custom && !m.downloaded) {
    const gone = document.createElement("div");
    gone.className = "whisper-card-ram";
    gone.textContent = t("whisperCustomMissing");
    main.appendChild(gone);
  } else if (tooBig) {
    const warn = document.createElement("div");
    warn.className = "whisper-card-ram";
    warn.textContent = lowRamText(m.min_ram_gb);
    main.appendChild(warn);
  }
  const actions = document.createElement("div");
  actions.className = "whisper-card-actions row-acts";
  const running = queue.current === m.id;
  const place = queue.queued.indexOf(m.id) + 1;
  if (m.custom) {
    if (m.downloaded) {
      if (m.id === active) actions.appendChild(button(t("whisperInUse"), () => {}, { disabled: true }));
      else actions.appendChild(button(t("whisperUse"), () => useModel(m), { disabled: tooBig }));
    }
    actions.appendChild(button(t("whisperRemove"), () => removeCustom(m)));
  } else if (running) {
    actions.appendChild(progressEl(m));
  } else if (place > 0) {
    const waiting = document.createElement("span");
    waiting.className = "whisper-queued";
    waiting.textContent = t("whisperQueued").replace("{n}", () => String(place));
    actions.append(waiting, button(t("cancel"), () => cancelDownload(m.id)));
  } else if (!m.downloaded) {
    // A model asked for while another downloads joins the line behind it.
    actions.appendChild(button(t("whisperDownload"), () => downloadModels([m]), { disabled: !catalog.supported }));
  } else {
    if (m.id === active) actions.appendChild(button(t("whisperInUse"), () => {}, { disabled: true }));
    else actions.appendChild(button(t("whisperUse"), () => useModel(m), { disabled: tooBig }));
    actions.appendChild(button(t("whisperDelete"), () => deleteModel(m), { disabled: !!queue.current }));
  }
  row.append(main, actions);
  return row;
}

function render() {
  const body = $("whisper-models-body");
  body.replaceChildren();
  if (!catalog) {
    if (loadFailed) {
      const retry = button(t("ocrLangsCheckNow"), async () => { await loadCatalog(); render(); });
      body.appendChild(retry);
    }
    return;
  }
  renderHead();
  renderActions();
  paintPath();
  const active = activeWhisperModel(catalog, settings.ui_texts?.whisperModel);
  const running = queue.current || "";
  if (running !== shownRunning) {
    for (const id of [shownRunning, running]) if (id) swapped.set(id, performance.now());
    shownRunning = running;
  }
  for (const m of catalog.models) body.appendChild(modelCard(m, active));
  paintProgress();
  fadeSwapped(body);
}

// The models still to fetch: built-in, not on disk, not already running or waiting.
const missingModels = () => catalog.models.filter((m) => !m.custom && !m.downloaded && queue.current !== m.id && !queue.queued.includes(m.id));

// Above the list: everything at once, stop the whole line, add an own model file.
function renderActions() {
  const bar = $("whisper-models-actions");
  bar.replaceChildren();
  const missing = missingModels();
  if (missing.length && catalog.supported) {
    const size = mb(missing.reduce((sum, m) => sum + m.bytes, 0));
    bar.appendChild(button(t("whisperDownloadAll").replace("{size}", () => size), () => downloadModels(missing)));
  }
  if (queue.current || queue.queued.length) bar.appendChild(button(t("whisperCancelAll"), () => cancelDownload("")));
  bar.appendChild(button(t("whisperAddCustom"), addCustom, { disabled: picking }));
  // The folder buttons sit beside the path line they act on.
  const pathBar = $("whisper-path-actions");
  pathBar.replaceChildren();
  pathBar.appendChild(button(t("whisperOpenFolder"), () => invoke("open_whisper_folder").catch((e) => errToast(e))));
  // No move while a download runs or waits (the backend refuses it too); the picker stays single.
  const lineBusy = Boolean(queue.current || queue.queued.length);
  pathBar.appendChild(button(t("whisperMoveFolder"), () => moveFolder(false), { disabled: picking || moving || lineBusy }));
  if (dirInfo?.custom) pathBar.appendChild(button(t("whisperMoveDefault"), () => moveFolder(true), { disabled: picking || moving || lineBusy }));
}

// Where the model files live now, and the one move that may be running.
function paintPath() {
  const line = $("whisper-models-path");
  const missing = Boolean(dirInfo?.missing);
  line.classList.toggle("is-missing", missing);
  line.textContent = dirInfo?.path
    ? t(missing ? "whisperPathMissing" : "whisperPathLine").replace("{path}", () => dirInfo.path)
    : "";
  line.classList.toggle("hidden", !dirInfo?.path);
}

function paintMove(phase, done, total) {
  const wrap = $("whisper-move-progress");
  wrap.classList.toggle("hidden", !moving);
  if (!moving) return;
  const pct = total > 0 ? Math.min(100, Math.floor((done / total) * 100)) : 0;
  wrap.querySelector(".whisper-progress-track").setAttribute("aria-valuenow", String(pct));
  setFill(wrap.querySelector(".whisper-progress-fill"), pct);
  wrap.querySelector(".whisper-progress-text").textContent = phase === "verify"
    ? t("whisperMoveVerifying")
    : (total > 0 ? t("whisperMoveCopying").replace("{done}", () => mb(done)).replace("{total}", () => mb(total)) : t("whisperMoving"));
}

// Picks a folder (or goes back to the default), asks once, then the backend moves every model file
// and keeps the old folder untouched when anything fails.
async function moveFolder(toDefault) {
  if (picking || moving) return;
  let dir = "";
  if (!toDefault) {
    picking = true;
    renderActions();
    try {
      dir = (await invoke("pick_folder", { purpose: "whisperModels" })) || "";
    } catch (e) {
      errToast(e);
    } finally {
      picking = false;
      renderActions();
    }
    if (!dir) return;
  }
  const target = toDefault ? dirInfo?.defaultPath || "" : dir;
  const ok = await confirmDialog({
    title: t(toDefault ? "whisperRestoreTitle" : "whisperMoveTitle"),
    message: t(toDefault ? "whisperRestoreBody" : "whisperMoveBody").replace("{path}", () => target),
    confirmLabel: t("whisperMoveConfirm"),
    danger: false,
  });
  if (!ok) return;
  moving = true;
  renderActions();
  paintMove("copy", 0, 0);
  try {
    const res = await invoke("move_whisper_dir", { dir });
    assignSettings(await invoke("get_settings"));
    toast(t(res.left > 0 ? "whisperMoveDoneLeft" : "whisperMoveDone").replace("{path}", () => res.path).replace("{n}", () => String(res.left)));
  } catch (e) {
    errToast(e);
  } finally {
    moving = false;
    paintMove("copy", 0, 0);
  }
  await refreshModels();
}

// The model's display name: a built-in one reads from its label, an own one is its file name.
function modelName(m) {
  return m.custom ? m.name : splitLabel(t(m.label_key)).name;
}

function renderHead() {
  const onDisk = catalog.models.filter((m) => m.downloaded && !m.custom).reduce((sum, m) => sum + m.bytes, 0);
  $("whisper-models-disk").textContent = t("whisperDisk").replace("{size}", () => mb(onDisk));
  const warn = $("whisper-models-cpu");
  warn.classList.toggle("hidden", catalog.supported);
  warn.textContent = catalog.supported ? "" : t("voiceWhisperCpu");
  const slot = $("whisper-gpu-switch");
  // The row's reset button hands control back here: draw the row again from the stored state.
  const drawSwitch = () => { slot.replaceChildren(flagRow("whisperGpu", drawSwitch)); paintHost(); paintGpu(); };
  // Built again on every render so the label and tooltip follow the interface language.
  slot.replaceChildren(flagRow("whisperGpu", drawSwitch));
  paintHost();
  paintGpu();
}

// The bar's plan from one snapshot: the model that is (or would be) on the card, up to three other
// programs by name, the rest of them summed, and what is free. `model` is { name, need, id }.
export function vramLayout(snap, model, gpuOn) {
  const total = snap.total_bytes || 0;
  const known = typeof snap.used_bytes === "number";
  const used = known ? Math.min(snap.used_bytes, total) : 0;
  const others = (snap.top || []).map((e) => ({ ...e }));
  let rest = snap.other_bytes || 0;
  const loaded = !!model && snap.loaded_model === model.id;
  let modelBytes = 0;
  if (model && loaded) {
    // The loaded model sits inside this app's own entry: cut it out so it is not counted twice.
    const own = others.find((e) => e.name === APP_NAME);
    modelBytes = Math.min(model.need, own ? own.bytes : known ? used : model.need);
    if (own) own.bytes -= modelBytes;
  } else if (model && gpuOn) {
    modelBytes = Math.min(model.need, Math.max(0, total - used));
  }
  const named = others.filter((e) => e.name && e.bytes > 0).sort((a, b) => b.bytes - a.bytes);
  for (const e of others) if (!e.name) rest += e.bytes;
  const shown = named.slice(0, 3);
  for (const e of named.slice(3)) rest += e.bytes;
  // The loaded model is already inside the used figure; one that would load adds on top of it.
  const occupied = known ? used : loaded ? modelBytes : 0;
  const free = Math.max(0, total - occupied - (loaded ? 0 : modelBytes));
  return {
    total, known, used, loaded, modelBytes, shown, rest, free,
    fits: !model || loaded || !gpuOn || model.need <= Math.max(0, total - used),
  };
}

// The model both pictures are about: the one a session holds open, else the one that would load.
// `needs` maps model ids to bytes from the snapshot; `fallback` covers a snapshot that lacks one.
function pictureModel(snap, needs, fallback) {
  if (!catalog) return null;
  const id = snap?.loaded_model || activeWhisperModel(catalog, settings.ui_texts?.whisperModel);
  const m = catalog.models.find((x) => x.id === id);
  return m ? { id: m.id, name: modelName(m), need: needs?.[m.id] || fallback(m) } : null;
}

function legendRow(cls, label, bytes, tip) {
  const row = document.createElement("div");
  row.className = "vram-row";
  const sw = document.createElement("span");
  sw.className = "vram-swatch " + cls;
  sw.setAttribute("aria-hidden", "true");
  const name = document.createElement("span");
  name.className = "vram-name";
  name.textContent = label;
  name.title = tip || label;
  const n = document.createElement("span");
  n.className = "vram-num";
  n.textContent = gb(bytes);
  const unit = document.createElement("span");
  unit.className = "vram-unit";
  unit.textContent = t("whisperUnitGb");
  row.append(sw, name, n, unit);
  return row;
}

// Fills one bar and its legend from a plan: the model, up to three programs, the rest, the free part.
function paintBar(bar, legend, title, plan, model) {
  bar.replaceChildren();
  legend.replaceChildren();
  const rows = []; // { cls, label, bytes, tip }
  if (model && plan.modelBytes > 0) {
    rows.push(plan.loaded
      ? { cls: "vram-model", label: model.name, bytes: plan.modelBytes }
      : { cls: "vram-would", label: t("whisperVramWould").replace("{name}", () => model.name), bytes: plan.modelBytes, tip: model.name });
  }
  plan.shown.forEach((e, i) => rows.push({ cls: "vram-o" + (i + 1), label: e.name, bytes: e.bytes }));
  if (plan.rest > 0) rows.push({ cls: "vram-rest", label: t("whisperVramOthers"), bytes: plan.rest });
  rows.push({ cls: "is-free", label: t("whisperVramFree"), bytes: plan.free });
  for (const r of rows) {
    if (r.cls !== "is-free") {
      const seg = document.createElement("span");
      seg.className = "vram-seg " + r.cls;
      seg.style.flexBasis = (r.bytes / plan.total) * 100 + "%";
      bar.appendChild(seg);
    }
    legend.appendChild(legendRow(r.cls, r.label, r.bytes, r.tip));
  }
  const freeSeg = document.createElement("span");
  freeSeg.className = "vram-seg is-free";
  freeSeg.style.flex = "1 1 0";
  bar.appendChild(freeSeg);
  bar.setAttribute("aria-label", `${title}: ` + rows.map((r) => `${r.label} ${gb(r.bytes)} ${t("whisperUnitGb")}`).join(", "));
}

// The "{used} of {total} GB in use" line, or just the total when the used figure could not be read.
function usedLine(title, plan) {
  return plan.known
    ? t("whisperVramUsed").replace("{used}", () => gb(plan.used)).replace("{total}", () => gb(plan.total))
    : `${title}: ${gb(plan.total)} ${t("whisperUnitGb")}`;
}

// Whether the model runs on the graphics card: a usable card, switched on, with room for it. Then
// the model lives in video memory and the main memory panel leaves it out.
function gpuCarriesModel() {
  if (!gpu?.adapter && !catalog?.adapter) return false;
  if (!gpu?.total_bytes || !flagState("whisperGpu")) return false;
  const model = pictureModel(gpu, gpu.model_bytes, (m) => m.vram_bytes || 0);
  return !!model && vramLayout(gpu, model, true).fits;
}

// The processor and main memory panel: always there. The model shows in it only when it runs on
// the processor; on the card it belongs to the graphics panel beside it.
function paintHost() {
  if (!catalog) return;
  const profile = catalog.profile || {};
  const name = $("whisper-host-name");
  name.textContent = hostInfo?.cpu_name || t("whisperPcName");
  name.title = name.textContent;
  const bits = [t("whisperCores").replace("{n}", () => String(profile.physical_cores))];
  if (typeof hostInfo?.cpu_load_pct === "number") bits.push(t("whisperCpuLoad").replace("{pct}", () => String(hostInfo.cpu_load_pct)));
  $("whisper-host-load").textContent = bits.join(" · ");
  const used = $("whisper-host-used");
  const bar = $("whisper-host-bar");
  const legend = $("whisper-host-legend");
  const total = hostInfo?.ram_total_bytes || 0;
  bar.classList.toggle("hidden", !total);
  legend.classList.toggle("hidden", !total);
  if (!total) {
    // No reading: the installed amount from the profile, in one line.
    used.textContent = profile.ram_gb ? `${t("whisperRamTitle")}: ${gb(profile.ram_gb * GIB)} ${t("whisperUnitGb")}` : "";
    return;
  }
  const model = gpuCarriesModel() ? null : pictureModel(hostInfo, hostInfo.model_ram_bytes, (m) => (m.min_ram_gb || 0) * GIB);
  const plan = vramLayout(
    { total_bytes: total, used_bytes: hostInfo.ram_used_bytes, top: hostInfo.ram_top, other_bytes: hostInfo.ram_other_bytes, loaded_model: hostInfo.loaded_model },
    model,
    true,
  );
  used.textContent = usedLine(t("whisperRamTitle"), plan);
  paintBar(bar, legend, t("whisperRamTitle"), plan, model);
}

function paintGpu() {
  if (!catalog) return;
  const adapter = gpu?.adapter || catalog.adapter || "";
  const total = gpu?.total_bytes || 0;
  const parts = ["whisper-gpu-name", "whisper-gpu-switch", "whisper-gpu-bar", "whisper-gpu-legend"].map($);
  const used = $("whisper-gpu-used");
  const note = $("whisper-gpu-note");
  if (!adapter || !total) {
    // No usable card (or no reading yet): one line, no bar.
    for (const el of parts) el.classList.add("hidden");
    note.classList.add("hidden");
    used.textContent = gpu ? t("whisperGpuNone") : "";
    return;
  }
  for (const el of parts) el.classList.remove("hidden");
  $("whisper-gpu-name").textContent = adapter;
  $("whisper-gpu-name").title = adapter;
  const model = pictureModel(gpu, gpu.model_bytes, (m) => m.vram_bytes || 0);
  const plan = vramLayout(gpu, model, flagState("whisperGpu"));
  used.textContent = usedLine(t("whisperVramTitle"), plan);
  paintBar($("whisper-gpu-bar"), $("whisper-gpu-legend"), t("whisperVramTitle"), plan, model);
  note.textContent = t("whisperVramNoRoom");
  note.classList.toggle("hidden", plan.fits);
}

// Both snapshots, read together; a failed read keeps the last picture, because the panels are a
// diagnosis aid and never an error source.
async function pollSnapshots() {
  if (pollBusy) return;
  pollBusy = true;
  const [g, h] = await Promise.allSettled([invoke("whisper_gpu_snapshot"), invoke("whisper_host_snapshot")]);
  if (g.status === "fulfilled") gpu = g.value;
  if (h.status === "fulfilled") hostInfo = h.value;
  pollBusy = false;
  if (pollTimer) {
    paintHost();
    paintGpu();
  }
}

function startPoll() {
  stopPoll();
  pollTimer = setInterval(pollSnapshots, POLL_MS);
  pollSnapshots();
}

function stopPoll() {
  if (pollTimer) clearInterval(pollTimer);
  pollTimer = 0;
}

async function refreshModels() {
  await loadCatalog();
  render();
}

// Coming back to the window may be a click on one of its buttons: the rows are only rebuilt when
// the folder really changed, or the button would vanish under the click.
async function refreshModelsIfChanged() {
  const seen = () => JSON.stringify([catalog, dirInfo]);
  const before = seen();
  await loadCatalog();
  if (seen() !== before) render();
}

// One consent for the whole list, then the backend takes the models into its line. The end of
// each one comes as an event.
async function downloadModels(list) {
  const ids = list.map((m) => m.id);
  const many = list.length > 1;
  const ok = await confirmDialog({
    title: many ? t("whisperConsentAllTitle") : t("whisperConsentTitle"),
    message: (many ? t("whisperConsentAllBody").replace("{n}", () => String(list.length)) : t("whisperConsentBody").replace("{name}", () => modelName(list[0])))
      .replace("{size}", () => mb(list.reduce((sum, m) => sum + m.bytes, 0))),
    confirmLabel: t("whisperDownload"),
    danger: false,
  });
  if (!ok) return;
  try {
    await invoke("grant_whisper_download_consent", { models: ids });
    setQueue(await invoke("queue_whisper_downloads", { models: ids }));
  } catch (e) {
    errToast(e);
  }
}

// An empty id stops the whole line.
function cancelDownload(id) {
  if (!id || queue.current === id) {
    cancelling = true;
    paintProgress();
  }
  // A failed cancel sends no queue event, so the button would stay disabled for good.
  invoke("cancel_whisper_download", id ? { model: id } : {}).then(setQueue).catch(() => {
    cancelling = false;
    paintProgress();
  });
}

// Takes the line the backend reports and redraws the cards while the window is open.
function setQueue(state) {
  const next = { current: state?.current || null, queued: [...(state?.queued || [])] };
  if (next.current !== queue.current) {
    cancelling = false;
    progress.id = next.current || "";
    progress.done = 0;
    progress.total = catalog?.models.find((m) => m.id === next.current)?.bytes || 0;
  }
  queue = next;
  if (catalog && !$("whisper-models-modal").classList.contains("hidden")) render();
}

// The files the user picked, checked by the backend; what it refused is named with the reason.
async function addCustom() {
  if (picking) return;
  picking = true;
  renderActions();
  let added = false;
  try {
    const paths = await invoke("pick_whisper_model_files");
    if (paths?.length) {
      added = true;
      const res = await invoke("add_whisper_custom_models", { paths });
      for (const r of res?.rejected || []) {
        failToast(t("whisperCustomRejected").replace("{name}", () => r.path.split(/[\\/]/).pop()).replace("{reason}", () => errText(r.error)));
      }
    }
  } catch (e) {
    errToast(e);
  } finally {
    picking = false;
    renderActions();
  }
  if (added) await refreshModels();
}

async function removeCustom(m) {
  const ok = await confirmDialog({
    title: t("whisperRemove"),
    message: t("whisperRemoveConfirm").replace("{name}", () => m.name),
    confirmLabel: t("whisperRemove"),
  });
  if (!ok) return;
  try {
    await invoke("remove_whisper_custom_model", { id: m.id });
  } catch (e) {
    errToast(e);
  }
  await refreshModels();
}

async function useModel(m) {
  if (await persistUiText("whisperModel", m.id)) await refreshModels();
}

async function deleteModel(m) {
  const name = modelName(m);
  const ok = await confirmDialog({
    title: t("whisperDelete"),
    message: t("whisperDeleteConfirm").replace("{name}", () => name),
    confirmLabel: t("whisperDelete"),
  });
  if (!ok) return;
  try {
    await invoke("delete_whisper_model", { model: m.id });
  } catch (e) {
    errToast(e);
  }
  await refreshModels();
}

export async function openWhisperModels() {
  rememberOpener($("whisper-models-modal"));
  $("whisper-models-modal").classList.remove("hidden");
  render();
  startPoll();
  await refreshModels();
  // The line may be running from before the window opened.
  try {
    setQueue(await invoke("whisper_queue_state"));
  } catch {
    // Events keep the picture current from here.
  }
  if (!$("whisper-models-modal").classList.contains("hidden")) $("whisper-models-close-x").focus();
}

export function closeWhisperModels() {
  hideRestoringFocus($("whisper-models-modal"));
  stopPoll();
}

export function wireWhisperModels() {
  $("whisper-models-close-x").addEventListener("click", closeWhisperModels);
  $("whisper-models-modal").addEventListener("pointerdown", (e) => { if (e.target === $("whisper-models-modal")) closeWhisperModels(); });
  // The switch is written by the expert menu, the dictation quick menu or this window: the picture follows.
  document.addEventListener("flag-written", (e) => { if (e.detail?.key === "whisperGpu") { paintHost(); paintGpu(); } });
  listen("whisper-device", (e) => {
    if (e.payload) toast(t(e.payload));
    if (!$("whisper-models-modal").classList.contains("hidden")) refreshModels();
    else catalog = null;
  });
  // A model file deleted or copied in by hand while the window was in the background shows up on return.
  window.addEventListener("focus", () => {
    if (!$("whisper-models-modal").classList.contains("hidden")) refreshModelsIfChanged();
  });
  listen("whisper-queue", (e) => setQueue(e.payload));
  listen("whisper-move", (e) => {
    const p = e.payload || {};
    if (moving) paintMove(p.phase, p.done || 0, p.total || 0);
  });
  listen("whisper-download-progress", (e) => {
    const p = e.payload || {};
    if (progress.id && p.model !== progress.id) return;
    progress.id = p.model;
    progress.done = p.done || 0;
    progress.total = p.total || progress.total;
    paintProgress();
  });
  listen("whisper-download-result", async (e) => {
    const r = e.payload || {};
    // The first model switches dictation to the local engine on the backend side; mirror it here.
    if (r.engine_set) {
      settings.ui_texts = { ...(settings.ui_texts || {}), voiceEngine: "whisper" };
      renderExpert();
    }
    if (r.error && r.error !== CANCELLED) {
      failToast(OWN_MESSAGE.has(r.error) ? errText(r.error) : t("whisperDownloadFailed").replace("{reason}", () => errText(r.error)));
    }
    if ($("whisper-models-modal").classList.contains("hidden")) catalog = null;
    else await refreshModels();
  });
}
