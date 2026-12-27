"""Dictation button probes: the quick voice settings menu a right-click opens, and the error messages."""
from .arprobe import make_ar_probe


def run(browser, tmp):
    ar_probe = make_ar_probe(browser, tmp)
    failed = 0
    # Right-click on the microphone opens the quick voice settings menu.
    failed += ar_probe('bvq01', 'voice input: right-click on the microphone opens the quick settings menu', 'index', '880x600', '<script>window.__SEED_SETTINGS__ = { ui_flags: { voice: true, voiceAutoStop: false } };</script>\n', r"""
    await bootReady();
    const core = await import('./core.js');
    const pop = () => document.querySelector('.voice-pop:not(.hidden)');
    const rowOf = (k) => document.querySelector('.voice-pop [data-setting-row="' + k + '"]');
    const rightClick = async (id) => {
      document.getElementById(id).dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      await sleep(400);
    };
    await rightClick('voice-btn');
    const p = pop();
    if (!p) errs.push('bvq01: no menu after the right-click on the microphone');
    else {
      const r = p.getBoundingClientRect();
      if (r.left < 0 || r.top < 0 || r.right > innerWidth || r.bottom > innerHeight) errs.push('bvq01: the menu leaves the window: ' + JSON.stringify([r.left, r.top, r.right, r.bottom]));
      for (const k of ['voiceAutoStop', 'voicePunct']) if (!rowOf(k)) errs.push('bvq01: the row ' + k + ' is missing');
      // The rarely changed settings live in the expert menu only.
      for (const k of ['voiceLang', 'voiceInsert', 'voiceInterim', 'voiceSounds']) if (rowOf(k)) errs.push('bvq01: the row ' + k + ' belongs to the expert menu only');
      const sec = rowOf('voiceAutoStopSec');
      if (!sec || !sec.classList.contains('hidden')) errs.push('bvq01: the silence seconds row should be hidden while auto-stop is off');
      if (p.querySelector('.voice-pop-mic, .voice-pop-sound, .voice-pop-sep')) errs.push('bvq01: the menu still has the microphone row or the sound settings button');
      if (!p.firstElementChild || !p.firstElementChild.classList.contains('voice-pop-head') || !p.firstElementChild.firstElementChild.classList.contains('voice-pop-title')) errs.push('bvq01: the menu does not start with its title');
      const gear = p.querySelector('.voice-pop-head .voice-pop-gear');
      if (!gear || gear.getAttribute('aria-label') !== core.t('voicePopAllSettings') || !gear.title) errs.push('bvq01: the settings gear in the corner is missing its label');
      else {
        gear.click();
        await sleep(300);
        if (pop()) errs.push('bvq01: the gear leaves the quick menu open');
        if (document.getElementById('settings').classList.contains('hidden') || !document.querySelector('#settings-expert [data-setting-row="voiceEngine"]')) errs.push('bvq01: the gear does not open the expert menu on the voice settings');
      }
      // The local engine rows: the engine choice always, microphone and model manager only for Whisper.
      if (!rowOf('voiceEngine')) errs.push('bvq01: the engine row is missing');
      const mic = rowOf('voiceMic');
      const models = p.querySelector('.voice-pop-models');
      if (!mic || !mic.classList.contains('hidden')) errs.push('bvq01: the microphone row should be hidden for the Windows engine');
      if (!models || !models.classList.contains('hidden')) errs.push('bvq01: the models button should be hidden for the Windows engine');
      const eng = rowOf('voiceEngine') && rowOf('voiceEngine').querySelector('select');
      if (!eng) errs.push('bvq01: the engine row has no list');
      else {
        eng.value = 'whisper';
        eng.dispatchEvent(new Event('change', { bubbles: true }));
        await sleep(300);
        if (mic && mic.classList.contains('hidden')) errs.push('bvq01: the microphone row stays hidden after picking Whisper');
        if (models && models.classList.contains('hidden')) errs.push('bvq01: the models button stays hidden after picking Whisper');
        eng.value = 'windows';
        eng.dispatchEvent(new Event('change', { bubbles: true }));
        await sleep(300);
        if (mic && !mic.classList.contains('hidden')) errs.push('bvq01: the microphone row stays visible after picking Windows again');
      }
      const sw = rowOf('voiceAutoStop') && rowOf('voiceAutoStop').querySelector('input');
      if (!sw) errs.push('bvq01: the auto-stop row has no switch');
      else {
        sw.click(); await sleep(300);
        if (sec && sec.classList.contains('hidden')) errs.push('bvq01: the silence seconds row stays hidden after auto-stop is switched on');
        if (core.settings.ui_flags.voiceAutoStop !== true) errs.push('bvq01: the auto-stop switch did not reach the settings');
      }
    }
    await rightClick('voice-btn');
    if (!pop()) errs.push('bvq01: the menu did not reopen');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await sleep(200);
    if (pop()) errs.push('bvq01: Escape did not close the menu');
    // Every dictation failure is shown: the nothing-heard toast names the device and offers the
    // sound settings, the other codes map to their own message.
    const dict = await import('./dictation.js');
    const toastMsg = () => (document.querySelector('#toast .toast-msg') || {}).textContent || '';
    dict.routeVoiceError({ code: 'voice-nothing-heard', mic: 'Test Microphone' });
    await sleep(100);
    if (toastMsg().indexOf('Test Microphone') < 0) errs.push('bvq01: the nothing-heard toast does not name the microphone: ' + toastMsg());
    const act = document.querySelector('#toast .toast-btn');
    if (!act) errs.push('bvq01: the nothing-heard toast has no sound settings button');
    else {
      act.click(); await sleep(150);
      if (window.__SOUND_SETTINGS_OPENED__ !== true) errs.push('bvq01: the sound settings button did not call the backend');
    }
    for (const code of ['voice-network', 'voice-mic', 'voice-audio', 'voice-no-topic', 'voice-failed']) {
      dict.routeVoiceError({ code });
      await sleep(60);
      if (!toastMsg() || toastMsg().indexOf('voice-') >= 0) errs.push('bvq01: ' + code + ' shows no message of its own: ' + toastMsg());
    }
    // A start the user cancelled is no failure: neither the string nor the payload form shows anything.
    const coreMod = await import('./core.js');
    coreMod.hideToast(); await sleep(100);
    dict.routeVoiceError('cancelled');
    dict.routeVoiceError({ code: 'cancelled' });
    await sleep(100);
    if (coreMod.toastEl.classList.contains('show')) errs.push('bvq01: a cancelled start raised a toast: ' + toastMsg());
    // From the editor: the menu sits above the dialog.
    document.querySelector('#grid .tile') && document.querySelector('#grid .tile').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 40 }));
    await sleep(300);
    const ed = document.querySelector('#ctx [data-act="edit"]');
    if (!ed) errs.push('bvq01: no edit entry in the tile menu (fixture)');
    else {
      ed.click(); await sleep(500);
      await rightClick('modal-voice-btn');
      const p2 = pop();
      if (!p2) errs.push('bvq01: no menu from the editor microphone');
      else {
        const zp = parseInt(getComputedStyle(p2).zIndex, 10);
        const zm = parseInt(getComputedStyle(document.getElementById('modal')).zIndex, 10);
        if (!(zp > zm)) errs.push('bvq01: the menu (z ' + zp + ') is not above the editor (z ' + zm + ')');
      }
    }
""")
    failed += ar_probe('v2', 'dictation: a final text that lands late replaces the live partial instead of doubling it', 'index', '1000x780', '<script>window.__SEED_SETTINGS__ = { ui_flags: { voiceInterim: true } };</script>\n', r"""
    await bootReady();
    const btn = document.getElementById('voice-btn');
    const input = document.getElementById('input');
    input.value = '';
    btn.click(); await sleep(100);
    window.__FIRE__('voice-partial', { id: 1, token: 1, text: 'hello' });
    await sleep(50);
    if (input.value.trim() !== 'hello') errs.push('564-v2: fixture: the partial did not land, got ' + JSON.stringify(input.value));
    window.__FIRE__('voice-stopped', { id: 1, token: 1, reason: 'manual' });
    await sleep(50);
    window.__FIRE__('voice-text', { id: 1, token: 1, text: 'hello world' });
    await sleep(100);
    if (input.value.trim() !== 'hello world') errs.push('564-v2: the late final text should replace the partial, field holds ' + JSON.stringify(input.value));
""")
    failed += ar_probe('bvp01', 'dictation: a final text that arrives after the stop still lands in the field it was started for (no live preview)', 'index', '1000x780', '<script>window.__SEED_SETTINGS__ = { ui_flags: { voiceInterim: false } };</script>\n', r"""
    await bootReady();
    const btn = document.getElementById('voice-btn');
    const input = document.getElementById('input');
    input.value = '';
    btn.click(); await sleep(100);
    window.__FIRE__('voice-partial', { id: 1, token: 1, text: '' });
    await sleep(50);
    window.__FIRE__('voice-stopped', { id: 1, token: 1, reason: 'manual' });
    await sleep(50);
    window.__FIRE__('voice-text', { id: 1, token: 1, text: 'spoken before the stop' });
    await sleep(100);
    if (input.value.trim() !== 'spoken before the stop') errs.push('bvp01: a final text after the stop did not land, field holds ' + JSON.stringify(input.value));
""")
    # The editor reuses one text field for every prompt: a phrase that arrives after the editor closed
    # and another prompt opened must not land in that next prompt.
    failed += ar_probe('bvp02', 'dictation: a late phrase of a closed editor never lands in the prompt opened next', 'index', '1000x780', '<script>window.__SEED_SETTINGS__ = { ui_flags: { voiceInterim: false, mdPreview: false } };</script>\n', r"""
    await bootReady();
    const core = await import('./core.js');
    const ses = await import('./editorSession.js');
    const mbtn = document.getElementById('modal-voice-btn');
    ses.openModal({ mode: 'create', text: '' });
    await sleep(150);
    mbtn.click(); await sleep(100);
    window.__FIRE__('voice-partial', { id: 1, token: 1, text: '' });
    await sleep(50);
    window.__FIRE__('voice-stopped', { id: 1, token: 1, reason: 'manual' });
    await sleep(50);
    window.__FIRE__('voice-text', { id: 1, token: 1, text: 'same editor' });
    await sleep(100);
    if (core.modal.text.value.indexOf('same editor') < 0) errs.push('bvp02: fixture: a late phrase inside the same editor session did not land, field holds ' + JSON.stringify(core.modal.text.value));
    ses.closeModal(); await sleep(100);
    ses.openModal({ mode: 'create', text: '' });
    await sleep(150);
    mbtn.click(); await sleep(100);
    window.__FIRE__('voice-partial', { id: 1, token: 2, text: '' });
    await sleep(50);
    window.__FIRE__('voice-stopped', { id: 1, token: 2, reason: 'manual' });
    await sleep(50);
    ses.closeModal(); await sleep(100);
    ses.openModal({ mode: 'create', text: 'second prompt' });
    await sleep(150);
    window.__FIRE__('voice-text', { id: 1, token: 2, text: 'belongs to the first' });
    await sleep(150);
    if (core.modal.text.value !== 'second prompt') errs.push('bvp02: a late phrase of the closed editor landed in the next prompt: ' + JSON.stringify(core.modal.text.value));
    """)
    # The pause slider starts at 1 min and reaches ten minutes (the start and end sounds are
    # played by Windows, see the stop_tone unit tests).
    failed += ar_probe('bvs01', 'dictation: the pause slider starts at 1 min and reaches 10 min', 'index', '880x600', '<script>window.__SEED_SETTINGS__ = { ui_flags: { voice: true, voiceAutoStop: true } };</script>\n', r"""
    await bootReady();
    const btn = document.getElementById('voice-btn');
    btn.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    await sleep(400);
    const row = document.querySelector('.voice-pop [data-setting-row="voiceAutoStopSec"]');
    const slider = row && row.querySelector('input[type=range]');
    const out = row && row.querySelector('.value-out');
    if (!slider || !out) errs.push('bvs01: the pause slider is missing');
    else {
      if (!/^1\s?min$/.test(out.textContent.trim())) errs.push('bvs01: the pause readout starts at ' + JSON.stringify(out.textContent));
      slider.value = slider.max;
      slider.dispatchEvent(new Event('input', { bubbles: true }));
      await sleep(50);
      if (out.textContent.indexOf('10') < 0 || /s$/.test(out.textContent.trim())) errs.push('bvs01: the top of the pause slider reads ' + JSON.stringify(out.textContent));
    }
""")
    # A value that differs from its default shows the small reset button; in the dictation menu
    # it must be as big as in the expert menu, not squeezed by the generic menu button padding.
    failed += ar_probe('bvr01', 'dictation menu: the reset button beside a changed value is full size', 'index', '880x600', '<script>window.__SEED_SETTINGS__ = { ui_flags: { voice: true, voiceAutoStop: true }, ui_values: { voiceAutoStopSec: 90 } };</script>\n', r"""
    await bootReady();
    document.getElementById('voice-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    await sleep(400);
    const row = document.querySelector('.voice-pop [data-setting-row="voiceAutoStopSec"]');
    const btn = row && row.querySelector('.expert-row-reset');
    if (!btn) errs.push('bvr01: no reset button in the changed row');
    else if (btn.classList.contains('hidden')) errs.push('bvr01: the reset button is hidden for a changed value');
    else {
      const r = btn.getBoundingClientRect();
      const icon = btn.querySelector('svg');
      const i = icon ? icon.getBoundingClientRect() : { width: 0, height: 0 };
      if (r.width < 20 || r.height < 20) errs.push('bvr01: the reset button is only ' + r.width + 'x' + r.height);
      if (i.width < 14 || i.height < 14) errs.push('bvr01: the reset icon is only ' + i.width + 'x' + i.height);
    }
""")
    # The per-row reset buttons of the quick menu act on the menu itself: the control shows the
    # default again and the button hides, whether or not the expert menu holds the same rows.
    reset_body = r"""
    await bootReady();
    const core = await import('./core.js');
    const cfgm = await import('./expertConfig.js');
    const rowsm = await import('./expertMenuRows.js');
    const rowOf = (k) => document.querySelector('.voice-pop:not(.hidden) [data-setting-row="' + k + '"]');
    const fire = (el, type) => el.dispatchEvent(new Event(type, { bubbles: true }));
    const esc = async () => { document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); await sleep(250); };
    const open = async () => { document.getElementById('voice-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })); await sleep(400); };
    const resetOf = (k) => { const r = rowOf(k); return r && r.querySelector('.expert-row-reset'); };
    if (%(expert)s) {
      document.getElementById('gear').click(); await sleep(300);
      document.getElementById('expert-open').click(); await sleep(400);
      const find = () => document.querySelector('#expert-flags [data-setting-row="voiceMic"]');
      for (const tab of document.querySelectorAll('#expert-tabs-bar .expert-tab')) { if (find()) break; tab.click(); await sleep(150); }
      if (!find()) errs.push('bvx: fixture: the expert menu does not hold the voice rows');
      await esc();
      await esc();
      if (!find()) errs.push('bvx: fixture: the expert rows are gone after closing the expert menu');
    }
    await open();
    if (!rowOf('voiceMic')) { errs.push('bvx: no quick menu'); return; }
    // A value row: slider and readout fall back to the default, the button hides.
    const cfg = cfgm.EXPERT_VALUES.voiceAutoStopSec;
    {
      const slider = rowOf('voiceAutoStopSec').querySelector('input[type=range]');
      slider.value = cfg.stops.indexOf(120);
      fire(slider, 'input'); fire(slider, 'change'); await sleep(300);
      if (resetOf('voiceAutoStopSec').classList.contains('hidden')) errs.push('bvx: no reset button after the pause value changed');
      resetOf('voiceAutoStopSec').click(); await sleep(400);
      const out = rowOf('voiceAutoStopSec').querySelector('.value-out').textContent;
      if (out !== rowsm.formatValue(cfg, cfg.def)) errs.push('bvx: the pause readout stays ' + JSON.stringify(out) + ' after the reset');
      if (cfg.stops[Number(rowOf('voiceAutoStopSec').querySelector('input[type=range]').value)] !== cfg.def) errs.push('bvx: the pause slider does not return to its default');
      if (!resetOf('voiceAutoStopSec').classList.contains('hidden')) errs.push('bvx: the pause reset button stays visible after the reset');
      if (core.settings.ui_values.voiceAutoStopSec !== cfg.def) errs.push('bvx: the pause default was not stored');
    }
    // A switch row.
    {
      const def = core.shipsOn('voicePunct');
      rowOf('voicePunct').querySelector('input').click(); await sleep(300);
      if (resetOf('voicePunct').classList.contains('hidden')) errs.push('bvx: no reset button after the punctuation switch changed');
      resetOf('voicePunct').click(); await sleep(400);
      if (rowOf('voicePunct').querySelector('input').checked !== def) errs.push('bvx: the punctuation switch does not return to its default');
      if (!resetOf('voicePunct').classList.contains('hidden')) errs.push('bvx: the punctuation reset button stays visible after the reset');
    }
    // A dropdown row.
    {
      const s = rowOf('voiceMic').querySelector('select');
      s.value = 'mic-b'; fire(s, 'change'); await sleep(300);
      if (resetOf('voiceMic').classList.contains('hidden')) errs.push('bvx: no reset button after the microphone changed');
      const before = document.querySelector('.voice-pop').getBoundingClientRect();
      resetOf('voiceMic').focus(); resetOf('voiceMic').click(); await sleep(400);
      const after = document.querySelector('.voice-pop').getBoundingClientRect();
      if (Math.abs(after.left - before.left) > 1 || Math.min(Math.abs(after.top - before.top), Math.abs(after.bottom - before.bottom)) > 1) errs.push('bvx: the menu left its button after a reset');
      if (!rowOf('voiceMic').contains(document.activeElement)) errs.push('bvx: the focus did not return to the reset row');
      if (rowOf('voiceMic').querySelector('select').value !== '') errs.push('bvx: the microphone does not return to its default');
      if (!resetOf('voiceMic').classList.contains('hidden')) errs.push('bvx: the microphone reset button stays visible after the reset');
    }
"""
    seed_voice = '<script>window.__SEED_SETTINGS__ = { ui_flags: { voice: true, voiceAutoStop: true }, ui_texts: { voiceEngine: "whisper" } };</script>\n'
    failed += ar_probe('bvx01', 'dictation menu: the reset buttons restore the default in the menu itself', 'index', '1000x780', seed_voice, reset_body % {'expert': 'false'})
    failed += ar_probe('bvx02', 'dictation menu: the reset buttons work while the expert menu holds the same rows', 'index', '1000x780', seed_voice, reset_body % {'expert': 'true'})
    # Every control of the quick menu once: change lands in the settings and shows in the menu
    # and the expert menu after reopening; the reset brings the default back and hides its button.
    failed += ar_probe('bvx03', 'dictation menu: every control writes its setting and resets', 'index', '1000x780', seed_voice, r"""
    await bootReady();
    const core = await import('./core.js');
    const cfgm = await import('./expertConfig.js');
    const rowsm = await import('./expertMenuRows.js');
    const xm = await import('./expertMenu.js');
    const rowOf = (k) => document.querySelector('.voice-pop:not(.hidden) [data-setting-row="' + k + '"]');
    const fire = (el, type) => el.dispatchEvent(new Event(type, { bubbles: true }));
    const esc = async () => { document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); await sleep(250); };
    const open = async () => { document.getElementById('voice-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })); await sleep(400); };
    const expertRow = async (k) => {
      xm.renderExpert();
      const find = () => document.querySelector('#expert-flags [data-setting-row="' + k + '"]');
      for (const tab of document.querySelectorAll('#expert-tabs-bar .expert-tab')) { if (find()) break; tab.click(); await sleep(120); }
      return find();
    };
    const cfg = cfgm.EXPERT_VALUES.voiceAutoStopSec;
    const dd = (k, text, to, def, gate) => ({
      k, apply: (row) => { const s = row.querySelector('select'); s.value = to; fire(s, 'change'); },
      read: (row) => row.querySelector('select').value, changed: to, def,
      stored: () => core.settings.ui_texts[text], gate });
    const sw = (k, gate) => ({
      k, apply: (row) => row.querySelector('input').click(),
      read: (row) => row.querySelector('input').checked, changed: !core.shipsOn(k), def: core.shipsOn(k),
      stored: () => core.settings.ui_flags[k], gate });
    const hiddenIs = (k, want, what) => { const r = rowOf(k); if (!r || r.classList.contains('hidden') !== want) errs.push('bvx03: ' + what); };
    const specs = [
      dd('voiceEngine', 'voiceEngine', 'windows', 'whisper', (changed) => {
        hiddenIs('voiceMic', changed, 'the microphone row ' + (changed ? 'stays' : 'does not come back') + ' after the engine ' + (changed ? 'change' : 'reset'));
        const m = document.querySelector('.voice-pop:not(.hidden) .voice-pop-models');
        if (!m || m.classList.contains('hidden') !== changed) errs.push('bvx03: the models button does not follow the engine');
      }),
      dd('voiceMic', 'voiceMic', 'mic-b', ''),
      sw('voiceAutoStop', () => hiddenIs('voiceAutoStopSec', !core.flag('voiceAutoStop'), 'the seconds row does not follow the auto-stop switch')),
      sw('voicePunct'),
      { k: 'voiceAutoStopSec',
        apply: (row) => { const s = row.querySelector('input[type=range]'); s.value = cfg.stops.indexOf(120); fire(s, 'input'); fire(s, 'change'); },
        read: (row) => row.querySelector('.value-out').textContent, changed: rowsm.formatValue(cfg, 120), def: rowsm.formatValue(cfg, cfg.def),
        stored: () => core.settings.ui_values.voiceAutoStopSec, storedChanged: 120, storedDef: cfg.def },
    ];
    await open();
    // The seconds row needs the auto-stop switch on: seeded on, restored after its own audit.
    for (const s of specs) {
      if (s.k === 'voiceAutoStopSec' && !core.flag('voiceAutoStop')) { rowOf('voiceAutoStop').querySelector('input').click(); await sleep(300); }
      const tag = 'bvx03: ' + s.k + ': ';
      const wantChanged = 'storedChanged' in s ? s.storedChanged : s.changed;
      const wantDef = 'storedDef' in s ? s.storedDef : s.def;
      s.apply(rowOf(s.k)); await sleep(350);
      if (s.stored() !== wantChanged) errs.push(tag + 'the change did not reach the settings: ' + JSON.stringify(s.stored()));
      if (s.gate) s.gate(true);
      const btn = rowOf(s.k).querySelector('.expert-row-reset');
      if (!btn || btn.classList.contains('hidden')) errs.push(tag + 'no reset button after the change');
      await esc(); await open();
      if (s.read(rowOf(s.k)) !== s.changed) errs.push(tag + 'the reopened menu shows ' + JSON.stringify(s.read(rowOf(s.k))));
      const er = await expertRow(s.k);
      if (!er || s.read(er) !== s.changed) errs.push(tag + 'the expert menu shows ' + JSON.stringify(er && s.read(er)));
      await esc(); await open();
      rowOf(s.k).querySelector('.expert-row-reset').click(); await sleep(450);
      if (s.read(rowOf(s.k)) !== s.def) errs.push(tag + 'the reset leaves ' + JSON.stringify(s.read(rowOf(s.k))));
      if (!rowOf(s.k).querySelector('.expert-row-reset').classList.contains('hidden')) errs.push(tag + 'the reset button stays after the reset');
      if (s.stored() !== wantDef) errs.push(tag + 'the default was not stored: ' + JSON.stringify(s.stored()));
      if (s.gate) s.gate(false);
    }
    // The models button closes the menu and opens the model manager.
    {
      const m = document.querySelector('.voice-pop:not(.hidden) .voice-pop-models');
      if (!m || m.classList.contains('hidden')) errs.push('bvx03: the models button is not shown for the local engine');
      else {
        m.click(); await sleep(400);
        if (document.querySelector('.voice-pop:not(.hidden)')) errs.push('bvx03: the menu stays open after the models button');
        if (document.getElementById('whisper-models-modal').classList.contains('hidden')) errs.push('bvx03: the models button did not open the model manager');
      }
    }
""")
    # The model manager button sits in the engine row, right of the engine choice, only for Whisper.
    failed += ar_probe('bvm01', 'dictation menu: a Models button right of the engine choice opens the model manager', 'index', '880x600', '<script>window.__SEED_SETTINGS__ = { ui_flags: { voice: true }, ui_texts: { voiceEngine: "whisper" } };</script>\n', r"""
    await bootReady();
    document.getElementById('voice-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    await sleep(400);
    const pop = () => document.querySelector('.voice-pop:not(.hidden)');
    const p = pop();
    const row = p && p.querySelector('[data-setting-row="voiceEngine"]');
    const btn = row && row.querySelector('.voice-pop-models');
    const sel = row && row.querySelector('select');
    if (!btn || !sel) errs.push('bvm01: the models button is not inside the engine row');
    else {
      if (btn.classList.contains('hidden') || btn.getBoundingClientRect().width < 20) errs.push('bvm01: the models button is not visible for Whisper');
      const b = btn.getBoundingClientRect(), s = sel.getBoundingClientRect();
      if (b.left < s.right - 1 || Math.abs(b.top - s.top) > 6) errs.push('bvm01: the models button is not right of the engine choice: ' + JSON.stringify([b.left, b.top, s.right, s.top]));
      if (btn.textContent.trim() !== 'Models') errs.push('bvm01: the models button reads ' + JSON.stringify(btn.textContent));
    }
    if (/Whisper[- ]?(models|Modelle)/i.test(p ? p.textContent : '')) errs.push('bvm01: the old Whisper models row is still in the menu');
    if (sel) {
      sel.value = 'windows';
      sel.dispatchEvent(new Event('change', { bubbles: true }));
      await sleep(300);
      if (btn && !btn.classList.contains('hidden')) errs.push('bvm01: the models button stays visible for the Windows engine');
      sel.value = 'whisper';
      sel.dispatchEvent(new Event('change', { bubbles: true }));
      await sleep(300);
      if (btn && btn.classList.contains('hidden')) errs.push('bvm01: the models button stays hidden after picking Whisper');
    }
    if (btn) {
      btn.click();
      await sleep(400);
      if (pop()) errs.push('bvm01: the menu stays open after the models button');
      if (document.getElementById('whisper-models-modal').classList.contains('hidden')) errs.push('bvm01: the models button did not open the model manager');
    }
""")
    # A fresh install dictates offline (the backend seeds the engine): the row reads Whisper without a
    # modified marker, and the first microphone click without a model opens the model window instead
    # of showing a notice.
    failed += ar_probe('bvm02', 'dictation: a fresh install starts on Whisper and a click without a model opens the model window', 'index', '880x600', '<script>window.__SEED_SETTINGS__ = { ui_flags: { voice: true }, ui_texts: { voiceEngine: "whisper" } }; window.__VOICE_START_FAIL__ = "voice-whisper-no-model";</script>\n', r"""
    await bootReady();
    const modal = document.getElementById('whisper-models-modal');
    document.getElementById('voice-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    await sleep(400);
    const sel = document.querySelector('.voice-pop:not(.hidden) [data-setting-row="voiceEngine"] select');
    if (!sel) errs.push('bvm02: no engine choice in the dictation menu');
    else if (sel.value !== 'whisper') errs.push('bvm02: the engine choice reads ' + sel.value + ' on a fresh install');
    const reset = document.querySelector('.voice-pop:not(.hidden) [data-setting-row="voiceEngine"] .expert-row-reset');
    if (reset && !reset.classList.contains('hidden')) errs.push('bvm02: the seeded engine counts as a changed value');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await sleep(300);
    if (!modal.classList.contains('hidden')) errs.push('bvm02: the model window is open before any click');
    window.__SMOKE_CALLS__.length = 0;
    document.getElementById('voice-btn').click();
    await sleep(600);
    if (modal.classList.contains('hidden')) errs.push('bvm02: the click without a model did not open the model window');
    if (/no model|kein Modell/i.test(document.getElementById('toast') ? document.getElementById('toast').textContent : '')) errs.push('bvm02: a notice shows instead of the model window');
""")
    # Three small animated dots mark where the text will land from the moment a phrase is handed to the engine
    # until its text, an empty result, an error or the end of the session arrives.
    failed += ar_probe('bvd01', 'dictation: typed dots at the insertion point while a phrase is recognized, gone on every result and end', 'index', '1000x780', '<script>window.__SEED_SETTINGS__ = { ui_flags: { voiceInterim: false } };</script>\n', r"""
    await bootReady();
    const btn = document.getElementById('voice-btn');
    const input = document.getElementById('input');
    const dot = () => document.querySelector('.voice-dot');
    const dict = await import('./dictation.js');
    const caret = () => {
      const b = input.getBoundingClientRect(), p = dict.caretPoint(input, input.selectionStart);
      return { x: b.left + input.clientLeft + p.x - input.scrollLeft, y: b.top + input.clientTop + p.y - input.scrollTop, h: p.h };
    };
    // The dots are text in the field's font: left edge within 2 px of the caret (or clamped inside the
    // field), baseline within 1 px of the text baseline, grey, smaller than the field's text.
    const checkDots = (d, tag) => {
      const r = d.getBoundingClientRect(), c = caret(), b = input.getBoundingClientRect();
      const pt = dict.caretPoint(input, input.selectionStart);
      const base = b.top + input.clientTop + pt.base - input.scrollTop;
      const own = d.querySelector('.voice-dot-base').getBoundingClientRect().top;
      if (Math.abs(own - base) > 1) errs.push('bvd01: ' + tag + ': baseline off by ' + (own - base) + ' px ' + JSON.stringify([own, base, pt, r.top, b.top]));
      const want = Math.min(c.x, b.left + input.clientLeft + input.clientWidth - d.querySelector('.voice-dot-size').offsetWidth);
      if (Math.abs(r.left - want) > 2) errs.push('bvd01: ' + tag + ': left edge ' + (r.left - want) + ' px off the caret');
      if (!(parseFloat(getComputedStyle(d).fontSize) < parseFloat(getComputedStyle(input).fontSize))) errs.push('bvd01: ' + tag + ': dots not smaller than the text');
      if (getComputedStyle(d).fontFamily !== getComputedStyle(input).fontFamily) errs.push('bvd01: ' + tag + ': another font');
      if (getComputedStyle(d).color === getComputedStyle(input).color) errs.push('bvd01: ' + tag + ': dots not grey');
      if (r.left < b.left - 0.5 || r.right > b.right + 0.5 || r.top < b.top || r.bottom > b.bottom) errs.push('bvd01: ' + tag + ': the dots leave the field: ' + JSON.stringify([r.left, r.right, b.left, b.right]));
      return r.left - c.x;
    };
    let token = 0;
    const begin = async (value) => {
      input.value = value;
      input.dispatchEvent(new Event('input', { bubbles: true }));
      input.setSelectionRange(value.length, value.length);
      btn.click(); await sleep(150);
      token += 1;
      window.__FIRE__('voice-partial', { id: 1, token, text: '' });
      await sleep(50);
      if (dot()) errs.push('bvd01: a dot shows before any phrase was handed over');
    };
    // 1. Empty field: the dot sits at the start of the first line.
    await begin('');
    window.__FIRE__('voice-phrase-end', { id: 1, token });
    await sleep(100);
    const d1 = dot();
    if (!d1) errs.push('bvd01: no dot after the phrase end');
    if (d1) {
      // The field's grey hint steps aside while the dots stand in it.
      const ph = getComputedStyle(input, '::placeholder');
      if (!input.classList.contains('voice-dots-field') || !(ph.opacity === '0' || /transparent|, 0\)$/.test(ph.color))) errs.push('bvd01: the placeholder still shows under the dots: ' + ph.color + ' ' + ph.opacity);
    }
    const cs = getComputedStyle(input);
    let top1 = 0;
    if (d1) {
      checkDots(d1, 'empty field');
      top1 = d1.getBoundingClientRect().top - input.getBoundingClientRect().top;
      // The animation: ".", "..", "..." through content steps; the global reduced-motion rule reaches it.
      const af = getComputedStyle(d1, '::after');
      if (af.animationName === 'none') errs.push('bvd01: the dots are not animated');
      if (Math.abs(parseFloat(af.animationDuration) - 1.2) > 0.01) errs.push('bvd01: the dot cycle is ' + af.animationDuration);
      const anim = d1.getAnimations({ subtree: true }).find((x) => x.animationName === 'voice-dot-typing');
      if (!anim) errs.push('bvd01: no running dot animation');
      else {
        // The headless page paints no frames, so the clock is set by hand: 0.4 s per step.
        anim.pause();
        const at = {};
        for (const t of [100, 500, 900, 1300]) { anim.currentTime = t; at[t] = getComputedStyle(d1, '::after').content; }
        if (at[100] !== '"."' || at[500] !== '".."' || at[900] !== '"..."' || at[1300] !== '"."') errs.push('bvd01: the cycle steps are ' + JSON.stringify(at));
      }
    }
    // 2. The text arrives: the dot is gone.
    window.__FIRE__('voice-text', { id: 1, token, text: 'hello' });
    await sleep(100);
    if (dot()) errs.push('bvd01: the dot stays after the text arrived');
    if (input.classList.contains('voice-dots-field')) errs.push('bvd01: the placeholder stays hidden after the text arrived');
    window.__FIRE__('voice-stopped', { id: 1, token, reason: 'manual' });
    await sleep(100);
    // 3. Two lines in the field: the caret is on the third line, so the dot is two lines lower.
    await begin('one\ntwo\n');
    window.__FIRE__('voice-phrase-end', { id: 1, token });
    await sleep(100);
    const d3 = dot();
    if (!d3) errs.push('bvd01: no dot below existing lines');
    else {
      checkDots(d3, 'third line');
      const rowH = (input.scrollHeight - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom)) / 3;
      const dy = (d3.getBoundingClientRect().top - input.getBoundingClientRect().top) + input.scrollTop - top1;
      if (Math.abs(dy - 2 * rowH) > 4) errs.push('bvd01: the dots are not two lines lower on the third line: ' + JSON.stringify([dy, rowH]));
    }
    // A desktop grab (screenshot) while the window stays on screen: the dots are out of the picture, then back.
    window.__FIRE__('capture-grab', true);
    await sleep(60);
    if (dot()) errs.push('bvd01: the dots show during a desktop grab');
    window.__FIRE__('capture-grab', false);
    await sleep(60);
    if (!dot()) errs.push('bvd01: the dots do not return after the desktop grab');
    // 4. Two phrases waiting: the dot stays until the second one is in.
    window.__FIRE__('voice-phrase-end', { id: 1, token });
    await sleep(60);
    window.__FIRE__('voice-text', { id: 1, token, text: 'first' });
    await sleep(100);
    if (!dot()) errs.push('bvd01: the dot vanished while a second phrase is still being recognized');
    window.__FIRE__('voice-text', { id: 1, token, text: 'second' });
    await sleep(100);
    if (dot()) errs.push('bvd01: the dot stays after the last text arrived');
    // 5. A phrase that came out empty ends with an empty partial.
    window.__FIRE__('voice-phrase-end', { id: 1, token });
    await sleep(60);
    if (!dot()) errs.push('bvd01: no dot for the next phrase');
    window.__FIRE__('voice-partial', { id: 1, token, text: '' });
    await sleep(100);
    if (dot()) errs.push('bvd01: the dot stays after an empty result');
    // 6. An error and a stop remove it.
    window.__FIRE__('voice-phrase-end', { id: 1, token });
    await sleep(60);
    window.__FIRE__('voice-error', { id: 1, token, code: 'voice-failed' });
    await sleep(150);
    if (dot()) errs.push('bvd01: the dot stays after an error');
    if (input.classList.contains('voice-dots-field')) errs.push('bvd01: the placeholder stays hidden after an error');
    await begin('');
    window.__FIRE__('voice-phrase-end', { id: 1, token });
    await sleep(60);
    window.__FIRE__('voice-stopped', { id: 1, token, reason: 'manual' });
    await sleep(100);
    if (dot()) errs.push('bvd01: the dot stays after the session ended');
    // 7. The caret at the right edge of a full line: the dots are clamped inside the field, not hidden.
    let full = '';
    const y0 = dict.caretPoint(input, 0).y;
    for (let i = 0; i < 400; i++) { full += 'm'; input.value = full; if (dict.caretPoint(input, full.length).y !== y0) { full = full.slice(0, -1); break; } }
    await begin(full);
    window.__FIRE__('voice-phrase-end', { id: 1, token });
    await sleep(100);
    if (!dot()) errs.push('bvd01: the dots are hidden at the right edge of the field');
    else checkDots(dot(), 'right edge');
    window.__FIRE__('voice-stopped', { id: 1, token, reason: 'manual' });
    await sleep(100);
    // 8. A phrase end of an old session shows nothing.
    window.__FIRE__('voice-phrase-end', { id: 1, token });
    await sleep(60);
    if (dot()) errs.push('bvd01: a phrase end outside a session shows a dot');
""", motion=True)
    # A cold model takes a while to load: a small bar above the field shows the percent until text arrives.
    failed += ar_probe('bvl01', 'dictation: a bar with the percent shows while the speech model loads', 'index', '1000x780', '<script>window.__SEED_SETTINGS__ = { ui_flags: { voiceInterim: false } };</script>\n', r"""
    await bootReady();
    const btn = document.getElementById('voice-btn');
    const input = document.getElementById('input');
    const bar = () => document.querySelector('.voice-load');
    const text = () => (bar() && bar().textContent) || '';
    let token = 0;
    const begin = async () => {
      btn.click(); await sleep(150);
      token += 1;
      window.__FIRE__('voice-partial', { id: 1, token, text: '' });
      await sleep(50);
    };
    await begin();
    if (bar()) errs.push('bvl01: a bar shows before any progress arrived');
    window.__FIRE__('voice-loading', { id: 1, token, stage: 'load', pct: 42 });
    await sleep(80);
    if (!bar()) errs.push('bvl01: no bar after a progress event');
    else {
      if (!/42/.test(text())) errs.push('bvl01: the text lacks the percent: ' + text());
      if (/\{n\}/.test(text())) errs.push('bvl01: the placeholder was not filled: ' + text());
      const fill = bar().querySelector('.whisper-progress-fill');
      const track = fill && fill.parentElement.getBoundingClientRect();
      const filled = fill && (fill.getBoundingClientRect().right - track.left) / track.width * 100;
      if (!fill || Math.abs(filled - 42) > 0.5) errs.push('bvl01: the fill is not at 42 %: ' + filled);
      if (bar().getAttribute('aria-valuenow') !== '42') errs.push('bvl01: aria-valuenow is ' + bar().getAttribute('aria-valuenow'));
      const r = bar().getBoundingClientRect(), b = input.getBoundingClientRect();
      if (r.bottom > b.top + 1 || r.left < 0 || r.right > innerWidth || r.top < 0) errs.push('bvl01: the bar is not above the field: ' + JSON.stringify([r.top, r.bottom, b.top]));
    }
    // Progress only grows; an event of another session is ignored.
    window.__FIRE__('voice-loading', { id: 1, token, stage: 'load', pct: 30 });
    await sleep(60);
    if (!/42/.test(text())) errs.push('bvl01: the bar went back: ' + text());
    window.__FIRE__('voice-loading', { id: 1, token: token + 7, stage: 'load', pct: 90 });
    await sleep(60);
    if (!/42/.test(text())) errs.push('bvl01: an event of another session moved the bar: ' + text());
    window.__FIRE__('voice-loading', { id: 1, token, stage: 'verify', pct: 77 });
    await sleep(60);
    if (!/77/.test(text())) errs.push('bvl01: the bar did not follow: ' + text());
    // A desktop grab keeps it out of the picture.
    window.__FIRE__('capture-grab', true);
    await sleep(60);
    if (bar()) errs.push('bvl01: the bar shows during a desktop grab');
    window.__FIRE__('capture-grab', false);
    await sleep(60);
    if (!bar()) errs.push('bvl01: the bar does not return after the desktop grab');
    // The last event ends it.
    window.__FIRE__('voice-loading', { id: 1, token, stage: 'load', pct: 100 });
    await sleep(60);
    if (bar()) errs.push('bvl01: the bar stays after the load ended');
    // Text, an error and the end of the session each remove it too.
    window.__FIRE__('voice-loading', { id: 1, token, stage: 'load', pct: 10 });
    await sleep(60);
    window.__FIRE__('voice-text', { id: 1, token, text: 'hello' });
    await sleep(80);
    if (bar()) errs.push('bvl01: the bar stays after the first text');
    window.__FIRE__('voice-loading', { id: 1, token, stage: 'load', pct: 10 });
    await sleep(60);
    window.__FIRE__('voice-error', { id: 1, token, code: 'voice-failed' });
    await sleep(150);
    if (bar()) errs.push('bvl01: the bar stays after an error');
    await begin();
    window.__FIRE__('voice-loading', { id: 1, token, stage: 'load', pct: 10 });
    await sleep(60);
    window.__FIRE__('voice-stopped', { id: 1, token, reason: 'manual' });
    await sleep(100);
    if (bar()) errs.push('bvl01: the bar stays after the session ended');
    window.__FIRE__('voice-loading', { id: 1, token, stage: 'load', pct: 50 });
    await sleep(60);
    if (bar()) errs.push('bvl01: a progress event outside a session shows a bar');
""")
    # A second right-click on the same button closes the menu; the other button takes it over.
    seed = '<script>window.__SEED_SETTINGS__ = { ui_flags: { voice: true }, ui_texts: { voiceEngine: "whisper", voiceMic: "gone", voiceMicName: "Studio mic" } };</script>\n'
    failed += ar_probe('bvt01', 'voice input: the second right-click closes the quick settings, a missing microphone keeps its name', 'index', '1000x780', seed, r"""
    await bootReady();
    const pop = () => document.querySelector('.voice-pop:not(.hidden)');
    const rightClick = async (id) => {
      const btn = document.getElementById(id);
      btn.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 2 }));
      btn.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 2 }));
      btn.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2 }));
      await sleep(400);
    };
    const mic = () => document.querySelector('.voice-pop:not(.hidden) [data-setting-row="voiceMic"] select');
    await rightClick('voice-btn');
    if (!pop()) { errs.push('bvt01: no menu after the first right-click'); return; }
    if (!mic() || mic().value !== 'gone' || !/Studio mic/.test(mic().selectedOptions[0]?.textContent || '')) errs.push('bvt01: the missing microphone is not named: ' + (mic() && mic().selectedOptions[0]?.textContent));
    await rightClick('voice-btn');
    if (pop()) errs.push('bvt01: the second right-click left the menu open');
    await rightClick('voice-btn');
    if (!pop()) errs.push('bvt01: the third right-click did not open the menu again');
    // Closed by a press elsewhere, the next right-click opens it.
    document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
    document.body.click();
    await sleep(300);
    if (pop()) errs.push('bvt01: a press elsewhere left the menu open');
    // The device comes back under a new id: the backend finds it by name and the row shows it.
    window.__MIC_LIST__ = [{ id: 'mic-new', name: 'Studio mic' }];
    window.__MIC_ROWS__ = { voiceMic: 'mic-new', voiceMicName: 'Studio mic' };
    await rightClick('voice-btn');
    await sleep(200);
    if (!mic() || mic().value !== 'mic-new' || mic().selectedOptions[0].textContent !== 'Studio mic') errs.push('bvt01: the returned microphone is not selected: ' + (mic() && mic().value));
    if (mic() && mic().options.length !== 2) errs.push('bvt01: the list still holds the old entry');
""")
    return failed
