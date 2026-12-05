"""Boot does not ask the backend about voice, microphones or the whisper catalog before they are needed."""
from .arprobe import make_ar_probe

VOICE_CMDS = "['list_mic_devices', 'whisper_catalog', 'voice_languages', 'voice_support']"


def run(browser, tmp):
    ar_probe = make_ar_probe(browser, tmp)
    failed = 0
    off = '<script>window.__SEED_SETTINGS__ = { ui_flags: { voice: false, recAudioMic: false } };</script>\n'
    failed += ar_probe('bvb01', 'voice boot: with voice and the microphone switched off, none of the four commands runs at boot', 'index', '880x600', off, r"""
    await bootReady();
    await sleep(800);
    const names = %s;
    for (const c of names) if (callsFor(c).length) errs.push('bvb01: ' + c + ' ran at boot with the feature off (' + callsFor(c).length + 'x)');
    // Switching voice on later is its first use: the expert menu asks once.
    const core = await import('./core.js');
    const menu = await import('./expertMenu.js');
    core.settings.ui_flags = { ...core.settings.ui_flags, voice: true };
    menu.showSettingsPage('expert');
    menu.renderExpert();
    await until(() => callsFor('list_mic_devices').length > 0 && callsFor('voice_support').length > 0, 60);
    menu.renderExpert();
    await sleep(200);
    for (const c of names) if (callsFor(c).length !== 1) errs.push('bvb01: ' + c + ' ran ' + callsFor(c).length + 'x after the first expert render, expected once');
    """ % VOICE_CMDS)
    failed += ar_probe('bvb02', 'voice boot: with voice on, only voice_support follows the first paint; the lists wait for the expert menu', 'index', '880x600', '', r"""
    await bootReady();
    await until(() => callsFor('voice_support').length > 0, 100);
    if (callsFor('voice_support').length !== 1) errs.push('bvb02: voice_support ran ' + callsFor('voice_support').length + 'x, expected once after the first paint');
    for (const c of ['list_mic_devices', 'whisper_catalog', 'voice_languages']) {
      if (callsFor(c).length) errs.push('bvb02: ' + c + ' ran at boot');
    }
    const menu = await import('./expertMenu.js');
    menu.showSettingsPage('expert');
    menu.renderExpert();
    await until(() => callsFor('voice_languages').length > 0 && callsFor('whisper_catalog').length > 0, 60);
    await sleep(200);
    for (const c of %s) if (callsFor(c).length !== 1) errs.push('bvb02: ' + c + ' ran ' + callsFor(c).length + 'x after the expert menu opened, expected once');
    const live = await import('./expertMenuLive.js');
    if (!live.micDevicesCache.some((d) => d.name === 'Desk microphone')) errs.push('bvb02: the microphone list did not arrive in the cache');
    if (!live.voiceLangsCache.length) errs.push('bvb02: the dictation languages did not arrive in the cache');
    """ % VOICE_CMDS)
    return failed
