// Screenshot editor: the tool-specific panel and the tool buttons.
import { attachSelectPicker } from "./selectpop.js";
import { numberField } from "./floatShared.js";
import { placePopover } from "./popover.js";
import { enter } from "./motion.js";
import { colorPop, openColorPop, t, withShortcut } from "./core.js";
import { buildSwatches } from "./editor.js";

export function initSnipToolbar(ctx) {
  const { SE, SNIP_EYEDROP_SVG, SNIP_TOOL_SVG, SNIP_WIDTH_PRESETS_OF, snipEditContextEl, snipEditToolList, snipEditToolsEl, snipEditWrap, snipWheelOn } = ctx;
  // ---- contextual (tool-specific) toolbar: only what the active tool understands ----
  function snipEditBuildWidthField(tool, ts) {
    // A plain div, not a <label>: the S/M/L buttons sit before the exact-value field, so a
    // <label> would forward a click on "Width" to the first of them. The field gets its own
    // aria-label instead.
    const wrap = document.createElement("div");
    wrap.className = "snip-edit-field";
    wrap.append(Object.assign(document.createElement("span"), { textContent: t("snipEditWidth") }));
    const row = document.createElement("div");
    row.className = "snip-edit-width-row";
    const presets = SNIP_WIDTH_PRESETS_OF(tool);
    // A size change updates these controls where they stand: rebuilding the panel would move
    // it and drop the focus. They are filled in below, before any click can reach them.
    const presetBtns = [];
    let num = null;
    const syncWidth = (px, fromField) => {
      ts.width = px;
      ctx.snipRememberSize(tool, "width", px);
      presetBtns.forEach((b, i) => b.classList.toggle("sel", presets[i] === px));
      if (!fromField && num) { num.value = String(px); num.numFieldRefresh?.(); }
    };
    // Three visibly different stroke weights, readable at a glance.
    const STROKE_ICON_W = [2.5, 5, 8];
    ["snipEditWidthS", "snipEditWidthM", "snipEditWidthL"].forEach((lab, i) => {
      const px = presets[i];
      const b = document.createElement("button");
      b.type = "button";
      b.className = "snip-edit-width-btn" + (ts.width === px ? " sel" : "");
      b.innerHTML = `<svg viewBox="0 0 20 12" width="20" height="12" aria-hidden="true"><line x1="2" y1="6" x2="18" y2="6" stroke="currentColor" stroke-width="${STROKE_ICON_W[i]}" stroke-linecap="round"/></svg>`;
      b.title = `${t(lab)} (${px}px)`;
      b.setAttribute("aria-label", `${t(lab)} (${px}px)`);
      b.addEventListener("click", () => syncWidth(px, false));
      presetBtns.push(b);
      row.appendChild(b);
    });
    wrap.appendChild(row);
    const control = numberField({
      wheelEnabled: snipWheelOn(),
      value: ts.width, min: 1, max: 80, step: 1, steppers: false,
      onChange: (v) => syncWidth(v, true),
    });
    num = control.querySelector("input");
    num.title = t("snipEditWidthTip");
    num.setAttribute("aria-label", t("snipEditWidthTip"));
    wrap.appendChild(control);
    return wrap;
  }
  // One trigger button (current color) opens a popover with the full palette and eyedropper, so
  // the toolbar stays one row tall.
  const snipColorPop = document.createElement("div");
  snipColorPop.className = "snip-color-pop pop-motion hidden"; // moves from the first opening on
  document.body.appendChild(snipColorPop);
  function closeSnipColorPop() {
    snipColorPop.classList.add("hidden");
  }
  function snipColorPopIsOpen() {
    return !snipColorPop.classList.contains("hidden");
  }
  function openSnipColorPop(anchor, tool, ts) {
    snipColorPop.innerHTML = "";
    const sw = document.createElement("div");
    sw.className = "swatches";
    buildSwatches(sw, ts.color,
      (hex) => { ts.color = hex; if (tool === "text") ctx.snipEditTextToolChanged(); snipEditRenderContext(); closeSnipColorPop(); },
      (anchor2, cur) => openColorPop(anchor2, cur, (hex) => { ts.color = hex; if (tool === "text") ctx.snipEditTextToolChanged(); snipEditRenderContext(); }),
      { noNone: true });
    snipColorPop.appendChild(sw);
    snipColorPop.classList.remove("hidden");
    placePopover(snipColorPop, anchor.getBoundingClientRect(), 6);
  }
  document.addEventListener("pointerdown", (e) => {
    if (!snipColorPopIsOpen()) return;
    if (snipColorPop.contains(e.target)) return;
    if (!colorPop.classList.contains("hidden") && colorPop.contains(e.target)) return;
    if (e.target.closest(".snip-edit-color-trigger")) return;
    closeSnipColorPop();
  });
  function snipEditBuildColorField(tool, ts) {
    const wrap = document.createElement("div");
    wrap.className = "snip-edit-field";
    const trigger = document.createElement("button");
    trigger.type = "button";
    trigger.className = "snip-edit-color-trigger";
    trigger.title = t("snipEditColorTip");
    trigger.setAttribute("aria-label", t("snipEditColor"));
    const chip = document.createElement("span");
    chip.className = "snip-edit-color-chip" + (ts.color ? "" : " none");
    if (ts.color) chip.style.background = ts.color;
    trigger.appendChild(chip);
    trigger.addEventListener("click", () => openSnipColorPop(trigger, tool, ts));
    wrap.appendChild(trigger);
    const eye = document.createElement("button");
    eye.type = "button";
    eye.className = "icon-btn snip-edit-eyedrop" + (SE.eyedropArm === tool ? " active" : "");
    eye.title = t("snipEditEyedropTip");
    eye.setAttribute("aria-label", t("snipEditEyedrop"));
    eye.innerHTML = SNIP_EYEDROP_SVG;
    eye.addEventListener("click", () => { SE.eyedropArm = tool; snipEditRenderContext(); });
    wrap.appendChild(eye);
    return wrap;
  }
  function snipEditBuildToggle(labelText, checked, onChange) {
    const wrap = document.createElement("label");
    wrap.className = "snip-edit-toggle";
    const cb = document.createElement("input");
    cb.type = "checkbox";
    cb.checked = checked;
    cb.addEventListener("change", () => onChange(cb.checked));
    wrap.append(cb, Object.assign(document.createElement("span"), { textContent: labelText }));
    return wrap;
  }
  function snipEditBuildSelectField(labelText, value, options, onChange) {
    const wrap = document.createElement("label");
    wrap.className = "snip-edit-field";
    wrap.append(Object.assign(document.createElement("span"), { textContent: labelText }));
    const select = document.createElement("select");
    select.className = "modal-input snip-edit-select";
    for (const [v, label] of options) {
      select.appendChild(Object.assign(document.createElement("option"), { value: v, textContent: label }));
    }
    select.value = value;
    select.addEventListener("change", () => onChange(select.value));
    attachSelectPicker(select);
    wrap.appendChild(select);
    return wrap;
  }
  function snipEditBuildNumField(labelText, value, min, max, title, onChange, presets) {
    // A real <label> so the input keeps an accessible name from its visible text; the
    // numFieldDec/-Inc/-List buttons below carry an explicit aria-label.
    const wrap = document.createElement("label");
    wrap.className = "snip-edit-field";
    wrap.append(Object.assign(document.createElement("span"), { textContent: labelText }));
    const control = numberField({
      wheelEnabled: snipWheelOn(),
      value, min, max, step: 1, presets, onChange,
      decreaseLabel: t("numFieldDecrease"), increaseLabel: t("numFieldIncrease"), presetsLabel: t("numFieldPresets"),
      decreaseAriaKey: "numFieldDecrease", increaseAriaKey: "numFieldIncrease", presetsAriaKey: "numFieldPresets",
    });
    control.querySelector("input").title = title;
    wrap.appendChild(control);
    return wrap;
  }
  function snipEditBuildDimField(ts) {
    const wrap = document.createElement("div");
    wrap.className = "snip-edit-field";
    wrap.append(Object.assign(document.createElement("span"), { textContent: t("snipEditDim") }));
    const range = document.createElement("input");
    range.type = "range";
    range.min = "10";
    range.max = "90";
    range.step = "5";
    range.value = String(Math.round(ts.dim * 100));
    range.title = t("snipEditDimTip");
    range.addEventListener("input", () => { ts.dim = Number(range.value) / 100; ctx.snipRememberSize("spotlight", "dim", ts.dim); });
    wrap.appendChild(range);
    return wrap;
  }
  // The tool's controls live in a panel under its button. Only the tools with fields
  // get one; the hand and crop tools have nothing to show.
  const SNIP_CTX_INSIDE = "#snip-edit-context, .snip-color-pop, .color-pop, .select-pop, .numfield-pop";
  const SNIP_TEXT_TOOL_BTN = '#snip-edit-tools [data-tool="text"]';
  // Reaching for the panel (or the text tool button that opens it) keeps the text open; it ends
  // with the next press on the canvas, Enter or a tool change.
  function snipEditOnTextBlur(e) {
    if (!SE.textEdit) return;
    const to = e.relatedTarget;
    if (to && to.closest && (to.closest(SNIP_CTX_INSIDE) || to.closest(SNIP_TEXT_TOOL_BTN))) return;
    ctx.snipEditCommitTextInput();
  }
  const snipEditToolHasPanel = (tool) => tool !== "hand" && tool !== "crop";
  function snipEditContextIsOpen() { return !snipEditContextEl.classList.contains("hidden"); }
  function closeSnipEditContext() {
    snipEditContextEl.classList.add("hidden");
    closeSnipColorPop();
  }
  function snipEditPlaceContext() {
    const btn = snipEditToolsEl.querySelector("button.active");
    if (btn) placePopover(snipEditContextEl, btn.getBoundingClientRect(), 6);
  }
  function snipEditOpenContext() {
    if (!snipEditToolHasPanel(SE.tool) || !snipEditContextEl.firstElementChild) { closeSnipEditContext(); return; }
    snipEditPlaceContext();
  }
  // One listener for the editor's lifetime. Capture phase, so the check runs before a control
  // inside the panel rebuilds the panel (a rebuilt control is detached and would look like an
  // outside press). A press on a tool button is handled by that button's own click.
  document.addEventListener("pointerdown", (e) => {
    if (!snipEditContextIsOpen()) return;
    if (e.target.closest?.(SNIP_CTX_INSIDE) || e.target.closest?.("#snip-edit-tools button")) return;
    closeSnipEditContext();
  }, true);
  window.addEventListener("resize", () => { if (SE.active && snipEditContextIsOpen()) snipEditPlaceContext(); });
  function snipEditRenderContext() {
    const box = snipEditContextEl;
    const tool = SE.tool;
    // A panel that closes keeps its controls, so it does not shrink while it fades out.
    if (!snipEditToolHasPanel(tool)) { closeSnipEditContext(); return; }
    box.innerHTML = "";
    const ts = ctx.snipEditToolState(tool);
    if (tool === "text") ctx.snipEditSyncTextToolFrom(ctx.snipEditTextTarget());
    const hasWidth = ["pen", "marker", "line", "arrow", "rect", "ellipse", "step"].includes(tool);
    if (hasWidth) box.appendChild(snipEditBuildWidthField(tool, ts));
    if (hasWidth || tool === "text") box.appendChild(snipEditBuildColorField(tool, ts));
    if (tool === "rect" || tool === "ellipse") {
      box.appendChild(snipEditBuildToggle(t("snipEditFilled"), !!ts.filled, (v) => { ts.filled = v; }));
    }
    if (tool === "text") {
      box.appendChild(snipEditBuildNumField(t("snipEditTextSize"), ts.fontPx, 10, 96, t("snipEditTextSizeTip"), (v) => { ts.fontPx = v; ctx.snipRememberSize("text", "fontPx", v); ctx.snipEditTextToolChanged(); }, [12, 16, 24, 32, 48, 64, 96]));
      box.appendChild(snipEditBuildSelectField(t("snipEditTextBack"), ts.back, [
        ["none", t("optSnipTextBackNone")], ["white", t("optSnipTextBackWhite")], ["plate", t("optSnipTextBackPlate")], ["outline", t("optSnipTextBackOutline")],
      ], (v) => { ts.back = v; ctx.snipEditTextToolChanged(); snipEditRenderContext(); }));
      if (ts.back === "outline") {
        box.appendChild(snipEditBuildNumField(t("snipEditTextOutline"), ts.outlinePx, 1, 12, t("snipEditTextOutlineTip"), (v) => { ts.outlinePx = v; ctx.snipRememberSize("text", "outlinePx", v); ctx.snipEditTextToolChanged(); }));
      }
    }
    if (tool === "pixelate") {
      box.appendChild(snipEditBuildNumField(t("snipEditBlockSize"), ts.blockPx, 4, 64, t("snipEditBlockSizeTip"), (v) => { ts.blockPx = v; ctx.snipRememberSize("pixelate", "blockPx", v); }, [8, 12, 16, 24, 32]));
    }
    if (tool === "spotlight") box.appendChild(snipEditBuildDimField(ts));
    if (snipEditContextIsOpen()) snipEditPlaceContext();
  }

  // ---- toolbar (left): one tool active at a time ----
  function snipEditBuildToolButtons() {
    snipEditToolsEl.innerHTML = "";
    for (const tdef of snipEditToolList()) {
      // Dividers between the drawing tools (pen..step) and the image tools (pixelate/spotlight),
      // and again before the view tool (hand), which does not draw.
      if (tdef.id === "pixelate" || tdef.id === "hand") {
        const sep = document.createElement("span");
        sep.className = "snip-edit-sep";
        sep.setAttribute("aria-hidden", "true");
        snipEditToolsEl.appendChild(sep);
      }
      const b = document.createElement("button");
      b.type = "button";
      b.className = "icon-btn";
      b.dataset.tool = tdef.id;
      b.setAttribute("aria-label", t(tdef.label));
      b.setAttribute("aria-pressed", "false");
      b.innerHTML = SNIP_TOOL_SVG[tdef.id];
      withShortcut(b, `snipTool.${tdef.id}`);
      b.addEventListener("click", () => {
        // A second click on the active tool toggles its panel.
        if (SE.tool === tdef.id && !SE.drag) {
          if (tdef.id === "crop") { SE.cropHintDismissed = false; ctx.snipEditUpdateNudgeHint(); return; }
          if (snipEditContextIsOpen()) closeSnipEditContext(); else snipEditOpenContext();
          return;
        }
        snipEditSetTool(tdef.id);
      });
      snipEditToolsEl.appendChild(b);
    }
  }
  function snipEditRenderToolButtons() {
    for (const b of snipEditToolsEl.children) {
      const on = b.dataset.tool === SE.tool;
      b.classList.toggle("active", on);
      b.setAttribute("aria-pressed", String(on));
    }
  }
  function snipEditSetTool(tool) {
    if (SE.drag) return;
    // Entering the text tool while a text is being edited or selected keeps it (the edit button
    // opens the box and then switches here).
    const keepText = tool === "text" && !!ctx.snipEditTextTarget();
    if (!keepText) ctx.snipEditFinishTextIfOpen();
    SE.eyedropArm = null;
    const replaces = snipEditContextIsOpen() && SE.tool !== tool;
    closeSnipEditContext();
    // A selected shape belongs to its own tool: left behind, its handles would come back later.
    if (SE.selOp && SE.selOp.tool !== tool) SE.selOp = null;
    SE.tool = tool;
    if (keepText) ctx.snipEditSyncTextToolFrom(ctx.snipEditTextTarget());
    else SE.lastNudged = null;
    ctx.snipEditUpdateNudgeHint();
    ctx.snipEditClearLive();
    // Clear a crop-hover cursor left from the previous tool: an inline style outranks the
    // panning class below and the per-tool crosshair default.
    snipEditWrap.style.cursor = "";
    // A grab cursor as soon as the Hand tool is picked, like Space-hold.
    snipEditWrap.classList.toggle("panning", tool === "hand");
    ctx.snipEditSyncCropFromOps();
    snipEditRenderToolButtons();
    snipEditRenderContext();
    snipEditOpenContext();
    // From one tool's panel to the next: the new one fades in under its own button.
    if (replaces && snipEditContextIsOpen()) enter(snipEditContextEl);
    ctx.snipEditRedrawBase(); // toggles the crop-dim pass on/off for the new tool
    if (SE.mode !== "ocr") ctx.snipRememberTool(tool);
    if (keepText) ctx.snipEditShowTextSelection();
  }

  Object.assign(ctx, {
    snipColorPop, closeSnipColorPop, closeSnipEditContext, snipColorPopIsOpen, snipEditBuildToolButtons,
    snipEditContextIsOpen, snipEditOnTextBlur, snipEditRenderContext, snipEditRenderToolButtons, snipEditSetTool,
  });
}
