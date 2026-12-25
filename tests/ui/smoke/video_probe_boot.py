"""First part of the video editor probe: the boot, the shared helpers and the first overlay checks.

The probe is one script split into three string pieces at statement boundaries; video.py joins them."""
from .harness import SIDE_SCAN


# The video editor: the recording is PULLED at boot (video_editor_source), not
# pushed, so the probe only has to wait -- tauri_stub.js's own fixture is a
# 10-minute 1080p30 clip with both a system and a mic track, real enough that a
# populated filmstrip and both waveforms are what "boot finished" looks like.
VIDEO_PROBE_BOOT = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));""" + SIDE_SCAN + """
  const rawKeyCheck = (where) => {
    for (const el of document.querySelectorAll('body *')) {
      if (el.children.length) continue;
      const txt = (el.textContent || '').trim();
      if (/^ve[A-Z][A-Za-z]+$/.test(txt)) errs.push(where + ': a raw i18n key rendered: ' + txt);
    }
  };
  const hitTestable = (el) => {
    const r = el.getBoundingClientRect();
    if (r.width < 4 || r.height < 4) return false;
    const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return !!hit && hit.closest('button') === el;
  };
  const until = async (fn, tries) => {
    for (let i = 0; i < (tries || 60) && !fn(); i++) await sleep(50);
    return fn();
  };
  try {
    // 517-win: the page got the window size this run asked for (the URL hash carries it).
    const asked = location.hash.slice(1).split("x").map(Number);
    if (asked.length === 2 && (window.innerWidth !== asked[0] || window.innerHeight !== asked[1])) {
      errs.push("517-win: the window is " + window.innerWidth + "x" + window.innerHeight + ", this run asked for " + asked.join("x"));
    }
    // The recording itself resolves through invoke calls (fast, deterministic),
    // but the localized text comes from a lazily imported module -- a real
    // async fetch that a flat sleep can race ahead of under the virtual clock
    // (same reasoning FLOAT_PROBE calls out for the pill window) -- and the
    // waveform draw sits behind its own scheduleWaves() timeout on top of that.
    // One combined poll for everything "boot finished" means, rather than a
    // fixed delay that only happens to be long enough some of the time.
    await until(() => {
      const opsHint = document.querySelector('#ve-ops-list p');
      return document.getElementById('ve-stage-msg').classList.contains('hidden') &&
        document.querySelectorAll('#ve-filmstrip .ve-thumb').length > 0 &&
        document.getElementById('ve-wave-sys').width > 10 &&
        document.getElementById('ve-wave-mic').width > 10 &&
        !!opsHint && opsHint.textContent && opsHint.textContent !== 'veOpsEmpty';
    }, 300);
    // ---- the pulled recording loaded into a populated editor ----
    if (!document.getElementById('ve-stage-msg').classList.contains('hidden')) {
      errs.push('the stage never left its loading state');
    }
    if (document.getElementById('ve-duration').textContent !== '10:00.000') {
      errs.push('duration did not render from probe_recording: ' + document.getElementById('ve-duration').textContent);
    }
    if (!document.querySelectorAll('#ve-filmstrip .ve-thumb').length) {
      errs.push('no filmstrip thumbnails rendered from generate_filmstrip');
    }
    // Both canvases carry a hardcoded placeholder width of 10 in the markup, so
    // "still 10" is what an un-rendered waveform looks like, not zero.
    if (document.getElementById('ve-wave-sys').width <= 10) {
      errs.push('the system waveform canvas was never redrawn from generate_waveform_peaks');
    }
    if (document.getElementById('ve-wave-mic').classList.contains('hidden')) {
      errs.push('the mic waveform track stayed hidden although the fixture reports a mic track');
    } else if (document.getElementById('ve-wave-mic').width <= 10) {
      errs.push('the mic waveform canvas was never redrawn from generate_waveform_peaks');
    }
    if (!document.getElementById('ve-ffmpeg-warn').classList.contains('hidden')) {
      errs.push('the ffmpeg-missing banner showed although probe_recording succeeded');
    }
    // ---- 337: the mic track starts muted, the system track does not ----
    if (!document.getElementById('ve-mute-mic').classList.contains('ve-muted-btn')) {
      errs.push('the mic track must start muted in the video editor');
    }
    if (document.getElementById('ve-mute-sys').classList.contains('ve-muted-btn')) {
      errs.push('the system track must not start muted in the video editor');
    }
    // 939: each volume slider carries a short label, and a muted track shows
    // a struck-through icon (so muted and missing no longer look alike).
    {
      const { tx } = await (await import('./i18n.js')).fullTexts('en');
      const labels = [...document.querySelectorAll('.ve-audio-label')].map((l) => l.textContent);
      if (labels.length !== 2 || labels[0] !== tx('veAudioSys') || labels[1] !== tx('veAudioMic')) {
        errs.push('939: the volume labels read ' + JSON.stringify(labels) + ' instead of the system and mic names');
      }
      const shown = (id) => { const e = document.querySelector('#' + id + ' .ve-mute-slash'); return !!e && getComputedStyle(e).display !== 'none'; };
      if (!shown('ve-mute-mic')) errs.push('939: the muted mic shows no strike-through');
      if (shown('ve-mute-sys')) errs.push('939: the live system track shows a strike-through');
      document.getElementById('ve-mute-sys').click();
      await sleep(30);
      if (!shown('ve-mute-sys')) errs.push('939: muting the system track shows no strike-through');
      document.getElementById('ve-mute-sys').click();
      await sleep(30);
      if (shown('ve-mute-sys')) errs.push('939: unmuting the system track left the strike-through');
    }
    document.getElementById('ve-mute-mic').click();
    await sleep(30);
    if (document.getElementById('ve-mute-mic').classList.contains('ve-muted-btn')) {
      errs.push('clicking the mic mute button must mix the mic track back in');
    }
    {
      const shortcutsBtn = document.getElementById('ve-shortcuts');
      const shortcutsModal = document.getElementById('shortcuts-modal');
      if (!shortcutsBtn || !hitTestable(shortcutsBtn)) {
        errs.push('video editor: shortcuts overview button is missing, hidden, or not clickable');
      } else {
        shortcutsBtn.click();
        await sleep(50);
        if (shortcutsModal.classList.contains('hidden')) {
          errs.push('video editor: shortcuts overview did not open');
        } else {
          const keysTab = document.querySelector('#ve-help-nav .ve-help-tab[data-help="keys"]');
          if (keysTab) keysTab.click();
          await sleep(50);
          const rows = shortcutsModal.querySelectorAll('.shortcuts-row');
          if (rows.length === 0) errs.push('video editor: shortcuts overview opened with no rows');
          document.getElementById('shortcuts-modal-close').click();
          await sleep(50);
          if (!shortcutsModal.classList.contains('hidden')) {
            errs.push('video editor: shortcuts overview did not close');
          }
        }
      }
    }
    rawKeyCheck('edit tab');
    sideScan(errs, 'edit tab');

    // ---- numberField's stepper aria-labels used to be set once at
    // construction and never revisited, so a live language switch left them
    // stuck in whatever language was current at boot ----
    // (see numberField's decreaseAriaKey/increaseAriaKey/presetsAriaKey in
    // ui/floatShared.js, wired up here and in ui/main.js so applyI18n()'s
    // existing generic [data-i18n-aria] refresh loop covers them too).
    const cropDecBtn = document.getElementById('ve-crop-x').parentElement.querySelector('.numfield-dec');
    if (cropDecBtn.getAttribute('aria-label') !== 'Decrease value') {
      errs.push('the crop-X stepper did not start with the English aria-label: ' + cropDecBtn.getAttribute('aria-label'));
    }
    if (cropDecBtn.dataset.i18nAria !== 'numFieldDecrease') {
      errs.push('the crop-X stepper has no data-i18n-aria, so its aria-label would go stale on a language switch: ' + cropDecBtn.dataset.i18nAria);
    }
    const speedListBtn = document.getElementById('ve-speed-custom').parentElement.querySelector('.numfield-list');
    if (!speedListBtn || speedListBtn.dataset.i18nAria !== 'numFieldPresets') {
      errs.push('the speed presets stepper has no data-i18n-aria: ' + (speedListBtn && speedListBtn.dataset.i18nAria));
    }

    // ---- the timeline never clips vertically (horizontal scroll is expected) ----
    const timeline = document.getElementById('ve-timeline');
    const track = document.getElementById('ve-track');
    if (track.getBoundingClientRect().height > timeline.getBoundingClientRect().height + 1) {
      errs.push('the timeline track is taller than its own scroller and gets clipped');
    }

    // ---- every tab and toolbar control stays reachable ----
    const controls = [...document.querySelectorAll(
      '.ve-transport button, .ve-tools button, .ve-tabs button, .ve-titlebar button, ' +
      '.ve-audio-group button, .ve-ops-head button')];
    // In the narrow layout the controls scroll under the sticky preview by
    // design, so each one is scrolled into view before it is hit-tested.
    const untestable = [];
    for (const b of controls) {
      b.scrollIntoView({ block: 'nearest' });
      await sleep(30);
      if (!hitTestable(b)) untestable.push(b);
    }
    if (untestable.length) {
      errs.push(untestable.length + ' toolbar control(s) cannot be hit-tested: ' +
        untestable.map((b) => b.id || b.className).join(', '));
    }
    document.querySelector('.ve-main').scrollTop = 0;

    // 933: the narrow layout keeps the preview at 40 % of the height, sticky
    // on top while the controls scroll under it, and the side panel (with the
    // undo/redo row) fits the room below the preview.
    {
      const stage = document.getElementById('ve-stage');
      const stageH = stage.getBoundingClientRect().height;
      if (stageH < 0.4 * window.innerHeight - 1) {
        errs.push('933: the preview is only ' + stageH.toFixed(0) + 'px of a ' + window.innerHeight + 'px window');
      }
      if (window.innerWidth <= 900) {
        const main = document.querySelector('.ve-main');
        main.scrollTop = 1e6;
        await sleep(60);
        const dTop = Math.abs(stage.getBoundingClientRect().top - main.getBoundingClientRect().top);
        if (dTop > 1) errs.push('933: the preview did not stay on top while the controls scrolled (off by ' + dTop.toFixed(1) + 'px)');
        const undo = document.getElementById('ve-undo');
        if (!hitTestable(undo)) errs.push('933: undo is not reachable when the narrow layout is scrolled to the end');
        main.scrollTop = 0;
        await sleep(30);
      }
    }

    // 994: at the side-by-side minimum (920x600) neither the page nor the main area scrolls.
    if (window.innerWidth > 900 && window.innerWidth <= 940) {
      const doc = document.documentElement;
      if (doc.scrollHeight !== window.innerHeight) {
        errs.push('994: the page scrolls at ' + window.innerWidth + 'x' + window.innerHeight + ' (' + doc.scrollHeight + 'px content)');
      }
      const main = document.querySelector('.ve-main');
      if (main.scrollHeight !== main.clientHeight) {
        errs.push('994: the main area scrolls at ' + window.innerWidth + 'x' + window.innerHeight + ' (' + main.scrollHeight + ' vs ' + main.clientHeight + ')');
      }
    }

    // 937: the timeline shows the whole 10-minute recording when it opens
    // (the track no longer gets a floor that makes it wider than the view),
    // and the ruler labels stay apart.
    {
      const tl = document.getElementById('ve-timeline');
      const tr = document.getElementById('ve-track');
      if (tr.getBoundingClientRect().width > tl.clientWidth + 1) {
        errs.push('937: the track is ' + tr.getBoundingClientRect().width.toFixed(0) + 'px in a ' + tl.clientWidth + 'px timeline');
      }
      if (document.getElementById('ve-zoom-val').textContent !== '100%') {
        errs.push('937: the zoom label does not read 100% on open: ' + document.getElementById('ve-zoom-val').textContent);
      }
      const ticks = [...document.querySelectorAll('#ve-ruler .ve-tick')];
      if (ticks.length >= 2) {
        const gap = ticks[1].getBoundingClientRect().left - ticks[0].getBoundingClientRect().left;
        if (gap < 60) errs.push('937: neighbouring ruler labels are only ' + gap.toFixed(0) + 'px apart');
      } else {
        errs.push('937: the ruler shows fewer than two labels');
      }
    }

    // 938: the frame counter reads the word and a 1-based number, compared
    // against the translated string so the probe holds in any boot language.
    {
      const { tx } = await (await import('./i18n.js')).fullTexts('en');
      const frameText = () => document.getElementById('ve-frame').textContent;
      const want = (n) => tx('veFrameNo').replace('{n}', String(n));
      if (frameText() !== want(1)) errs.push('938: the frame counter at the start reads "' + frameText() + '" instead of "' + want(1) + '"');
      document.getElementById('ve-next-frame').click();
      await sleep(60);
      if (frameText() !== want(2)) errs.push('938: one frame on, the counter reads "' + frameText() + '" instead of "' + want(2) + '"');
      document.getElementById('ve-prev-frame').click();
      await sleep(60);
    }

    // 936-wide: the clip start and end fields share a line in every layout,
    // also in the 320 px side panel of the wide layout.
    {
      const a = document.getElementById('ve-trim-start-val').getBoundingClientRect();
      const b = document.getElementById('ve-trim-end-val').getBoundingClientRect();
      if (Math.abs(a.top - b.top) > 2) errs.push('936-wide: the clip start and end fields are on two lines at ' + window.innerWidth + 'px');
    }

    // ---- tabs actually switch panels ----
    document.getElementById('ve-tab-overlays').click();
    await sleep(80);
    if (document.getElementById('ve-panel-overlays').classList.contains('hidden')) {
      errs.push('the Overlays tab did not reveal its panel');
    }
    if (!document.getElementById('ve-panel-edit').classList.contains('hidden')) {
      errs.push('the Edit panel stayed visible under the Overlays tab');
    }

    // ---- 334: one of each overlay kind actually renders in the live-preview
    // layer, not just the edit-handle rectangle ----
    const liveLayer = document.getElementById('ve-overlay-live');
    if (liveLayer.children.length) {
      errs.push('the live overlay preview shows something before any overlay was added');
    }
    const overlayKinds = [
      ['ve-ov-add-image', 've-live-image'],
      ['ve-ov-add-frame', 've-live-frame'],
      ['ve-ov-add-text', 've-live-text'],
      ['ve-ov-add-pixelate', 've-live-pixelate'],
      ['ve-ov-add-spotlight', 've-live-spotlight'],
      ['ve-ov-add-keys', 've-live-keys'],
    ];
    for (const [btnId, liveClass] of overlayKinds) {
      document.getElementById(btnId).click();
      await sleep(30);
      if (!liveLayer.querySelector('.' + liveClass)) {
        errs.push(btnId + ' did not produce a .' + liveClass + ' element in the live overlay preview');
      }
    }
    // 526: an inserted "video" overlay (a picture-in-picture clip, added
    // through "Add a video" -> "As an overlay" rather than one of the plain
    // ADD AN OVERLAY buttons above) used to have no live-preview branch at
    // all in buildLiveOverlayEl -- it rendered fine in export but never
    // showed anything in the editor while working on it.
    document.getElementById('ve-add-video').click();
    await sleep(30);
    document.getElementById('ve-add-video-as-overlay').click();
    await sleep(30);
    if (!liveLayer.querySelector('.ve-live-video')) {
      errs.push('a "video" overlay did not produce a .ve-live-video element in the live overlay preview');
    }
    // Every overlay just defaulted to the clip's [0, ve-duration] range --
    // seeking to the exact start must still keep them all visible (inclusive
    // boundary), proving the gate really reads the range rather than always
    // showing everything regardless of the playhead.
    document.getElementById('ve-tab-edit').click();
    await sleep(30);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Home' }));
    await sleep(30);
    if (liveLayer.children.length !== overlayKinds.length + 1) {
      errs.push('live overlay preview lost overlays at the exact start of their range (playhead 0)');
    }
    document.getElementById('ve-tab-overlays').click();
    await sleep(30);

    // ---- 524: the spotlight dim must be real painted geometry, not a huge
    // box-shadow spread some GPUs drop on real hardware. Select the spotlight
    // row so its edit outline (sized to op.rect, same transform the live
    // preview uses) gives a ground-truth clear rect. The live layer has
    // pointer-events: none (it is never interactive), so elementFromPoint
    // cannot see it -- instead read the actual painted shape back from the
    // computed clip-path: the dim element must cover far more than the clear
    // rect, and the punched-out hole in its clip-path must line up with that
    // same rect. A plain box-shadow spread sets no clip-path and keeps the
    // element itself sized to op.rect, so this fails on the old code.
    {
      const spotlightRowIdx = overlayKinds.findIndex(([id]) => id === 've-ov-add-spotlight');
      const rowsNow = [...document.querySelectorAll('#ve-ov-list .ve-ov-row')];
      const spotRow = rowsNow[spotlightRowIdx];
      if (!spotRow) {
        errs.push('524: could not find the spotlight overlay row to select it');
      } else {
        spotRow.click();
        await sleep(30);
        const clearEl = document.querySelector('.ve-rect-spotlight');
        const liveEl = document.querySelector('.ve-live-spotlight');
        if (!clearEl || !liveEl) {
          errs.push('524: spotlight edit outline or live preview element is missing');
        } else {
          const clear = clearEl.getBoundingClientRect();
          const live = liveEl.getBoundingClientRect();
          const bg = getComputedStyle(liveEl).backgroundColor;
          const parts = bg.match(/rgba?\\(([^)]+)\\)/);
          const nums = parts ? parts[1].split(',').map((s) => parseFloat(s.trim())) : [];
          const alpha = nums.length > 3 ? nums[3] : (bg === 'transparent' ? 0 : 1);
          if (Math.abs(alpha - 0.6) > 0.05) {
            errs.push('524: spotlight live dim background alpha is ' + alpha + ', expected about 0.6 (op.dim)');
          }
          if (live.width < clear.width + 20 || live.height < clear.height + 20) {
            errs.push('524: the spotlight dim element is not larger than its own clear rect (no dim area outside it)');
          }
          const clipPath = getComputedStyle(liveEl).clipPath;
          if (!clipPath || clipPath === 'none') {
            errs.push('524: the spotlight dim has no clip-path, so it cannot punch a clear hole in real geometry');
          } else {
            const pts = [...clipPath.matchAll(/([\\d.]+)px\\s+([\\d.]+)px/g)].map((m) => [parseFloat(m[1]), parseFloat(m[2])]);
            const hole = pts.slice(5, 9);
            if (hole.length < 4) {
              errs.push('524: the spotlight clip-path does not carry a separate hole shape: ' + clipPath);
            } else {
              const xs = hole.map((p) => p[0]), ys = hole.map((p) => p[1]);
              const holeLeft = live.left + Math.min(...xs), holeTop = live.top + Math.min(...ys);
              const holeW = Math.max(...xs) - Math.min(...xs), holeH = Math.max(...ys) - Math.min(...ys);
              const near = (a, b) => Math.abs(a - b) <= 3;
              if (!near(holeLeft, clear.left) || !near(holeTop, clear.top) || !near(holeW, clear.width) || !near(holeH, clear.height)) {
                errs.push('524: the clip-path hole (' + [holeLeft, holeTop, holeW, holeH].map((n) => n.toFixed(1)) +
                  ') does not line up with the clear rect (' + [clear.left, clear.top, clear.width, clear.height].map((n) => n.toFixed(1)) + ')');
              }
            }
          }
        }
      }
    }

    rawKeyCheck('overlays tab');
    sideScan(errs, 'overlays tab');

    // ---- 354: text can be selected in the side panels, not on the drag surfaces ----
    const selectableIds = ['ve-export-dest', 've-trim-start-val'];
    for (const id of selectableIds) {
      const style = getComputedStyle(document.getElementById(id));
      if (style.userSelect === 'none') {
        errs.push('#' + id + ' cannot be text-selected (user-select: none)');
      }
    }
    if (getComputedStyle(document.querySelector('.ve-titlebar')).userSelect !== 'none') {
      errs.push('the titlebar drag surface must stay non-selectable');
    }

    // ---- 355/356: select the text overlay, check it draws once and that a
    // value commit does not steal focus away from the field being edited ----
    const ovRows = [...document.querySelectorAll('#ve-ov-list .ve-ov-row')];
    const textRowIdx = overlayKinds.findIndex(([id]) => id === 've-ov-add-text');
    if (!ovRows[textRowIdx]) {
      errs.push('could not find the text overlay row in the overlay list');
    } else {
      ovRows[textRowIdx].click();
      await sleep(30);
      const textField = document.querySelector('#ve-ov-editor [data-ov-field="text"]');
      if (!textField) {
        errs.push('the text overlay editor has no tracked text-value field');
      } else {
        const before = textField.value;
        const withText = [...document.querySelectorAll('#ve-stage *')].filter((el) => el.textContent === before && el.children.length === 0);
        if (withText.length !== 1) {
          errs.push('expected exactly one element showing the overlay text in #ve-stage, found ' + withText.length);
        }
        textField.focus();
        textField.value = before + '!';
        // Set the caret AFTER the value assignment -- assigning .value itself
        // always snaps the caret to the end, so this reflects where a real
        // typist's cursor sits right before the commit this probe simulates.
        textField.setSelectionRange(2, 2);
        textField.dispatchEvent(new Event('input'));
        textField.dispatchEvent(new Event('change'));
        await sleep(30);
        if (document.activeElement !== textField) {
          errs.push('356: committing a text overlay value moved focus away from the field being edited');
        } else if (textField.selectionStart !== 2) {
          errs.push('356: committing a text overlay value moved the caret in the still-focused field');
        }
      }
      // the currently selected op is text, not spotlight/pixelate -- select the
      // spotlight row to check its rect-tip hint carries no duplicate tooltip
      const spotRowIdx = overlayKinds.findIndex(([id]) => id === 've-ov-add-spotlight');
      if (ovRows[spotRowIdx]) {
        ovRows[spotRowIdx].click();
        await sleep(30);
        const hint = document.querySelector('#ve-ov-editor .modal-hint');
        if (hint && hint.hasAttribute('title')) {
          errs.push('355: the pixelate/spotlight hint still repeats itself as a tooltip');
        }
      }
    }

    // ---- 463: the keys overlay offers all four presets plus a free
    // selection, and switching to the free selection reveals its picker ----
    {
      const keysRowIdx = overlayKinds.findIndex(([id]) => id === 've-ov-add-keys');
      if (!ovRows[keysRowIdx]) {
        errs.push('could not find the keys overlay row in the overlay list');
      } else {
        ovRows[keysRowIdx].click();
        await sleep(30);
        const presetSelect = document.querySelector('#ve-ov-editor select');
        const values = presetSelect ? [...presetSelect.options].map((o) => o.value) : [];
        const expected = ['pressed', 'half', 'full', 'game', 'custom'];
        if (!presetSelect || expected.some((v) => !values.includes(v))) {
          errs.push('463: the keys overlay preset dropdown is missing one of ' + expected.join(', ') + ', got ' + values.join(', '));
        } else {
          presetSelect.value = 'custom';
          presetSelect.dispatchEvent(new Event('change'));
          await sleep(30);
          const picker = document.querySelector('#ve-ov-editor .ve-keys-picker');
          if (!picker || !picker.querySelector('input[type="checkbox"]')) {
            errs.push('463: choosing the custom preset did not reveal the free-selection key picker');
          }
        }
      }
    }

    // ---- 356: dragging an overlay's rectangle updates its X/Y fields in
    // place while a different field in the same panel keeps focus ----
    {
      const imgRowIdx = overlayKinds.findIndex(([id]) => id === 've-ov-add-image');
      if (ovRows[imgRowIdx]) {
        ovRows[imgRowIdx].click();
        await sleep(30);
        const opacityField = document.querySelector('#ve-ov-editor [data-ov-field="opacity"]');
        const xField = document.querySelector('#ve-ov-editor [data-ov-field="rect.x"]');
        const rectEl = document.querySelector('#ve-rects .ve-rect-image');
        if (opacityField && xField && rectEl) {
          opacityField.focus();
          const beforeX = xField.value;
          const box = rectEl.getBoundingClientRect();
          const cx = box.left + box.width / 2, cy = box.top + box.height / 2;
          rectEl.dispatchEvent(new PointerEvent('pointerdown', { clientX: cx, clientY: cy, pointerId: 1, bubbles: true }));
          document.getElementById('ve-rects').dispatchEvent(new PointerEvent('pointermove', { clientX: cx + 20, clientY: cy + 20, pointerId: 1, bubbles: true }));
          document.getElementById('ve-rects').dispatchEvent(new PointerEvent('pointerup', { clientX: cx + 20, clientY: cy + 20, pointerId: 1, bubbles: true }));
          await sleep(30);
          if (document.activeElement !== opacityField) {
            errs.push('356: dragging an overlay rectangle moved focus away from an unrelated field in the same panel');
          }
          if (xField.value === beforeX) {
            errs.push('356: dragging an overlay rectangle did not refresh its own X field');
          }
        } else {
          errs.push('356: could not find the image overlay rect/fields to test the drag path');
        }
      }
    }

    // 370 + 388: the overlay colour dot opens the palette popover; its custom swatch opens the
    // same shared colour popup the main window uses, and picking a hex both updates the
    // live preview and shows on the dot itself.
    {
      ovRows[textRowIdx].click();
      await sleep(30);
      const ovDot = document.querySelector('#ve-ov-editor .color-dot');
      if (!ovDot) errs.push('388: no colour dot in the overlay colour field');
      else ovDot.click();
      await sleep(30);
      const customSwatch = document.querySelector('.color-dot-pop:not(.hidden) .swatch.custom');
      if (!customSwatch) {
        errs.push('370: no custom-colour swatch in the overlay colour row');
      } else {
        customSwatch.click();
        await sleep(30);
        const pop = document.querySelector('.color-pop');
        if (!pop || pop.classList.contains('hidden')) {
          errs.push('370: clicking the custom swatch did not open the shared colour popup');
        } else {
          const hexInput = pop.querySelector('.cp-hex');
          const liveText = document.querySelector('#ve-overlay-live .ve-live-text');
          hexInput.value = '#3fa796';
          hexInput.dispatchEvent(new Event('change', { bubbles: true }));
          await sleep(30);
          if (!liveText) {
            errs.push('370: no .ve-live-text element to check the colour change against');
          } else if (liveText.style.color !== 'rgb(63, 167, 150)') {
            errs.push('370: picking a custom colour did not update the live overlay preview, got ' + liveText.style.color);
          }
          const freshDot = document.querySelector('#ve-ov-editor .color-dot');
          if (!freshDot || freshDot.style.background !== 'rgb(63, 167, 150)') {
            errs.push('370: the colour dot does not show the picked colour after the row refreshes');
          }
          document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
          await sleep(30);
          if (!pop.classList.contains('hidden')) {
            errs.push('370: Escape did not close the shared colour popup');
          }
          if (!document.getElementById('confirm-modal').classList.contains('hidden')) {
            errs.push('370: Escape while the colour popup was open also triggered the close-window confirm dialog');
          }
        }
      }
      // Restore the image overlay selection the later 364/365 checks below
      // depend on -- this block borrowed the text overlay for its own probe.
      const imgRowIdxAgain = overlayKinds.findIndex(([id]) => id === 've-ov-add-image');
      if (ovRows[imgRowIdxAgain]) {
        ovRows[imgRowIdxAgain].click();
        await sleep(30);
      }
    }

    // 364: the shared mouse-only number field, exercised on the still-selected
    // image overlay's opacity control (step 5, presets 25/50/75/100).
    {
      const opacityInput = document.querySelector('#ve-ov-editor [data-ov-field="opacity"]');
      const numfield = opacityInput && opacityInput.closest('.numfield');
      if (!numfield) {
        errs.push('364: could not find the opacity number field to test it');
      } else {
        const inc = numfield.querySelector('.numfield-inc');
        const dec = numfield.querySelector('.numfield-dec');
        const list = numfield.querySelector('.numfield-list');
        // Seed a mid-range value first -- the overlay's default opacity can
        // already sit at this field's max, which would leave + disabled and
        // make the click/hold steps below silent no-ops.
        opacityInput.value = '50';
        opacityInput.dispatchEvent(new Event('change', { bubbles: true }));
        await sleep(10);
        // Click: one pointerdown+up steps by exactly `step` (5).
        const beforeClick = Number(opacityInput.value);
        inc.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerId: 21 }));
        await sleep(10);
        inc.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, pointerId: 21 }));
        await sleep(10);
        if (Number(opacityInput.value) !== beforeClick + 5) {
          errs.push('364: clicking + did not step the opacity field by exactly 5');
        }
        // Hold: still down past the 400ms/60ms repeat threshold must step more
        // than once (using - this time, so it also cannot get stuck at max=100).
        const beforeHold = Number(opacityInput.value);
        dec.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerId: 22 }));
        await sleep(550);
        dec.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, pointerId: 22 }));
        await sleep(10);
        if (Number(opacityInput.value) > beforeHold - 10) {
          errs.push('364: holding - did not repeat-step the opacity field past a single step');
        }
        // Wheel: one wheel tick steps by exactly `step` (5), and must not
        // scroll the panel underneath it.
        const beforeWheel = Number(opacityInput.value);
        opacityInput.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true, deltaY: -100 }));
        await sleep(30);
        if (Number(opacityInput.value) !== beforeWheel + 5) {
          errs.push('364: wheel over the opacity field did not step by exactly 5');
        }
        // Presets: opening the list and picking 100 sets the field to it and
        // closes the popover again.
        if (!list) {
          errs.push('364: the opacity field has no presets button');
        } else {
          list.click();
          await sleep(30);
          const pop = document.querySelector('.numfield-pop');
          const target = pop && [...pop.querySelectorAll('button')].find((b) => b.textContent === '100');
          if (!target) {
            errs.push('364: the opacity presets popover did not offer 100');
          } else {
            target.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerId: 23 }));
            await sleep(30);
            if (Number(opacityInput.value) !== 100) {
              errs.push('364: picking the 100 preset did not set the opacity field to it');
            }
            if (document.querySelector('.numfield-pop')) {
              errs.push('364: picking a preset did not close the popover');
            }
          }
        }
        // At its max (just set to 100 above), + must now be visibly dead.
        if (!inc.disabled) {
          errs.push('364: the + button is not disabled once the opacity field is at its max');
        }
      }
      // The overlay editor column must not scroll sideways at this window's
      // minimum width just because a numfield now lives in it.
      const ovEditor = document.getElementById('ve-ov-editor');
      if (ovEditor && ovEditor.scrollWidth > ovEditor.clientWidth + 1) {
        errs.push('364: a number field overflows the overlay editor column at this window width');
      }
    }

    // 365: wheel-zooming the stage keeps the point under the cursor fixed
    // instead of always zooming to the stage centre. The image overlay's
    // rectangle from the 356 drag above sits off-centre by now -- its own
    // top-left corner is a known, trackable point to zoom onto.
    {
      const rectEl = document.querySelector('#ve-rects .ve-rect-image');
      if (!rectEl) {
        errs.push('365: could not find the image overlay rectangle to test the zoom anchor');
      } else {
        const boxBefore = rectEl.getBoundingClientRect();
        const cx = boxBefore.left, cy = boxBefore.top;
        document.getElementById('ve-stage').dispatchEvent(
          new WheelEvent('wheel', { bubbles: true, cancelable: true, clientX: cx, clientY: cy, deltaY: -100 }));
        await sleep(30);
        // renderRects() rebuilds the rectangle elements on every zoom/pan
        // change, so the original rectEl reference is now detached -- re-query.
        const rectElAfter = document.querySelector('#ve-rects .ve-rect-image');
        const boxAfter = rectElAfter ? rectElAfter.getBoundingClientRect() : { left: NaN, top: NaN };
        const moved = Math.hypot(boxAfter.left - cx, boxAfter.top - cy);
        if (!rectElAfter) {
          errs.push('365: the image overlay rectangle disappeared after zooming the stage');
        } else if (boxAfter.width <= boxBefore.width + 1) {
          errs.push('365: the wheel did not zoom the video stage in');
        } else if (moved >= 2) {
          errs.push('365: zooming the video stage with the wheel did not keep the point under the cursor fixed (moved ' + moved.toFixed(1) + 'px)');
        }
        document.getElementById('ve-preview-zoom-reset')?.click();
        await sleep(30);
      }
    }

"""
