"""Side-window probes for the launcher, the tray menu and the recorder bar."""


LAUNCHER_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  try {
    await sleep(500);
    const search = document.getElementById('search');
    if (!search.placeholder.trim()) errs.push('the search field has no placeholder');
    const rows = () => [...document.querySelectorAll('#results .launcher-row')];
    if (!rows().length) errs.push('the empty-query default list shows nothing');
    if (rows().length > 8) errs.push('the default list is not capped at 8');
    // 944-dg: a footer names the launcher's keys, built from the shortcut table,
    // and it sits fully inside the card at the launcher's own size.
    {
      const keys = document.getElementById('keys');
      const kbds = keys ? [...keys.querySelectorAll('kbd')].map((k) => k.textContent) : [];
      const arrows = String.fromCharCode(0x2191, 0x2193);
      if (kbds.join('|') !== 'Enter|' + arrows + '|ESC') errs.push('944-dg: the footer keys read ' + JSON.stringify(kbds));
      if (keys) {
        const kr = keys.getBoundingClientRect();
        const cr = document.getElementById('card').getBoundingClientRect();
        if (kr.height <= 0 || kr.left < cr.left || kr.right > cr.right || kr.bottom > cr.bottom + 0.5) errs.push('944-dg: the footer is not fully inside the card');
        const items = [...keys.children];
        if (items.length !== 3 || items.some((s) => s.textContent.trim().length <= s.querySelector('kbd').textContent.length)) errs.push('944-dg: a footer key has no word next to it');
      }
    }
    // A query nothing matches shows the empty-state text, not a stale row.
    search.value = 'zzzznomatch';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    await sleep(50);
    if (rows().length) errs.push('a query with no matches still shows rows');
    const empty = document.getElementById('empty');
    if (empty.classList.contains('hidden') || !empty.textContent.trim()) {
      errs.push('the no-matches state has no visible message');
    }
    // p1's TEXT (not its name) carries the only "Translate" in the fixture, so a
    // hit here proves the body is searched too, not just the name.
    search.value = 'Translate';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    await sleep(50);
    if (rows().length !== 1) errs.push('searching "Translate" found ' + rows().length + ' rows instead of 1');
    else if (rows()[0].dataset.id !== 'p1') errs.push('the wrong prompt matched: ' + rows()[0].dataset.id);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await sleep(50);
    if (window.__LAUNCHER_SELECTED__ !== 'p1') {
      errs.push('Enter did not select the highlighted row: ' + window.__LAUNCHER_SELECTED__);
    }
    // "One action ever" - same guard vars.js uses (see its own SENTINEL check): a
    // stray Escape after a real selection must never ALSO fire launcher_close.
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await sleep(50);
    if (window.__LAUNCHER_CLOSED__) errs.push('closing fired even though a selection already had');
  } catch (e) { errs.push('probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# The tray filter row opens the launcher with its text: the stub's launcher_items
# carries a prefill, which must land in the search field with the caret at the end.
LAUNCHER_PREFILL_PROBE = """
<script>
window.__LAUNCHER_PREFILL__ = 'Translate';
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  try {
    await sleep(500);
    const search = document.getElementById('search');
    if (search.value !== 'Translate') errs.push('the prefill did not reach the search field: ' + search.value);
    const rows = [...document.querySelectorAll('#results .launcher-row')];
    if (rows.length !== 1 || rows[0].dataset.id !== 'p1') errs.push('the prefilled query did not filter the list: ' + rows.length + ' rows');
    if (search.selectionStart !== 9 || search.selectionEnd !== 9) errs.push('the caret is not at the end of the prefill');
    // Characters the tray passes on after this window is up replace the starting query.
    window.__FIRE__('launcher-prefill', 'Translate it');
    await sleep(60);
    if (search.value !== 'Translate it') errs.push('a late prefill did not reach the search field: ' + search.value);
    if (search.selectionStart !== 12) errs.push('the caret is not at the end after a late prefill');
  } catch (e) { errs.push('probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# A prompt written in Markdown shows its words, not its marks, in the launcher's
# one-line preview.
LAUNCHER_MD_STUB = """
<script>
const mdInvoke = window.__TAURI__.core.invoke;
window.__TAURI__.core.invoke = async (cmd, args) => {
  const r = await mdInvoke(cmd, args);
  if (cmd === 'launcher_items') {
    const nl = String.fromCharCode(10);
    r.prompts = [{ id: 'pmd', name: 'Markdown prompt', text: ['# Heading one', '## Heading two with **bold** text'].join(nl), color: '' }].concat(r.prompts);
  }
  return r;
};
</script>
"""


LAUNCHER_MD_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  try {
    await sleep(500);
    const search = document.getElementById('search');
    search.value = 'Markdown prompt';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    await sleep(60);
    // 943-dg: the preview line carries no Markdown marks.
    const prev = document.querySelector('#results .launcher-row[data-id="pmd"] .launcher-row-preview');
    if (!prev) errs.push('943-dg: the Markdown prompt has no preview line');
    else {
      if (/#|[*][*]/.test(prev.textContent)) errs.push('943-dg: the preview still shows Markdown marks: ' + prev.textContent);
      if (prev.textContent !== 'Heading one Heading two with bold text') errs.push('943-dg: unexpected preview text: ' + prev.textContent);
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


# The custom Windows-11-style tray menu: rendering, keyboard nav and
# activation. The Rust-side content (favorites/recent selection, ordering, caps)
# has its own unit tests -- this only proves the window draws what it is given
# and responds to the keyboard the same way the launcher and vars windows do.
TRAY_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  try {
    await sleep(300);
    const rows = () => [...document.querySelectorAll('#card .tray-menu-row')];
    if (rows().length !== 5) errs.push('expected 5 rows (3 entries + show + quit), found ' + rows().length);
    const heads = [...document.querySelectorAll('#card .tray-menu-head')];
    if (heads.length !== 2) errs.push('expected 2 section headers, found ' + heads.length);
    const seps = [...document.querySelectorAll('#card .tray-menu-sep')];
    if (seps.length !== 3) errs.push('expected 3 separators (2 section separators plus the one above Quit), found ' + seps.length);
    // 945-dg: Open and Quit are set apart, Quit last behind its own line, both with
    // a plain glyph; the content is not clipped by the window.
    {
      const all = rows();
      const last = all[all.length - 1];
      if (!last || last.dataset.id !== 'quit') errs.push('945-dg: the last row is not Quit');
      else if (!last.querySelector('.tray-menu-action-icon')) errs.push('945-dg: Quit has no action icon');
      const lastSep = seps[seps.length - 1];
      const before = lastSep && lastSep.previousElementSibling;
      if (!before || before.dataset.id !== 'show') errs.push('945-dg: the row above the last separator is not Open');
      else if (!before.querySelector('.tray-menu-action-icon')) errs.push('945-dg: Open has no action icon');
      if (lastSep && lastSep.nextElementSibling !== last) errs.push('945-dg: Quit does not follow the last separator directly');
      const card = document.getElementById('card');
      if (card.scrollHeight > card.clientHeight + 1) errs.push('945-dg: the tray content is clipped (' + card.scrollHeight + ' > ' + card.clientHeight + ')');
    }
    if (!rows()[0].classList.contains('active')) errs.push('the first row is not highlighted on open');
    // Every entry row (not show/quit) carries a colored icon chip, and the one
    // entry with its own tile color must use it instead of the kind's tint.
    const icons = rows().slice(0, 3).map((r) => r.querySelector('.tray-menu-icon'));
    if (icons.some((i) => !i)) errs.push('an entry row has no icon chip');
    else if (!/59,\\s*130,\\s*246/.test(icons[1].style.background)) {
      errs.push('the entry with a custom color did not use it: ' + icons[1].style.background);
    }
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
    await sleep(30);
    if (!rows()[1].classList.contains('active')) errs.push('ArrowDown did not move the highlight to row 1');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }));
    await sleep(30);
    if (!rows()[0].classList.contains('active')) errs.push('ArrowUp did not move the highlight back to row 0');
    // Enter on a fixed row still goes through the plain activation.
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await sleep(30);
    if (window.__TRAY_ACTIVATED__ !== 'tray-copy-p1') {
      errs.push('Enter on a fixed row did not go through tray_window_activate: ' + window.__TRAY_ACTIVATED__);
    }
    // Same "one action ever" guard the launcher and vars windows use: a stray
    // Escape after a real activation must never ALSO fire tray_window_close.
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await sleep(30);
    if (window.__TRAY_CLOSED__) errs.push('closing fired even though an activation already had');
    // The filter row at the very top hands the first keystroke to the quick
    // launcher: what was typed travels along, the tray list itself stays as it was.
    // Characters typed before the launcher has focus are passed on once, not lost,
    // and never start a second hand-off. The activation closed the menu, so it is opened anew.
    window.__FIRE__('tray-open');
    await sleep(80);
    const field = document.getElementById('tray-search');
    if (!field || field.hidden) errs.push('the search field is missing or hidden while traySearch is on');
    field.value = 'alpha';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    field.value = 'alphabet';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    await sleep(80);
    if (window.__TRAY_LAUNCHER_QUERY__ !== 'alpha') {
      errs.push('typing in the tray filter did not hand the text to the launcher: ' + window.__TRAY_LAUNCHER_QUERY__);
    }
    if (window.__TRAY_LAUNCHER_CALLS__ !== 1) errs.push('typing twice started ' + window.__TRAY_LAUNCHER_CALLS__ + ' hand-offs instead of 1');
    // The text is held back while the tray still owns the focus, and passed on in one
    // piece the moment the launcher takes the focus (the tray blurs).
    if (window.__TRAY_LAUNCHER_PREFILL__ !== undefined) {
      errs.push('the tray passed its text on before the launcher took the focus: ' + window.__TRAY_LAUNCHER_PREFILL__);
    }
    window.dispatchEvent(new Event('blur'));
    await sleep(60);
    if (window.__TRAY_LAUNCHER_PREFILL__ !== 'alphabet') {
      errs.push('the characters typed during the hand-off were not passed on: ' + window.__TRAY_LAUNCHER_PREFILL__);
    }
    if (rows().length !== 5) errs.push('typing changed the tray rows, found ' + rows().length);
  } catch (e) { errs.push('probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


RECBAR_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  // A small quiet headless frame stops producing rendering frames once
  // nothing keeps invalidating it, and a ResizeObserver's notifications ride
  // that same rendering step -- dirtying an unused custom property keeps
  // frames coming without touching any real geometry (same trick the main
  // window's own probe wrapper uses for its startup rAF).
  const heartbeat = setInterval(() => {
    document.documentElement.style.setProperty('--smoke-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  try {
    await sleep(300);
    const timeEl = document.getElementById('time');
    if (timeEl.textContent !== '01:05') errs.push('time did not render from recording_status: ' + timeEl.textContent);
    const sizeEl = document.getElementById('size');
    if (!/MB/.test(sizeEl.textContent)) errs.push('size did not render: ' + sizeEl.textContent);
    if (sizeEl.classList.contains('rec-size-warn')) errs.push('size was highlighted well below the ceiling');
    const until = async (fn, tries) => {
      for (let i = 0; i < (tries || 40) && !fn(); i++) await sleep(50);
      return fn();
    };
    // 505: recbar.css now sizes the bar to its own content instead of a fixed
    // 320x56 window, so stop-btn/cancel-btn must never fall outside the width
    // fit_rec_bar was actually sent -- checked once both audio icons (always
    // shown by applyAudio) and the hotkey warning (shown here since the
    // fixture leaves stop_hotkey_ok/pause_hotkey_ok undefined) have settled,
    // the widest this harness can reach (the disk warning needs the i18n
    // module, which never finishes loading here, same limitation the eta
    // tooltip check above already lives with).
    const fitCalls = () => (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'fit_rec_bar');
    const hotkeyWarnEl = document.getElementById('hotkey-warn');
    if (!await until(() => fitCalls().length > 0)) errs.push('fit_rec_bar was never called');
    else if (!await until(() => !hotkeyWarnEl.classList.contains('hidden'))) errs.push('hotkey warning never showed for the undefined stop/pause hotkey state');
    else {
      await sleep(100);
      const lastFit = fitCalls()[fitCalls().length - 1][1];
      const barLeft = bar.getBoundingClientRect().left;
      const stopRight = document.getElementById('stop-btn').getBoundingClientRect().right - barLeft;
      const cancelRight = document.getElementById('cancel-btn').getBoundingClientRect().right - barLeft;
      if (stopRight > lastFit.width) errs.push('stop-btn falls outside the fitted width: ' + stopRight + ' > ' + lastFit.width);
      if (cancelRight > lastFit.width) errs.push('cancel-btn falls outside the fitted width: ' + cancelRight + ' > ' + lastFit.width);
    }
    // 940-dg: Discard sits apart from the other actions, which stay close together,
    // and the split button is a scissors icon.
    {
      const rc = (id) => document.getElementById(id).getBoundingClientRect();
      const gapShown = !document.getElementById('continue-gap').classList.contains('hidden');
      const actionsRight = gapShown ? rc('continue-gap').right : rc('continue-btn').right;
      const apart = rc('cancel-btn').left - actionsRight;
      if (apart < 30) errs.push('940-dg: Discard is only ' + apart.toFixed(1) + 'px from the other actions');
      const tight = rc('stop-btn').left - rc('pause-btn').right;
      if (tight > 12) errs.push('940-dg: Pause and Stop drifted apart (' + tight.toFixed(1) + 'px)');
      if (document.querySelectorAll('#bar .rec-sep').length !== 1) errs.push('940-dg: the separator before Discard is missing');
      if (document.querySelectorAll('#continue-btn svg circle').length !== 2) errs.push('940-dg: the split button has no scissors icon');
    }
    // 941-dg: the hotkey triangle carries a visible word and the bar still fits it;
    // the hidden disk warning leaves no box behind.
    {
      const hotText = document.querySelector('#hotkey-warn .rec-warn-text');
      const diskText = document.querySelector('#disk-warn .rec-warn-text');
      const lastFit = fitCalls()[fitCalls().length - 1];
      if (!hotText) errs.push('941-dg: the hotkey warning has no text');
      else {
        const hr = hotText.getBoundingClientRect();
        if (hr.width <= 20) errs.push('941-dg: the hotkey warning text is only ' + hr.width.toFixed(1) + 'px wide');
        if (lastFit && hr.right - bar.getBoundingClientRect().left > lastFit[1].width) errs.push('941-dg: the hotkey warning text falls outside the fitted width');
      }
      if (!diskText) errs.push('941-dg: the disk warning has no text');
      else if (diskText.getClientRects().length !== 0) errs.push('941-dg: the hidden disk warning text still has a box');
    }
    // Under the show threshold: the readout should go blank on the next poll.
    window.__REC_STATUS_OVERRIDE__ = { bytes: 50 * 1024 * 1024, show_size: false, size_eta_secs: null };
    if (!await until(() => sizeEl.textContent === '')) errs.push('size stayed visible under the show threshold: ' + sizeEl.textContent);
    // Past three quarters of the configured ceiling: highlighted. The eta
    // tooltip text itself needs the i18n module, which this stripped-down
    // harness never finishes loading (no real navigation, so the dynamic
    // import never settles) -- rec_bar_size_state's own ETA math has its own
    // Rust unit tests, so this only checks what this harness can see.
    window.__REC_STATUS_OVERRIDE__ = { bytes: 7500 * 1024 * 1024, show_size: true, size_eta_secs: 45 };
    if (!await until(() => /MB/.test(sizeEl.textContent) && sizeEl.classList.contains('rec-size-warn'))) errs.push('size did not render/highlight near the ceiling: ' + sizeEl.textContent);
    window.__REC_STATUS_OVERRIDE__ = null;
    await sleep(600);
    // Target-switch button: disabled by the default fixture (not a window
    // recording on a placement canvas), enabled once the status says so,
    // and a pick routed back through recorder-target-picked with forSwitch
    // reaches switch_recording_target rather than start_recording.
    const switchBtn = document.getElementById('switch-btn');
    if (!switchBtn.disabled) errs.push('switch button was not disabled by default');
    window.__REC_STATUS_OVERRIDE__ = { target_switch_enabled: true };
    if (!await until(() => !switchBtn.disabled)) errs.push('switch button never enabled once the status allowed it');
    switchBtn.click();
    await sleep(30);
    if (!window.__SMOKE_CALLS__.includes('open_recorder_switch')) errs.push('switch button did not open the picker');
    window.__FIRE__('recorder-target-picked', { kind: 'window', id: 4242, forSwitch: true });
    await sleep(30);
    const switchCall = (window.__SMOKE_ARGS__ || []).find((c) => c[0] === 'switch_recording_target');
    if (!switchCall) errs.push('a forSwitch pick did not call switch_recording_target');
    else if (switchCall[1].targetId !== 4242) errs.push('switch_recording_target got the wrong target id: ' + JSON.stringify(switchCall[1]));
    window.__REC_STATUS_OVERRIDE__ = null;
    await sleep(600);
    // "Finish and continue": disabled inside the first five seconds
    // (elapsed_ms mirrors the backend's own started_at_ms guard), enabled
    // past it, and a click reaches the backend command and shows its gap.
    const continueBtn = document.getElementById('continue-btn');
    const continueGapEl = document.getElementById('continue-gap');
    window.__REC_STATUS_OVERRIDE__ = { elapsed_ms: 2000 };
    if (!await until(() => continueBtn.disabled)) errs.push('continue button was not disabled in the first five seconds');
    window.__REC_STATUS_OVERRIDE__ = { elapsed_ms: 65000 };
    if (!await until(() => !continueBtn.disabled)) errs.push('continue button never enabled past the five-second lockout');
    continueBtn.click();
    await sleep(30);
    if (!window.__REC_CONTINUED__) errs.push('continue button did not call finish_and_continue_recording');
    if (continueGapEl.classList.contains('hidden')) errs.push('continue gap badge did not show after a successful continue');
    window.__REC_STATUS_OVERRIDE__ = null;
    await sleep(600);
    document.getElementById('pause-btn').click();
    await sleep(30);
    if (!window.__REC_PAUSED__) errs.push('pause button did not call pause_recording');
    document.getElementById('pause-btn').click();
    await sleep(30);
    if (window.__REC_PAUSED__ !== false) errs.push('pause button did not call resume_recording on the second click');
    document.getElementById('stop-btn').click();
    await sleep(30);
    if (!window.__REC_STOPPED__) errs.push('stop button did not call stop_recording');
    if (!window.__REC_BAR_HIDDEN__) errs.push('stop did not hide the bar afterwards');
  } catch (e) { errs.push('probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  clearInterval(heartbeat);
  document.documentElement.style.removeProperty('--smoke-tick');
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""
