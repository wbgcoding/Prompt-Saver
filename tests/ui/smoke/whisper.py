"""Local dictation probes: the listening state of a session that says nothing until a phrase is done."""
from .arprobe import make_ar_probe
from .harness import LANG_PRELOADS


def run(browser, tmp):
    ar_probe = make_ar_probe(browser, tmp)
    failed = 0
    # The local engine sends one empty partial when its microphone is open: the button moves from arming to listening, the field stays as it was.
    failed += ar_probe('bwh01', 'dictation: an empty partial moves the button to listening and inserts nothing', 'index', '880x600', '', r"""
    await bootReady();
    const btn = document.getElementById('voice-btn');
    const input = document.getElementById('input');
    input.value = 'Hello';
    btn.click(); await sleep(100);
    if (!btn.classList.contains('is-arming')) errs.push('bwh01: fixture: the button should be arming right after the click, classes ' + btn.className);
    window.__FIRE__('voice-partial', { id: 1, token: 1, text: '' });
    await sleep(80);
    if (!btn.classList.contains('is-listening')) errs.push('bwh01: an empty partial did not move the button to listening, classes ' + btn.className);
    if (btn.classList.contains('is-arming')) errs.push('bwh01: the button is still arming');
    if (input.value !== 'Hello') errs.push('bwh01: an empty partial changed the field to ' + JSON.stringify(input.value));
    window.__FIRE__('voice-text', { id: 1, token: 1, text: 'world' });
    await sleep(80);
    if (input.value !== 'Hello world') errs.push('bwh01: the first phrase did not land after the empty partial, field holds ' + JSON.stringify(input.value));
    """)

    # The model manager, opened the way the expert menu does it.
    open_manager = r"""
    await bootReady();
    const core = await import('./core.js');
    core.EXPERT_ACTIONS['whisper-models-open']();
    await until(() => document.querySelectorAll('#whisper-models-body .whisper-card').length === 7, 100);
    const card = (id) => document.querySelector('#whisper-models-body .whisper-card[data-model="' + id + '"]');
    const btn = (id, i) => card(id) && card(id).querySelectorAll('.whisper-card-actions button')[i || 0];
    """
    failed += ar_probe('bwh02', 'whisper models: the recommended badge sits on the catalog recommendation only', 'index', '880x600', '', open_manager + r"""
    const badges = [...document.querySelectorAll('#whisper-models-body .whisper-badge')];
    if (badges.length !== 1) errs.push('bwh02: expected one recommended badge, found ' + badges.length);
    if (!card('small') || !card('small').querySelector('.whisper-badge')) errs.push('bwh02: the badge is not on the recommended model (small)');
    if (card('turbo') && card('turbo').querySelector('.whisper-badge')) errs.push('bwh02: the badge sits on turbo');
    if (card('base') && card('base').querySelector('.whisper-badge')) errs.push('bwh02: the badge sits on base');
    for (const id of ['base', 'small', 'turbo']) {
      const b = btn(id);
      if (!b || b.disabled) errs.push('bwh02: ' + id + ' should offer an enabled download button');
    }
    if (!document.getElementById('whisper-host-load').textContent.includes('8')) errs.push('bwh02: the processor line misses the core count: ' + document.getElementById('whisper-host-load').textContent);
    if (!document.getElementById('whisper-host-used').textContent.includes('16')) errs.push('bwh02: the memory line misses the installed amount: ' + document.getElementById('whisper-host-used').textContent);
    if (!document.getElementById('whisper-models-cpu').classList.contains('hidden')) errs.push('bwh02: the AVX2 warning shows on a capable PC');
    """)
    failed += ar_probe('bwh03', 'whisper models: a download shows progress, then the model is in use and the engine is local', 'index', '880x600',
                       '<script>window.__WHISPER_GATE__ = [];</script>\n', open_manager + r"""
    btn('small').click();
    await until(() => !document.getElementById('confirm-modal').classList.contains('hidden'), 60);
    document.getElementById('confirm-ok').click();
    await until(() => card('small') && card('small').querySelector('.whisper-progress'), 60);
    if (!card('small') || !card('small').querySelector('.whisper-progress')) errs.push('bwh03: no progress row on the downloading card');
    if (btn('base').disabled || btn('turbo').disabled) errs.push('bwh03: the other downloads should stay enabled while one runs, they join the line');
    window.__FIRE__('whisper-download-progress', { model: 'small', done: 95042744, total: 190085487 });
    await sleep(60);
    const bar = card('small').querySelector('[role="progressbar"]');
    if (!bar || bar.getAttribute('aria-valuenow') !== '50') errs.push('bwh03: progress should read 50, reads ' + (bar && bar.getAttribute('aria-valuenow')));
    if (!/MB/.test(card('small').querySelector('.whisper-progress-text').textContent)) errs.push('bwh03: the progress text shows no sizes');
    if (callsFor('grant_whisper_download_consent').length !== 1) errs.push('bwh03: consent was not recorded before the download');
    window.__WHISPER_GATE__.shift().finish();
    await until(() => card('small') && !card('small').querySelector('.whisper-progress') && card('small').classList.contains('is-active'), 80);
    if (!card('small').classList.contains('is-active')) errs.push('bwh03: the finished model is not marked active');
    if (!btn('small').disabled) errs.push('bwh03: the active model should show a disabled In use button');
    if (core.settings.ui_texts.voiceEngine !== 'whisper') errs.push('bwh03: the first model did not switch the engine to whisper');
    """)
    failed += ar_probe('bwh04', 'whisper models: cancelling a download is silent and restores the card', 'index', '880x600',
                       '<script>window.__WHISPER_GATE__ = [];</script>\n', open_manager + r"""
    btn('base').click();
    await until(() => !document.getElementById('confirm-modal').classList.contains('hidden'), 60);
    document.getElementById('confirm-ok').click();
    await until(() => card('base') && card('base').querySelector('.whisper-progress-cancel'), 60);
    card('base').querySelector('.whisper-progress-cancel').click();
    await until(() => card('base') && !card('base').querySelector('.whisper-progress'), 80);
    await sleep(100);
    if (card('base').querySelector('.whisper-progress')) errs.push('bwh04: the progress row stays after a cancel');
    if (callsFor('cancel_whisper_download').length !== 1) errs.push('bwh04: cancel_whisper_download was not called once');
    if (btn('base').disabled || btn('base').textContent !== core.t('whisperDownload')) errs.push('bwh04: the card did not return to a download button');
    if (core.toastEl.classList.contains('show') && /fail|Fehler/i.test(core.toastEl.textContent)) errs.push('bwh04: a cancel raised a failure toast: ' + core.toastEl.textContent);
    """)
    # A cancel the backend refuses must not leave the cancel button dead.
    failed += ar_probe('bwh04b', 'whisper models: a failed cancel leaves the cancel button usable', 'index', '880x600',
                       '<script>window.__WHISPER_GATE__ = []; window.__WHISPER_CANCEL_FAIL__ = true;</script>\n', open_manager + r"""
    btn('base').click();
    await until(() => !document.getElementById('confirm-modal').classList.contains('hidden'), 60);
    document.getElementById('confirm-ok').click();
    await until(() => card('base') && card('base').querySelector('.whisper-progress-cancel'), 60);
    card('base').querySelector('.whisper-progress-cancel').click();
    await sleep(150);
    const stop = card('base') && card('base').querySelector('.whisper-progress-cancel');
    if (!stop) errs.push('bwh04b: the download row vanished although the cancel failed');
    else if (stop.disabled) errs.push('bwh04b: the cancel button stays disabled after a failed cancel');
    """)
    failed += ar_probe('bwh05', 'whisper models: use switches the model, delete removes it after a confirmation', 'index', '880x600',
                       "<script>window.__WHISPER_HAVE__ = ['base', 'small'];</script>\n", open_manager + r"""
    if (!card('small').classList.contains('is-active')) errs.push('bwh05: the recommended downloaded model should be active by default');
    btn('base').click();
    await until(() => card('base') && card('base').classList.contains('is-active'), 60);
    if (!card('base').classList.contains('is-active')) errs.push('bwh05: Use did not make base active');
    if (core.settings.ui_texts.whisperModel !== 'base') errs.push('bwh05: whisperModel was not saved, holds ' + core.settings.ui_texts.whisperModel);
    btn('small', 1).click();
    await until(() => !document.getElementById('confirm-modal').classList.contains('hidden'), 60);
    document.getElementById('confirm-ok').click();
    await until(() => btn('small') && btn('small').textContent === core.t('whisperDownload'), 80);
    if (callsFor('delete_whisper_model').length !== 1) errs.push('bwh05: delete_whisper_model was not called once');
    if (btn('small').textContent !== core.t('whisperDownload')) errs.push('bwh05: the deleted model does not offer a download again');
    """)
    failed += ar_probe('bwh06', 'whisper models: a PC without AVX2 gets a warning, no downloads and a greyed engine option', 'index', '880x600',
                       '<script>window.__WHISPER_SUPPORTED__ = false;</script>\n', open_manager + r"""
    if (document.getElementById('whisper-models-cpu').classList.contains('hidden')) errs.push('bwh06: no AVX2 warning in the manager');
    for (const id of ['base', 'small', 'turbo']) if (!btn(id).disabled) errs.push('bwh06: ' + id + ' can be downloaded on an unsupported PC');
    document.getElementById('whisper-models-close-x').click();
    document.getElementById('gear').click(); await sleep(300);
    document.getElementById('expert-open').click(); await sleep(400);
    const row = () => document.querySelector('[data-setting-row="voiceEngine"]');
    for (const tab of document.querySelectorAll('#expert-tabs-bar .expert-tab')) { if (row()) break; tab.click(); await sleep(150); }
    const opt = row() && row().querySelector('option[value="whisper"]');
    if (!opt) errs.push('bwh06: the recognition row has no whisper option');
    else if (!opt.disabled) errs.push('bwh06: the whisper option is selectable on an unsupported PC');
    """)
    # 880x600 is the default window at 100 %; the 150 % UI scale zooms the whole WebView, so the page
    # then sees a viewport of 587x400 CSS pixels.
    for scale, size in (('1x', '880x600'), ('1.5x', '587x400')):
        failed += ar_probe('bwh07-' + scale, 'whisper models: the large-f16 line stays on one line in German at ' + scale + ' UI scale', 'index', size, LANG_PRELOADS, r"""
    await bootReady();
    const core = await import('./core.js');
    await core.setLang('de');
    core.EXPERT_ACTIONS['whisper-models-open']();
    await until(() => document.querySelectorAll('#whisper-models-body .whisper-card').length === 7, 100);
    const el = document.querySelector('#whisper-models-body .whisper-card[data-model="large-f16"] .lang-row-sub');
    // Lines of a text box: distinct tops of the rects of the text inside it.
    const lines = (box) => { const r = document.createRange(); r.selectNodeContents(box); return new Set([...r.getClientRects()].map((q) => Math.round(q.top))).size; };
    if (!el || !/Arbeitsspeicher/.test(el.textContent)) errs.push('bwh07: NOT_MEASURED: the sub line is not the German large-f16 one: ' + (el && el.textContent));
    else {
      // The line must also fit with room to spare: a box a few pixels wider than the text wraps on the
      // next font or DPI, so a bare "one line now" would pass on a layout that breaks elsewhere.
      const probe = el.cloneNode(true);
      probe.style.cssText = 'position:absolute;visibility:hidden;white-space:nowrap;width:auto';
      el.parentNode.appendChild(probe);
      const natural = probe.getBoundingClientRect().width;
      probe.remove();
      const box = el.getBoundingClientRect().width;
      if (lines(el) !== 1) errs.push('bwh07: the large-f16 sub line wraps onto ' + lines(el) + ' lines (box ' + Math.round(el.getBoundingClientRect().width) + ' px in a ' + innerWidth + ' px viewport)');
      else if (natural * 1.15 > box) errs.push('bwh07: the large-f16 sub line fits with less than 15 % to spare (text ' + Math.round(natural) + ' px in a ' + Math.round(box) + ' px box)');
    }
    """)
    # The graphics memory picture in the header: one fake snapshot (model not loaded, three big programs,
    # a few small ones, free rest), read in both languages and both themes.
    snapshot = ("<script>window.__WHISPER_HAVE__ = ['small'];"
                "const G = 1073741824;"
                "window.__WHISPER_SNAPSHOT__ = { adapter: 'Test GPU 8 GB', total_bytes: 8 * G, used_bytes: 5.5 * G,"
                " model_bytes: { small: 0.6 * G }, loaded_model: null, other_bytes: 0.1 * G,"
                " top: [ { name: 'Browser', bytes: 1.6 * G }, { name: 'Game', bytes: 2.0 * G },"
                " { name: 'Explorer', bytes: 0.3 * G }, { name: 'Editor', bytes: 0.2 * G } ] };"
                "window.__WHISPER_HOST__ = { cpu_name: 'Test CPU 8-Core', cpu_load_pct: 23, ram_total_bytes: 16 * G, ram_used_bytes: 9 * G,"
                " model_ram_bytes: { small: 1.2 * G }, loaded_model: null, ram_other_bytes: 0.3 * G,"
                " ram_top: [ { name: 'Browser', bytes: 3 * G }, { name: 'Game', bytes: 2.5 * G }, { name: 'Editor', bytes: 1 * G },"
                " { name: 'Chat', bytes: 0.8 * G }, { name: 'Mail', bytes: 0.4 * G } ] };</script>\n")
    failed += ar_probe('bwh08', 'whisper models: the graphics memory bar and legend, figures in one right-aligned column, light+dark, DE+EN',
                       'index', '880x600', LANG_PRELOADS + snapshot, r"""
    await bootReady();
    const core = await import('./core.js');
    const modal = () => document.getElementById('whisper-models-modal');
    const root = document.documentElement;
    const surfaces = {};
    for (const lang of ['de', 'en']) {
      for (const theme of ['light', 'dark']) {
        const tag = 'bwh08 ' + lang + '/' + theme + ': ';
        await core.setLang(lang);
        root.setAttribute('data-theme', theme);
        surfaces[theme] = getComputedStyle(root).getPropertyValue('--surface').trim();
        core.EXPERT_ACTIONS['whisper-models-open']();
        await until(() => document.querySelectorAll('#whisper-models-body .whisper-card').length === 7 && document.querySelectorAll('#whisper-gpu-legend .vram-row').length > 0, 100);
        const rows = [...document.querySelectorAll('#whisper-gpu-legend .vram-row')];
        // Would-use model, the three named programs, the rest summed, free.
        if (rows.length !== 6) { errs.push(tag + 'NOT_MEASURED: expected 6 legend rows, found ' + rows.length); }
        else {
          const names = rows.map((r) => r.querySelector('.vram-name').textContent);
          const would = lang === 'de' ? /würde belegen/ : /would use/;
          if (!would.test(names[0])) errs.push(tag + 'the first row is not the would-use model: ' + names[0]);
          if (names[1] !== 'Game' || names[2] !== 'Browser' || names[3] !== 'Explorer') errs.push(tag + 'the named programs are not the three largest: ' + names.join(' | '));
          if (names[4] !== core.t('whisperVramOthers')) errs.push(tag + 'the summed row is not labelled as other programs: ' + names[4]);
          if (names[5] !== core.t('whisperVramFree')) errs.push(tag + 'the last row is not the free rest: ' + names[5]);
          const nums = rows.map((r) => r.querySelector('.vram-num'));
          const units = rows.map((r) => r.querySelector('.vram-unit'));
          const right = nums.map((n) => Math.round(n.getBoundingClientRect().right * 10) / 10);
          if (Math.max(...right) - Math.min(...right) > 0.6) errs.push(tag + 'the figures do not share one right edge: ' + right.join(', '));
          const left = units.map((u) => Math.round(u.getBoundingClientRect().left * 10) / 10);
          if (Math.max(...left) - Math.min(...left) > 0.6) errs.push(tag + 'the units do not share one left edge: ' + left.join(', '));
          if (units.some((u) => u.textContent !== 'GB')) errs.push(tag + 'a unit column cell is not GB');
          const dec = lang === 'de' ? ',' : '.';
          if (nums.some((n) => !n.textContent.includes(dec))) errs.push(tag + 'the figures are not formatted for ' + lang + ': ' + nums.map((n) => n.textContent).join(' '));
          if (getComputedStyle(nums[0]).fontVariantNumeric.indexOf('tabular-nums') < 0) errs.push(tag + 'the figures have no tabular digits');
          if (nums[0].textContent !== (lang === 'de' ? '0,6' : '0.6')) errs.push(tag + 'the model figure is ' + nums[0].textContent);
          if (nums[5].textContent !== (lang === 'de' ? '1,9' : '1.9')) errs.push(tag + 'the free figure is ' + nums[5].textContent);
        }
        const bar = document.getElementById('whisper-gpu-bar');
        const segs = [...bar.querySelectorAll('.vram-seg')];
        const would = bar.querySelector('.vram-would');
        if (!would) errs.push(tag + 'the bar has no hatched model segment');
        else {
          if (getComputedStyle(would).backgroundImage.indexOf('repeating-linear-gradient') < 0) errs.push(tag + 'the model segment is not hatched');
          const share = would.getBoundingClientRect().width / (bar.clientWidth || 1);
          if (Math.abs(share - 0.075) > 0.02) errs.push(tag + 'the model segment is ' + Math.round(share * 1000) / 10 + ' % of the bar, expected about 7.5 %');
        }
        if (segs.length !== 6) errs.push(tag + 'the bar has ' + segs.length + ' segments, expected 6');
        const sum = segs.reduce((s, e) => s + e.getBoundingClientRect().width, 0);
        if (sum > bar.clientWidth + 1) errs.push(tag + 'the segments overflow the bar: ' + Math.round(sum) + ' of ' + bar.clientWidth + ' px');
        if (bar.getAttribute('role') !== 'img' || !/Browser/.test(bar.getAttribute('aria-label') || '')) errs.push(tag + 'the bar has no descriptive aria-label: ' + bar.getAttribute('aria-label'));
        const used = document.getElementById('whisper-gpu-used').textContent;
        if (used !== core.t('whisperVramUsed').replace('{used}', lang === 'de' ? '5,5' : '5.5').replace('{total}', lang === 'de' ? '8,0' : '8.0')) errs.push(tag + 'the used line reads ' + used);
        if (document.getElementById('whisper-gpu-name').textContent !== 'Test GPU 8 GB') errs.push(tag + 'the adapter name is missing');
        if (!document.getElementById('whisper-gpu-note').classList.contains('hidden')) errs.push(tag + 'the no-room note shows although the model fits');
        const sw = document.querySelector('#whisper-gpu-switch input.switch');
        if (!sw) errs.push(tag + 'the graphics card switch is missing');
        else {
          const row = sw.closest('[data-setting-row]');
          if (!row || !row.title) errs.push(tag + 'the switch has no tooltip');
          if (row && row.textContent.trim() !== core.t('flagWhisperGpu')) errs.push(tag + 'the switch label is ' + row.textContent.trim());
        }
        // The panel and the cards stay inside the modal (nothing clipped sideways).
        const box = document.querySelector('#whisper-models-modal .modal').getBoundingClientRect();
        for (const id of ['whisper-gpu', 'whisper-gpu-legend']) {
          const r = document.getElementById(id).getBoundingClientRect();
          if (r.right > box.right + 0.5 || r.left < box.left - 0.5) errs.push(tag + id + ' leaves the modal sideways');
        }
        // The processor and memory panel: same build as the graphics one, but the model runs on the
        // card here, so the memory panel leaves it out.
        const hrows = [...document.querySelectorAll('#whisper-host-legend .vram-row')];
        if (hrows.length !== 5) errs.push(tag + 'the memory legend has ' + hrows.length + ' rows, expected 5');
        else {
          const hn = hrows.map((r) => r.querySelector('.vram-name').textContent);
          if (hn[0] !== 'Browser' || hn[1] !== 'Game' || hn[2] !== 'Editor') errs.push(tag + 'the memory programs are not the three largest: ' + hn.join(' | '));
          const hnums = hrows.map((r) => r.querySelector('.vram-num'));
          const hright = hnums.map((n) => Math.round(n.getBoundingClientRect().right * 10) / 10);
          if (Math.max(...hright) - Math.min(...hright) > 0.6) errs.push(tag + 'the memory figures do not share one right edge: ' + hright.join(', '));
          const dec = lang === 'de' ? ',' : '.';
          const want = ['3' + dec + '0', '2' + dec + '5', '1' + dec + '0', '1' + dec + '5', '7' + dec + '0'];
          if (hnums.map((n) => n.textContent).join(' ') !== want.join(' ')) errs.push(tag + 'the memory figures read ' + hnums.map((n) => n.textContent).join(' ') + ', expected ' + want.join(' '));
        }
        if (document.getElementById('whisper-host-name').textContent !== 'Test CPU 8-Core') errs.push(tag + 'the processor name is missing');
        const load = document.getElementById('whisper-host-load').textContent;
        if (!load.includes('23') || !load.includes('8')) errs.push(tag + 'the processor line misses cores or load: ' + load);
        if (document.getElementById('whisper-host-used').textContent !== core.t('whisperVramUsed').replace('{used}', lang === 'de' ? '9,0' : '9.0').replace('{total}', lang === 'de' ? '16,0' : '16.0')) errs.push(tag + 'the memory line reads ' + document.getElementById('whisper-host-used').textContent);
        const hbar = document.getElementById('whisper-host-bar');
        if (hbar.querySelector('.vram-would')) errs.push(tag + 'the memory bar shows the model although the card runs it');
        if (hbar.getAttribute('role') !== 'img' || !/Browser/.test(hbar.getAttribute('aria-label') || '')) errs.push(tag + 'the memory bar has no descriptive aria-label');
        for (const id of ['whisper-host', 'whisper-gpu']) {
          const r = document.getElementById(id).getBoundingClientRect();
          if (r.right > box.right + 0.5 || r.left < box.left - 0.5) errs.push(tag + id + ' panel leaves the modal sideways');
        }
        document.getElementById('whisper-models-close-x').click();
        await sleep(60);
      }
    }
    if (surfaces.light === surfaces.dark) errs.push('bwh08: NOT_MEASURED: the light and dark themes have the same surface colour');
    """)
    # The flag path: the window's switch writes through the same call as the expert menu, and the bar follows it.
    failed += ar_probe('bwh09', 'whisper models: the graphics card switch persists through the flag path and the bar follows', 'index', '880x600',
                       snapshot, open_manager + r"""
    const sw = () => document.querySelector('#whisper-gpu-switch input.switch');
    await until(() => document.querySelector('#whisper-gpu-bar .vram-would'), 60);
    if (!sw() || !sw().checked) errs.push('bwh09: the switch should start on (default on)');
    if (!document.querySelector('#whisper-gpu-bar .vram-would')) errs.push('bwh09: NOT_MEASURED: no would-use segment with the switch on');
    sw().click();
    await until(() => !document.querySelector('#whisper-gpu-bar .vram-would'), 60);
    const writes = callsFor('set_ui_flag').filter((a) => a.key === 'whisperGpu');
    if (writes.length !== 1 || writes[0].enabled !== false) errs.push('bwh09: expected one set_ui_flag whisperGpu=false, got ' + JSON.stringify(writes));
    if (core.flagState('whisperGpu') !== false) errs.push('bwh09: the flag did not change in the settings the app reads');
    if (document.querySelector('#whisper-gpu-bar .vram-would')) errs.push('bwh09: the would-use segment stays with the switch off');
    await until(() => document.querySelector('#whisper-host-bar .vram-would'), 60);
    if (!document.querySelector('#whisper-host-bar .vram-would')) errs.push('bwh09: with the card off the memory bar does not show the model');
    sw().click();
    await until(() => document.querySelector('#whisper-gpu-bar .vram-would'), 60);
    if (core.flagState('whisperGpu') !== true || !document.querySelector('#whisper-gpu-bar .vram-would')) errs.push('bwh09: switching back on did not bring the segment back');
    if (document.querySelector('#whisper-host-bar .vram-would')) errs.push('bwh09: with the card on the memory bar still shows the model');
    """)
    # A card that cannot hold the model says so; a PC without a usable card gets one line and no bar.
    tight = ("<script>window.__WHISPER_HAVE__ = ['small'];"
             "const G = 1073741824;"
             "window.__WHISPER_SNAPSHOT__ = { adapter: 'Small GPU', total_bytes: 2 * G, used_bytes: 1.8 * G,"
             " model_bytes: { small: 0.6 * G }, loaded_model: null, top: [ { name: 'Game', bytes: 1.8 * G } ] };</script>\n")
    failed += ar_probe('bwh10', 'whisper models: a model that does not fit shows the note, free reads zero', 'index', '880x600', tight, open_manager + r"""
    await until(() => document.querySelectorAll('#whisper-gpu-legend .vram-row').length > 0, 60);
    const note = document.getElementById('whisper-gpu-note');
    if (note.classList.contains('hidden') || note.textContent !== core.t('whisperVramNoRoom')) errs.push('bwh10: no note although the model does not fit');
    const rows = [...document.querySelectorAll('#whisper-gpu-legend .vram-row .vram-num')].map((n) => n.textContent);
    if (rows[rows.length - 1] !== '0.0') errs.push('bwh10: the free figure should read 0.0, figures ' + rows.join(' '));
    """)
    failed += ar_probe('bwh11', 'whisper models: no graphics card gives one line and no bar', 'index', '880x600',
                       "<script>window.__WHISPER_SNAPSHOT__ = {}; window.__WHISPER_HOST__ = { cpu_name: 'Test CPU', ram_total_bytes: 16 * 1073741824, ram_used_bytes: 8 * 1073741824, model_ram_bytes: { small: 1073741824 }, loaded_model: null };</script>\n", open_manager + r"""
    await until(() => document.getElementById('whisper-gpu-used').textContent !== '', 60);
    if (document.getElementById('whisper-host-bar').classList.contains('hidden') || !document.querySelector('#whisper-host-legend .vram-row')) errs.push('bwh11: the memory panel is gone without a card');
    if (document.getElementById('whisper-gpu-used').textContent !== core.t('whisperGpuNone')) errs.push('bwh11: the one line reads ' + JSON.stringify(document.getElementById('whisper-gpu-used').textContent));
    for (const id of ['whisper-gpu-bar', 'whisper-gpu-legend', 'whisper-gpu-switch', 'whisper-gpu-name']) {
      if (!document.getElementById(id).classList.contains('hidden')) errs.push('bwh11: ' + id + ' shows without a card');
    }
    """)
    # The picture is read again every two seconds while the window is open, and not after it is closed.
    failed += ar_probe('bwh12', 'whisper models: the snapshot is polled while the window is open only', 'index', '880x600', snapshot, open_manager + r"""
    await until(() => callsFor('whisper_gpu_snapshot').length >= 1, 40);
    const G = 1073741824;
    window.__WHISPER_SNAPSHOT__ = { ...window.__WHISPER_SNAPSHOT__, used_bytes: 6.5 * G };
    await sleep(2600);
    if (callsFor('whisper_gpu_snapshot').length < 2) errs.push('bwh12: the snapshot was not read again while open');
    if (!/6\.5/.test(document.getElementById('whisper-gpu-used').textContent)) errs.push('bwh12: the used line did not follow the new snapshot: ' + document.getElementById('whisper-gpu-used').textContent);
    document.getElementById('whisper-models-close-x').click();
    const n = callsFor('whisper_gpu_snapshot').length;
    await sleep(2600);
    if (callsFor('whisper_gpu_snapshot').length !== n) errs.push('bwh12: the snapshot is still polled after the window closed');
    """)
    failed += ar_probe('bwh13', 'whisper models: without a host reading the processor panel shows the installed memory in one line', 'index', '880x600',
                       "<script>window.__WHISPER_HOST__ = {};</script>\n", open_manager + r"""
    await until(() => document.getElementById('whisper-host-used').textContent !== '', 60);
    if (!document.getElementById('whisper-host-bar').classList.contains('hidden') || !document.getElementById('whisper-host-legend').classList.contains('hidden')) errs.push('bwh13: a bar shows without a reading');
    if (document.getElementById('whisper-host-name').textContent !== core.t('whisperPcName')) errs.push('bwh13: the panel is not named after the PC: ' + document.getElementById('whisper-host-name').textContent);
    if (!/16/.test(document.getElementById('whisper-host-used').textContent)) errs.push('bwh13: the installed memory is missing: ' + document.getElementById('whisper-host-used').textContent);
    """)
    # The download line: one model runs, the others wait with their place, "download all" asks once and queues every
    # missing model, "cancel all" empties the line.
    line = ("<script>window.__WHISPER_GATE__ = [];"
            "window.__WHISPER_QUEUE__ = { current: 'small', queued: ['base', 'turbo'] };"
            "window.__WHISPER_GATE__.push({ model: 'small', finish() {}, reject() { window.__WHISPER_QUEUE__.current = null; } });</script>\n")
    failed += ar_probe('bwh14', 'whisper models: a running and two waiting downloads render, cancel all empties the line', 'index', '880x600', line, open_manager + r"""
    await until(() => card('small') && card('small').querySelector('.whisper-progress'), 80);
    if (!card('small') || !card('small').querySelector('.whisper-progress')) errs.push('bwh14: NOT_MEASURED: the running card has no progress row');
    else {
      const bar = card('small').querySelector('[role="progressbar"]');
      if (!bar || bar.getAttribute('aria-valuenow') === null) errs.push('bwh14: the progress bar has no value');
    }
    const waiting = (id) => card(id) && card(id).querySelector('.whisper-queued');
    if (!waiting('base') || waiting('base').textContent !== core.t('whisperQueued').replace('{n}', '1')) errs.push('bwh14: base should wait at place 1: ' + (waiting('base') && waiting('base').textContent));
    if (!waiting('turbo') || waiting('turbo').textContent !== core.t('whisperQueued').replace('{n}', '2')) errs.push('bwh14: turbo should wait at place 2: ' + (waiting('turbo') && waiting('turbo').textContent));
    if (!btn('base') || btn('base').textContent !== core.t('cancel')) errs.push('bwh14: a waiting card has no cancel button');
    if (card('small').querySelector('.whisper-card-actions button:not(.whisper-progress-cancel):not(.whisper-progress-sizer)')) errs.push('bwh14: the running card shows a second action beside its progress bar');
    // The window asks for the line when it opens.
    if (callsFor('whisper_queue_state').length < 1) errs.push('bwh14: the line was not read on open');
    // One waiting model leaves the line, the others keep their place.
    btn('base').click();
    await until(() => !waiting('base'), 60);
    const one = callsFor('cancel_whisper_download');
    if (one.length !== 1 || one[0].model !== 'base') errs.push('bwh14: cancelling base should call cancel_whisper_download with its id: ' + JSON.stringify(one));
    if (waiting('base')) errs.push('bwh14: the cancelled model still waits');
    if (!waiting('turbo') || waiting('turbo').textContent !== core.t('whisperQueued').replace('{n}', '1')) errs.push('bwh14: turbo did not move up to place 1');
    // The header offers cancel all while a line exists; it empties the line.
    const all = [...document.querySelectorAll('#whisper-models-actions button')].find((b) => b.textContent === core.t('whisperCancelAll'));
    if (!all) errs.push('bwh14: no cancel all button while a download runs');
    else {
      all.click();
      await until(() => !document.querySelector('#whisper-models-body .whisper-progress') && !document.querySelector('#whisper-models-body .whisper-queued'), 80);
      if (document.querySelector('#whisper-models-body .whisper-progress') || document.querySelector('#whisper-models-body .whisper-queued')) errs.push('bwh14: cancel all left a running or waiting card');
      const calls = callsFor('cancel_whisper_download');
      if (calls.length !== 2 || calls[1].model !== undefined) errs.push('bwh14: cancel all should call cancel_whisper_download without a model: ' + JSON.stringify(calls));
      if (btn('small') && btn('small').textContent !== core.t('whisperDownload')) errs.push('bwh14: the cancelled card did not return to a download button');
    }
    if ([...document.querySelectorAll('#whisper-models-actions button')].some((b) => b.textContent === core.t('whisperCancelAll'))) errs.push('bwh14: cancel all stays after the line is empty');
    """)
    failed += ar_probe('bwh15', 'whisper models: download all asks once, queues every missing model and shows the total size', 'index', '880x600',
                       "<script>window.__WHISPER_GATE__ = []; window.__WHISPER_HAVE__ = ['base'];</script>\n", open_manager + r"""
    const allBtn = () => [...document.querySelectorAll('#whisper-models-actions button')].find((b) => b.textContent.startsWith(core.t('whisperDownloadAll').split('{')[0]));
    if (!allBtn()) errs.push('bwh15: NOT_MEASURED: no download all button');
    else {
      // Six models are missing: 190 + 574 + 874 + 1625 + 1081 + 3095 MB = 7.4 GB.
      if (!/7[.,]4 GB/.test(allBtn().textContent)) errs.push('bwh15: the button does not show the 7.4 GB total: ' + allBtn().textContent);
      allBtn().click();
      await until(() => !document.getElementById('confirm-modal').classList.contains('hidden'), 60);
      const msg = document.getElementById('confirm-modal').textContent;
      if (!/6/.test(msg) || !/7[.,]4 GB/.test(msg)) errs.push('bwh15: the consent text names neither the count nor the size: ' + msg);
      document.getElementById('confirm-ok').click();
      await until(() => callsFor('queue_whisper_downloads').length === 1, 60);
      const grant = callsFor('grant_whisper_download_consent');
      const queued = callsFor('queue_whisper_downloads');
      if (grant.length !== 1 || grant[0].models.length !== 6) errs.push('bwh15: one consent should cover the six models: ' + JSON.stringify(grant));
      if (queued.length !== 1 || queued[0].models.length !== 6 || queued[0].models.includes('base')) errs.push('bwh15: the queue call should list the six missing models: ' + JSON.stringify(queued));
      await until(() => card('turbo') && card('turbo').querySelector('.whisper-queued') && card('small').querySelector('.whisper-progress'), 80);
      // The first of the list runs (small), the five others wait at places 1 to 5.
      if (!card('small').querySelector('.whisper-progress')) errs.push('bwh15: the first model of the list does not run');
      const places = ['turbo', 'turbo-q8', 'turbo-f16', 'large-q5', 'large-f16'].map((id) => card(id).querySelector('.whisper-queued') && card(id).querySelector('.whisper-queued').textContent);
      if (places.some((p) => !p)) errs.push('bwh15: not every other model waits: ' + places.join(' | '));
      if (allBtn()) errs.push('bwh15: download all stays after every model is queued');
    }
    """)
    # A single download also asks for consent and joins the line.
    failed += ar_probe('bwh16', 'whisper models: one download joins a running line behind the other', 'index', '880x600',
                       "<script>window.__WHISPER_GATE__ = [];</script>\n", open_manager + r"""
    btn('base').click();
    await until(() => !document.getElementById('confirm-modal').classList.contains('hidden'), 60);
    document.getElementById('confirm-ok').click();
    await until(() => card('base') && card('base').querySelector('.whisper-progress'), 60);
    btn('small').click();
    await until(() => !document.getElementById('confirm-modal').classList.contains('hidden'), 60);
    document.getElementById('confirm-ok').click();
    await until(() => card('small') && card('small').querySelector('.whisper-queued'), 60);
    if (!card('small').querySelector('.whisper-queued')) errs.push('bwh16: the second download does not wait behind the first');
    const q = callsFor('queue_whisper_downloads');
    if (q.length !== 2 || q[0].models.join() !== 'base' || q[1].models.join() !== 'small') errs.push('bwh16: expected two single-model queue calls: ' + JSON.stringify(q));
    // The first one ends: it is on disk, the second starts.
    window.__WHISPER_GATE__.shift().finish();
    await until(() => card('small') && card('small').querySelector('.whisper-progress'), 80);
    await until(() => card('base') && btn('base').textContent !== core.t('whisperDownload'), 80);
    if (!card('small').querySelector('.whisper-progress')) errs.push('bwh16: the waiting model did not start after the first ended');
    if (card('base').querySelector('.whisper-progress') || btn('base').textContent === core.t('whisperDownload')) errs.push('bwh16: the finished model is not on disk');
    """)
    # Own model files: listed with the others, picked through the file dialog, removed after a confirmation.
    own = ("<script>window.__WHISPER_HAVE__ = ['small'];"
           "window.__WHISPER_CUSTOM__ = [ { id: 'custom:00000001', path: 'D:\\\\models\\\\my-ggml.bin', name: 'my-ggml', bytes: 1624555275 },"
           " { id: 'custom:00000002', path: 'D:\\\\models\\\\gone.bin', name: 'gone', bytes: 1000000000, missing: true } ];</script>\n")
    own_manager = open_manager.replace('.length === 7', '.length === 9')
    failed += ar_probe('bwh17', 'whisper models: own model files show as cards with use and remove, a missing file says so', 'index', '880x600', own, own_manager + r"""
    const mine = card('custom:00000001');
    const gone = card('custom:00000002');
    if (!mine || !gone) errs.push('bwh17: NOT_MEASURED: the own model cards are missing');
    else {
      if (mine.querySelector('.whisper-card-name').textContent !== 'my-ggml') errs.push('bwh17: the card is not named after the file: ' + mine.querySelector('.whisper-card-name').textContent);
      if (!/1[.,]6 GB/.test(mine.querySelector('.lang-row-sub').textContent)) errs.push('bwh17: the size is missing: ' + mine.querySelector('.lang-row-sub').textContent);
      if (mine.querySelector('.whisper-card-link')) errs.push('bwh17: an own model offers a download page');
      if (mine.querySelector('.whisper-card-file').textContent !== 'D:\\models\\my-ggml.bin') errs.push('bwh17: the path is not shown: ' + mine.querySelector('.whisper-card-file').textContent);
      const labels = [...mine.querySelectorAll('.whisper-card-actions button')].map((b) => b.textContent);
      if (labels.join('|') !== core.t('whisperUse') + '|' + core.t('whisperRemove')) errs.push('bwh17: the own card actions are ' + labels.join('|'));
      if (!gone.textContent.includes(core.t('whisperCustomMissing'))) errs.push('bwh17: the missing file is not announced');
      const goneLabels = [...gone.querySelectorAll('.whisper-card-actions button')].map((b) => b.textContent);
      if (goneLabels.join('|') !== core.t('whisperRemove')) errs.push('bwh17: a missing file should offer remove only: ' + goneLabels.join('|'));
      // Use: the own model becomes the chosen one.
      mine.querySelector('.whisper-card-actions button').click();
      await until(() => card('custom:00000001') && card('custom:00000001').classList.contains('is-active'), 60);
      if (core.settings.ui_texts.whisperModel !== 'custom:00000001') errs.push('bwh17: use did not save the own model: ' + core.settings.ui_texts.whisperModel);
      // Remove: after the confirmation the command runs with the id and the card goes.
      btn('custom:00000002', 0).click();
      await until(() => !document.getElementById('confirm-modal').classList.contains('hidden'), 60);
      if (!document.getElementById('confirm-modal').textContent.includes('gone')) errs.push('bwh17: the confirmation does not name the model');
      document.getElementById('confirm-ok').click();
      await until(() => !card('custom:00000002'), 80);
      const rm = callsFor('remove_whisper_custom_model');
      if (rm.length !== 1 || rm[0].id !== 'custom:00000002') errs.push('bwh17: remove_whisper_custom_model should run once with the id: ' + JSON.stringify(rm));
      if (card('custom:00000002')) errs.push('bwh17: the removed card stays');
    }
    """)
    failed += ar_probe('bwh18', 'whisper models: adding an own file goes through the file dialog, a refused file is named with the reason', 'index', '880x600',
                       "<script>window.__PICK_WHISPER_FILES__ = ['D:\\\\models\\\\new-model.bin'];</script>\n", open_manager + r"""
    const add = () => [...document.querySelectorAll('#whisper-models-actions button')].find((b) => b.textContent === core.t('whisperAddCustom'));
    if (!add()) errs.push('bwh18: NOT_MEASURED: no add button');
    else {
      add().click();
      await until(() => card('custom:00000001'), 80);
      if (!card('custom:00000001') || card('custom:00000001').querySelector('.whisper-card-name').textContent !== 'new-model') errs.push('bwh18: the added file has no card');
      const sent = callsFor('add_whisper_custom_models');
      if (sent.length !== 1 || sent[0].paths.join() !== 'D:\\models\\new-model.bin') errs.push('bwh18: the picked path did not reach the command: ' + JSON.stringify(sent));
      window.__PICK_WHISPER_FILES__ = ['D:\\models\\notes.txt'];
      add().click();
      await until(() => core.toastEl.classList.contains('show') && core.toastEl.textContent.includes('notes.txt'), 80);
      const text = core.toastEl.textContent;
      if (!text.includes('notes.txt') || !text.includes(core.errText('whisper-custom-not-ggml'))) errs.push('bwh18: the refusal does not name the file and the reason: ' + text);
      if (document.querySelectorAll('#whisper-models-body .whisper-card').length !== 8) errs.push('bwh18: a refused file added a card');
    }
    """)
    # The quick voice menu carries the same switch for the local engine only, and the models window reads the same flag.
    failed += ar_probe('bwh20', 'whisper models: cancelling the file dialog leaves the add button usable again', 'index', '880x600', '', open_manager + r"""
    const add = () => [...document.querySelectorAll('#whisper-models-actions button')].find((b) => b.textContent === core.t('whisperAddCustom'));
    if (!add()) errs.push('bwh20: NOT_MEASURED: no add button');
    else {
      window.__PICK_WHISPER_FILES__ = [];
      add().click();
      await until(() => callsFor('pick_whisper_model_files').length === 1, 60);
      await sleep(200);
      if (!add() || add().disabled) errs.push('bwh20: the add button stays disabled after the dialog was cancelled');
      if (callsFor('add_whisper_custom_models').length) errs.push('bwh20: a cancelled dialog still sent paths to the backend');
      if (add() && !add().disabled) {
        window.__PICK_WHISPER_FILES__ = ['D:\\models\\one.bin', 'D:\\models\\two.bin'];
        add().click();
        await until(() => card('custom:00000002'), 80);
        const sent = callsFor('add_whisper_custom_models');
        if (sent.length !== 1 || sent[0].paths.length !== 2) errs.push('bwh20: all picked files should reach the command in one call: ' + JSON.stringify(sent));
      }
    }
    """)
    failed += ar_probe('bwh19', 'whisper models: the voice menu switch for the graphics card shows for Whisper only and flips the flag the window reads', 'index', '880x600',
                       snapshot.replace('<script>', "<script>window.__SEED_SETTINGS__ = { ui_flags: { voice: true } };", 1), r"""
    await bootReady();
    const core = await import('./core.js');
    document.getElementById('voice-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    await sleep(400);
    const row = () => document.querySelector('.voice-pop:not(.hidden) [data-setting-row="whisperGpu"]');
    if (!row()) errs.push('bwh19: the voice menu has no graphics card row');
    else {
      if (!row().classList.contains('hidden')) errs.push('bwh19: the graphics card row shows for the Windows engine');
      const eng = document.querySelector('.voice-pop [data-setting-row="voiceEngine"] select');
      eng.value = 'whisper';
      eng.dispatchEvent(new Event('change', { bubbles: true }));
      await sleep(300);
      if (row().classList.contains('hidden')) errs.push('bwh19: the graphics card row stays hidden after picking Whisper');
      const sw = row().querySelector('input');
      if (!sw || !sw.checked) errs.push('bwh19: the menu switch should start on (default on)');
      else {
        sw.click();
        await until(() => core.flagState('whisperGpu') === false, 60);
        const writes = callsFor('set_ui_flag').filter((a) => a.key === 'whisperGpu');
        if (writes.length !== 1 || writes[0].enabled !== false) errs.push('bwh19: expected one set_ui_flag whisperGpu=false, got ' + JSON.stringify(writes));
        if (core.flagState('whisperGpu') !== false) errs.push('bwh19: the menu switch did not change the flag the app reads');
        core.EXPERT_ACTIONS['whisper-models-open']();
        await until(() => document.querySelectorAll('#whisper-models-body .whisper-card').length === 7, 100);
        const winSw = document.querySelector('#whisper-gpu-switch input.switch');
        if (!winSw || winSw.checked) errs.push('bwh19: the models window does not show the flag the menu wrote');
      }
    }
    """)
    # The storage folder: shown in the window, moved after one confirmation, restorable, and a refusal reads in the toast.
    failed += ar_probe('bwh20', 'whisper models: the storage folder is shown, a move asks once and restores the default', 'index', '880x600',
                       "<script>window.__PICK_FOLDER__ = 'D:\\\\Models';</script>\n", open_manager + r"""
    const btnByText = (label) => [...document.querySelectorAll('#whisper-path-actions button')].find((b) => b.textContent === core.t(label));
    const pathText = () => document.getElementById('whisper-models-path').textContent;
    if (!pathText().includes('Prompt-Saver')) errs.push('bwh20: the default storage folder is not shown: ' + pathText());
    if (btnByText('whisperMoveDefault')) errs.push('bwh20: restore is offered while the default folder is in use');
    const move = btnByText('whisperMoveFolder');
    if (!move) errs.push('bwh20: NOT_MEASURED: no change button');
    else {
      move.click();
      await until(() => !document.getElementById('confirm-modal').classList.contains('hidden'), 60);
      if (!document.getElementById('confirm-modal').textContent.includes('D:\\Models')) errs.push('bwh20: the confirmation does not name the target folder');
      document.getElementById('confirm-ok').click();
      await until(() => pathText().includes('D:\\Models'), 80);
      const sent = callsFor('move_whisper_dir');
      if (sent.length !== 1 || sent[0].dir !== 'D:\\Models') errs.push('bwh20: the picked folder did not reach the command: ' + JSON.stringify(sent));
      if (!pathText().includes('D:\\Models')) errs.push('bwh20: the window does not show the new folder: ' + pathText());
      const back = btnByText('whisperMoveDefault');
      if (!back) errs.push('bwh20: no restore button after a move');
      else {
        back.click();
        await until(() => !document.getElementById('confirm-modal').classList.contains('hidden'), 60);
        document.getElementById('confirm-ok').click();
        await until(() => pathText().includes('Prompt-Saver'), 80);
        const all = callsFor('move_whisper_dir');
        if (all.length !== 2 || all[1].dir !== '') errs.push('bwh20: restore did not send an empty folder: ' + JSON.stringify(all));
      }
      window.__WHISPER_MOVE_FAIL__ = 'whisper-move-no-space';
      btnByText('whisperMoveFolder').click();
      await until(() => !document.getElementById('confirm-modal').classList.contains('hidden'), 60);
      document.getElementById('confirm-ok').click();
      await until(() => core.toastEl.classList.contains('show') && core.toastEl.textContent.includes(core.errText('whisper-move-no-space')), 80);
      if (!core.toastEl.textContent.includes(core.errText('whisper-move-no-space'))) errs.push('bwh20: a refused move does not show its reason: ' + core.toastEl.textContent);
    }
    """)
    return failed
