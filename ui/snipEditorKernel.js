// Screenshot editor kernel: the constants, DOM handles and state every part of the editor shares,
// collected on one ctx object that the other snipEditor modules receive.
import { makeHoldOrTapToggle } from "./floatShared.js";
import { placePopoverAt } from "./popover.js";
import { $, flag, invoke, settings, t, txt } from "./core.js";
import { EXPERT_DROPDOWNS } from "./expertMenuRegistry.js";
import { createSnipDraw } from "./snipDraw.js";

export function createSnipCtx() {
  const ctx = {};
  // The expert switch for the mouse wheel on number fields, read when a field is built.
  const snipWheelOn = () => settings.ui_flags?.numFieldWheel !== false;
  // ==== screenshot editor ====
  // Opens right after a capture and carries its actions in the bottom bar. Pure frontend: it takes a data URL and
  // hands back an edited one. Every knob reads live from the expert menu.
  // Starting sizes of a tool nobody has used yet; afterwards each tool starts at its last used
  // size (ui_texts "snipToolSizes", see snipRememberSize).
  const SNIP_DEFAULT_SIZES = { pen: 6, marker: 18, line: 4, arrow: 4, rect: 4, ellipse: 4, step: 8, textPx: 24, outlinePx: 3, blockPx: 12, dim: 0.55 };
  const SNIP_ARROW_HEAD_SCALE = 3.2;
  const SNIP_SIZE_LIMITS = { width: [1, 80], fontPx: [10, 96], outlinePx: [1, 12], blockPx: [4, 64], dim: [0.1, 0.9] };
  function snipSizesRead() {
    try {
      const all = JSON.parse(txt("snipToolSizes") || "{}");
      return all && typeof all === "object" && !Array.isArray(all) ? all : {};
    } catch (e) { return {}; }
  }
  let snipSizesTimer = 0;
  function snipRememberSize(tool, field, value) {
    const lim = SNIP_SIZE_LIMITS[field];
    const n = Number(value);
    if (!lim || !Number.isFinite(n)) return;
    const all = snipSizesRead();
    const entry = all[tool] && typeof all[tool] === "object" ? all[tool] : {};
    entry[field] = Math.round(Math.min(lim[1], Math.max(lim[0], n)) * 100) / 100;
    all[tool] = entry;
    const json = JSON.stringify(all);
    settings.ui_texts = { ...(settings.ui_texts || {}), snipToolSizes: json };
    clearTimeout(snipSizesTimer);
    snipSizesTimer = setTimeout(() => {
      invoke("set_ui_text", { key: "snipToolSizes", value: json }).catch(() => {});
    }, 400);
  }
  let snipToolTimer = 0;
  function snipRememberTool(tool) {
    settings.ui_texts = { ...(settings.ui_texts || {}), snipLastTool: tool };
    clearTimeout(snipToolTimer);
    snipToolTimer = setTimeout(() => {
      invoke("set_ui_text", { key: "snipLastTool", value: tool }).catch(() => {});
    }, 400);
  }
  const SNIP_EDIT_UNDO_MAX = 50; // undo steps kept per edit
  // Refuse a target this large rather than risk an out-of-memory canvas allocation; far above
  // any real screen resolution.
  const SNIP_SCALE_MAX_AREA = 80_000_000;
  const SNIP_EDIT_SNAP = () => flag("snipEditSnap");
  const SNIP_TEXT_BACK = () => EXPERT_DROPDOWNS.snipTextBack.get();
  // The tool the editor opens with: a fixed expert-menu choice or (default) the tool picked
  // last, kept in ui_texts "snipLastTool". A first open or a stale id falls back to the hand.
  const SNIP_EDIT_DEFAULT_TOOL = () => {
    const pick = txt("snipEditDefaultTool") || "last";
    if (pick !== "last") return pick;
    const last = txt("snipLastTool");
    return SNIP_TOOLS.some((d) => d.id === last) ? last : "hand";
  };
  const SNIP_EDIT_SNAP_TOL = 6; // px (screen)
  const SNIP_DUP_OFFSET_PX = 16;
  // Small / medium / large stroke widths per tool; the middle one is the starting size.
  const SNIP_WIDTH_PRESETS_OF = (tool) => ({
    pen: [2, SNIP_DEFAULT_SIZES.pen, 14],
    marker: [10, SNIP_DEFAULT_SIZES.marker, 28],
    line: [2, SNIP_DEFAULT_SIZES.line, 8],
    arrow: [2, SNIP_DEFAULT_SIZES.arrow, 8],
    rect: [2, SNIP_DEFAULT_SIZES.rect, 8],
    ellipse: [2, SNIP_DEFAULT_SIZES.ellipse, 8],
    step: [4, SNIP_DEFAULT_SIZES.step, 14],
  }[tool] || [2, 4, 8]);
  const SNIP_TOOL_SVG = {
    crop: '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M3 8V3h5M16 3h5v5M21 16v5h-5M8 21H3v-5"/><rect x="8" y="8" width="8" height="8" rx="1" fill="none" stroke="currentColor" stroke-width="1.8" stroke-dasharray="2 2"/></svg>',
    pen: '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M4 20l1-4L15.5 5.5l3 3L8 19l-4 1Z"/><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" d="M13.5 7l3 3"/></svg>',
    marker: '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" stroke-linecap="round" d="M8 14l7-7 3 3-7 7-4 1 1-4Z"/><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" d="M4 21h7"/></svg>',
    line: '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><circle cx="5" cy="19" r="1.6" fill="currentColor"/><circle cx="19" cy="5" r="1.6" fill="currentColor"/><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" d="M6.3 17.7 17.7 6.3"/></svg>',
    arrow: '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M5 19 18 6M11 6h7v7"/></svg>',
    rect: '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><rect x="4" y="6" width="16" height="12" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.8"/></svg>',
    ellipse: '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><ellipse cx="12" cy="12" rx="8" ry="6" fill="none" stroke="currentColor" stroke-width="1.8"/></svg>',
    text: '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" d="M5 5.5h14M12 5.5v13"/></svg>',
    step: '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><circle cx="12" cy="12" r="8" fill="none" stroke="currentColor" stroke-width="1.8"/><text x="12" y="15.5" font-size="9" text-anchor="middle" fill="currentColor" font-family="sans-serif">1</text></svg>',
    pixelate: '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><g fill="currentColor"><rect x="3" y="3" width="7" height="7"/><rect x="14" y="3" width="7" height="7" opacity="0.5"/><rect x="3" y="14" width="7" height="7" opacity="0.5"/><rect x="14" y="14" width="7" height="7"/></g></svg>',
    spotlight: '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><circle cx="12" cy="12" r="5" fill="none" stroke="currentColor" stroke-width="1.8"/><path fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" opacity="0.6" d="M12 1.5v3M12 19.5v3M1.5 12h3M19.5 12h3"/></svg>',
    // Panning as a toolbar entry, for the same gesture as middle-click or holding Space.
    hand: '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M8 13V6a1.5 1.5 0 0 1 3 0v5.5M11 11.2V4.5a1.5 1.5 0 0 1 3 0V11M14 11.3V6a1.5 1.5 0 0 1 3 0v7M17 12.5V9a1.5 1.5 0 0 1 3 0v6c0 3.6-2.2 6.5-6 6.5h-1c-2.7 0-4-.9-5.4-2.8L4.8 15c-.6-.9-.3-1.9.5-2.3.7-.4 1.5-.2 2.1.5L8 14"/></svg>',
  };
  const SNIP_EYEDROP_SVG = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M15 5l4 4-9.5 9.5H5v-4.5L14.5 5Z"/><path fill="none" stroke="currentColor" stroke-width="1.8" d="M13 7l4 4"/></svg>';
  const SNIP_TOOLS = [
    { id: "crop", key: "1", label: "snipToolCrop" },
    { id: "pen", key: "2", label: "snipToolPen" },
    { id: "marker", key: "3", label: "snipToolMarker" },
    { id: "line", key: "4", label: "snipToolLine" },
    { id: "arrow", key: "5", label: "snipToolArrow" },
    { id: "rect", key: "6", label: "snipToolRect" },
    { id: "ellipse", key: "7", label: "snipToolEllipse" },
    { id: "text", key: "8", label: "snipToolText" },
    { id: "step", key: "9", label: "snipToolStep" },
    { id: "pixelate", key: "0", label: "snipToolPixelate" },
    { id: "spotlight", key: "-", label: "snipToolSpotlight" },
    { id: "hand", key: "h", label: "snipToolHand" },
  ];
  // The crop view for text recognition offers only the frame and the hand.
  const SNIP_OCR_TOOLS = ["crop", "hand"];
  const snipEditToolList = () => (SE.mode === "ocr" ? SNIP_TOOLS.filter((d) => SNIP_OCR_TOOLS.includes(d.id)) : SNIP_TOOLS);

  const snipEdit = $("snip-edit");
  const snipEditToolsEl = $("snip-edit-tools");
  const snipEditContextEl = $("snip-edit-context");
  const snipEditWrap = $("snip-edit-canvas-wrap");
  const snipEditStage = $("snip-edit-stage");
  const snipEditBaseCv = $("snip-edit-base");
  const snipEditLiveCv = $("snip-edit-live");
  const snipEditHandlesEl = $("snip-edit-handles");
  const snipEditTextInput = $("snip-edit-text-input");
  const snipEditMeasureEl = $("snip-edit-measure");
  const snipEditNudgeHintEl = $("snip-edit-nudge-hint");
  const snipEditActionsBar = $("snip-edit-apply").parentElement;
  // Right-click menu for duplicating/deleting a shape, built once like the other dynamic
  // popovers.
  const snipCtxPop = document.createElement("div");
  snipCtxPop.className = "ctx snip-ctx-pop hidden";
  snipCtxPop.setAttribute("role", "menu");
  const snipCtxDupBtn = document.createElement("button");
  snipCtxDupBtn.type = "button";
  const snipCtxDelBtn = document.createElement("button");
  snipCtxDelBtn.type = "button";
  snipCtxDelBtn.className = "danger";
  snipCtxPop.append(snipCtxDupBtn, snipCtxDelBtn);
  document.body.appendChild(snipCtxPop);
  let snipCtxOp = null;
  function closeSnipCtxPop() { snipCtxPop.classList.add("hidden"); snipCtxOp = null; }
  function openSnipCtxPop(op, x, y) {
    snipCtxOp = op;
    snipCtxDupBtn.textContent = t("duplicate");
    snipCtxDupBtn.classList.toggle("hidden", op.tool === "spotlight");
    snipCtxDelBtn.textContent = t("delete");
    placePopoverAt(snipCtxPop, x, y);
  }
  snipCtxDupBtn.addEventListener("click", () => {
    const op = snipCtxOp;
    closeSnipCtxPop();
    if (op) ctx.snipEditDuplicateOp(op);
  });
  snipCtxDelBtn.addEventListener("click", () => {
    const op = snipCtxOp;
    closeSnipCtxPop();
    if (op) ctx.snipEditRemoveOp(op);
  });
  document.addEventListener("pointerdown", (e) => {
    if (snipCtxPop.classList.contains("hidden") || snipCtxPop.contains(e.target)) return;
    closeSnipCtxPop();
  });
  const snipEditBaseCtx = snipEditBaseCv.getContext("2d");
  const snipEditLiveCtx = snipEditLiveCv.getContext("2d");

  // SE.ops is the ordered operation list (base image, then every operation in sequence).
  // SE.rawCanvas holds only the untouched capture at native size, so pixelate always samples
  // the base, never already-drawn operations.
  const SE = {
    active: false, img: null, rawCanvas: null, w: 0, h: 0,
    ops: [], redo: [], floor: 0, perTool: {}, tool: SNIP_EDIT_DEFAULT_TOOL(),
    zoom: 1, drag: null, panState: null, spaceDown: false, showRaw: false,
    cropRect: null, cropHintDismissed: false, lastNudged: null, eyedropArm: null, textEdit: null, textStyleRec: null, selOp: null,
    onClose: null, onCancel: null, actions: null, autoSaves: null,
    // "ocr": the crop-only view that picks the area to read (see snipEditOpen), else "".
    mode: "",
    // rev counts every change to the edits, savedRev the revision last written to a file.
    rev: 0, savedRev: 0,
  };

  const {
    snipEditDrawPenOp, snipEditDrawMarkerOp, snipEditDrawLineOp, snipEditDrawArrowOp,
    snipEditDrawRectOp, snipEditDrawEllipseOp, snipEditDrawTextOp, snipEditMeasureTextWidth,
    snipEditDrawPixelate, snipEditDrawSpotlight, snipEditDrawCropDim, snipEditDrawOp, snipEditReleaseMarkerLayer,
  } = createSnipDraw(SE, snipEditBaseCtx, SNIP_DEFAULT_SIZES, SNIP_ARROW_HEAD_SCALE);

  // Hold the toolbar button (or V) to peek at the untouched capture, or tap it to lock the
  // original on screen until pressed again. One control drives both button and key.
  const snipOriginalToggle = makeHoldOrTapToggle((shown) => {
    SE.showRaw = shown;
    ctx.snipEditRedrawBase();
    $("snip-edit-original").classList.toggle("active", shown);
    $("snip-edit-original-badge").classList.toggle("hidden", !shown);
  });

  ctx.snipLiveCopyTimer = 0;
  ctx.snipLiveCopyFailed = false;
  Object.assign(ctx, {
    SE, SNIP_DEFAULT_SIZES, SNIP_DUP_OFFSET_PX, SNIP_EDIT_DEFAULT_TOOL, SNIP_EDIT_SNAP, SNIP_EDIT_SNAP_TOL,
    SNIP_EDIT_UNDO_MAX, SNIP_EYEDROP_SVG, SNIP_SCALE_MAX_AREA, SNIP_SIZE_LIMITS, SNIP_TEXT_BACK, SNIP_TOOL_SVG,
    SNIP_WIDTH_PRESETS_OF, snipCtxPop, snipEdit, snipEditActionsBar, snipEditBaseCtx, snipEditBaseCv,
    snipEditContextEl, snipEditDrawArrowOp, snipEditDrawCropDim, snipEditDrawEllipseOp, snipEditDrawLineOp,
    snipEditDrawMarkerOp, snipEditDrawOp, snipEditDrawPenOp, snipEditDrawPixelate, snipEditDrawRectOp,
    snipEditDrawSpotlight, snipEditDrawTextOp, snipEditHandlesEl, snipEditLiveCtx, snipEditLiveCv, snipEditMeasureEl,
    snipEditMeasureTextWidth, snipEditNudgeHintEl, snipEditReleaseMarkerLayer, snipEditStage, snipEditTextInput,
    snipEditToolList, snipEditToolsEl, snipEditWrap, snipOriginalToggle, snipWheelOn, closeSnipCtxPop, openSnipCtxPop,
    snipRememberSize, snipRememberTool, snipSizesRead,
  });
  return ctx;
}
