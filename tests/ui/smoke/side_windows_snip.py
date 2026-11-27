"""Side-window probes for the screenshot overlay: the colour picker and the region drag."""


# F26: the colour picker runs inside the snip overlay, so this is the only place it
# is observable. A tiny frozen desktop of known pixels is handed to the overlay, then
# the loupe readout is checked against it in all three notations, plus the arrow-key
# nudge, the edge clamp, the click payload and Esc.
PICK_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const until = async (fn) => { for (let i = 0; i < 80 && !fn(); i++) await sleep(50); return fn(); };
  // 8x4 frozen desktop; row 0 is a known colour run, later rows rotate through it.
  const W = 8, H = 4;
  const COLORS = [[26,43,60],[255,0,0],[128,128,128],[255,128,0],[0,0,255],[0,255,0],[1,2,3],[255,255,255]];
  const rgb = new Uint8Array(W * H * 3);
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    const c = COLORS[(x + y) % COLORS.length], i = (y * W + x) * 3;
    rgb[i] = c[0]; rgb[i + 1] = c[1]; rgb[i + 2] = c[2];
  }
  // The overlay background must decode, so paint the same pixels into a data URL.
  const cv = document.createElement('canvas');
  cv.width = W; cv.height = H;
  const ctx = cv.getContext('2d');
  const img = ctx.createImageData(W, H);
  for (let p = 0; p < W * H; p++) {
    img.data[p * 4] = rgb[p * 3]; img.data[p * 4 + 1] = rgb[p * 3 + 1];
    img.data[p * 4 + 2] = rgb[p * 3 + 2]; img.data[p * 4 + 3] = 255;
  }
  ctx.putImageData(img, 0, 0);
  const url = cv.toDataURL('image/png');

  let format = 'hex';
  const seen = [];
  const base = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = async (cmd, args) => {
    seen.push([cmd, args]);
    if (cmd === 'snip_should_begin') return true;
    if (cmd === 'snip_background') {
      return { src: url, is_file: false, width: W, height: H, pick: true, pick_zoom: 6, pick_format: format };
    }
    // The overlay caches ONE patch around the cursor instead of the whole desktop;
    // this mirrors the backend crop, including its refusal of a rect that runs off.
    if (cmd === 'pick_tile') {
      const { x, y, width, height } = args;
      if (x < 0 || y < 0 || x + width > W || y + height > H) return new Uint8Array(0).buffer;
      const out = new Uint8Array(width * height * 3);
      for (let r = 0; r < height; r++) for (let c = 0; c < width; c++) {
        const si = ((y + r) * W + (x + c)) * 3, di = (r * width + c) * 3;
        out[di] = rgb[si]; out[di + 1] = rgb[si + 1]; out[di + 2] = rgb[si + 2];
      }
      return out.buffer;
    }
    if (cmd === 'pick_color') return '#000000';
    return base(cmd, args);
  };
  const called = (cmd) => seen.some((c) => c[0] === cmd);
  const main = () => document.getElementById('pick-main').textContent;
  const alt = () => document.getElementById('pick-alt').textContent;
  const bg = () => document.getElementById('snip-bg').getBoundingClientRect();
  // Aim at the middle of image pixel (px, py) - the same ratio mapping the overlay
  // uses, which is what keeps it exact on a mixed-DPI desktop.
  const moveTo = (px, py) => {
    const r = bg();
    window.dispatchEvent(new MouseEvent('mousemove', { bubbles: true,
      clientX: r.left + (px + 0.5) * r.width / W, clientY: r.top + (py + 0.5) * r.height / H }));
  };
  const key = (k) => window.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true }));
  const session = async (fmt) => {
    format = fmt;
    window.__FIRE__('snip-begin');
    await until(() => document.body.classList.contains('pick'));
    await sleep(120);
  };
  const expect = async (want, what) => {
    const ok = await until(() => main() === want);
    if (!ok) errs.push(what + ': readout is "' + main() + '" instead of "' + want + '"');
  };

  try {
    await until(() => called('pick_tile'));
    if (!called('pick_tile')) errs.push('the picker never fetched a frozen patch');
    // Opening the picker must not pull the whole desktop across - that transfer is
    // what made it slow to start.
    if (called('pick_frame')) errs.push('the picker still transfers the whole frozen desktop');
    if (!document.body.classList.contains('pick')) errs.push('the overlay did not enter pick mode');
    moveTo(1, 0);
    await expect('#FF0000', 'hex');
    if (alt() !== 'rgb(255,0,0)') errs.push('the second readout line is "' + alt() + '" instead of rgb(255,0,0)');
    const loupe = document.getElementById('pick-loupe');
    if (loupe.classList.contains('hidden')) errs.push('the loupe stayed hidden');
    if (document.getElementById('pick-dot').classList.contains('hidden')) errs.push('the crosshair stayed hidden');
    const grid = document.getElementById('pick-grid');
    if (grid.width !== 15 * 6) errs.push('the loupe grid is ' + grid.width + 'px wide, not 15 cells at 6x');
    // The magnified grid must be centred on the picked pixel, not offset by a cell:
    // read the cells back and compare them with the frame they came from.
    const cell = (gx, gy) => {
      const d = grid.getContext('2d').getImageData(gx * 6 + 3, gy * 6 + 3, 1, 1).data;
      return [d[0], d[1], d[2]].join();
    };
    if (cell(7, 7) !== '255,0,0') errs.push('the centre cell of the loupe is ' + cell(7, 7) + ', not the picked pixel');
    if (cell(8, 7) !== '128,128,128') errs.push('the cell right of centre is ' + cell(8, 7) + ', not the next pixel');
    if (cell(6, 7) !== '26,43,60') errs.push('the cell left of centre is ' + cell(6, 7) + ', not the previous pixel');
    if (cell(7, 8) !== '128,128,128') errs.push('the cell below centre is ' + cell(7, 8) + ', not the pixel one row down');
    if (cell(7, 6) !== '0,0,0') errs.push('a cell above the desktop is ' + cell(7, 6) + ' instead of black');
    if (getComputedStyle(document.body).cursor !== 'none') errs.push('the OS cursor is still shown while picking');
    // The masks must be collapsed: a dimmed desktop would not match the colour read.
    if (document.getElementById('snip-mask-top').getBoundingClientRect().height > 0) {
      errs.push('the picker dimmed the desktop it is sampling');
    }
    // Arrow keys nudge exactly one pixel, and stop at the edge instead of wrapping.
    key('ArrowRight');
    await expect('#808080', 'one pixel right');
    key('ArrowLeft'); key('ArrowLeft');
    await expect('#1A2B3C', 'two pixels left');
    key('ArrowLeft');
    await expect('#1A2B3C', 'clamped at the left edge');
    key('ArrowUp');
    await expect('#1A2B3C', 'clamped at the top edge');
    // The hint has to name the controls, zoom included - the wheel is invisible
    // otherwise and the expert slider is not where anyone looks mid-pick.
    const hintTxt = document.getElementById('snip-hint').textContent;
    if (!hintTxt.includes('+/-')) errs.push('the picker hint never mentions zoom: "' + hintTxt + '"');

    // A shorter or longer value must NEVER resize the loupe - it used to jitter as
    // the sampled pixel changed. Measured at one zoom, across all three notations.
    const geo = [];
    const box = () => {
      const r = document.getElementById('pick-loupe').getBoundingClientRect();
      return Math.round(r.width) + 'x' + Math.round(r.height);
    };
    const measure = async (px, want, tag) => { moveTo(px, 0); await expect(want, tag); geo.push([tag, box()]); };
    await measure(6, '#010203', 'hex, dark pixel');
    await measure(7, '#FFFFFF', 'hex, white pixel');

    await session('rgb');
    moveTo(1, 0);
    await expect('rgb(255,0,0)', 'rgb notation');
    if (alt() !== '#FF0000') errs.push('rgb mode shows "' + alt() + '" instead of the hex line');
    await measure(6, 'rgb(1,2,3)', 'rgb, shortest value');
    await measure(7, 'rgb(255,255,255)', 'rgb, longest value');

    await session('hsl');
    moveTo(1, 0);
    await expect('hsl(0,100%,50%)', 'hsl notation');
    moveTo(2, 0);
    await expect('hsl(0,0%,50%)', 'hsl of pure grey');
    moveTo(0, 0);
    await expect('hsl(210,40%,17%)', 'hsl with a real hue');
    await measure(7, 'hsl(0,0%,100%)', 'hsl, short value');
    await measure(0, 'hsl(210,40%,17%)', 'hsl, long value');
    const sizes = [...new Set(geo.map((g) => g[1]))];
    if (sizes.length !== 1) errs.push('the loupe resizes with the value: ' + JSON.stringify(geo));

    // A click copies the pixel under the crosshair, by image coordinate.
    moveTo(3, 0);
    await expect('hsl(30,100%,50%)', 'before the click');
    window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0 }));
    await until(() => called('pick_color'));
    const call = seen.filter((c) => c[0] === 'pick_color').pop();
    if (!call) errs.push('the click never copied a colour');
    else if (call[1].x !== 3 || call[1].y !== 0) {
      errs.push('the click copied pixel ' + call[1].x + ',' + call[1].y + ' instead of 3,0');
    }
    // Nothing about a pick may reach the prompts or the copy history.
    for (const forbidden of ['add_prompt', 'record_copy', 'copy_text', 'copy_prompt']) {
      if (called(forbidden)) errs.push('picking a colour called ' + forbidden);
    }

    // Zoom is reachable from the overlay itself: wheel, or +/- for anyone without one.
    // It starts at the setting and is clamped to the same 4-16x range as the slider.
    await session('hex');
    moveTo(1, 0);
    await expect('#FF0000', 'zoom session');
    const zoom = () => document.getElementById('pick-grid').width / 15;
    const atZoom = async (want, what) => {
      if (!await until(() => zoom() === want)) errs.push(what + ': ' + zoom() + 'x instead of ' + want + 'x');
    };
    await atZoom(6, 'the overlay did not start at the loupeZoom setting');
    const wheel = (dy, n) => {
      for (let i = 0; i < n; i++) {
        window.dispatchEvent(new WheelEvent('wheel', { deltaY: dy, bubbles: true, cancelable: true }));
      }
    };
    wheel(-100, 2);
    await atZoom(8, 'two wheel notches up');
    wheel(100, 3);
    await atZoom(5, 'three wheel notches down');
    wheel(100, 20);
    await atZoom(4, 'the wheel ran past the 4x floor');
    wheel(-100, 30);
    await atZoom(16, 'the wheel ran past the 16x ceiling');
    key('-'); key('-');
    await atZoom(14, 'the - key');
    key('+');
    await atZoom(15, 'the + key');
    // The zoom the user stops on is written back to the expert setting.
    const savedZoom = () => seen.filter((c) => c[0] === 'set_ui_value' && c[1] && c[1].key === 'loupeZoom').pop();
    if (!await until(() => savedZoom())) errs.push('the picker never persisted the zoom it ended on');
    else if (savedZoom()[1].value !== 15) {
      errs.push('the persisted zoom is ' + savedZoom()[1].value + ' instead of 15');
    }

    // A fresh session where the pointer never moves: a click must still take the
    // pixel under the cursor, not the seed the loupe opened on (desktop centre).
    await session('hex');
    await sleep(150); // let the seed's own patch land before the click
    window.dispatchEvent(new MouseEvent('mouseup', {
      bubbles: true, button: 0, clientX: bg().left + 3.5 * bg().width / W, clientY: bg().top + 0.5 * bg().height / H,
    }));
    await until(() => seen.filter((c) => c[0] === 'pick_color').length >= 2);
    const call2 = seen.filter((c) => c[0] === 'pick_color').pop();
    if (call2[1].x !== 3 || call2[1].y !== 0) {
      errs.push('a click with no prior pointer move copied ' + call2[1].x + ',' + call2[1].y + ' instead of the pixel under it (3,0)');
    }

    key('Escape');
    await until(() => called('snip_cancel'));
    if (!called('snip_cancel')) errs.push('Esc did not cancel the picker');
  } catch (e) { errs.push('probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# 501: a real drag over a highlighted window must still crop to the dragged rect,
# never fall back to capturing the whole window or the whole stitched canvas.
# Runs once at 1x and once at a simulated 150 percent display scale (the ratio
# mapping toImg uses is meant to be scale independent, so both must resolve the
# same rect). Shares snip.html with PICK_PROBE above: waits for its own #SMOKE
# element instead of creating a second one, then merges its findings into it.
REGION_PROBE = """
<script>
(() => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const until = async (fn) => { for (let i = 0; i < 80 && !fn(); i++) await sleep(50); return fn(); };
  // PICK_PROBE runs its own long walk on this same page first and only creates
  // #SMOKE at its very end; a plain re-assignment of window.__TAURI__.core.invoke
  // done only after that walk finishes would arrive too late, because snip.js
  // reads the invoke property exactly once, when its deferred module evaluates
  // (right after the document finishes parsing) -- long before either probe
  // script has finished its own async work. The last SYNCHRONOUS assignment
  // before that point wins, so this installs one stable dispatcher right now,
  // synchronously, and simply forwards to whatever was there before (PICK_PROBE
  // own wrapper) until this probe own session is actually ready to run.
  const priorInvoke = window.__TAURI__.core.invoke;
  let seen = null; // non-null only while a region session below is live
  let fullW = 0, fullH = 0;
  const cv = document.createElement("canvas");
  cv.width = 8; cv.height = 4;
  cv.getContext("2d").fillStyle = "#336699";
  cv.getContext("2d").fillRect(0, 0, 8, 4);
  const url = cv.toDataURL("image/png");
  window.__TAURI__.core.invoke = async (cmd, args) => {
    if (!seen) return priorInvoke(cmd, args);
    seen.push([cmd, args]);
    if (cmd === "snip_should_begin") return true;
    if (cmd === "snip_background") {
      return { src: url, is_file: false, width: fullW, height: fullH, pick: false, record: false };
    }
    // One maximized window covering the whole stitched canvas, topmost --
    // exactly what a real desktop hands back when a window fills the screen
    // under the drag.
    if (cmd === "snip_windows") return [{ id: 42, x: 0, y: 0, width: fullW, height: fullH }];
    if (cmd === "capture_region" || cmd === "capture_window") return null;
    return priorInvoke(cmd, args);
  };

  const bg = () => document.getElementById("snip-bg").getBoundingClientRect();
  const called = (cmd) => seen.some((c) => c[0] === cmd);

  const runSession = async (w, h, tag) => {
    fullW = w; fullH = h; seen = [];
    window.__FIRE__("snip-begin");
    await until(() => called("snip_background"));
    await sleep(200); // let snip_windows resolve too

    const r = bg();
    const sx = r.width / fullW, sy = r.height / fullH;
    const wantX = 200, wantY = 200, wantW = 800, wantH = 600;
    const cA = { x: r.left + wantX * sx, y: r.top + wantY * sy };
    const cMid = { x: r.left + 600 * sx, y: r.top + 500 * sy };
    const cB = { x: r.left + (wantX + wantW) * sx, y: r.top + (wantY + wantH) * sy };
    window.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0, clientX: cA.x, clientY: cA.y }));
    window.dispatchEvent(new MouseEvent("mousemove", { bubbles: true, clientX: cMid.x, clientY: cMid.y }));
    window.dispatchEvent(new MouseEvent("mousemove", { bubbles: true, clientX: cB.x, clientY: cB.y }));
    window.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0, clientX: cB.x, clientY: cB.y }));
    await until(() => called("capture_region") || called("capture_window"));
    const call = seen.filter((c) => c[0] === "capture_region" || c[0] === "capture_window").pop();
    if (!call) {
      errs.push(tag + ": no capture command was invoked after the drag over a window");
    } else if (call[0] !== "capture_region") {
      errs.push(tag + ": drag over a maximized window invoked " + call[0] + " instead of capture_region");
    } else {
      const a = call[1];
      const tol = 3;
      if (Math.abs(a.x - wantX) > tol || Math.abs(a.y - wantY) > tol ||
          Math.abs(a.width - wantW) > tol || Math.abs(a.height - wantH) > tol) {
        errs.push(tag + ": capture_region got x=" + a.x + " y=" + a.y + " width=" + a.width + " height=" + a.height +
          " instead of roughly x=" + wantX + " y=" + wantY + " width=" + wantW + " height=" + wantH);
      }
    }
  };

  const untilLong = async (fn) => { for (let i = 0; i < 500 && !fn(); i++) await sleep(50); return fn(); };
  (async () => {
    // Wait for PICK_PROBE own #SMOKE before this dispatcher starts intercepting
    // (seen stays null, so every call above still forwards to priorInvoke), so
    // its long walk keeps seeing exactly the responses it expects.
    await untilLong(() => document.getElementById("SMOKE"));
    try {
      await runSession(1280, 800, "1x scale");
      await runSession(1920, 1200, "150 percent scale");
    } catch (e) { errs.push("region probe: " + e.message); }
    seen = null; // stop intercepting, back to pure pass-through

    const prior = document.getElementById("SMOKE");
    if (prior) {
      let merged = errs;
      try { merged = JSON.parse(prior.textContent).concat(errs); } catch (e) { /* keep just this run own errs */ }
      prior.textContent = JSON.stringify(merged);
    } else {
      const pre = document.createElement("pre");
      pre.id = "SMOKE";
      pre.textContent = JSON.stringify(errs);
      document.body.appendChild(pre);
    }
  })();
})();
</script>
"""
