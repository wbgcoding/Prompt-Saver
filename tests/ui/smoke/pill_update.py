"""The prompt-updated event carries no picture: a pill shows it after a follow-up fetch, and only when its revision changed."""
from .arprobe import make_ar_probe

PIXEL = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="


def run(browser, tmp):
    ar_probe = make_ar_probe(browser, tmp)
    return ar_probe('bpu01', 'pill update: a slim prompt-updated event shows the picture after one fetch per revision', 'floating', '240x60', '', r"""
    await until(() => callsFor('resize_float_pill').length > 0, 100);
    const img = document.getElementById('img');
    const pill = document.getElementById('pill');
    let served = '%s';
    window.__STUB_RESULTS__.prompt_image = () => served;
    const slim = (rev, extra) => Object.assign({ id: 'p0', name: 'Slim', text: 'x', color: '#336699', show_image: true,
      image: '', has_image: true, image_rev: rev, variants: [], caption: '' }, extra || {});
    const fetches = () => callsFor('prompt_image').length;
    const before = fetches();
    window.__FIRE__('prompt-updated', slim(7));
    await until(() => img.getAttribute('src') === served, 40);
    if (img.getAttribute('src') !== served) errs.push('bpu01: the picture did not show after the slim event, src ' + img.getAttribute('src'));
    if (!pill.classList.contains('has-image')) errs.push('bpu01: the pill is not in picture mode');
    if (fetches() !== before + 1) errs.push('bpu01: expected one prompt_image fetch, saw ' + (fetches() - before));
    // Same revision: the picture stays, nothing is fetched again.
    window.__FIRE__('prompt-updated', slim(7, { name: 'Renamed' }));
    await sleep(150);
    if (fetches() !== before + 1) errs.push('bpu01: an unchanged revision fetched the picture again');
    if (document.getElementById('label').textContent !== 'Renamed') errs.push('bpu01: the new name did not show');
    if (img.getAttribute('src') !== served) errs.push('bpu01: the picture vanished on an event with the same revision');
    // A new revision: fetched once more.
    served = served + '#2';
    window.__FIRE__('prompt-updated', slim(8));
    await until(() => img.getAttribute('src') === served, 40);
    if (img.getAttribute('src') !== served) errs.push('bpu01: a new revision did not bring the new picture');
    if (fetches() !== before + 2) errs.push('bpu01: expected two fetches in total, saw ' + (fetches() - before));
    // The picture was removed: back to the plain pill, no fetch.
    window.__FIRE__('prompt-updated', slim(0, { has_image: false }));
    await sleep(150);
    if (pill.classList.contains('has-image')) errs.push('bpu01: the pill still shows a picture after it was removed');
    if (fetches() !== before + 2) errs.push('bpu01: removing the picture fetched something');
    """ % PIXEL)
