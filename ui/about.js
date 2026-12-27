// About and update dialog.
import { $, LANG, appVersion, hideRestoringFocus, rememberOpener, errToast, invoke, listen, setStatusText, settings, t, toast } from "./core.js";
import { unroll } from "./motion.js";

// Set by bindAbout: marks the running version as seen and tells once what changed in it. Runs
// after the start questions, with the window on screen: the notice would cover their buttons, or
// run out unseen in the tray.
let tellWhatsNew = async () => {};
export const whatsNewNotice = () => tellWhatsNew();

export function bindAbout() {
  // About dialog: version + project page link.
  const aboutEl = $("about-modal");
  const closeAbout = () => hideRestoringFocus(aboutEl);
  $("about-btn").addEventListener("click", () => { rememberOpener(aboutEl); aboutEl.classList.remove("hidden"); });
  $("about-close").addEventListener("click", closeAbout);
  $("about-ok").addEventListener("click", closeAbout);
  $("about-repo").addEventListener("click", () => invoke("open_repo").catch((e) => errToast(e)));
  // The privacy summary expands in place, like the license list; the full policy opens from its link.
  $("about-privacy").addEventListener("click", () => {
    const body = $("about-privacy-body");
    const open = body.classList.contains("hidden");
    unroll(body, open);
    $("about-privacy").setAttribute("aria-expanded", String(open));
  });
  $("about-privacy-link").addEventListener("click", () => invoke("open_repo", { page: "privacy" }).catch((e) => errToast(e)));
  aboutEl.addEventListener("pointerdown", (e) => {
    if (e.target === aboutEl) closeAbout();
  });

  // Updates: manual check in the settings + daily background notification.
  let updateInfo = null;
  let checking = false;
  const updateBtn = $("update-btn");
  const updateVersion = $("update-version");
  // The status line (left of the button) is the version by default, and switches to
  // "Update to X available" once an update is found (manual OR auto). The button text
  // never changes: it always offers a fresh manual check.
  const offerUpdate = (info) => {
    updateInfo = info;
    setStatusText(updateVersion, "updateAvailableBtn", "v", info.version);
    updateVersion.classList.add("update-avail");
    // Undo a previous "up to date" check's tooltip override, if any.
    updateVersion.dataset.i18nTitle = "openReleases";
    updateVersion.title = t("openReleases");
  };
  // Clicking the status line: open the update dialog if one is pending, else the
  // GitHub releases page.
  updateVersion.addEventListener("click", () => {
    if (updateInfo?.available) openUpdateModal(updateInfo);
    else invoke("open_repo", { page: "releases" }).catch((e) => errToast(e));
  });

  // Changelog popup shown before any install (manual check or daily toast).
  const updateModal = {
    root: $("update-modal"),
    title: $("update-modal-title"),
    notes: $("update-modal-notes"),
    warn: $("update-modal-warn"),
    cancel: $("update-modal-cancel"),
    skip: $("update-modal-skip"),
    install: $("update-modal-install"),
    github: $("update-modal-github"),
    close: $("update-modal-close"),
  };
  // The release body arrives as Markdown. Render the part release notes actually use
  // (headings, bullets, tables, bold and code) instead of dumping the raw source
  // with its "###" and "**" into a monospace box. Everything is built node by node:
  // the text comes from the network and must never reach innerHTML.
  const renderNotes = (box, text, version) => {
    box.textContent = "";
    const inline = (target, s) => {
      // A link has nowhere to go inside a dialog, so only its label survives.
      const re = /\*\*(.+?)\*\*|`([^`]+?)`|\[(.+?)\]\([^)]*\)/g;
      let last = 0, m;
      while ((m = re.exec(s))) {
        if (m.index > last) target.append(s.slice(last, m.index));
        if (m[3] !== undefined) target.append(m[3]);
        else {
          const el = document.createElement(m[1] !== undefined ? "strong" : "code");
          el.textContent = m[1] ?? m[2];
          target.append(el);
        }
        last = re.lastIndex;
      }
      target.append(s.slice(last));
    };
    let list = null, table = null, para = null;
    for (const raw of text.replace(/\r/g, "").split("\n")) {
      const line = raw.trim();
      if (!line) { list = table = para = null; continue; }
      const head = /^#{1,6}\s+(.*)$/.exec(line);
      const item = /^[-*+]\s+(.*)$/.exec(line);
      const row = line.startsWith("|") && line.endsWith("|");
      // An indented line under a bullet is the bullet's own text, wrapped.
      if (list && !head && !item && !row && /^\s/.test(raw)) {
        list.lastChild.append(" ");
        inline(list.lastChild, line);
        continue;
      }
      if (!item) list = null;
      if (!row) table = null;
      if (head || item || row) para = null;
      if (head) {
        // The dialog title already names the version, so its heading would only repeat it.
        if (version && head[1].includes(version)) continue;
        const h = document.createElement("h3");
        h.textContent = head[1];
        box.append(h);
      } else if (item) {
        if (!list) { list = document.createElement("ul"); box.append(list); }
        const li = document.createElement("li");
        inline(li, item[1]);
        list.append(li);
      } else if (row) {
        const cells = line.slice(1, -1).split("|").map((c) => c.trim());
        if (cells.every((c) => /^:?-{2,}:?$/.test(c))) continue; // the |---|---| divider
        if (!table) { table = document.createElement("table"); box.append(table); }
        const tr = document.createElement("tr");
        for (const c of cells) {
          const cell = document.createElement(table.rows.length ? "td" : "th");
          inline(cell, c);
          tr.append(cell);
        }
        table.append(tr);
      } else {
        // Markdown wraps a paragraph over several lines; keep it as one.
        if (para) para.append(" ");
        else { para = document.createElement("p"); box.append(para); }
        inline(para, line);
      }
    }
  };

  // The same dialog also shows the shipped changelog ("what's new"): no install or
  // skip then, a link to the releases page instead, and Close returns to About when
  // About was where it came from.
  let notesFromAbout = false;
  const setUpdateButtons = (notes) => {
    updateModal.skip.classList.toggle("hidden", notes);
    updateModal.install.classList.toggle("hidden", notes);
    updateModal.github.classList.toggle("hidden", !notes);
    updateModal.cancel.dataset.i18n = notes ? "close" : "cancel";
    updateModal.cancel.textContent = t(notes ? "close" : "cancel");
  };
  const openUpdateModal = (info) => {
    offerUpdate(info);
    notesFromAbout = false;
    setUpdateButtons(false);
    updateModal.title.textContent = t("updateAvailable").replace("{v}", () => info.version);
    renderNotes(updateModal.notes, info.notes?.trim() || t("noChangelog"), info.version || "");
    updateModal.warn.classList.toggle("hidden", !info.skipped);
    rememberOpener(updateModal.root);
    updateModal.root.classList.remove("hidden");
  };
  const openNotesInUpdateModal = (sections, fromAbout) => {
    notesFromAbout = !!fromAbout;
    setUpdateButtons(true);
    updateModal.title.textContent = t("whatsNewTitle");
    updateModal.warn.classList.add("hidden");
    const combined = (sections || []).map((s) => s.markdown).join("\n\n").trim();
    // Every heading kept (no `version` passed to renderNotes): several
    // sections need their own "## x.y.z" to stay tellable apart.
    renderNotes(updateModal.notes, combined || t("noChangelog"), "");
    rememberOpener(updateModal.root);
    updateModal.root.classList.remove("hidden");
  };
  // Every install has its own number and closing the dialog cancels the one that is running. The
  // count starts at the clock, so a reloaded window never reuses a cancelled number.
  let updateRun = Date.now();
  let installing = false;
  const setInstalling = (on) => {
    installing = on;
    updateModal.install.disabled = on;
    updateModal.skip.disabled = on;
  };
  const closeUpdateModal = () => {
    if (installing) {
      // The number moves on, so the cancelled run's answer is ignored.
      invoke("cancel_update", { run: updateRun++ }).catch((e) => errToast(e));
      setInstalling(false);
    }
    if (notesFromAbout) aboutEl.classList.remove("hidden"); // first: its button takes the focus back
    hideRestoringFocus(updateModal.root);
    notesFromAbout = false;
  };

  // A check shows a spinner for at least 600 ms and then one result line under the version, so even a fast or repeated check is visibly answered.
  updateBtn.addEventListener("click", async () => {
    if (checking) return;
    checking = true;
    updateBtn.classList.add("is-busy");
    updateBtn.setAttribute("aria-busy", "true");
    const started = Date.now();
    let info = null, failed = false;
    try { info = await invoke("check_update"); } catch { failed = true; }
    const left = 600 - (Date.now() - started);
    if (left > 0) await new Promise((r) => setTimeout(r, left));
    updateBtn.classList.remove("is-busy");
    updateBtn.removeAttribute("aria-busy");
    checking = false;
    const res = $("update-result");
    res.classList.remove("hidden");
    res.classList.toggle("update-result-error", failed);
    if (failed) setStatusText(res, "errUpdateCheckFailed", "time", "");
    else if (info.available) {
      offerUpdate(info);                              // status → "Update to X available"
      setStatusText(res, "updateResultAvailable", "v", info.version);
    } else {
      setStatusText(res, "updateResultLatest", "time", new Date().toLocaleTimeString(LANG, { hour: "2-digit", minute: "2-digit" }));
      // Back to the plain installed version, in case an earlier check offered an update.
      setStatusText(updateVersion, "versionInstalled", "v", appVersion);
      updateVersion.dataset.i18nTitle = "openReleases";
      updateVersion.title = t("openReleases");
      updateVersion.classList.remove("update-avail");
      updateInfo = null;
      // A dialog opened while the check ran still shows the withdrawn offer. The "what's new"
      // view (no skip button) and a running install stay.
      if (!installing && !updateModal.skip.classList.contains("hidden") && !updateModal.root.classList.contains("hidden")) closeUpdateModal();
    }
  });
  // No launch check here: the backend schedules the automatic check itself (a couple
  // of seconds after start, then at the chosen interval) and announces what it finds
  // through "update-available". It does nothing while Auto update is off.
  updateModal.install.addEventListener("click", async () => {
    const run = ++updateRun;
    setInstalling(true);
    try {
      await invoke("install_update", { url: updateInfo.url, run }); // app exits
    } catch (err) {
      if (run !== updateRun) return; // cancelled: nothing to report
      setInstalling(false);
      // A portable copy, or an install for all users on a standard account, is not an error:
      // the release page opened instead.
      const manual = { "portable-update-manual": "errUpdatePortableManual", "admin-update-manual": "errUpdateAdminManual" }[String(err)];
      if (manual) {
        closeUpdateModal();
        toast(t(manual));
        return;
      }
      errToast(err);
    }
  });
  updateModal.skip.addEventListener("click", async () => {
    const v = updateInfo?.version;
    if (!v) return;
    // A refused save keeps the notice: it would come back on the next start anyway.
    try { await invoke("skip_version", { version: v }); } catch (err) { errToast(err); return; }
    updateInfo = null;
    setStatusText(updateVersion, "versionInstalled", "v", appVersion);
    updateVersion.classList.remove("update-avail");
    $("update-result").classList.add("hidden");
    closeUpdateModal();
    toast(t("versionSkipped").replace("{v}", () => v));
  });
  updateModal.cancel.addEventListener("click", closeUpdateModal);
  updateModal.close.addEventListener("click", closeUpdateModal);
  updateModal.root.addEventListener("pointerdown", (e) => {
    if (e.target === updateModal.root) closeUpdateModal();
  });

  $("opt-autoupdate").addEventListener("change", async (e) => {
    const box = e.target;
    const previous = settings.auto_update;
    settings.auto_update = box.checked;
    try {
      await invoke("set_auto_update", { enabled: box.checked });
    } catch (err) {
      // A refused write would bring the old choice back at the next start: show it as it is.
      settings.auto_update = previous;
      box.checked = !!previous;
      errToast(err);
    }
  });
  // An update that left this version in place (prompt declined, setup aborted) is said once.
  let failedVersion = "";
  invoke("take_failed_update")
    .then((version) => {
      if (!version) return;
      failedVersion = version;
      toast(t("updateNotInstalled").replace("{v}", () => version), {
        label: t("whatsNewOnGithub"),
        onClick: () => invoke("open_repo", { page: "releases" }).catch((e) => errToast(e)),
      }, "", null, 15000, true);
    })
    .catch(() => {});

  listen("update-available", (e) => {
    offerUpdate(e.payload);
    // The notice about the failed install stays readable.
    if (e.payload.version === failedVersion) return;
    const icon =
      '<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 16V4"/><path d="M7 9l5-5 5 5"/><path d="M5 20h14"/></svg>';
    toast(t("updateAvailable").replace("{v}", () => e.payload.version), {
      label: t("installNow"),
      variant: "update",
      icon,
      onClick: () => openUpdateModal(e.payload),
    });
  });

  // ---------- what's new ----------
  updateModal.github.addEventListener("click", () => {
    invoke("open_repo", { page: "releases" }).catch((e) => errToast(e));
  });
  $("about-whats-new").addEventListener("click", async () => {
    try {
      const sections = await invoke("whats_new_current");
      closeAbout();
      openNotesInUpdateModal(sections, true);
    } catch (err) {
      errToast(err);
    }
  });
  tellWhatsNew = () => invoke("whats_new_check")
    .then((result) => {
      if (!result?.sections?.length) return;
      toast(t("whatsNewToast"), {
        label: t("whatsNewBtn"),
        onClick: () => openNotesInUpdateModal(result.sections, false),
      });
    })
    .catch(() => {});

  // ---------- third-party licenses ----------
  // The list itself comes from src-tauri/build.rs (generated at build time from the
  // real dependency manifests); this only renders whatever it returns. Fetched once
  // and cached, since the list cannot change while the app is running.
  let thirdPartyCache = null;
  const licensesView = {
    search: $("licenses-search"),
    list: $("licenses-list"),
    empty: $("licenses-empty"),
  };
  const renderLicenseEntries = (data) => {
    licensesView.list.textContent = "";
    const entries = data.entries || [];
    licensesView.search.classList.toggle("hidden", entries.length <= 20);
    for (const entry of entries) {
      const row = document.createElement("div");
      row.className = "license-row";
      row.dataset.searchKey = `${entry.name} ${entry.license}`.toLowerCase();

      const toggle = document.createElement("button");
      toggle.type = "button";
      toggle.className = "license-row-toggle";
      toggle.setAttribute("aria-expanded", "false");
      const nameSpan = document.createElement("span");
      nameSpan.className = "license-row-name";
      nameSpan.textContent = `${entry.name} ${entry.version}`;
      const licenseSpan = document.createElement("span");
      licenseSpan.className = "license-row-license";
      licenseSpan.textContent = entry.license;
      toggle.append(nameSpan, licenseSpan);

      const body = document.createElement("div");
      body.className = "license-row-body hidden";
      if (entry.note) {
        const note = document.createElement("p");
        note.className = "license-row-note";
        note.textContent = entry.note;
        body.appendChild(note);
      }
      // A grouped row can carry several licenses; show each distinct text once.
      const ids = Array.isArray(entry.licenseIds) ? entry.licenseIds : entry.licenseId ? [entry.licenseId] : [];
      let shownText = false;
      for (const id of ids) {
        const text = data.licenseTexts[id];
        if (!text) continue;
        const pre = document.createElement("pre");
        pre.className = "license-row-text";
        pre.textContent = text;
        body.appendChild(pre);
        shownText = true;
      }
      if (!shownText && !entry.note) {
        // Public-domain style entries with neither a note nor a license text
        // still get something visible on expand: never a blank panel.
        const p = document.createElement("p");
        p.className = "license-row-note";
        p.textContent = entry.license;
        body.appendChild(p);
      }

      toggle.addEventListener("click", () => {
        const open = toggle.getAttribute("aria-expanded") === "true";
        toggle.setAttribute("aria-expanded", String(!open));
        unroll(body, !open);
      });

      row.append(toggle, body);
      licensesView.list.appendChild(row);
    }
    filterLicenseRows(licensesView.search.value);
  };
  const filterLicenseRows = (query) => {
    const q = query.trim().toLowerCase();
    let visible = 0;
    licensesView.list.querySelectorAll(".license-row").forEach((row) => {
      const match = !q || row.dataset.searchKey.includes(q);
      row.classList.toggle("hidden", !match);
      if (match) visible++;
    });
    licensesView.empty.classList.toggle("hidden", visible !== 0);
  };
  licensesView.search.addEventListener("input", () => filterLicenseRows(licensesView.search.value));
  // The list expands in place inside About; the dialog widens while it is open.
  $("about-licenses").addEventListener("click", async () => {
    const body = $("about-licenses-body");
    const open = body.classList.contains("hidden");
    $("about-licenses").setAttribute("aria-expanded", String(open));
    const box = aboutEl.querySelector(".about-box");
    if (open) box.classList.add("licenses-open");
    const folded = unroll(body, open);
    if (!open) {
      // Narrower only once the list is rolled up: its text would wrap anew on the way.
      await folded;
      if (body.classList.contains("hidden")) box.classList.remove("licenses-open");
      return;
    }
    try {
      if (!thirdPartyCache) {
        thirdPartyCache = JSON.parse(await invoke("third_party_notices"));
      }
      renderLicenseEntries(thirdPartyCache);
    } catch (err) {
      errToast(err);
    }
  });
  return { closeUpdateModal };
}
