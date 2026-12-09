"""Capture controls remain hidden until the expert switch is enabled."""
from .arprobe import make_ar_probe
from .harness import module_preloads


def run(browser, tmp):
    probe = make_ar_probe(browser, tmp)
    # The capture modules stay lazy here, so they are preloaded (fetched, not run): the
    # first right click on Record imports them, and an import that was not preloaded can
    # stall under virtual time on a slow machine.
    return probe("capture-tools", "capture tools: disabled boot, live enable and live disable",
                 "index", "1000x780",
                 module_preloads("captureUi.js", "capture.js") +
                 '<script>window.__KEEP_CAPTURE_LAZY__ = true; window.__SEED_SETTINGS__ = { ui_flags: { captureTools: false, cameraRecord: true } };</script>\n', r"""
    await bootReady();
    const byId = (id) => document.getElementById(id);
    const shown = (el) => !!el && el.getClientRects().length > 0;
    const controls = ['snip-btn', 'record-btn', 'picker-btn', 'ocr-btn'];
    const capture = await import('./captureUi.js');
    const captureRows = ['screenshot', 'screenRecord', 'cameraRecord', 'keyOverlay', 'videoEditor', 'ocr'];
    const row = (key) => document.querySelector(`#expert-flags [data-setting-row="${key}"]`);
    const master = () => row('captureTools')?.querySelector('input[type="checkbox"]');
    const captureTab = () => [...document.querySelectorAll('#expert-tabs-bar .expert-tab')]
      .find((tab) => tab.textContent.trim() === 'Capture');
    const checkControls = (on) => {
      for (const id of controls) {
        if (shown(byId(id)) !== on) errs.push(`wrong visibility for ${id} with captureTools=${on}`);
      }
    };
    const checkHotkeys = (on) => {
      byId('hotkey-list-btn').click();
      for (const kind of ['recStop', 'recPause']) {
        if (shown(document.querySelector(`[data-hk-row="${kind}:"]`)) !== on) errs.push(`wrong visibility for ${kind} hotkey`);
      }
      byId('shortcuts-modal-close').click();
    };
    checkControls(false);
    byId('snip-btn').click();
    window.__FIRE__('snip-captured', {});
    await sleep(200);
    if (capture.captureUi || callsFor('open_snip').length) errs.push('disabled capture loaded or opened the editor');
    if (callsFor('ocr_languages').length || callsFor('default_recording_dir').length) errs.push('disabled capture fetched capture settings');
    if (shown(byId('file-btn')) === false) errs.push('the shared file control was hidden');

    byId('gear').click();
    checkHotkeys(false);
    byId('expert-open').click();
    await until(captureTab);
    captureTab().click();
    if (!shown(master()) || master().checked) errs.push('the capture switch is missing or initially on');
    for (const key of captureRows) if (row(key)) errs.push(`disabled capture still renders the ${key} row`);
    master().click();
    await until(() => row('screenRecord'));
    if (!master().checked || !callsFor('set_ui_flag').some((a) => a.key === 'captureTools' && a.enabled)) {
      errs.push('the master switch did not enable capture');
    }
    for (const key of captureRows) if (!shown(row(key))) errs.push(`enabled capture has no visible ${key} row`);
    if (capture.captureUi) errs.push('enabling capture loaded the editor before its first use');
    byId('expert-back').click();
    checkHotkeys(true);
    byId('settings-close').click();
    checkControls(true);
    byId('record-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    await until(() => shown(byId('camera-menu-item')));
    if (!shown(byId('camera-menu-item')) || !shown(byId('open-editor-pop-item')) || !shown(byId('manage-recordings-item'))) {
      errs.push('the record menu did not show the camera, editor and manager after enabling');
    }
    byId('camera-menu-item').click();
    await until(() => callsFor('open_camera_window').length);
    if (callsFor('open_camera_window').length !== 1) errs.push('the camera entry did not open exactly once');
    byId('snip-btn').click();
    await until(() => callsFor('open_snip').length);
    if (callsFor('open_snip').length !== 1) errs.push('the screenshot button did not open exactly once');

    byId('gear').click();
    byId('expert-open').click();
    captureTab().click();
    master().click();
    await until(() => document.body.classList.contains('noflag-captureTools'));
    checkControls(false);
    for (const key of captureRows) if (row(key)) errs.push(`live disable still renders the ${key} row`);
    byId('settings-close').click();
    byId('record-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    byId('snip-btn').click();
    await sleep(200);
    if (shown(byId('camera-menu-item')) || callsFor('open_snip').length !== 1) errs.push('live disable left a capture opener active');
""")
