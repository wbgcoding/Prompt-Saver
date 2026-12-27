// Background jobs popup.
import { $, EMPTY_VALUE, errToast, invoke, listen, failToast, t, toast } from "./core.js";
import { placePopover } from "./popover.js";
import { confirmDialog } from "./dialog.js";
import { errMessageLogged } from "./errors.js";
import { exportAfterMessages } from "./floatShared.js";

// An export finished its clipboard and tile steps. The editor that asked says so itself; only
// when it is gone does this window.
export function showExportAfter(report) {
  if (!report?.editorGone) return;
  for (const text of exportAfterMessages(report, t, (err) => errMessageLogged(err, t, "video"))) toast(text);
}

// ---- Background jobs popover (header button) --------------------------
// The registry lives in Rust (see list_bg_ops/push_bg_op) and is shared with the taskbar
// icon; this only displays it. Export runs in the video-editor window, convert and the
// ffmpeg download can run from here, but every progress event is broadcast app-wide, so
// this window learns about all three the same way.
export const BG_OP_CANCEL_CMD = {
  export: "cancel_export",
  convert: "cancel_recording_convert",
  "ffmpeg-download": "cancel_ffmpeg_download",
  "ocr-index": "cancel_ocr_index_backfill",
};
export function bgKindNoun(kind) {
  if (kind === "export") return t("bgKindExport");
  if (kind === "convert") return t("bgKindConvert");
  if (kind === "ocr-index") return t("bgKindOcrIndex");
  return t("bgKindDownload");
}
// Short present-tense label of a running job; its own strings, because the
// progress sentences carry a placeholder in a language-dependent place.
export function bgOpLabel(kind) {
  if (kind === "export") return t("bgOpLabelExport");
  if (kind === "convert") return t("bgOpLabelConvert");
  if (kind === "ocr-index") return t("bgOpLabelOcrIndex");
  if (kind === "backup") return t("bgOpLabelBackup");
  if (kind === "restore") return t("bgOpLabelRestore");
  if (kind === "import") return t("bgOpLabelImport");
  return t("bgOpLabelDownload");
}
export const bgOpsPop = document.createElement("div");

export function closeBgOpsPop() {
  bgOpsPop.classList.add("hidden");
  bgOpsRows.clear(); // the next opening builds its rows anew, in the language of that moment
}

// Rows of the open popover by job: a progress tick only rewrites the figure, so the focus and a
// click under way on a row's button survive it. A job in another state gets a new row.
const bgOpsRows = new Map(); // id -> { shape, row }
const bgOpShape = (op) => [op.kind, op.state, !!op.cancelled, op.target || "", op.pct != null, op.started_at_ms].join("|");

function paintBgOpPct(pct, op) {
  // A stopped job reached no figure.
  if (op.cancelled) { pct.textContent = EMPTY_VALUE; return; }
  const pctNum = op.state === "done" ? 100 : op.pct != null ? op.pct : null;
  pct.textContent = op.state === "error" ? EMPTY_VALUE : op.state === "done" ? "100%" : (op.pct != null ? `${op.pct}%` : "…");
  if (pctNum == null) return;
  pct.setAttribute("role", "progressbar");
  pct.setAttribute("aria-valuemin", "0");
  pct.setAttribute("aria-valuemax", "100");
  pct.setAttribute("aria-valuenow", String(pctNum));
  pct.setAttribute("aria-valuetext", t("a11yPctOnly").replace("{pct}", String(pctNum)));
}

export function renderBgOpsPop(ops) {
  if (!ops.length) {
    bgOpsRows.clear();
    bgOpsPop.innerHTML = "";
    const empty = document.createElement("div");
    empty.className = "pick-history-empty";
    empty.textContent = t("bgNone");
    bgOpsPop.appendChild(empty);
    return;
  }
  const rows = ops.map((op) => {
    const id = op.id || op.kind;
    const shape = bgOpShape(op);
    const known = bgOpsRows.get(id);
    if (known?.shape === shape) {
      paintBgOpPct(known.row.children[1], op);
      return known.row;
    }
    const row = buildBgOpRow(op);
    bgOpsRows.set(id, { shape, row });
    return row;
  });
  for (const [id, { row }] of bgOpsRows) if (!rows.includes(row)) bgOpsRows.delete(id);
  for (const el of [...bgOpsPop.children]) if (!rows.includes(el)) el.remove();
  // Only a row that is out of place is moved: moving one would drop its focus.
  rows.forEach((row, i) => { if (bgOpsPop.children[i] !== row) bgOpsPop.insertBefore(row, bgOpsPop.children[i] || null); });
}

function buildBgOpRow(op) {
  const row = document.createElement("div");
  row.className = "bg-ops-row";
  const label = document.createElement("span");
  label.className = "bg-ops-label";
  label.textContent = bgOpLabel(op.kind);
  const pct = document.createElement("span");
  pct.className = "bg-ops-pct";
  paintBgOpPct(pct, op);
  row.append(label, pct);
  if (op.target) {
    const openBtn = document.createElement("button");
    openBtn.type = "button";
    openBtn.className = "ghost-btn bg-ops-action";
    openBtn.textContent = t("bgOpenFolder");
    openBtn.addEventListener("click", () => invoke("open_bg_op_folder", { path: op.target }).catch((err) => errToast(err)));
    row.appendChild(openBtn);
  }
  if (op.state === "running" || op.state === "indeterminate") {
    const cancelCmd = BG_OP_CANCEL_CMD[op.kind];
    if (cancelCmd) {
      const cancelBtn = document.createElement("button");
      cancelBtn.type = "button";
      cancelBtn.className = "ghost-btn bg-ops-action";
      cancelBtn.textContent = t("cancel");
      cancelBtn.addEventListener("click", () => {
        // A batch export can show several "export" rows, each with its own generation
        // number in op.id ("export-<n>"); a plain cancel_export() would hit the video
        // editor's last export instead of the clicked row.
        if (op.kind === "export") {
          const generation = Number(op.id.split("-").pop());
          invoke("cancel_export_job", { generation }).catch(() => {});
        } else {
          invoke(cancelCmd).catch(() => {});
        }
      });
      row.appendChild(cancelBtn);
    }
  }
  return row;
}

// Keyed by "id:started_at_ms": the id is unique per job (a batch of exports runs
// several jobs of one kind, possibly started in the same millisecond), and the start
// time tells this toast-once check a NEW run of the same job id from one it showed.
export const bgOpsToasted = new Set();
// The window that started one of these says itself how it ended, also when it failed.
const TOASTED_BY_CALLER = new Set(["backup", "restore", "import"]);
export let bgOpsFirstRun = true;

// list_bg_ops runs on the thread pool, so two calls (a last progress tick and the done
// event) can answer out of order: each call takes a number and an answer older than the
// newest one already applied is dropped, or a stale "running" list would land last.
let bgOpsCallSeq = 0;
let bgOpsAppliedSeq = 0;

export async function refreshBgOps() {
  const seq = ++bgOpsCallSeq;
  let ops = [];
  try { ops = (await invoke("list_bg_ops")) || []; } catch { return; }
  if (seq < bgOpsAppliedSeq) return;
  bgOpsAppliedSeq = seq;
  const running = ops.filter((o) => o.state === "running" || o.state === "indeterminate");
  $("bg-ops-btn").classList.toggle("hidden", running.length === 0);
  $("bg-ops-badge").classList.toggle("hidden", running.length === 0);
  $("bg-ops-badge").textContent = String(running.length);
  if (!bgOpsPop.classList.contains("hidden")) renderBgOpsPop(ops);
  for (const op of ops) {
    if (op.state !== "done" && op.state !== "error") continue;
    const key = `${op.id || op.kind}:${op.started_at_ms}`;
    if (bgOpsToasted.has(key)) continue;
    bgOpsToasted.add(key);
    // First call after load just learns the current state: a job finished
    // before this window ever asked about it does not need a toast for it.
    // Nor does a job the user stopped.
    if (bgOpsFirstRun || op.cancelled || TOASTED_BY_CALLER.has(op.kind)) continue;
    if (op.state === "error") {
      // A conversion shows its failure in the recording's result dialog while that is open.
      if (op.kind !== "convert" || $("rec-modal").classList.contains("hidden")) {
        failToast(t("bgJobFailed").replace("{name}", () => bgKindNoun(op.kind)));
      }
      continue;
    }
    const action = op.target
      ? { label: t("bgOpenFolder"), onClick: () => invoke("open_bg_op_folder", { path: op.target }).catch((err) => errToast(err)) }
      : null;
    toast(t("bgDoneToast").replace("{what}", () => bgKindNoun(op.kind)), action);
  }
  bgOpsFirstRun = false;
}

export function wireBgOps() {
  bgOpsPop.className = "pick-history-pop hidden";
  document.body.appendChild(bgOpsPop);
  document.addEventListener("pointerdown", (e) => {
    if (bgOpsPop.classList.contains("hidden")) return;
    if (!bgOpsPop.contains(e.target) && !e.target.closest("#bg-ops-btn")) closeBgOpsPop();
  });
  $("bg-ops-btn").addEventListener("click", async () => {
    if (!bgOpsPop.classList.contains("hidden")) { closeBgOpsPop(); return; }
    let ops = [];
    try { ops = (await invoke("list_bg_ops")) || []; } catch { /* show empty rather than nothing */ }
    renderBgOpsPop(ops);
    bgOpsPop.classList.remove("hidden");
    placePopover(bgOpsPop, $("bg-ops-btn").getBoundingClientRect());
    // A job may have ended while the list was on its way and the popover still hidden.
    refreshBgOps();
  });
  // push_bg_op (Rust) broadcasts this on every state change: running tick,
  // done, error: regardless of which window (if any) started the job, so this
  // popover stays live without a separate poll timer.
  listen("bg-ops-changed", refreshBgOps);
  listen("video-export-after", (e) => showExportAfter(e.payload));
  // Some Windows builds keep a window out of screenshots after the switch is turned
  // on; the backend says so once when its readback still shows it.
  listen("capture-restart-notice", () => toast(t("allowScreenshotRestart")));
  refreshBgOps();
  listen("bg-quit-requested", async (e) => {
    const n = Number(e.payload) || 0;
    const ok = await confirmDialog({
      title: t("bgTitle"),
      message: t("bgQuitRunning").replace("{n}", String(n)),
      confirmLabel: t("bgQuitAnyway"),
      danger: true,
    });
    if (ok) invoke("confirm_quit_with_running_ops").catch(() => {});
  });
  // The database still owes prompt or trash changes, so closing now may lose them.
  listen("bg-quit-unsaved", async () => {
    const ok = await confirmDialog({
      title: t("persistQuitTitle"),
      message: t("persistQuitUnsaved"),
      confirmLabel: t("bgQuitAnyway"),
      danger: true,
    });
    if (ok) invoke("confirm_quit_with_unsaved").catch(() => {});
  });
}
