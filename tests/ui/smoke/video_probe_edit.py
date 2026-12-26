"""Second part of the video editor probe: overlay snapping, duplicates, added clips, colours."""


VIDEO_PROBE_EDIT = """\
    // ---- 393: dragging an overlay near the frame centre snaps it exactly
    // onto that centre, and Alt held during the drag suppresses the snap.
    // Runs after 365 above (rather than right after 356, where it would
    // otherwise sit) because 365 depends on the image overlay still sitting
    // exactly where the 356 drag left it, off-centre, as its own known point
    // to zoom onto -- this block moves it around a great deal, so it runs
    // once that dependency is no longer needed. ----
    {
      const imgRowIdxSnap = overlayKinds.findIndex(([id]) => id === 've-ov-add-image');
      if (ovRows[imgRowIdxSnap]) {
        // The row is still the one selected from 356/364/365 above; a row
        // click toggles selection off, so only click if it is not open.
        const ovEditorBox = document.getElementById('ve-ov-editor');
        const imageAlreadyOpen = !ovEditorBox.classList.contains('hidden') && !!ovEditorBox.querySelector('.ve-path');
        if (!imageAlreadyOpen) {
          ovRows[imgRowIdxSnap].click();
          await sleep(30);
        }
        const xField = document.querySelector('#ve-ov-editor [data-ov-field="rect.x"]');
        const yField = document.querySelector('#ve-ov-editor [data-ov-field="rect.y"]');
        const wField = document.querySelector('#ve-ov-editor [data-ov-field="rect.w"]');
        const hField = document.querySelector('#ve-ov-editor [data-ov-field="rect.h"]');
        if (!xField || !yField || !wField || !hField || !document.querySelector('#ve-rects .ve-rect-image')) {
          errs.push('393: could not find the image overlay rect/fields to test snapping');
        } else {
          const expectX = 960 - Number(wField.value) / 2;
          const expectY = 540 - Number(hField.value) / 2;
          // Moves the overlay by a source-pixel delta, converting it to a
          // client-space drag distance from the rect element's OWN current
          // size against its known source width -- robust to however the
          // video is actually laid out inside the stage, rather than
          // recomputing that layout by hand. Reuses pointerId 1, same as the
          // 356 drag above: a fresh custom id is never recognised as an
          // active pointer by setPointerCapture, only the mouse's own is.
          // renderRects() also rebuilds '#ve-rects' from scratch on every
          // drag, so the rect element is re-queried fresh each call rather
          // than reused from an earlier, by-then-detached one.
          const dragBy = (dxSource, dySource, altKey) => {
            const el = document.querySelector('#ve-rects .ve-rect-image');
            const box = el.getBoundingClientRect();
            const scale = box.width / Number(wField.value);
            const from = { x: box.left + box.width / 2, y: box.top + box.height / 2 };
            const to = { x: from.x + dxSource * scale, y: from.y + dySource * scale };
            el.dispatchEvent(new PointerEvent('pointerdown', { clientX: from.x, clientY: from.y, pointerId: 1, bubbles: true }));
            document.getElementById('ve-rects').dispatchEvent(new PointerEvent('pointermove', { clientX: to.x, clientY: to.y, pointerId: 1, altKey, bubbles: true }));
            document.getElementById('ve-rects').dispatchEvent(new PointerEvent('pointerup', { clientX: to.x, clientY: to.y, pointerId: 1, altKey, bubbles: true }));
          };
          // Move it well away from the centre first, Alt held so this setup
          // move does not get pulled onto a snap line itself.
          dragBy(-300, 200, true);
          await sleep(30);
          if (Number(xField.value) === expectX && Number(yField.value) === expectY) {
            errs.push('393: the Alt-held setup drag left the overlay exactly on the frame centre, cannot prove the next drag snaps it there');
          }
          // Aim to within a source pixel or two of the exact centre -- not
          // exactly on it -- and expect the snap to land it exactly there.
          // The fixed 1920x1080 fixture puts the frame centre at source
          // (960, 540); the tolerance is always well above a couple of
          // source pixels here since the preview is always shown well below
          // its native size.
          let curX = Number(xField.value) + Number(wField.value) / 2;
          let curY = Number(yField.value) + Number(hField.value) / 2;
          dragBy(960 + 1 - curX, 540 - 1 - curY, false);
          await sleep(30);
          if (Number(xField.value) !== expectX || Number(yField.value) !== expectY) {
            errs.push('393: dragging near the frame centre did not snap onto it exactly, got ' +
              xField.value + ',' + yField.value + ' expected ' + expectX + ',' + expectY);
          }
          // The same near-centre approach with Alt held must not snap. The
          // overlay is already sitting exactly on the centre from the drag
          // above, so this nudges it 4 source pixels off -- an even number,
          // so the drag's own even-pixel rounding cannot coincidentally land
          // back on the same value the snap itself would have produced.
          curX = Number(xField.value) + Number(wField.value) / 2;
          curY = Number(yField.value) + Number(hField.value) / 2;
          dragBy(960 + 4 - curX, 540 - 4 - curY, true);
          await sleep(30);
          if (Number(xField.value) === expectX && Number(yField.value) === expectY) {
            errs.push('393: holding Alt during the drag did not suppress the centre snap');
          }
        }
      }
    }

    // ---- 383: the video editor's other half of the zoom-key and
    // click-to-select-handles parity check, screenshot editor side in
    // smoke_test.py's own '383:' block above ----
    {
      const zoomValVe = document.getElementById('ve-preview-zoom-val');
      if (!zoomValVe) {
        errs.push('383: video editor preview has no zoom readout to check');
      } else {
        const readVePct = () => Number(zoomValVe.textContent.replace('%', ''));
        const startPct = readVePct(); // reset to 100 by the 365 check just above
        document.dispatchEvent(new KeyboardEvent('keydown', { key: '+', ctrlKey: true, bubbles: true }));
        await sleep(30);
        const inPct = readVePct();
        if (inPct <= startPct) {
          errs.push('383: Ctrl+Plus did not zoom the video editor preview in (was ' + startPct + '%, now ' + inPct + '%)');
        }
        document.dispatchEvent(new KeyboardEvent('keydown', { key: '-', ctrlKey: true, bubbles: true }));
        await sleep(30);
        document.dispatchEvent(new KeyboardEvent('keydown', { key: '-', ctrlKey: true, bubbles: true }));
        await sleep(30);
        const outPct = readVePct();
        if (outPct >= inPct) {
          errs.push('383: Ctrl+Minus did not zoom the video editor preview out (was ' + inPct + '%, now ' + outPct + '%)');
        }
        document.dispatchEvent(new KeyboardEvent('keydown', { key: '0', ctrlKey: true, bubbles: true }));
        await sleep(30);
        const fitPctVe = readVePct();
        if (fitPctVe !== startPct) {
          errs.push('383: Ctrl+0 did not reset the video editor preview to its starting ' + startPct + '% (got ' + fitPctVe + '%)');
        }
      }

      // 473: zoomed in, every corner of the picture can be panned up to the
      // middle of the stage instead of stopping at the stage border.
      if (zoomValVe) {
        const readPct473 = () => Number(zoomValVe.textContent.replace('%', ''));
        const stageVe = document.getElementById('ve-stage');
        for (let i = 0; i < 20 && readPct473() < 400; i++) {
          document.dispatchEvent(new KeyboardEvent('keydown', { key: '+', ctrlKey: true, bubbles: true }));
          await sleep(20);
        }
        const videoOrig473 = document.getElementById('ve-video');
        let v = videoOrig473;
        // The stub recording never decodes (its asset URL is not loadable), so
        // the element reports no picture size. For this check only, a stand-in
        // <video> that plays a tiny 16:9 clip shipped with the tests (same aspect
        // as the stub probe) takes the original's place in the stage: the preview
        // code looks the element up by id on every call, while the frame loop keeps
        // driving the detached original, which is otherwise never touched.
        if (v && !v.videoWidth) {
          v = videoOrig473.cloneNode(false);
          v.removeAttribute('src');
          videoOrig473.replaceWith(v);
          v.src = 'pan_probe.webm';
          // Virtual time runs through sleeps at once while the decoder needs real time. A load holds
          // the virtual clock, so each round reads the clip again and gives the decoder a moment.
          for (let i = 0; i < 400 && !v.videoWidth; i++) {
            await new Promise((done) => {
              const clip = new XMLHttpRequest(); // fetch() refuses file addresses
              clip.onloadend = done;
              clip.open('GET', 'pan_probe.webm?' + i);
              clip.send();
            });
            await sleep(50);
          }
        }
        if (readPct473() <= 100 || !v || !v.videoWidth) {
          errs.push('473: the pan check could not run (zoom ' + readPct473() + '%, decoded picture width ' + (v ? v.videoWidth : 'no video element') + ')');
        } else {
          // Middle button: a left press on an overlay would grab that overlay instead of the picture.
          const pan = (dx, dy) => {
            stageVe.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 1, pointerId: 1, clientX: 0, clientY: 0 }));
            stageVe.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, button: 1, pointerId: 1, clientX: dx, clientY: dy }));
            stageVe.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 1, pointerId: 1, clientX: dx, clientY: dy }));
          };
          const pictureBox = () => {
            const videoRect = v.getBoundingClientRect();
            const stageRect = stageVe.getBoundingClientRect();
            const zoom = videoRect.width / stageRect.width;
            const s = Math.min(stageRect.width / v.videoWidth, stageRect.height / v.videoHeight);
            const picW = v.videoWidth * s * zoom, picH = v.videoHeight * s * zoom;
            const vcx = videoRect.left + videoRect.width / 2, vcy = videoRect.top + videoRect.height / 2;
            return { left: vcx - picW / 2, top: vcy - picH / 2, right: vcx + picW / 2, bottom: vcy + picH / 2, stageRect };
          };
          pan(5000, 5000);
          await sleep(30);
          {
            const { left, top, stageRect } = pictureBox();
            const scx = stageRect.left + stageRect.width / 2, scy = stageRect.top + stageRect.height / 2;
            if (Math.abs(left - scx) > 2) errs.push('473: the picture left edge cannot be panned to the middle of the stage');
            if (Math.abs(top - scy) > 2) errs.push('473: the picture top edge cannot be panned to the middle of the stage');
          }
          pan(-5000, -5000);
          await sleep(30);
          {
            const { right, bottom, stageRect } = pictureBox();
            const scx = stageRect.left + stageRect.width / 2, scy = stageRect.top + stageRect.height / 2;
            if (Math.abs(right - scx) > 2) errs.push('473: the picture right edge cannot be panned to the middle of the stage');
            if (Math.abs(bottom - scy) > 2) errs.push('473: the picture bottom edge cannot be panned to the middle of the stage');
          }
          document.getElementById('ve-preview-zoom-reset')?.click();
          await sleep(30);
          if (v.style.transform !== '') {
            errs.push('473: resetting the preview zoom left a stale transform on the video element');
          }
        }
        // Whatever happened above, the original element goes back into the stage and
        // the preview to its fit zoom, so the later checks start from the state they expect.
        if (v !== videoOrig473) v.replaceWith(videoOrig473);
        document.getElementById('ve-preview-zoom-reset')?.click();
        await sleep(30);
      }

      // The video editor selects an overlay from its own list rather than by
      // clicking its canvas rectangle -- renderRects() only ever draws the
      // rect and handles of the overlay already selected, so there is
      // nothing on the canvas to click before that. Selecting the pixelate
      // overlay (the same rectangular-region tool the screenshot editor
      // unified the wording for) must still show the same 8 handles.
      // Earlier edits above (355/356: the text and image overlays each got a
      // field or drag commit) replace-and-reappend the edited op, so the list
      // no longer sits in its original add order -- find the pixelate row by
      // its own label rather than assuming overlayKinds' add-time position.
      const ovRows383 = [...document.querySelectorAll('#ve-ov-list .ve-ov-row')];
      const pixelRow = ovRows383.find((r) => r.textContent.startsWith('Pixelate'));
      if (!pixelRow) {
        errs.push('383: could not find the pixelate overlay row to select for the handle count');
      } else {
        pixelRow.click();
        await sleep(30);
        const veHandles = document.querySelectorAll('#ve-rects .ve-rect-pixelate .ve-rect-handle');
        if (veHandles.length !== 8) {
          errs.push('383: selecting the pixelate overlay showed ' + veHandles.length + ' handles, expected 8');
        }
      }
    }

    // ---- 395: with an overlay selected, arrow keys move it (by numFieldStep,
    // default 1 -- see tests/ui/tauri_stub.js), Ctrl+Arrow resizes it instead,
    // comma/period take over frame-stepping, and Escape gives the arrow keys
    // back to the playhead. The pixelate overlay is still selected from the
    // 383 check just above -- being a rect-based overlay its x/y/w/h must
    // stay on even numbers (see snapRect() in video.js), so each press here
    // moves it by 2 (the nearest even number to the default step of 1), not
    // by the step itself; a text overlay has no such rect and moves by the
    // exact step, which is covered by the screenshot editor's own 395 check. ----
    {
      const xField395 = document.querySelector('#ve-ov-editor [data-ov-field="rect.x"]');
      const wField395 = document.querySelector('#ve-ov-editor [data-ov-field="rect.w"]');
      const hintEl = document.getElementById('ve-nudge-hint');
      if (!xField395 || !wField395 || !hintEl) {
        errs.push('395: could not find the selected overlay rect fields or the nudge hint element');
      } else {
        if (hintEl.classList.contains('hidden')) {
          errs.push('395: the nudge hint is not shown while an overlay is selected');
        }
        if (hintEl.offsetHeight !== 0) {
          errs.push('395: the nudge hint takes layout height, so showing it resizes the preview');
        }
        const beforeX = Number(xField395.value);
        for (let i = 0; i < 4; i++) {
          document.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true, cancelable: true }));
          await sleep(20);
        }
        const afterX = Number(document.querySelector('#ve-ov-editor [data-ov-field="rect.x"]').value);
        if (afterX !== beforeX + 8) {
          errs.push('395: four ArrowRight presses moved the selected overlay by ' + (afterX - beforeX) + ', expected exactly 8 (2 per press, rounded up to stay even)');
        }
        const beforeW = Number(document.querySelector('#ve-ov-editor [data-ov-field="rect.w"]').value);
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', ctrlKey: true, bubbles: true, cancelable: true }));
        await sleep(20);
        const afterW = Number(document.querySelector('#ve-ov-editor [data-ov-field="rect.w"]').value);
        if (afterW <= beforeW) {
          errs.push('395: Ctrl+ArrowRight did not grow the selected overlay instead of moving it (was ' + beforeW + ', now ' + afterW + ')');
        }
        const beforeFrame = document.getElementById('ve-frame').textContent;
        document.dispatchEvent(new KeyboardEvent('keydown', { key: '.', bubbles: true, cancelable: true }));
        await sleep(30);
        const afterFrame = document.getElementById('ve-frame').textContent;
        if (afterFrame === beforeFrame) {
          errs.push('395: period did not step a frame forward while an overlay is selected');
        }
        // Escape deselects and hands the arrow keys back to frame-stepping,
        // rather than also popping the close-window confirm dialog.
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
        await sleep(30);
        if (!document.getElementById('confirm-modal').classList.contains('hidden')) {
          errs.push('395: Escape while an overlay was selected also opened the close-window confirm dialog');
        }
        if (!hintEl.classList.contains('hidden')) {
          errs.push('395: the nudge hint stayed visible after Escape deselected the overlay');
        }
        const frameAfterDeselect = document.getElementById('ve-frame').textContent;
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true, cancelable: true }));
        await sleep(30);
        const frameAfterArrow = document.getElementById('ve-frame').textContent;
        if (frameAfterArrow === frameAfterDeselect) {
          errs.push('395: ArrowRight did not move the playhead once nothing was selected');
        }
      }
    }

    // ---- 398: the show-original button (and V) hide the overlay and edit-
    // handle layers so the live preview compares against the untouched source
    // (fades and the export scale target never render live in the first
    // place, so hiding these two is the whole of it here) -- a quick click
    // locks it on until clicked again, holding it only peeks for as long as
    // it stays held, and a badge marks either state. ----
    {
      const origBtn398 = document.getElementById('ve-original');
      const origBadge398 = document.getElementById('ve-original-badge');
      const overlayLive398 = document.getElementById('ve-overlay-live');
      const rects398 = document.getElementById('ve-rects');
      if (!origBtn398 || !origBadge398 || !overlayLive398 || !rects398) {
        errs.push('398: the video editor is missing the show-original button, badge or overlay/rects layers');
      } else {
        if (overlayLive398.classList.contains('hidden') || rects398.classList.contains('hidden')) {
          errs.push('398: the overlay or rects layer starts hidden before the show-original check even runs');
        }
        origBtn398.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerId: 4 }));
        origBtn398.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, pointerId: 4 }));
        await sleep(30);
        if (!overlayLive398.classList.contains('hidden') || !rects398.classList.contains('hidden')) {
          errs.push('398: a quick click on the show-original button did not hide the overlay and rects layers');
        }
        if (origBadge398.classList.contains('ve-badge-off')) errs.push('398: the original badge did not appear once the original was locked on');
        if (!origBtn398.classList.contains('active')) errs.push('398: the show-original button did not switch to its active state while locked on');
        origBtn398.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerId: 4 }));
        origBtn398.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, pointerId: 4 }));
        await sleep(30);
        if (overlayLive398.classList.contains('hidden') || rects398.classList.contains('hidden')) {
          errs.push('398: a second click did not lock the original back off');
        }
        if (!origBadge398.classList.contains('ve-badge-off')) errs.push('398: the original badge stayed after the second click turned it off');
        origBtn398.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerId: 4 }));
        await sleep(450);
        if (!overlayLive398.classList.contains('hidden')) errs.push('398: holding the show-original button down did not hide the overlay layer');
        origBtn398.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, pointerId: 4 }));
        await sleep(30);
        if (overlayLive398.classList.contains('hidden')) errs.push('398: releasing a held show-original press did not restore the overlay layer');
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'v', code: 'KeyV', bubbles: true }));
        await sleep(450);
        if (!overlayLive398.classList.contains('hidden')) errs.push('398: holding V did not hide the overlay layer');
        document.dispatchEvent(new KeyboardEvent('keyup', { key: 'v', code: 'KeyV', bubbles: true }));
        await sleep(30);
        if (overlayLive398.classList.contains('hidden')) errs.push('398: releasing V did not restore the overlay layer');
        // A keyboard activation (Enter or Space on the focused button) arrives as a click with
        // detail 0 and must toggle the locked view like a quick pointer tap.
        origBtn398.focus();
        origBtn398.click();
        await sleep(30);
        if (origBadge398.classList.contains('ve-badge-off')) errs.push('keyboard activation of the show-original button did not turn the original on');
        origBtn398.click();
        await sleep(30);
        if (!origBadge398.classList.contains('ve-badge-off')) errs.push('a second keyboard activation of the show-original button did not turn it off');
      }
    }

    // Both 358 probes below depend on tick()'s own requestAnimationFrame loop
    // actually firing across several real sleeps -- headless Chromium stops
    // producing frames once the page is quiet (see the heartbeat comment
    // earlier in this file), which would otherwise starve tick() of any
    // chance to run during the waits below. Same fix: keep something dirty.
    const beat358 = setInterval(() => {
      document.documentElement.style.setProperty('--smoke-tick-358', String(Date.now()));
      document.body.getBoundingClientRect();
    }, 20);

    // ---- 358: the live-preview element for an overlay is REUSED across
    // renders, not rebuilt (a fresh <img>/<canvas> every frame was the wear
    // pattern behind "the preview works at first and then stops") ----
    {
      const img0 = document.querySelector('#ve-overlay-live .ve-live-image');
      if (!img0) {
        errs.push('358: no live image element to check for node reuse');
      } else {
        img0._probeMarker = 'kept';
        for (let i = 0; i < 5; i++) {
          document.dispatchEvent(new KeyboardEvent('keydown', { key: i % 2 ? 'Home' : 'End', bubbles: true }));
          await sleep(30);
        }
        const img1 = document.querySelector('#ve-overlay-live .ve-live-image');
        if (img1 !== img0 || img1._probeMarker !== 'kept') {
          errs.push('358: the live image overlay element was rebuilt instead of reused across renders');
        }
        const allImages = document.querySelectorAll('#ve-overlay-live .ve-live-image');
        if (allImages.length !== 1) {
          errs.push('358: expected exactly one live image element, found ' + allImages.length);
        }
      }
    }

    // ---- 358: a throw inside tick() must be caught once (toasted) and must
    // not stop the frame loop from correcting the playhead on a later tick ----
    {
      const waitFor358 = async (fn) => { for (let i = 0; i < 20 && !fn(); i++) await sleep(50); return fn(); };
      if (document.activeElement) document.activeElement.blur();
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'End', bubbles: true }));
      await waitFor358(() => document.getElementById('ve-time').textContent === '10:00.000');
      if (document.getElementById('ve-time').textContent !== '10:00.000') {
        errs.push('358: setup: End did not seek to the end of the clip');
      }
      const videoElD = document.getElementById('ve-video');
      const playheadEl = document.getElementById('ve-playhead');
      const realId = playheadEl.id;
      playheadEl.id = 've-playhead-broken-for-test';
      // The stub video mirrors any currentTime assignment back immediately, so
      // going through seek() (which sets VE.playhead to the same value at the
      // same time) never leaves tick() anything to correct. Desyncing
      // currentTime directly, bypassing seek(), is what actually forces the
      // next tick() into its mismatch-correction branch -- the one that
      // touches the (now-broken) #ve-playhead node and should throw.
      videoElD.currentTime = 0;
      const toastEl = document.getElementById('ve-toast');
      await waitFor358(() => !toastEl.classList.contains('hidden') && !!toastEl.textContent);
      if (toastEl.classList.contains('hidden') || !toastEl.textContent || toastEl.textContent === 'veTickError') {
        errs.push('358: a failing tick() did not report itself once via the toast');
      }
      playheadEl.id = realId;
      // Desync again so a later, now-healthy tick has something to correct.
      videoElD.currentTime = 5;
      await waitFor358(() => document.getElementById('ve-time').textContent === '00:05.000');
      if (document.getElementById('ve-time').textContent !== '00:05.000') {
        errs.push('358: the frame loop did not keep correcting the playhead on a later, healthy tick');
      }
    }
    clearInterval(beat358);

    // ---- 359: a replacing op's own _prev undo chain must be capped at
    // undoMax links, not grow forever with every re-edit of the same overlay
    // (editing one overlay 500 times used to keep 500 linked copies alive) ----
    {
      const frameRowIdx = overlayKinds.findIndex(([id]) => id === 've-ov-add-frame');
      let opacityField = null;
      if (ovRows[frameRowIdx]) {
        ovRows[frameRowIdx].click();
        await sleep(30);
        opacityField = document.querySelector('#ve-ov-editor [data-ov-field="opacity"]');
      }
      if (!opacityField) {
        errs.push('359: could not find the frame overlay opacity field to drive 500 commits through');
      } else {
        for (let i = 0; i < 500; i++) {
          opacityField.value = String(10 + (i % 80));
          opacityField.dispatchEvent(new Event('change'));
        }
        await sleep(30);
        const rowsBefore = document.querySelectorAll('#ve-ops-list .ve-op-row').length;
        document.activeElement && document.activeElement.blur();
        // undoMax defaults to 40 (UNDO_MAX_DEFAULT, unset by this fixture): the
        // frame overlay's chain must be exhausted at exactly that many undos,
        // never sooner and never later than the SINGLE row it owns disappearing.
        for (let i = 0; i < 40; i++) {
          document.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', code: 'KeyZ', ctrlKey: true, bubbles: true }));
        }
        await sleep(30);
        const rowsAfter = document.querySelectorAll('#ve-ops-list .ve-op-row').length;
        if (rowsAfter !== rowsBefore - 1) {
          errs.push('359: the _prev undo chain was not capped at undoMax -- expected ' + (rowsBefore - 1) +
            ' op row(s) after 40 undos into 500 commits, found ' + rowsAfter);
        }
      }
    }

    // ---- 392: duplicate an overlay from its row context menu; undo removes
    // only the duplicate, nothing else in the list ----
    {
      const rowsDup = [...document.querySelectorAll('#ve-ov-list .ve-ov-row')];
      const pixelRowDup = rowsDup.find((r) => r.textContent.startsWith('Pixelate'));
      if (!pixelRowDup) {
        errs.push('392: could not find the pixelate overlay row to duplicate');
      } else {
        const beforeCount = rowsDup.length;
        const box = pixelRowDup.getBoundingClientRect();
        pixelRowDup.dispatchEvent(new MouseEvent('contextmenu', {
          bubbles: true, clientX: box.left + 4, clientY: box.top + 4,
        }));
        await sleep(30);
        const ctxMenu = document.querySelector('.ctx');
        const ctxBtns = ctxMenu ? [...ctxMenu.querySelectorAll('button')] : [];
        if (!ctxMenu || ctxMenu.classList.contains('hidden') || ctxBtns.length !== 2) {
          errs.push('392: right-clicking an overlay row did not open a two-action context menu');
        } else {
          ctxBtns[0].click();
          await sleep(30);
          const afterCount = document.querySelectorAll('#ve-ov-list .ve-ov-row').length;
          if (afterCount !== beforeCount + 1) {
            errs.push('392: duplicating an overlay produced ' + afterCount + ' rows, expected ' + (beforeCount + 1));
          }
          if (document.activeElement) document.activeElement.blur();
          document.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', code: 'KeyZ', ctrlKey: true, bubbles: true }));
          await sleep(30);
          const undoCount = document.querySelectorAll('#ve-ov-list .ve-ov-row').length;
          if (undoCount !== beforeCount) {
            errs.push('392: undo after duplicating left ' + undoCount + ' row(s), expected exactly ' + beforeCount +
              ' (undo must remove only the duplicate)');
          }
        }
      }
    }

    // ---- 416: "Add a video" as a section clip updates the timeline scale,
    // and an unreadable extra source is rejected before it reaches the list ----
    {
      const beforeText = document.getElementById('ve-cut-count').textContent;
      document.getElementById('ve-add-video').click();
      await sleep(30);
      const pickPop = document.getElementById('ve-add-video-pop');
      if (!pickPop || pickPop.classList.contains('hidden') || pickPop.querySelectorAll('button').length !== 2) {
        errs.push('416: "Add a video" did not open the overlay/section choice');
      } else {
        pickPop.querySelectorAll('button')[1].click(); // "As its own section"
        await sleep(30);
        const posButtons = pickPop.querySelectorAll('button');
        if (pickPop.classList.contains('hidden') || posButtons.length !== 3) {
          errs.push('416: choosing "as its own section" did not open the start/end/current-position choice');
        } else {
          posButtons[1].click(); // "At the end"
          await sleep(30);
          const clipList = document.getElementById('ve-clip-list');
          const clipRow = clipList ? clipList.querySelector('.ve-op-row') : null;
          if (!clipRow || clipList.classList.contains('hidden')) {
            errs.push('416: the inserted section did not appear in the clip list');
          } else if (!/ps-smoke-badge/.test(clipRow.textContent)) {
            errs.push('416: the clip row did not show the name of the inserted file: ' + clipRow.textContent);
          }
          const afterText = document.getElementById('ve-cut-count').textContent;
          if (afterText === beforeText) {
            errs.push('416: the total-length readout did not change once a section was inserted (timeline scale not updated)');
          }
          // Clean up so later probes see the plain single-source state again.
          const del = clipRow ? clipRow.querySelector('.ve-op-del') : null;
          if (del) { del.click(); await sleep(30); }
        }
      }
    }
    {
      window.__EXTRA_VIDEO_FAIL__ = true;
      const beforeCount = document.querySelectorAll('#ve-clip-list .ve-op-row').length;
      document.getElementById('ve-add-video').click();
      await sleep(30);
      window.__EXTRA_VIDEO_FAIL__ = false;
      const toastEl = document.getElementById('ve-toast');
      const pickPop = document.getElementById('ve-add-video-pop');
      const popOpened = pickPop && !pickPop.classList.contains('hidden') && pickPop.querySelectorAll('button').length;
      if (popOpened) {
        errs.push('416: an unreadable extra video source still opened the overlay/section choice');
      }
      if (!toastEl || toastEl.classList.contains('hidden') || toastEl.textContent.includes('ffErrUnreadable')) {
        errs.push('416: an unreadable extra video source was not rejected with plain-language wording, got: ' +
          (toastEl ? toastEl.textContent : '(no toast)'));
      }
      const afterCount = document.querySelectorAll('#ve-clip-list .ve-op-row').length;
      if (afterCount !== beforeCount) {
        errs.push('416: an unreadable extra video source was added to the clip list anyway');
      }
    }

    // ---- 834: an error string the map does not know shows the generic text and
    // writes exactly one log_error entry carrying the raw text ----
    {
      window.__EXTRA_VIDEO_FAIL_RAW__ = 'weird backend failure 834';
      const before = (window.__SMOKE_ARGS__ || []).length;
      document.getElementById('ve-add-video').click();
      await sleep(60);
      window.__EXTRA_VIDEO_FAIL_RAW__ = null;
      const logged = (window.__SMOKE_ARGS__ || []).slice(before).filter(([c, a]) => c === 'log_error');
      if (logged.length !== 1) {
        errs.push('834: an unmapped backend error wrote ' + logged.length + ' log_error entries, expected 1');
      } else if (!logged[0][1] || logged[0][1].raw !== 'weird backend failure 834') {
        errs.push('834: the log_error entry lost the raw text: ' + JSON.stringify(logged[0][1]));
      }
      const toastEl = document.getElementById('ve-toast');
      if (!toastEl || toastEl.textContent.includes('weird backend failure')) {
        errs.push('834: the raw backend text reached the person');
      }
    }

    // ---- 392: the last colour picked for a text overlay is remembered as the
    // starting colour for the next text overlay ----
    {
      const rowsRem = [...document.querySelectorAll('#ve-ov-list .ve-ov-row')];
      const textRowRem = rowsRem.find((r) => r.textContent.startsWith('Text'));
      if (!textRowRem) {
        errs.push('392: could not find the text overlay row to test the remembered colour');
      } else {
        textRowRem.click();
        await sleep(30);
        const pickDot = document.querySelector('#ve-ov-editor .color-dot');
        if (pickDot) pickDot.click();
        await sleep(30);
        const pick = document.querySelector('.color-dot-pop .swatch[title="#ef4444"]');
        if (!pick) {
          errs.push('392: no red swatch to pick for the remembered-colour check');
        } else {
          pick.click();
          await sleep(30);
          const afterPick = await window.__TAURI__.core.invoke('get_settings');
          if ((afterPick.ui_texts || {}).veOvLastTextColor !== '#ef4444') {
            errs.push('392: picking a text overlay colour did not remember it as veOvLastTextColor');
          }
          // The new overlay is already selected by addOverlay() itself -- clicking
          // its row again would TOGGLE the selection back off (ve-ov-row's own
          // click handler flips VE.selOv when it already matches).
          document.getElementById('ve-ov-add-text').click();
          await sleep(30);
          const selDot = document.querySelector('#ve-ov-editor .color-dot');
          if (!selDot || selDot.style.background !== 'rgb(239, 68, 68)') {
            errs.push('392: a new text overlay did not start with the remembered colour, got ' +
              (selDot && selDot.style.background));
          }
        }
      }
    }

"""
