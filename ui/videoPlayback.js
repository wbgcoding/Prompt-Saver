// Video editor: playback and timeline input.
import { videoBox, renderOverlayLive } from "./videoPreview.js";
import { $, MIN_CLIP_MS, VE, clamp, t, toast, videoEl } from "./videoCore.js";
import { commitPendingField, opOf, pushReplacing, selectOp, selectOverlay } from "./videoOps.js";
import { barEls, barOps, keptSegments, msToPx, nextKept, pxToMs, renderPlayhead, renderRegions, setTimeValue, setZoom, speedRate, trackWidth } from "./videoTimeline.js";
import { setTrim } from "./videoEditPanel.js";
import { popIcon } from "./motion.js";

// ---------------------------------------------------------------- playback


export function updatePlayButton() {
  const playing = !videoEl.paused && !videoEl.ended;
  const changed = $("ve-play-icon").classList.contains("hidden") !== playing;
  $("ve-play-icon").classList.toggle("hidden", playing);
  $("ve-pause-icon").classList.toggle("hidden", !playing);
  if (changed) popIcon($(playing ? "ve-pause-icon" : "ve-play-icon"));
  const label = t(playing ? "vePause" : "vePlay");
  $("ve-play").title = label;
  $("ve-play").setAttribute("aria-label", label);
}

export function applyPreviewSpeed() {
  const rate = speedRate();
  const op = opOf("speed");
  // The browser's own limits are narrower than ffmpeg's; the preview shows what
  // it can and the export is unaffected either way.
  videoEl.playbackRate = clamp(rate, 0.0625, 16);
  if ("preservesPitch" in videoEl) videoEl.preservesPitch = op ? op.pitch !== false : true;
  const sys = VE.audio.sys;
  videoEl.muted = sys.mute;
  videoEl.volume = clamp(sys.vol / 100, 0, 1);
}

export function seek(ms, vb) {
  const target = clamp(ms, 0, VE.dur);
  VE.playhead = target;
  videoEl.currentTime = target / 1000;
  renderPlayhead();
  renderOverlayLive(vb);
  keepPlayheadVisible();
}

function keepPlayheadVisible() {
  const view = $("ve-timeline");
  const x = msToPx(VE.playhead);
  const left = view.scrollLeft;
  const right = left + view.clientWidth;
  if (x < left + 20) view.scrollLeft = Math.max(0, x - 40);
  else if (x > right - 20) view.scrollLeft = Math.max(0, x - view.clientWidth + 60);
}

// A single throw must not kill this loop for good (the playhead, time display and live overlay
// would freeze). Reported once, never per frame; the loop always re-arms itself in the finally below.
let tickErrorReported = false;
function noteTickError(err) {
  if (tickErrorReported) return;
  tickErrorReported = true;
  console.error("video editor tick() failed", err);
  toast(t("veTickError"));
}

// Cut regions are skipped seamlessly during playback, so the preview is the finished clip. A
// frame loop rather than the video's timeupdate event, which fires about four times a second,
// long enough to see a cut region play before it is skipped.
export function tick() {
  try {
    if (VE.dur) {
      const now = videoEl.currentTime * 1000;
      const playing = !videoEl.paused;
      // Paused and already in step with the playhead: nothing to do, so an idle
      // editor costs no segment sort and no layout read per frame.
      if (playing || Math.abs(now - VE.playhead) > 0.5) {
        const vb = videoBox();
        if (playing) {
          const segments = keptSegments();
          const last = segments[segments.length - 1];
          if (now >= last.b - 1) {
            videoEl.pause();
            seek(last.b, vb);
          } else {
            const kept = nextKept(now);
            if (kept > now + 1) videoEl.currentTime = kept / 1000;
          }
        }
        if (Math.abs(now - VE.playhead) > 0.5) {
          VE.playhead = now;
          renderPlayhead();
          renderOverlayLive(vb);
          if (!videoEl.paused) keepPlayheadVisible();
        }
      }
    }
  } catch (err) {
    noteTickError(err);
  } finally {
    requestAnimationFrame(tick);
  }
}

export function togglePlay() {
  if (videoEl.paused) {
    const segments = keptSegments();
    const last = segments[segments.length - 1];
    // Play again from the start of the kept range once the end was reached,
    // instead of sitting on the last frame doing nothing.
    if (VE.playhead >= last.b - 1) seek(segments[0].a);
    // A refused play() may leave the element unpaused without any event. An interrupted one
    // has a newer call behind it, which must keep running.
    videoEl.play().catch((err) => {
      if (err.name !== "AbortError") videoEl.pause();
      updatePlayButton();
    });
  } else {
    videoEl.pause();
  }
  updatePlayButton();
}

// A seek draws the overlays before the target frame is decoded; the pixelate preview samples the
// frame itself and needs a second pass.
videoEl.addEventListener("seeked", () => renderOverlayLive(videoBox()));
videoEl.addEventListener("play", updatePlayButton);
videoEl.addEventListener("pause", updatePlayButton);

// ---------------------------------------------------------------- timeline input

const timelineEl = $("ve-timeline");
const regionsEl = $("ve-regions");

function timelineMs(clientX) {
  const rect = $("ve-track").getBoundingClientRect();
  return clamp(pxToMs(clientX - rect.left), 0, VE.dur);
}

// A drag that reaches past the visible timeline keeps scrolling it, faster the further out the
// pointer is, and re-applies the drag at the last pointer position after every step.
const AUTOSCROLL_MAX_PX = 40;
const AUTOSCROLL_TICK_MS = 16;
let dragClientX = 0;
let dragTimer = 0;

function dragAutoscroll() {
  dragTimer = 0;
  if (!VE.drag) return;
  const view = timelineEl.getBoundingClientRect();
  const over = dragClientX < view.left ? dragClientX - view.left : dragClientX > view.right ? dragClientX - view.right : 0;
  if (over) {
    const before = timelineEl.scrollLeft;
    const step = Math.sign(over) * clamp(Math.abs(over) / 4, 2, AUTOSCROLL_MAX_PX);
    timelineEl.scrollLeft = before + step;
    if (timelineEl.scrollLeft !== before) applyTimelineDrag(dragClientX);
  }
  dragTimer = setTimeout(dragAutoscroll, AUTOSCROLL_TICK_MS);
}

function startDragAutoscroll(clientX) {
  dragClientX = clientX;
  if (!dragTimer) dragTimer = setTimeout(dragAutoscroll, AUTOSCROLL_TICK_MS);
}

export function stopDragAutoscroll() {
  if (dragTimer) clearTimeout(dragTimer);
  dragTimer = 0;
}

// A press on the ruler band scrubs; a press anywhere lower on the track starts a selection that
// only counts once the pointer moved a few pixels, so a plain click just sets the playhead.
const DRAG_SLOP_PX = 4;
regionsEl.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  const handle = e.target.closest(".ve-handle");
  // A press the page did not start as a real pointer (a synthetic one) has nothing to capture.
  try { regionsEl.setPointerCapture(e.pointerId); } catch { /* the move and up events still reach the track */ }
  const barEl = e.target.closest(".ve-cut, .ve-ovbar");
  let barOp = barEl && barOps.get(barEl);
  const grip = barOp && e.target.closest(".ve-bar-edge");
  // Read the pressed elements first: confirming a field redraws the bars.
  commitPendingField();
  const ms = timelineMs(e.clientX);
  const trackLeft = $("ve-track").getBoundingClientRect().left;
  if (handle) {
    const trim = opOf("trim") || { startMs: 0, endMs: VE.dur };
    const edge = handle.id === "ve-trim-a" ? "a" : "b";
    // The handle keeps the spot where it was grabbed instead of jumping its centre to the pointer.
    const grabPx = e.clientX - (trackLeft + msToPx(edge === "a" ? trim.startMs : trim.endMs));
    VE.drag = { kind: "trim", edge, grabPx, live: { startMs: trim.startMs, endMs: trim.endMs } };
    startDragAutoscroll(e.clientX);
    return;
  }
  if (barOp) {
    if (barOp.tool === "overlay") {
      const id = barOp.id;
      barOp = VE.ops.find((o) => o.id === id);
      if (!barOp) return;
    }
    if (grip) {
      if (barOp.tool === "overlay") selectOverlay(barOp.id);
      const a = Math.min(barOp.startMs, barOp.endMs), b = Math.max(barOp.startMs, barOp.endMs);
      const edge = grip.dataset.edge;
      const grabPx = e.clientX - (trackLeft + msToPx(edge === "a" ? a : b));
      VE.drag = { kind: "resize", op: barOp, edge, grabPx, live: { startMs: a, endMs: b } };
      startDragAutoscroll(e.clientX);
    } else {
      selectOp(barOp);
      VE.drag = { kind: "bar" };
    }
    return;
  }
  const rulerH = $("ve-ruler").offsetHeight || 18;
  if (e.clientY - $("ve-track").getBoundingClientRect().top < rulerH) {
    VE.drag = { kind: "scrub" };
    seek(ms);
    startDragAutoscroll(e.clientX);
    return;
  }
  VE.drag = { kind: "select", anchor: ms, startX: e.clientX, moved: false };
  startDragAutoscroll(e.clientX);
});

regionsEl.addEventListener("pointermove", (e) => {
  if (!VE.drag) return;
  dragClientX = e.clientX;
  applyTimelineDrag(e.clientX);
});

function applyTimelineDrag(clientX) {
  const drag = VE.drag;
  if (!drag) return;
  const ms = timelineMs(clientX);
  if (drag.kind === "scrub") { seek(ms); return; }
  if (drag.kind === "resize") {
    const grabbed = clamp(pxToMs(clientX - $("ve-track").getBoundingClientRect().left - drag.grabPx), 0, VE.dur);
    if (drag.edge === "a") drag.live.startMs = clamp(grabbed, 0, drag.live.endMs - MIN_CLIP_MS);
    else drag.live.endMs = clamp(grabbed, drag.live.startMs + MIN_CLIP_MS, VE.dur);
    const el = barEls.get(drag.op);
    if (el) {
      el.style.left = `${msToPx(drag.live.startMs)}px`;
      el.style.width = `${Math.max(2, msToPx(drag.live.endMs - drag.live.startMs))}px`;
    }
    return;
  }
  if (drag.kind === "select") {
    if (!drag.moved && Math.abs(clientX - drag.startX) < DRAG_SLOP_PX) return;
    drag.moved = true;
    VE.sel = { a: Math.min(drag.anchor, ms), b: Math.max(drag.anchor, ms) };
    renderRegions();
    return;
  }
  if (drag.kind === "trim") {
    const grabbed = clamp(pxToMs(clientX - $("ve-track").getBoundingClientRect().left - drag.grabPx), 0, VE.dur);
    if (drag.edge === "a") drag.live.startMs = clamp(grabbed, 0, drag.live.endMs - MIN_CLIP_MS);
    else drag.live.endMs = clamp(grabbed, drag.live.startMs + MIN_CLIP_MS, VE.dur);
    $("ve-trim-a").style.left = `${msToPx(drag.live.startMs)}px`;
    $("ve-trim-b").style.left = `${msToPx(drag.live.endMs)}px`;
    setTimeValue($("ve-trim-a"), drag.live.startMs, VE.dur);
    setTimeValue($("ve-trim-b"), drag.live.endMs, VE.dur);
    $("ve-dim-a").style.width = `${msToPx(drag.live.startMs)}px`;
    $("ve-dim-b").style.left = `${msToPx(drag.live.endMs)}px`;
    $("ve-dim-b").style.width = `${Math.max(0, trackWidth() - msToPx(drag.live.endMs))}px`;
  }
}

function endTimelineDrag() {
  const drag = VE.drag;
  if (!drag) return;
  VE.drag = null;
  stopDragAutoscroll();
  if (drag.kind === "resize") {
    const op = drag.op;
    const a = Math.min(op.startMs, op.endMs), b = Math.max(op.startMs, op.endMs);
    // A press on an edge that did not move it is no edit: no undo step, no dirty mark.
    if (drag.live.startMs === a && drag.live.endMs === b) return;
    const match = op.tool === "overlay" ? (o) => o.id === op.id : (o) => o === op;
    // An overlay may have been changed while the edge was held.
    const cur = op.tool === "overlay" ? VE.ops.find(match) || op : op;
    pushReplacing(match, { ...cur, startMs: drag.live.startMs, endMs: drag.live.endMs }, { keepEditor: true });
    return;
  }
  if (drag.kind === "select") {
    if (!drag.moved) seek(drag.anchor);
    else if (VE.sel && VE.sel.b - VE.sel.a < MIN_CLIP_MS) { VE.sel = null; renderRegions(); }
    return;
  }
  if (drag.kind === "trim") {
    // A click on a handle that did not move it is no edit: no undo step, no dirty mark.
    const cur = opOf("trim");
    const a = cur ? cur.startMs : 0, b = cur ? cur.endMs : VE.dur;
    if (drag.live.startMs !== a || drag.live.endMs !== b) setTrim(drag.live.startMs, drag.live.endMs);
  }
}

regionsEl.addEventListener("pointerup", endTimelineDrag);
regionsEl.addEventListener("pointercancel", endTimelineDrag);

// Ctrl+wheel zooms under the pointer; a plain wheel scrolls the timeline
// sideways, which is the only direction it can go.
timelineEl.addEventListener("wheel", (e) => {
  if (e.ctrlKey) {
    e.preventDefault();
    // The zoom keeps the moment under the pointer where it is.
    const delta = e.deltaY || e.deltaX;
    if (delta) setZoom(VE.zoom * (delta < 0 ? 1.25 : 0.8), timelineMs(e.clientX));
  } else if (e.deltaY && !e.shiftKey) {
    e.preventDefault();
    timelineEl.scrollLeft += e.deltaY;
  }
}, { passive: false });
