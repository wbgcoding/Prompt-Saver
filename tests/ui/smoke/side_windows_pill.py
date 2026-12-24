"""Side-window probes for the floating pill, the folder window and the fill-in window."""

from .harness import SIDE_SCAN


# F25 + F22: the pill window is the only place these two are observable. Both used to
# fail for the same kind of reason -- a drag that never reports its end, and settings
# that were read once when the window opened and never again.
FLOAT_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));""" + SIDE_SCAN + """
  const calls = () => (window.__SMOKE_CALLS__ = window.__SMOKE_CALLS__ || []);
  const args = () => (window.__SMOKE_ARGS__ = window.__SMOKE_ARGS__ || []);
  const until = async (fn) => { for (let i = 0; i < 80 && !fn(); i++) await sleep(50); return fn(); };
  const pill = document.getElementById('pill');
  const down = (opts) => pill.dispatchEvent(new MouseEvent('mousedown', Object.assign(
    { bubbles: true, cancelable: true, button: 0, buttons: 1 }, opts)));
  const move = (opts) => window.dispatchEvent(new MouseEvent('mousemove', Object.assign(
    { bubbles: true, button: 0, buttons: 1 }, opts)));
  const up = () => window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0, buttons: 0 }));
  try {
    // applyPrefs ends by sizing the window, so that call is the signal that the
    // settings are in place. Deliberately NOT the localized labels: those wait on a
    // lazily imported module, and behaviour must never be gated on it.
    await until(() => calls().includes('resize_float_pill'));
    if (!calls().includes('resize_float_pill')) errs.push('the pill never applied its settings');
    sideScan(errs, 'pill');
    // A headless window reports no inner size, so give the ring a known one.
    Object.defineProperty(window, 'innerWidth', { configurable: true, value: 240 });
    Object.defineProperty(window, 'innerHeight', { configurable: true, value: 160 });
    // and a quiet headless frame fires no animation frame, so run the handler on a timer.
    window.requestAnimationFrame = (fn) => setTimeout(fn, 0);
    window.dispatchEvent(new Event('resize'));
    await sleep(200);
    { const rz = parseFloat(getComputedStyle(document.getElementById('resize')).getPropertyValue('--rz'));
      if (Math.abs(rz - 29) > 0.5) errs.push('the pill resize ring is ' + rz + 'px, expected 29px'); }
    // The OS move loop startDragging() hands the window to CONSUMES the button
    // release, so a dragged pill never sees `mouseup`. The merge test therefore has
    // to run off the first later event that reports no button held.
    // Edge resize. Grabbing the ring starts a backend-driven drag (float_resize_start), which
    // reads the real cursor and does all geometry in physical pixels, so the page sends only
    // the grabbed edge. The tracking itself runs in the backend and is a VM check.
    args().length = 0;
    const cat = document.getElementById('rz-catch');
    // The faked 240x160 window: the middle third of its right side is the right edge.
    const cx = 236, cy = 80;
    const ring = () => cat.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0, buttons: 1,
      clientX: cx, clientY: cy, screenX: cx, screenY: cy }));
    // A plain click on the ring must not count as a drag: it would store the box as a chosen size.
    ring();
    up();
    move({ screenX: cx + 40, screenY: cy });
    if (pill.classList.contains('resizing') || args().some((c) => c[0] === 'float_resize_start')) {
      errs.push('a plain click on the resize ring started a resize');
    }
    ring();
    move({ screenX: cx + 40, screenY: cy });
    const starts = args().filter((c) => c[0] === 'float_resize_start').map((c) => c[1]);
    if (!pill.classList.contains('resizing')) {
      errs.push('grabbing the resize ring did not start a resize');
    } else if (!starts.length) {
      errs.push('grabbing the resize ring did not start the backend resize');
    } else {
      const a = starts[0];
      if (!(a.dirX === 1 && a.dirY === 0)) errs.push('the right edge grab sent direction ' + a.dirX + ',' + a.dirY);
      if (a.pill !== null) errs.push('a closed menu must not send a pill box');
    }
    up();
    await sleep(50);
    if (pill.classList.contains('resizing')) errs.push('the resize did not end on mouseup');

    // pill-wrap: a freely sized box wraps the label at word boundaries: a tall, narrow box shows two
    // lines at a larger size than one squeezed line would get, and nothing spills out.
    window.__FIRE__('prompt-updated', { id: 'p0', name: 'Weekly status report', text: 'x' });
    await sleep(50);
    const label = document.getElementById('label');
    const fitBox = async (w, h) => {
      window.__STUB_RESULTS__.float_resize_move = () => [w, h];
      // The backend sizes the window to the box; the headless frame stays put, so the pill
      // takes the box itself.
      pill.style.width = w + 'px';
      pill.style.height = h + 'px';
      ring();
      move({ screenX: cx + 40, screenY: cy });
      await sleep(30);
      up();
      await sleep(50);
      const lh = parseFloat(getComputedStyle(label).lineHeight);
      const fw = parseFloat(label.style.getPropertyValue('--fit-w'));
      return { fs: parseFloat(label.style.fontSize), lines: Math.round((label.clientHeight - 0.4 * parseFloat(label.style.fontSize)) / lh), sw: label.scrollWidth, fw };
    };
    const wide = await fitBox(420, 60);
    if (wide.lines !== 1) errs.push('pill-wrap: a wide free box broke the label into ' + wide.lines + ' lines');
    const tall = await fitBox(110, 150);
    if (tall.lines < 2) errs.push('pill-wrap: a tall narrow free box kept the label on one line (' + tall.fs + 'px)');
    if (tall.sw > tall.fw + 0.5) errs.push('pill-wrap: the wrapped label is wider than its box: ' + tall.sw + ' > ' + tall.fw);
    const flat = await fitBox(110, 40);
    if (!(tall.fs > flat.fs)) errs.push('pill-wrap: wrapping did not give the tall box a larger text: ' + tall.fs + ' vs ' + flat.fs + 'px');
    window.__STUB_RESULTS__.float_resize_move = () => null;
    pill.style.width = '';
    pill.style.height = '';

    // 41: folders must default ON even with folders ABSENT from ui_flags
    // (a fresh install) -- the stub otherwise ships it pre-set true, which cannot
    // tell an inverted default-off check apart from the correct default-on one
    // (both read true). undefined is the one value where they disagree.
    await window.__TAURI__.core.invoke('set_ui_flag', { key: 'folders', enabled: undefined });
    window.__FIRE__('settings-changed');
    await sleep(50);
    calls().length = 0;
    down({ screenX: 100, screenY: 100 });
    move({ screenX: 260, screenY: 180 });
    await until(() => pill.classList.contains('dragging'));
    if (!pill.classList.contains('dragging')) errs.push('a pill press-and-move did not start a window drag');
    if (calls().includes('float_folder_drop')) errs.push('the merge test ran while the pill was still being dragged');
    move({ screenX: 262, screenY: 182, buttons: 0 }); // the release, noticed late
    await until(() => calls().includes('float_folder_drop'));
    if (!calls().includes('float_folder_drop')) {
      errs.push('a finished pill drag never asked the backend to merge');
    }
    if (pill.classList.contains('dragging')) errs.push('the pill stayed marked as dragging');
    // A pill reads the expert settings when it opens, so a feature switched on later
    // only reaches it through `settings-changed` -- without that, drag-out (and the
    // merge above) stay dead on every pill already on screen.
    down({ screenX: 400, screenY: 400, altKey: true });
    if (pill.draggable) errs.push('a pill armed a drag-out although the feature is off');
    up();
    await sleep(150);
    // Flip it exactly the way the main window does, then deliver the broadcast.
    await window.__TAURI__.core.invoke('set_ui_flag', { key: 'dragOut', enabled: true });
    window.__FIRE__('settings-changed');
    await until(() => { down({ screenX: 400, screenY: 400, altKey: true }); const on = pill.draggable; up(); return on; });
    down({ screenX: 400, screenY: 400, altKey: true });
    if (!pill.draggable) errs.push('switching drag-out on never reached a pill that was already open');
    else {
      const ev = new DragEvent('dragstart', { bubbles: true, cancelable: true, dataTransfer: new DataTransfer() });
      pill.dispatchEvent(ev);
      if (!ev.dataTransfer.getData('text/plain')) errs.push('a pill drag-out carried no text');
    }
    up();
    // 43: "hide for now" - a distinct action from Remove, must never touch the
    // permanent toggle_floating command.
    calls().length = 0;
    document.getElementById('menu-hide').click();
    await until(() => calls().includes('hide_float_for_now'));
    if (!calls().includes('hide_float_for_now')) errs.push('menu-hide did not call hide_float_for_now');
    const hideArgs = args().find((c) => c[0] === 'hide_float_for_now');
    if (!hideArgs || hideArgs[1].id !== 'p0') errs.push('menu-hide sent the wrong id: ' + JSON.stringify(hideArgs));
    if (calls().includes('toggle_floating')) errs.push('menu-hide also called the permanent toggle_floating');

    // 427: a synthesised "copy" sound plays through the shared beep helper --
    // exactly once per successful copy, only while the switch is on, never at
    // volume 0. A stand-in AudioContext counts real oscillator starts.
    window.__BEEP_COUNT__ = 0;
    window.AudioContext = window.webkitAudioContext = function () {
      return {
        currentTime: 0,
        createOscillator: () => ({ frequency: { value: 0 }, connect() { return this; }, start() { window.__BEEP_COUNT__++; }, stop() {} }),
        createGain: () => ({ gain: { setValueAtTime() {}, linearRampToValueAtTime() {} }, connect() { return this; } }),
        destination: {},
      };
    };
    // Auto-paste and the copy cooldown belong to a different feature -- both would
    // otherwise swallow the rapid, scripted clicks this test needs. The cooldown is fixed,
    // so each click moves the clock past it instead.
    await window.__TAURI__.core.invoke('set_ui_flag', { key: 'autoPaste', enabled: false });
    const realNow = Date.now.bind(Date);
    let skew = 0;
    Date.now = () => realNow() + skew;
    const pastCooldown = () => { skew += 5000; };
    await window.__TAURI__.core.invoke('set_ui_flag', { key: 'copySound', enabled: true });
    window.__FIRE__('settings-changed');
    await sleep(50);
    pastCooldown(); down({ screenX: 100, screenY: 100 }); up();
    await until(() => window.__BEEP_COUNT__ === 1);
    if (window.__BEEP_COUNT__ !== 1) errs.push('427: copySound on did not play exactly one beep on copy: ' + window.__BEEP_COUNT__);
    pastCooldown(); down({ screenX: 100, screenY: 100 }); up();
    await until(() => window.__BEEP_COUNT__ === 2);
    if (window.__BEEP_COUNT__ !== 2) errs.push('427: a second copy did not play a second beep: ' + window.__BEEP_COUNT__);
    // Volume 0 must play nothing.
    await window.__TAURI__.core.invoke('set_ui_value', { key: 'copySoundVolume', value: 0 });
    window.__FIRE__('settings-changed');
    await sleep(50);
    pastCooldown(); down({ screenX: 100, screenY: 100 }); up();
    await sleep(150);
    if (window.__BEEP_COUNT__ !== 2) errs.push('427: volume 0 still played a beep: ' + window.__BEEP_COUNT__);
    // Switching the option off must play nothing either, even at a normal volume.
    await window.__TAURI__.core.invoke('set_ui_value', { key: 'copySoundVolume', value: 30 });
    await window.__TAURI__.core.invoke('set_ui_flag', { key: 'copySound', enabled: false });
    window.__FIRE__('settings-changed');
    await sleep(50);
    pastCooldown(); down({ screenX: 100, screenY: 100 }); up();
    await sleep(150);
    if (window.__BEEP_COUNT__ !== 2) errs.push('427: copySound off still played a beep: ' + window.__BEEP_COUNT__);
  } catch (e) { errs.push('probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# 851: a pill whose prompt carries a placeholder hands the copy to the main window
# (event "prompt-tray-copy") instead of copying the raw text itself; a plain pill still
# calls copy_prompt. The page names its prompt through __FLOAT_PROMPT_ID__.
FLOAT_VARS_PROBE = """
<script>
(async () => {
  // 851:
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const calls = () => (window.__SMOKE_CALLS__ = window.__SMOKE_CALLS__ || []);
  const args = () => (window.__SMOKE_ARGS__ = window.__SMOKE_ARGS__ || []);
  const until = async (fn) => { for (let i = 0; i < 80 && !fn(); i++) await sleep(50); return fn(); };
  const id = window.__FLOAT_PROMPT_ID__;
  const pill = document.getElementById('pill');
  try {
    await until(() => calls().includes('resize_float_pill') && calls().includes('get_prompt'));
    await sleep(150);
    pill.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0, buttons: 1, screenX: 100, screenY: 100 }));
    window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0, buttons: 0 }));
    await sleep(300);
    const emits = (window.__SMOKE_EMITS__ || []).filter((e) => e[0] === 'prompt-tray-copy');
    const copies = args().filter((c) => c[0] === 'copy_prompt');
    if (id === 'p1') {
      if (emits.length !== 1 || emits[0][1] !== 'p1') errs.push('851: a placeholder pill did not hand the copy to the main window: ' + JSON.stringify(window.__SMOKE_EMITS__));
      if (copies.length) errs.push('851: a placeholder pill copied the raw text itself: ' + JSON.stringify(copies));
    } else {
      if (copies.length !== 1 || copies[0][1].id !== id) errs.push('851: a plain pill did not call copy_prompt once: ' + JSON.stringify(copies));
      if (emits.length) errs.push('851: a plain pill handed its copy to the main window: ' + JSON.stringify(emits));
    }
  } catch (e) { errs.push('851: probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# F25: the folder window is the only place its UI is observable: the closed icon
# (previews + count + label), the grid the window grows into, and Esc collapsing it.
FOLDER_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));""" + SIDE_SCAN + """
  const calls = () => window.__SMOKE_CALLS__ || [];
  const until = async (fn) => { for (let i = 0; i < 80 && !fn(); i++) await sleep(100); return fn(); };
  try {
    // The window loads its state and its translations asynchronously. Wait on the
    // label, which renderIcon fills in the same pass as the previews.
    const ready = await until(() => document.getElementById('fname').textContent !== '');
    if (!ready) errs.push('the folder window never rendered its state');
    const faces = document.querySelectorAll('#preview .folder-face').length;
    if (faces !== 4) errs.push('the closed folder shows ' + faces + ' previews instead of 4');
    // No count badge anywhere on a folder: the member count lives in the tooltip.
    if (document.getElementById('badge') || document.querySelector('.folder-badge')) {
      errs.push('the folder icon still carries a count badge');
    }
    // With the badge gone the tooltip is the only place the folder says what is in
    // it, so it has to name the folder AND its members.
    const iconEl = document.getElementById('icon');
    const tip = (iconEl && iconEl.title) || '';
    if (!tip.includes('Drafts') || !tip.includes('Prompt 1')) {
      errs.push('the folder tooltip does not describe its contents: ' + tip);
    }
    const name = document.getElementById('fname');
    if (name.classList.contains('hidden') || name.textContent !== 'Drafts') {
      errs.push('the folder label is missing: ' + name.textContent);
    }
    sideScan(errs, 'folder, closed');
    // Free resize from ANY edge, exactly like a pill: nothing is drawn for it, so the
    // ring is what this proves. It must change the size and must NOT open the folder
    // (the icon's own press is the open gesture), and the centre must stay free -
    // rz-hole covers it, or dragging the middle would resize instead of moving.
    const grip = document.getElementById('rz-catch');
    const hole = document.getElementById('rz-hole');
    if (!grip || !hole) {
      errs.push('the folder has no resize ring');
    } else {
      const ring = getComputedStyle(document.getElementById('resize')).getPropertyValue('--rz').trim();
      if (!ring || parseFloat(ring) < 8) errs.push('the resize ring has no usable thickness: ' + ring);
      const before = getComputedStyle(document.body).getPropertyValue('--folder-box').trim();
      // The per-frame write of a drag sits inside requestAnimationFrame, which never fires in
      // this frame: the same stand-in the pill probe uses lets it run (put back after the release).
      const realRaf = window.requestAnimationFrame;
      window.requestAnimationFrame = (fn) => setTimeout(fn, 0);
      const scaleCalls = () => (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'set_float_folder_scale');
      const calls0 = scaleCalls().length;
      // Pressed on the bottom-right part of the ring: dragging outward from there grows the folder.
      grip.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0, screenX: 100, screenY: 100, clientX: window.innerWidth - 2, clientY: window.innerHeight - 2 }));
      window.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, buttons: 1, screenX: 148, screenY: 148 }));
      await sleep(60);
      const during = getComputedStyle(document.body).getPropertyValue('--folder-box').trim();
      if (during === before) errs.push('dragging the resize grip did not change the folder size (' + before + ')');
      // A mouse fires far more often than the icon can usefully be redrawn, and a
      // redraw rebuilds every preview face. A burst of moves inside one frame has to
      // collapse into a single repaint - the icon is watched through the ring width,
      // which only renderIcon ever writes.
      let paints = 0;
      const obs = new MutationObserver((recs) => { paints += recs.length; });
      obs.observe(document.body, { attributes: true, attributeFilter: ['style'] });
      for (let i = 1; i <= 50; i++) {
        window.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, buttons: 1, screenX: 148 + i * 2, screenY: 148 + i * 2 }));
      }
      await sleep(60);
      obs.disconnect();
      if (paints > 4) errs.push('50 resize moves repainted the folder ' + paints + ' times');
      if (paints < 1) errs.push('50 resize moves never repainted the folder at all');
      // A drag frame resizes the window only: every call that lacks persist:false rewrites the
      // whole settings block and reloads the open folder, so none may be sent before the release.
      const dragCalls = scaleCalls().slice(calls0);
      if (!dragCalls.length) errs.push('the resize moves never reached the backend');
      const writing = dragCalls.filter((c) => !(c[1] && c[1].persist === false)).length;
      if (writing) errs.push('the resize moves sent ' + writing + ' settings-writing size calls before the release');
      window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0 }));
      await sleep(60);
      window.requestAnimationFrame = realRaf;
      const released = scaleCalls().slice(calls0 + dragCalls.length);
      if (released.length !== 1 || (released[0][1] && released[0][1].persist === false)) {
        errs.push('the release sent ' + released.length + ' size calls instead of exactly one writing call');
      }
      // Skipping repaints is only allowed while the grab lasts: what stays on screen
      // afterwards has to be the size that was stored, not the last one drawn.
      const sent = (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'set_float_folder_scale').pop();
      const settled = getComputedStyle(document.body).getPropertyValue('--folder-box').trim();
      if (!sent) errs.push('the resize never reached the backend');
      else if (settled !== Math.round(96 * sent[1].scale) + 'px') {
        errs.push('the released folder kept a stale size: ' + settled + ' for scale ' + sent[1].scale);
      }
      if (!document.getElementById('pop').classList.contains('hidden')) {
        errs.push('resizing the folder opened it as well');
      }
    }
    // Opening: press and release on the icon, the gesture a click really is here.
    const icon = document.getElementById('icon');
    icon.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
    window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0 }));
    const pop = document.getElementById('pop');
    await until(() => !pop.classList.contains('hidden'));
    if (pop.classList.contains('hidden')) errs.push('clicking the folder did not open it');
    if (!calls().includes('expand_float_folder')) errs.push('opening the folder never resized its window');
    if (!document.body.classList.contains('pop-open')) errs.push('the open folder is not marked open');
    const tiles = [...document.querySelectorAll('#grid .folder-member')];
    if (tiles.length !== 5) errs.push('the open folder shows ' + tiles.length + ' members instead of 5');
    sideScan(errs, 'folder, open');
    { const ex = (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'expand_float_folder').pop();
      const gs = getComputedStyle(document.getElementById('grid'));
      // Measured before the tile and popover spacing became fixed values: at this
      // folder scale the popover gap was 15.25px, the grid padding 25px, the tile gap 20px.
      if (!ex) errs.push('the open folder never asked for its popover gap');
      else if (Math.abs(ex[1].gap - 15.25) > 0.5) errs.push('the folder popover gap is ' + ex[1].gap + 'px, expected 15.25px');
      if (Math.abs(parseFloat(gs.paddingTop) - 25) > 0.5) errs.push('the folder grid padding is ' + gs.paddingTop + ', expected 25px');
      if (Math.abs(parseFloat(gs.rowGap) - 20) > 0.5) errs.push('the folder tile gap is ' + gs.rowGap + ', expected 20px'); }
    if (!tiles.length) {
      errs.push('the open folder rendered no members at all');
    } else {
      if (!tiles[0].title) errs.push('a member tile carries no tooltip');
      if (!tiles[0].querySelector('.member-ok')) errs.push('a member tile has no copy feedback');
      if (!tiles[0].querySelector('.member-face')) errs.push('a member tile renders no face');
      // A member click copies through the same path a pill uses.
      tiles[0].dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
      window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0, clientX: 10, clientY: 10 }));
      await until(() => calls().includes('record_copy'));
      if (!calls().includes('copy_prompt')) errs.push('clicking a member did not copy it');
      if (!calls().includes('record_copy')) errs.push('a copy from a folder was not recorded');

      // 427: same beep helper, same "exactly one per copy, only while on, never
      // at volume 0" contract as a plain pill. clickMember() re-queries the tile
      // by id on every call rather than reusing `tiles[0]` -- each settings-changed
      // fire below reaches folder.js's own listener, which reloads state and (the
      // grid being open) calls renderGrid() again, detaching the old tile node; a
      // dispatchEvent on a detached node never bubbles to the delegated listener,
      // so a stale reference would silently swallow every click here. Outlast the
      // 400ms auto-paste double-click window too -- the member click just above
      // leaves lastClick[id] fresh, and clicking again inside that window pastes
      // instead of copying.
      const memberId = tiles[0].dataset.id;
      await sleep(450);
      window.__BEEP_COUNT__ = 0;
      window.AudioContext = window.webkitAudioContext = function () {
        return {
          currentTime: 0,
          createOscillator: () => ({ frequency: { value: 0 }, connect() { return this; }, start() { window.__BEEP_COUNT__++; }, stop() {} }),
          createGain: () => ({ gain: { setValueAtTime() {}, linearRampToValueAtTime() {} }, connect() { return this; } }),
          destination: {},
        };
      };
      const clickMember = () => {
        const t = document.querySelector(`#grid .folder-member[data-id="${CSS.escape(memberId)}"]`);
        if (!t) { errs.push('427: the member tile disappeared mid-test'); return; }
        skew += 5000; // past the fixed copy cooldown
        t.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
        window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0, clientX: 10, clientY: 10 }));
      };
      await window.__TAURI__.core.invoke('set_ui_flag', { key: 'autoPaste', enabled: false });
      const realNow = Date.now.bind(Date);
      let skew = 0;
      Date.now = () => realNow() + skew;
      await window.__TAURI__.core.invoke('set_ui_flag', { key: 'copySound', enabled: true });
      window.__FIRE__('settings-changed');
      await sleep(50);
      clickMember();
      await until(() => window.__BEEP_COUNT__ === 1);
      if (window.__BEEP_COUNT__ !== 1) errs.push('427: copySound on did not play a beep on a folder-member copy: ' + window.__BEEP_COUNT__);
      await window.__TAURI__.core.invoke('set_ui_value', { key: 'copySoundVolume', value: 0 });
      window.__FIRE__('settings-changed');
      await sleep(50);
      clickMember();
      await sleep(150);
      if (window.__BEEP_COUNT__ !== 1) errs.push('427: volume 0 still played a beep in a folder: ' + window.__BEEP_COUNT__);
      await window.__TAURI__.core.invoke('set_ui_value', { key: 'copySoundVolume', value: 30 });
      await window.__TAURI__.core.invoke('set_ui_flag', { key: 'copySound', enabled: false });
      window.__FIRE__('settings-changed');
      await sleep(50);
      clickMember();
      await sleep(150);
      if (window.__BEEP_COUNT__ !== 1) errs.push('427: copySound off still played a beep in a folder: ' + window.__BEEP_COUNT__);
    }
    // 851-folder: a member whose prompt carries a placeholder hands the copy to the main
    // window; no raw-text copy_prompt for it. (p1 is such a member, p0 stayed plain above.)
    { const t1 = document.querySelector('#grid .folder-member[data-id="p1"]');
      if (!t1) {
        errs.push('851-folder: the placeholder member is missing');
      } else {
        const before = (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'copy_prompt' && c[1].id === 'p1').length;
        window.__SMOKE_EMITS__ = [];
        t1.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
        window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0, clientX: 10, clientY: 10 }));
        await sleep(300);
        const after = (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'copy_prompt' && c[1].id === 'p1').length;
        const em = (window.__SMOKE_EMITS__ || []).filter((e) => e[0] === 'prompt-tray-copy');
        if (after !== before) errs.push('851-folder: a placeholder member copied the raw text itself');
        if (em.length !== 1 || em[0][1] !== 'p1') errs.push('851-folder: a placeholder member did not hand the copy to the main window: ' + JSON.stringify(window.__SMOKE_EMITS__));
      } }
    // 43: "hide for now" - a distinct action from Dissolve, must never touch the
    // permanent dissolve_float_folder command.
    window.__SMOKE_CALLS__.length = 0;
    document.getElementById('menu-hide').click();
    await until(() => calls().includes('hide_float_for_now'));
    if (!calls().includes('hide_float_for_now')) errs.push('menu-hide did not call hide_float_for_now');
    const hideArgs = (window.__SMOKE_ARGS__ || []).find((c) => c[0] === 'hide_float_for_now');
    if (!hideArgs || hideArgs[1].id !== 'f1') errs.push('menu-hide sent the wrong id: ' + JSON.stringify(hideArgs));
    if (calls().includes('dissolve_float_folder')) errs.push('menu-hide also called the permanent dissolve_float_folder');
    // Esc collapses it again and shrinks the window back to the icon.
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await until(() => pop.classList.contains('hidden'));
    if (!pop.classList.contains('hidden')) errs.push('Esc did not collapse the folder');
    if (document.body.classList.contains('pop-open')) errs.push('the collapsed folder is still marked open');
    if (!calls().includes('collapse_float_folder')) errs.push('collapsing never shrank the window back');
    // Window geometry commands keep their order. A member dragged out reloads the folder, which
    // re-sends the expand, while the blur of that same drag collapses it: if the collapse is
    // answered first, the window stays at popover size with nothing painted over a desktop it
    // now blocks. The expand is slow here and the collapse instant; the fade before a blur
    // close is 150 ms, so the expand has to outlast that to still be in flight when the
    // collapse is sent.
    icon.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
    window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0 }));
    const fastUntil = async (fn) => { for (let i = 0; i < 400 && !fn(); i++) await sleep(5); return fn(); };
    await fastUntil(() => document.body.classList.contains('pop-open'));
    await sleep(50);
    const expandCount = () => (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'expand_float_folder').length;
    const expandsBefore = expandCount();
    window.__STUB_DELAY_MS__ = { expand_float_folder: 400, collapse_float_folder: 0 };
    window.__SMOKE_RESOLVED__ = [];
    window.__FIRE__('folder-changed', null);
    const resent = await fastUntil(() => expandCount() > expandsBefore);
    if (!resent) errs.push('a folder change did not re-send the expand of the open grid');
    window.dispatchEvent(new Event('blur'));
    await sleep(900);
    window.__STUB_DELAY_MS__ = {};
    const geomOrder = (window.__SMOKE_RESOLVED__ || []).filter((c) => c === 'expand_float_folder' || c === 'collapse_float_folder').join(',');
    if (geomOrder !== 'expand_float_folder,collapse_float_folder') {
      errs.push('the collapse was answered before the expand still in flight: ' + geomOrder);
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# The standalone fill-in window: it renders the rows the main window handed over,
# answers with what was typed, and treats Esc / a click outside as a cancel.
VARS_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  try {
    await sleep(300);
    const rows = [...document.querySelectorAll('#fields .vars-row')];
    if (rows.length !== 2) errs.push('the window rendered ' + rows.length + ' rows instead of 2');
    if (!document.getElementById('title').textContent.trim()) errs.push('the window shows no title');
    if (!document.getElementById('ok').textContent.trim()) errs.push('the confirm button has no label');
    if (!document.getElementById('cancel').textContent.trim()) errs.push('the cancel button has no label');
    const text = rows[0] && rows[0].querySelector('input[type=text]');
    if (!text) errs.push('the free-text row has no input');
    else if (text.value !== 'roadmap') errs.push('the remembered value was not filled in: ' + text.value);
    if (!rows[0] || !rows[0].querySelector('input[type=checkbox]')) {
      errs.push('the free-text row has no remember switch');
    }
    // The window asks to be exactly as tall as its form: a request smaller than the
    // content leaves a scrollbar on a form that would fit on screen.
    const fits = (window.__SMOKE_ARGS__ || []).filter(([c]) => c === 'var_window_fit');
    const fields = document.getElementById('fields');
    // Measured independently of vars.js: the list at its natural height, unclipped.
    const boxH = fields.clientHeight;
    fields.style.flex = 'none';
    fields.style.overflow = 'visible';
    const needed = window.innerHeight - boxH + fields.offsetHeight;
    fields.style.flex = '';
    fields.style.overflow = '';
    if (!fits.length) errs.push('the window never asked to fit its content');
    else if (!(fits[fits.length - 1][1].height >= needed)) {
      errs.push('the fit request ' + fits[fits.length - 1][1].height + ' is shorter than the form (' + needed + ')');
    }
    // The width follows the content: this short form asks for less than the 340 px the
    // window opens at, yet enough for both buttons side by side.
    const fitW = fits.length ? fits[fits.length - 1][1].width : undefined;
    const actions = document.querySelector('.vars-actions');
    const buttonsW = [...actions.children].reduce((s, b) => s + b.offsetWidth, 0) + 6 + 2 * 12 + 2 * 6;
    if (!(fitW < 340)) errs.push('the short form did not ask for a narrower window: ' + fitW);
    else if (!(fitW >= buttonsW)) errs.push('the width request ' + fitW + ' is narrower than the buttons (' + buttonsW + ')');
    // The choice row must NOT be a native <select> - its OS popup would blur (and
    // therefore cancel) this window.
    if (rows[1] && rows[1].querySelector('select')) errs.push('a choice row uses a native select');
    const choice = rows[1] && rows[1].querySelector('.vars-choice-btn');
    const list = rows[1] && rows[1].querySelector('.vars-choice-list');
    if (!choice || !list) {
      errs.push('the choice row has no in-window dropdown');
    } else {
      if (choice.textContent !== 'casual') errs.push('the choice row did not preselect its value');
      choice.click();
      await sleep(120);
      if (list.classList.contains('hidden')) errs.push('the choice dropdown did not open');
      // The open list in the last row must not end below the field list unseen: the
      // window asks for the height it sticks out by.
      const over = list.getBoundingClientRect().bottom - fields.getBoundingClientRect().bottom;
      const lastFit = (window.__SMOKE_ARGS__ || []).filter(([c]) => c === 'var_window_fit').at(-1);
      if (over > 0 && !(lastFit && lastFit[1].height >= window.innerHeight + over)) {
        errs.push('the open dropdown sticks out ' + Math.round(over) + ' px and the window did not grow for it');
      }
      const items = [...list.querySelectorAll('.vars-choice-item')];
      if (items.map(i => i.textContent).join(',') !== 'formal,casual,witty') {
        errs.push('the choice dropdown lists the wrong options');
      }
      items[2] && items[2].click();
      await sleep(120);
      if (!list.classList.contains('hidden')) errs.push('picking an option left the dropdown open');
      if (choice.textContent !== 'witty') errs.push('the pick did not land in the button');
      // 58: Enter landing on a choice control (the button, or a focused item in an
      // open list) must not be hijacked into an immediate whole-window confirm --
      // it belongs to that control alone (open the list / pick the item).
      choice.click();
      await sleep(120);
      window.__VAR_RESULT__ = undefined;
      const firstItem = list.querySelector('.vars-choice-item');
      (firstItem || choice).dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
      await sleep(80);
      if (window.__VAR_RESULT__ !== undefined) {
        errs.push('Enter on a choice control confirmed the whole window instead of staying local to it');
      }
      if (!list.classList.contains('hidden')) choice.click(); // close it again for what follows
      await sleep(80);
    }
    if (text) text.value = 'Rust';
    // Nothing may have been sent before the user confirms.
    if (window.__VAR_RESULT__ !== undefined) errs.push('the window answered before it was confirmed');
    document.getElementById('ok').click();
    await sleep(200);
    let answer = null;
    try { answer = JSON.parse(window.__VAR_RESULT__ || 'null'); } catch (e) { answer = null; }
    if (!answer) errs.push('confirming sent no answer');
    else {
      if (answer.values.join('|') !== 'Rust|witty') errs.push('the answer carries ' + answer.values.join('|'));
      if (answer.remember[0] !== true) errs.push('the remember switch was not reported');
    }
    // One answer only: Esc after a confirm must not send a cancel on top of it.
    window.__VAR_RESULT__ = 'SENTINEL';
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    window.dispatchEvent(new Event('blur'));
    await sleep(150);
    if (window.__VAR_RESULT__ !== 'SENTINEL') errs.push('the window answered a second time');
  } catch (e) { errs.push('probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""
