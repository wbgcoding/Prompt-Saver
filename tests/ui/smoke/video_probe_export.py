"""Third part of the video editor probe: the Export tab, scale fields and the closing record."""


VIDEO_PROBE_EXPORT = """\
    // Export opens from its own tab; the Export tab is the selected one then, there is no title
    // bar Export button, and the Edit tab leads back.
    document.getElementById('ve-tab-export').click();
    await sleep(80);
    if (document.getElementById('ve-panel-export').classList.contains('hidden')) {
      errs.push('the export button did not reveal the export panel');
    }
    if (document.getElementById('ve-tab-export').getAttribute('aria-selected') !== 'true'
        || [...document.querySelectorAll('.ve-tab')].filter((t) => t.getAttribute('aria-selected') === 'true').length !== 1) {
      errs.push('987: the Export tab is not the one selected tab while the export panel is shown');
    }
    if (document.getElementById('ve-export-' + 'open')) errs.push('the title bar still has an Export button');
    if (!document.querySelector('.ve-tab[data-panel="ve-panel-export"]')) errs.push('987: the Export tab is missing');
    {
      const tabEdit = document.getElementById('ve-tab-edit');
      tabEdit.click();
      await sleep(60);
      if (document.getElementById('ve-panel-edit').classList.contains('hidden')) errs.push('935: the Edit tab did not lead back from the export panel');
      document.getElementById('ve-tab-export').click();
      await sleep(60);
    }
    rawKeyCheck('export tab');
    sideScan(errs, 'export tab');

    // ---- 366: free width/height/percent scale fields, lock-aspect,
    // snap-to-even, the fixed-height anti-upscale guard, the Export tab's
    // read-only summary + "Change..." button, and undo ----
    document.getElementById('ve-tab-edit').click();
    await sleep(80);
    {
      const wField = document.getElementById('ve-scale-w');
      const hField = document.getElementById('ve-scale-h');
      const lockBox = document.getElementById('ve-scale-lock');
      const opsBefore = document.querySelectorAll('#ve-ops-list .ve-op-row').length;

      if (!lockBox.checked) errs.push('366: aspect lock is not on by default');
      // 1280x720 on the 1920x1080 fixture, lock on -- height must follow.
      wField.value = '1280';
      wField.dispatchEvent(new Event('change'));
      await sleep(30);
      if (wField.value !== '1280' || hField.value !== '720') {
        errs.push('366: locked width change did not carry height to 720, got ' + wField.value + 'x' + hField.value);
      }
      const rowsAfterScale = document.querySelectorAll('#ve-ops-list .ve-op-row').length;
      if (rowsAfterScale !== opsBefore + 1) {
        errs.push('366: setting a scale did not add exactly one op row');
      }
      const scaleRow = [...document.querySelectorAll('#ve-ops-list .ve-op-row')].pop();
      if (!scaleRow || !scaleRow.textContent.includes('1280') || !scaleRow.textContent.includes('720')) {
        errs.push('366: the op row does not show the 1280x720 target: ' + (scaleRow && scaleRow.textContent));
      }

      // Unlock: a width change must leave the height field alone.
      lockBox.checked = false;
      lockBox.dispatchEvent(new Event('change'));
      await sleep(30);
      wField.value = '800';
      wField.dispatchEvent(new Event('change'));
      await sleep(30);
      if (hField.value !== '720') {
        errs.push('366: an unlocked width change moved the height field, got ' + hField.value);
      }

      // An odd width always snaps to an even number.
      wField.value = '801';
      wField.dispatchEvent(new Event('change'));
      await sleep(30);
      if (Number(wField.value) % 2 !== 0) {
        errs.push('366: an odd width was not snapped to an even number, got ' + wField.value);
      }

      // Re-lock, then the 25% preset must set both numbers and mark itself selected.
      lockBox.checked = true;
      lockBox.dispatchEvent(new Event('change'));
      await sleep(30);
      const presetBtns = [...document.querySelectorAll('#ve-scale-presets button')];
      const pct25 = presetBtns.find((b) => b.dataset.key === '25');
      if (!pct25) {
        errs.push('366: no 25% preset button found');
      } else {
        pct25.click();
        await sleep(30);
        if (wField.value !== '480' || hField.value !== '270') {
          errs.push('366: the 25% preset did not set 480x270, got ' + wField.value + 'x' + hField.value);
        }
        if (!pct25.classList.contains('sel')) {
          errs.push('366: the 25% preset button is not marked selected after being picked');
        }
      }

      // The Export tab mirrors the same target as a read-only summary (no Change button) and
      // shows the resulting size as plain text.
      document.getElementById('ve-tab-export').click();
      await sleep(80);
      const summary = document.getElementById('ve-export-scale-summary').textContent;
      if (summary.trim() !== '480 × 270 px') {
        errs.push('366: the export-tab scale summary is not the scaled size 480 x 270: ' + summary);
      }
      if (document.getElementById('ve-export-scale-edit')) {
        errs.push('366: the export tab still has a Change button next to the scale summary');
      }

      // A fixed-height preset at or above the source size leaves the frame
      // untouched instead of upscaling it (the source here is 1080p).
      const rowsBeforeGuard = document.querySelectorAll('#ve-ops-list .ve-op-row').length;
      const preset1080 = presetBtns.find((b) => b.dataset.key === '1080');
      if (!preset1080) {
        errs.push('366: no 1080p preset button found');
      } else {
        preset1080.click();
        await sleep(30);
        const rowsAfterGuard = document.querySelectorAll('#ve-ops-list .ve-op-row').length;
        if (rowsAfterGuard !== rowsBeforeGuard - 1) {
          errs.push('366: picking the 1080p preset on a 1080p source did not clear the scale op (anti-upscale guard)');
        }
        if (wField.value !== '1920' || hField.value !== '1080') {
          errs.push('366: after the guard clears the scale, the fields do not show the source size, got ' + wField.value + 'x' + hField.value);
        }
      }

      // Undo restores the original resolution.
      wField.value = '1280';
      wField.dispatchEvent(new Event('change'));
      await sleep(30);
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', code: 'KeyZ', ctrlKey: true, bubbles: true }));
      await sleep(30);
      if (wField.value !== '1920' || hField.value !== '1080') {
        errs.push('366: undo did not restore the original resolution, got ' + wField.value + 'x' + hField.value);
      }
    }

    // ---- 335: the export destination input + its two picker buttons ----
    const destInput = document.getElementById('ve-export-dest');
    if (!destInput.value) {
      errs.push('the export destination field starts empty');
    }
    if (destInput.value.includes('/')) errs.push('the export destination mixes in a forward slash: ' + destInput.value);
    destInput.value = 'C:\\\\Custom\\\\my-clip.mp4';
    destInput.dispatchEvent(new Event('change'));
    await sleep(30);
    if (destInput.value !== 'C:\\\\Custom\\\\my-clip.mp4') {
      errs.push('typing a destination path directly did not stick as an override');
    }
    destInput.value = 'C:/Custom/slash-clip.mp4';
    destInput.dispatchEvent(new Event('change'));
    await sleep(30);
    if (destInput.value !== 'C:\\\\Custom\\\\slash-clip.mp4') {
      errs.push('a typed forward-slash destination was not written with backslashes: ' + destInput.value);
    }
    destInput.value = 'C:\\\\Custom\\\\my-clip.mp4';
    destInput.dispatchEvent(new Event('change'));
    await sleep(30);
    const pickedFile = destInput.value;
    document.getElementById('ve-export-choose-folder').click();
    await sleep(80);
    if (destInput.value === pickedFile) {
      errs.push('"Export to..." did not change the destination after picking a folder');
    }
    if (!destInput.value.startsWith('C:\\\\Videos\\\\Exports')) {
      errs.push('"Export to..." did not build the path from the picked folder');
    }
    // An externally opened file suggests its own folder, but a folder picked here wins.
    const { VE } = await import('./videoCore.js');
    const { updateExportNote } = await import('./videoExport.js');
    VE.originDir = 'C:\\\\Elsewhere';
    updateExportNote();
    if (!destInput.value.startsWith('C:\\\\Elsewhere')) {
      errs.push('an externally opened file does not suggest its own folder');
    }
    document.getElementById('ve-export-choose-folder').click();
    await sleep(80);
    if (!destInput.value.startsWith('C:\\\\Videos\\\\Exports')) {
      errs.push('"Export to..." lost against the folder of an externally opened file: ' + destInput.value);
    }

    // ---- the plain "File name" field, separate from the full path above --
    // a valid custom name flows straight into the export call, an invalid
    // one shows an inline hint and disables Export, but leaves Copy to
    // clipboard alone since that one never reads this field ----
    const nameInput = document.getElementById('ve-export-name');
    const nameHint = document.getElementById('ve-export-name-hint');
    nameInput.value = 'Demo 1';
    nameInput.dispatchEvent(new Event('input'));
    await sleep(30);
    if (!destInput.value.endsWith('Demo 1.mp4')) {
      errs.push('typing "Demo 1" into the file-name field did not update the export destination: ' + destInput.value);
    }
    if (!nameHint.classList.contains('hidden')) {
      errs.push('a valid file name still shows the invalid-name hint');
    }
    window.__SMOKE_ARGS__ = [];
    document.getElementById('ve-export-start').click();
    await sleep(150);
    const nameExportCall = (window.__SMOKE_ARGS__ || []).find(([cmd]) => cmd === 'export_video');
    if (!nameExportCall || !String(nameExportCall[1].req.dest_path).endsWith('Demo 1.mp4')) {
      errs.push('export_video was not called with the typed file name');
    }
    nameInput.value = 'a/b';
    nameInput.dispatchEvent(new Event('input'));
    await sleep(30);
    if (nameHint.classList.contains('hidden')) {
      errs.push('an invalid file name ("a/b") does not show the inline hint');
    }
    if (!nameInput.classList.contains('invalid')) {
      errs.push('an invalid file name does not mark the field itself invalid');
    }
    if (!document.getElementById('ve-export-start').disabled) {
      errs.push('an invalid file name does not disable Export');
    }
    // Copy to clipboard writes to its own throwaway temp name and never
    // reads this field, so an invalid name here must not block it.
    if (document.getElementById('ve-export-clip').disabled) {
      errs.push('an invalid file name wrongly disables Copy to clipboard');
    }
    // Leave the field valid again so the probe steps below are not blocked
    // by this one's own leftover invalid state.
    nameInput.value = 'ps-smoke-recording-edit';
    nameInput.dispatchEvent(new Event('input'));
    await sleep(30);

    // ---- 503: a destination the backend does not recognize (e.g. a file
    // opened from outside the app) opens the export-folder picker and
    // retries once instead of failing outright ----
    window.__EXPORT_DEST_REFUSED_ONCE__ = false;
    window.__SMOKE_CALLS__ = [];
    destInput.value = 'C:\\\\Outside\\\\REFUSEDEST-clip.mp4';
    destInput.dispatchEvent(new Event('change'));
    await sleep(30);
    window.__PICK_FOLDER__ = 'C:\\\\Retry\\\\Folder';
    document.getElementById('ve-export-start').click();
    await sleep(250);
    if (!window.__SMOKE_CALLS__.includes('pick_export_folder')) {
      errs.push('503: a refused export destination did not open the export-folder picker');
    }
    const retryStatus = document.getElementById('ve-export-status').textContent;
    if (!retryStatus.includes('C:\\\\Retry\\\\Folder')) {
      errs.push(`503: the retried export did not land in the picked folder, status reads ${JSON.stringify(retryStatus)}`);
    }
    if (document.getElementById('ve-export-saveas').classList.contains('hidden')) {
      errs.push('503: the retried export did not complete successfully');
    }
    // After a file export the two actions on the result show up under the status line and act on
    // the file just written.
    {
      const doneRow = document.getElementById('ve-export-done-row');
      const exportedPath = (await import('./videoCore.js')).VE.lastExport;
      if (doneRow.classList.contains('hidden')) errs.push('open-file: the folder/file buttons are hidden after a file export');
      if (doneRow.previousElementSibling.id !== 've-export-status') errs.push('open-file: the buttons do not sit directly under the status line');
      window.__SMOKE_ARGS__ = [];
      document.getElementById('ve-export-open-folder').click();
      document.getElementById('ve-export-open-file').click();
      await sleep(40);
      const reveals = window.__SMOKE_ARGS__.filter((c) => c[0] === 'reveal_export_output');
      const opens = window.__SMOKE_ARGS__.filter((c) => c[0] === 'open_export_output');
      if (reveals.length !== 1 || reveals[0][1].path !== exportedPath) errs.push('open-file: Open folder did not reveal the exported file once: ' + JSON.stringify(reveals));
      if (opens.length !== 1 || opens[0][1].path !== exportedPath) errs.push('open-file: Open file did not open the exported file once: ' + JSON.stringify(opens));
    }
    {
      const keptDest = String((await import('./videoCore.js')).VE.destOverride || '');
      if (!keptDest.includes('Retry')) errs.push('F-dest: the typed destination kept its refused folder after the retry: ' + keptDest);
    }
    // The one control that acts on a finished export reads "Save as..." (it moves
    // the file) with a tooltip, and the old pre-export file picker is gone: the name
    // field plus "Export to..." cover it. The row reads like the screenshot editor's:
    // Stop export, Save as, Copy, then the primary Export; Stop export shows only while a run goes.
    {
      const moveBtn = document.getElementById('ve-export-saveas');
      const moveText = moveBtn.textContent.trim();
      if (moveText !== 'Save as…') errs.push('547: the post-export button reads ' + JSON.stringify(moveText) + ', expected Save as...');
      if (!moveBtn.title || !moveBtn.title.includes('exported')) errs.push('547: the Save as button has no tooltip: ' + JSON.stringify(moveBtn.title));
      if (document.getElementById('ve-export-choose-file')) errs.push('547: the pre-export Save as button still exists');
      const saveAsLike = [...document.querySelectorAll('#ve-panel-export button')].filter((b) => /Save as|Speichern unter/.test(b.textContent) && b.id !== 've-export-saveas');
      if (saveAsLike.length) errs.push('547: a Save as button is still in the export panel: ' + saveAsLike.map((b) => b.id).join(','));
      const rowIds = [...document.getElementById('ve-export-cancel').parentElement.querySelectorAll('button')].map((b) => b.id).join(',');
      if (rowIds !== 've-export-cancel,ve-export-saveas,ve-export-clip,ve-export-start') errs.push('673: the export row order is ' + rowIds);
      if (!document.getElementById('ve-export-cancel').classList.contains('hidden')) errs.push('673: Stop export is shown although no export runs');
      if (document.getElementById('ve-export-clip').textContent.trim() !== 'Copy') errs.push('673: the clipboard button reads ' + JSON.stringify(document.getElementById('ve-export-clip').textContent.trim()));
    }
    window.__PICK_FOLDER__ = null;

    // ---- 503: cancelling that picker is a plain no-op -- no export, no error ----
    window.__EXPORT_DEST_REFUSED_ONCE__ = false;
    destInput.value = 'C:\\\\Outside\\\\REFUSEDEST-cancel.mp4';
    destInput.dispatchEvent(new Event('change'));
    await sleep(30);
    window.__PICK_FOLDER__ = null; // cancel
    window.__SMOKE_CALLS__ = [];
    document.getElementById('ve-export-start').click();
    await sleep(250);
    if (!window.__SMOKE_CALLS__.includes('pick_export_folder')) {
      errs.push('503: cancelling the retry picker was never even offered');
    }
    if (document.getElementById('ve-export-status').textContent.toLowerCase().includes('not recognized')) {
      errs.push('503: a cancelled retry showed the raw backend refusal instead of staying silent');
    }
    // gfexp: an auto-named export whose folder was refused keeps the picked folder for the
    // next export of the same recording instead of asking again
    {
      const { VE: veGf } = await import('./videoCore.js');
      const { destPath: destPathGf } = await import('./videoExport.js');
      destInput.value = '';
      destInput.dispatchEvent(new Event('change'));
      await sleep(30);
      veGf.originDir = 'C:\\\\REFUSEDEST-dir';
      window.__EXPORT_DEST_REFUSED_ONCE__ = false;
      window.__PICK_FOLDER__ = 'C:\\\\Retry\\\\Folder';
      document.getElementById('ve-export-start').click();
      await sleep(250);
      const nextDest = destPathGf();
      if (!nextDest.includes('Retry')) errs.push('gfexp: the next export still targets the refused folder: ' + nextDest);
      veGf.originDir = '';
      window.__PICK_FOLDER__ = null;
    }
    destInput.value = 'C:\\\\Custom\\\\my-clip.mp4';
    destInput.dispatchEvent(new Event('change'));
    await sleep(30);

    const formatSel = document.getElementById('ve-export-format');
    // 508: the export format/quality selects, themed across every built-in
    // theme -- a bare select used to fall back to the plain OS look.
    {
      const priorTheme = document.documentElement.getAttribute('data-theme');
      const BUILTIN_THEMES508 = ['light', 'dark', 'programmer', 'neon', 'cyberpunk', 'ocean'];
      const swatch = document.createElement('div');
      swatch.style.cssText = 'position:absolute;left:-9999px;top:-9999px;background-color:var(--surface)';
      document.body.appendChild(swatch);
      const qSel508 = document.getElementById('ve-export-quality');
      for (const theme of BUILTIN_THEMES508) {
        document.documentElement.setAttribute('data-theme', theme);
        const surfaceRgb = getComputedStyle(swatch).backgroundColor;
        for (const sel of [formatSel, qSel508]) {
          if (!sel) continue;
          const label = sel.id;
          const cs = getComputedStyle(sel);
          if (parseFloat(cs.borderTopWidth) <= 0) errs.push('508: ' + label + ' has no border in theme ' + theme);
          if (cs.backgroundColor === 'rgba(0, 0, 0, 0)' || cs.backgroundColor === 'transparent') {
            errs.push('508: ' + label + ' has a transparent background in theme ' + theme);
          }
          // A selected option shows the accent colour (option:checked); pick
          // an unselected one to check the plain surface colour instead.
          const unselected = [...sel.options].find((o) => !o.selected);
          if (unselected) {
            const optBg = getComputedStyle(unselected).backgroundColor;
            if (optBg !== surfaceRgb) {
              errs.push('508: ' + label + ' option background is ' + optBg + ', expected ' + surfaceRgb + ' in theme ' + theme);
            }
          }
        }
      }
      swatch.remove();
      if (priorTheme) document.documentElement.setAttribute('data-theme', priorTheme);
      else document.documentElement.removeAttribute('data-theme');
    }
    const otherOpt = formatSel && [...formatSel.options].find((o) => o.value !== formatSel.value);
    if (otherOpt) {
      const beforeFormatChange = destInput.value;
      formatSel.value = otherOpt.value;
      formatSel.dispatchEvent(new Event('change'));
      await sleep(30);
      if (destInput.value === beforeFormatChange) {
        errs.push('changing the export format did not clear the manual destination override');
      }
    }

    // ---- 367: the avi export format -- extension follows, audio controls
    // and the quality dropdown are disabled exactly for the silent one (gif) ----
    const newFormats = ['avi'];
    const formatExpectedExt = {};
    const silentFormats = new Set(['gif']);
    const optionValues = formatSel ? [...formatSel.options].map((o) => o.value) : [];
    for (const fmt of newFormats) {
      if (!optionValues.includes(fmt)) errs.push(`367: export format select is missing an option for "${fmt}"`);
    }
    const muteMic = document.getElementById('ve-mute-mic');
    const volMic = document.getElementById('ve-vol-mic');
    const muteSys = document.getElementById('ve-mute-sys');
    const volSys = document.getElementById('ve-vol-sys');
    const qualitySel = document.getElementById('ve-export-quality');
    for (const fmt of [...newFormats, 'gif', 'mp4']) {
      if (!optionValues.includes(fmt)) continue;
      formatSel.value = fmt;
      formatSel.dispatchEvent(new Event('change'));
      await sleep(30);
      const wantExt = formatExpectedExt[fmt] || fmt;
      if (!destInput.value.endsWith(`.${wantExt}`)) {
        errs.push(`367: picking "${fmt}" left the destination as "${destInput.value}" instead of ending in .${wantExt}`);
      }
      const wantSilent = silentFormats.has(fmt);
      if (qualitySel.disabled !== wantSilent) {
        errs.push(`367: quality dropdown disabled=${qualitySel.disabled} for "${fmt}", expected ${wantSilent}`);
      }
      for (const [name, el] of [['mute-mic', muteMic], ['vol-mic', volMic], ['mute-sys', muteSys], ['vol-sys', volSys]]) {
        if (wantSilent && !el.disabled) {
          errs.push(`367: ${name} stayed enabled for the silent format "${fmt}"`);
        }
      }
    }
    // Leaving the destination on the last silent format's ".gif" name
    // would break the next real test step below -- put it back on mp4.
    formatSel.value = 'mp4';
    formatSel.dispatchEvent(new Event('change'));
    await sleep(30);

    // ---- 412: the export format note changes with the format, names the
    // silent formats' missing audio, and carries a size estimate ----
    const exportNoteEl = document.getElementById('ve-export-note');
    {
      const trimStartEn = document.querySelector('span[data-i18n="veTrimStart"]');
      const trimEndEn = document.querySelector('span[data-i18n="veTrimEnd"]');
      if (!trimStartEn || trimStartEn.textContent !== 'Video start') errs.push('412: the trim start label reads ' + JSON.stringify(trimStartEn && trimStartEn.textContent));
      if (!trimEndEn || trimEndEn.textContent !== 'Video end') errs.push('412: the trim end label reads ' + JSON.stringify(trimEndEn && trimEndEn.textContent));
    }
    if (optionValues.includes('avi')) {
      formatSel.value = 'avi';
      formatSel.dispatchEvent(new Event('change'));
      await sleep(30);
      const aviNote = exportNoteEl.textContent;
      formatSel.value = 'mp4';
      formatSel.dispatchEvent(new Event('change'));
      await sleep(30);
      const mp4Note = exportNoteEl.textContent;
      if (aviNote === mp4Note) {
        errs.push('412: the export note did not change when the format changed');
      }
      if (!/\\d/.test(mp4Note)) {
        errs.push(`412: the export note carries no size figure for mp4, got ${JSON.stringify(mp4Note)}`);
      }
    }
    for (const fmt of ['gif']) {
      if (!optionValues.includes(fmt)) continue;
      formatSel.value = fmt;
      formatSel.dispatchEvent(new Event('change'));
      await sleep(30);
      const note = exportNoteEl.textContent;
      if (!note.includes('cannot carry sound')) {
        errs.push(`412: the export note is missing the no-audio hint for "${fmt}", got ${JSON.stringify(note)}`);
      }
      if ((note.match(/cannot carry sound/g) || []).length !== 1 || note.includes('GIF carries')) errs.push('412: the gif note names the missing sound more than once, got ' + JSON.stringify(note));
      if (!/\\d/.test(note)) {
        errs.push(`412: the export note carries no size figure for "${fmt}", got ${JSON.stringify(note)}`);
      }
    }
    formatSel.value = 'mp4';
    formatSel.dispatchEvent(new Event('change'));
    await sleep(30);

    // ---- 387: the remaining-time estimate stays hidden below the minimum percent (10%
    // by default), regardless of how fast progress is moving ----
    const exportEtaEl = document.getElementById('ve-export-eta');
    const exportStartBtn = document.getElementById('ve-export-start');
    // probe_recording's fixture duration is 10 real minutes (600000ms) and
    // nothing before this point trims or re-speeds the clip, so a payload's
    // percentage is exactly ms/600000 -- no need to derive it indirectly.
    exportStartBtn.click();
    await sleep(10);
    window.__FIRE__('recording-convert-progress', { job: 'export', ms: 18000 }); // 3%
    await sleep(15);
    window.__FIRE__('recording-convert-progress', { job: 'export', ms: 30000 }); // 5%, fast rate but still under 10%
    await sleep(10);
    if (exportEtaEl.textContent.trim() !== '') {
      errs.push(`387: remaining-time text showed before the minimum percent, got ${JSON.stringify(exportEtaEl.textContent)}`);
    }
    await sleep(120); // let this export resolve so a second one can start clean

    // ---- 387: past the minimum percent, a slow enough rate shows an "about ..." text ----
    // startExport() itself feeds an initial 0% sample the instant it starts, so
    // the very first real tick below is measured against that -- a real 3s gap
    // keeps that first rate low enough for the average to clear the minimum seconds.
    // export_video needs to still be pending 3s in, hence the longer delay.
    window.__EXPORT_DELAY_MS__ = 3500;
    exportStartBtn.click();
    await sleep(3000);
    window.__FIRE__('recording-convert-progress', { job: 'export', ms: 60000 }); // 10% after ~3s -> roughly 3.3%/s
    await sleep(10);
    // A conversion's progress (no job) must not move the export bar.
    window.__FIRE__('recording-convert-progress', { ms: 300000 });
    await sleep(10);
    if (Math.round(document.getElementById('ve-export-progress').value) !== 10) {
      errs.push(`F10: a conversion progress event moved the export bar to ${document.getElementById('ve-export-progress').value}`);
    }
    if (!/about/i.test(exportEtaEl.textContent)) {
      errs.push(`387: remaining-time text did not appear past the minimum percent with a slow rate, got ${JSON.stringify(exportEtaEl.textContent)}`);
    }
    // 55a: while that export is pending the Stop export button shows and stops it; afterwards it is gone.
    {
      const stopBtn = document.getElementById('ve-export-cancel');
      if (stopBtn.classList.contains('hidden') || stopBtn.textContent.trim() !== 'Stop export') {
        errs.push('55a: a running export shows no Stop export button, got ' + JSON.stringify(stopBtn.textContent.trim()) + ' hidden=' + stopBtn.classList.contains('hidden'));
      }
      window.__SMOKE_ARGS__ = [];
      stopBtn.click();
      await sleep(30);
      if (!(window.__SMOKE_ARGS__ || []).some(([cmd]) => cmd === 'cancel_export')) errs.push('55a: Stop export did not call cancel_export');
    }
    await sleep(700);
    window.__EXPORT_DELAY_MS__ = undefined;
    if (!document.getElementById('ve-export-cancel').classList.contains('hidden')) errs.push('55a: Stop export stays shown after the export ended');

    // ---- 399: a real classified ffmpeg failure never shows its raw log text
    // as the headline -- the status line gets the translated key, the raw
    // text only appears, closed by default, under "Technical details" ----
    const errDetails = document.getElementById('ve-export-error-details');
    const errRaw = document.getElementById('ve-export-error-raw');
    const rawNeedle = 'No space left on device';
    destInput.value = 'C:\\\\FAILCLASSIFY\\\\clip.mp4';
    destInput.dispatchEvent(new Event('change'));
    await sleep(30);
    exportStartBtn.click();
    await sleep(120);
    const statusText = document.getElementById('ve-export-status').textContent;
    if (statusText.includes(rawNeedle) || statusText.trim().startsWith('{')) {
      errs.push(`399: export failure status showed the raw/JSON text verbatim, got ${JSON.stringify(statusText)}`);
    }
    if (!statusText.trim()) {
      errs.push('399: export failure left the status line empty');
    }
    if (errDetails.classList.contains('hidden') || errDetails.open) {
      errs.push('399: "Technical details" must appear closed, not hidden and not pre-opened');
    }
    if (!errRaw.textContent.includes(rawNeedle)) {
      errs.push(`399: "Technical details" did not carry the raw ffmpeg text, got ${JSON.stringify(errRaw.textContent)}`);
    }
    // A later successful export must clear both the status wording concern is
    // moot for and the stale details row -- nothing about a past failure
    // should linger once a new export actually starts.
    destInput.value = 'C:\\\\Custom\\\\my-clip.mp4';
    destInput.dispatchEvent(new Event('change'));
    await sleep(30);
    exportStartBtn.click();
    await sleep(120);
    if (!errDetails.classList.contains('hidden')) {
      errs.push('399: a later successful export left the previous failure details row visible');
    }

    // ---- 336: "Copy to clipboard" runs its own export into a throwaway temp
    // file and lands that file on the clipboard, without touching destInput ----
    window.__CLIP_EXPORT_COPIED__ = undefined;
    // The clipboard file is a temp file that gets swept: it never counts as saving the edits.
    const clipVE = (await import('./videoCore.js')).VE;
    clipVE.dirty = true;
    clipVE.editStateKeepOn = true;
    window.__EDIT_STATE_DISCARDED__ = undefined;
    document.getElementById('ve-export-clip').click();
    await sleep(150);
    if (!clipVE.dirty) errs.push('F-clip: a clipboard export cleared the unsaved-edits mark');
    if (window.__EDIT_STATE_DISCARDED__) errs.push('F-clip: a clipboard export dropped the remembered edit state');
    if (!document.getElementById('ve-export-done-row').classList.contains('hidden')) errs.push('open-file: a clipboard export shows the folder/file buttons');
    if (!window.__CLIP_EXPORT_COPIED__) {
      errs.push('"Copy to clipboard" never reached copy_file_to_clipboard');
    } else if (!window.__CLIP_EXPORT_COPIED__.includes('clipexport')) {
      errs.push('"Copy to clipboard" copied something other than its own throwaway temp file');
    }

    document.getElementById('ve-tab-edit').click();
    await sleep(80);

    // ---- a gated control actually reacts when its switch flips ----
    const cropFields = document.getElementById('ve-crop-fields');
    const cropOn = document.getElementById('ve-crop-on');
    const dimmedBefore = cropFields.classList.contains('ve-off');
    cropOn.click();
    await sleep(80);
    if (cropFields.classList.contains('ve-off') === dimmedBefore) {
      errs.push('switching crop on did not change the crop fields enabled state');
    }
    const cropInput = cropFields.querySelector('input');
    if (cropInput && cropInput.disabled !== !cropOn.checked) {
      errs.push('a crop field disabled state does not track the crop switch');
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
