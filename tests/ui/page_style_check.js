// The real stylesheets in a headless browser: states that must stay visible in Windows' contrast
// mode (forced colours), without animations, and on hover. Each group puts a small piece of markup
// on a page with the window's stylesheets and compares computed styles.
// Run:  node tests/ui/page_style_check.js [group ...]      Exit: 0 = clean, 1 = problems.
// Skips cleanly when no Chromium is installed (fails on a CI runner). UI_CHECK_DIR points it at
// another copy of ui/.
const { spawn, execFileSync } = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { pathToFileURL } = require("url");
const { findBrowser, headlessArgs } = require("../browser_path");

const UI = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const LIMIT_MS = 150000;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const problems = [];
const check = (ok, what) => { if (!ok) problems.push(what); };
const CLEAR = "rgba(0, 0, 0, 0)";

// Colours as the browser reports them, mixed and compared by the WCAG formula.
const rgba = (s) => {
  const n = (s.match(/-?\d*\.?\d+(?:e-?\d+)?/g) || []).map(Number);
  return s.startsWith("color(srgb") ? [n[0] * 255, n[1] * 255, n[2] * 255, n[3] ?? 1] : [n[0], n[1], n[2], n[3] ?? 1];
};
const over = (top, under) => [0, 1, 2].map((i) => top[i] * top[3] + under[i] * (1 - top[3])).concat(1);
const light = (c) => [0.2126, 0.7152, 0.0722].reduce((sum, w, i) => {
  const v = c[i] / 255;
  return sum + w * (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
}, 0);
const ratio = (ink, fill) => {
  const [a, b] = [light(over(ink, fill)), light(fill)].sort((x, y) => y - x);
  return (a + 0.05) / (b + 0.05);
};
const THEMES = ["light", "dark", "programmer", "neon", "cyberpunk", "ocean"];

// Every group: the window whose stylesheets it needs, its markup, and what has to hold.
const groups = {
  tag_button: {
    page: "index.html",
    html: '<div class="tag-field"><input class="modal-input" id="field"><button type="button" class="tag-pick">v</button></div>',
    async run(p) {
      await p.mode({ still: true });
      await p.hover(".tag-pick");
      const over = await p.css(".tag-pick", "background-color");
      check(over !== CLEAR && over !== await p.css("#field", "background-color"), `the list button of the tag field shows a background on hover (${over})`);
    },
  },
  chosen_tab_and_entry: {
    page: "index.html",
    html: '<div class="expert-tabs"><button class="expert-tab active" id="tab">A</button><button class="expert-tab" id="tab2">B</button></div>'
      + '<div class="num-pop"><button class="sel" id="num">1</button><button class="kb" id="num2">2</button></div>',
    async run(p) {
      await p.selected("#tab", "#tab2");
      await p.selected("#num", "#num2");
      check(await p.css("#num2", "outline-style") === "solid", "the entry the arrow keys stand on has an outline in contrast mode");
      for (const file of ["expertMenu.js", "helpView.js"]) {
        const src = fs.readFileSync(path.join(UI, file), "utf8");
        check(/className = "expert-tab" \+ \(i === \w+ \? " active" : ""\);\s+if \(i === \w+\) b\.setAttribute\("aria-current", "true"\);/.test(src), `${file} names the open tab for a screen reader`);
      }
    },
  },
  editor_tools: {
    page: "index.html",
    html: '<div class="snip-edit-tools"><button class="icon-btn active" id="tool">x</button><button class="icon-btn" id="tool2">x</button></div>'
      + '<div class="snip-edit-view"><button class="icon-btn active" id="view">x</button><button class="icon-btn" id="view2">x</button></div>'
      + '<span class="snip-edit-color-chip" style="background: rgb(1, 2, 3)"></span>',
    async run(p) {
      await p.selected("#tool", "#tool2");
      await p.selected("#view", "#view2");
      check(await p.css(".snip-edit-color-chip", "background-color") === "rgb(1, 2, 3)", "the colour chip keeps its colour in contrast mode");
    },
  },
  settings_search_hit: {
    page: "index.html",
    html: '<div class="settings-search-hit" id="hit">row</div>',
    async run(p) {
      for (const [how, mode] of STILL) {
        await p.mode(mode);
        check(await p.css("#hit", "background-color") !== CLEAR && await p.css("#hit", "box-shadow") !== "none", `with ${how} the found setting is marked`);
      }
      await p.mode();
      check(await p.css("#hit", "animation-name") === "settings-search-flash", "with animations the mark fades out");
    },
  },
  daily_chart: {
    page: "index.html",
    html: '<div class="stat-daily-bar" id="bar" style="height: 20px"></div><div class="stat-daily-bar zero" id="none"></div>',
    async run(p) {
      await p.selected("#bar", "#none");
      check(await p.css("#none", "background-color") !== await p.css("body", "background-color"), "a day without copies keeps its line in contrast mode");
    },
  },
  media_choice_and_swatches: {
    page: "index.html",
    html: '<div class="modal-display-row"><button class="ghost-btn active" id="choice">A</button><button class="ghost-btn" id="choice2">B</button></div>'
      + '<div class="numfield-pop"><button class="sel" id="size">1</button><button id="size2">2</button></div>'
      + '<span class="cp-preview" style="background: rgb(1, 2, 3)"></span><span class="compare-swatch" style="background: rgb(1, 2, 3)"></span>',
    async run(p) {
      await p.selected("#choice", "#choice2");
      await p.selected("#size", "#size2");
      for (const swatch of [".cp-preview", ".compare-swatch"]) check(await p.css(swatch, "background-color") === "rgb(1, 2, 3)", `${swatch} keeps its colour in contrast mode`);
    },
  },
  copied_message: {
    page: "index.html",
    html: '<button class="tile"><span class="copy-pop">Copied</span></button>',
    async run(p) {
      for (const [how, mode] of STILL) {
        await p.mode(mode);
        check(await p.css(".copy-pop", "opacity") === "1", `with ${how} the copied message shows`);
      }
      await p.mode();
      check(await p.css(".copy-pop", "animation-name") === "copy-pop", "with animations the copied message fades in and out");
    },
  },
  blocked_copy: {
    page: "index.html",
    html: '<div class="flag-mediaBorder" style="position: relative; width: 90px; height: 60px"><button class="tile has-image cooldown-blocked">A</button></div>'
      + '<i id="red" style="color: var(--danger)"></i>',
    async run(p) {
      for (const [how, mode] of STILL) {
        await p.mode(mode);
        for (const at of [null, ".tile"]) {
          await p.hover(at);
          check(await p.css(".tile", "border-top-color") === await p.css("#red", "color"), `with ${how} a blocked click turns the tile's border red${at ? " under the pointer" : ""}`);
        }
      }
      await p.mode();
      check(await p.css(".tile", "animation-name") === "tile-cooldown-shake", "with animations the tile shakes");
    },
  },
  manager_filters: {
    page: "manager.html",
    html: '<label class="mm-field"><select id="mm-sort"><option>Newest first</option></select></label>',
    async run(p) {
      check(await p.css("#mm-sort", "background-image") !== "none", "the sort field shows its arrow");
      check(parseFloat(await p.css("#mm-sort", "padding-right")) >= 26, "the text of the sort field ends before the arrow");
    },
  },
  manager_kinds: {
    page: "manager.html",
    html: '<div class="mm-kind"><button class="active" id="kind">A</button><button id="kind2">B</button></div>',
    async run(p) { await p.selected("#kind", "#kind2"); },
  },
  code_colours: {
    page: "index.html",
    html: "",
    async run(p) {
      const token = (name) => p.js(`(() => { const d = document.body.appendChild(document.createElement("i")); d.style.color = "var(${name})"; const c = getComputedStyle(d).color; d.remove(); return c; })()`);
      for (const theme of THEMES) {
        await p.js(`document.documentElement.dataset.theme = "${theme}"`);
        const surface = rgba(await token("--surface"));
        for (const name of ["--hl-cmt", "--hl-str", "--hl-num", "--hl-kw", "--hl-fn"]) {
          const seen = ratio(rgba(await token(name)), surface);
          check(seen >= 4.5, `${theme}: ${name} is readable (${seen.toFixed(2)})`);
        }
      }
    },
  },
  active_search_row: {
    page: "index.html",
    html: '<div class="search-suggest-item active" data-pinned="1" id="row"><span class="search-suggest-text" id="text">A</span><span class="search-suggest-tags" id="tags">t</span><button class="search-suggest-pin" id="pin">p</button><button class="search-suggest-del" id="del">x</button></div>'
      + '<div class="gs-row active gs-recent-row" id="gs"><span class="gs-row-sub" id="sub">s</span><button class="search-suggest-del" id="gsdel">x</button></div>',
    async run(p) {
      await p.mode({ forced: true });
      for (const [row, parts] of [["#row", ["#text", "#tags", "#pin", "#del"]], ["#gs", ["#sub", "#gsdel"]]]) {
        for (const part of parts) check(await p.css(part, "color") === await p.css(row, "color"), `${part} takes the ink of the chosen row in contrast mode`);
      }
      await p.hover("#del");
      check(await p.css("#del", "color") === await p.css("#row", "color") && await p.css("#del", "background-color") === CLEAR, "a hovered button of the chosen row stays readable in contrast mode");
    },
  },
  only_changed_chip: {
    page: "index.html",
    html: '<label class="expert-chip active" id="chip"><input type="checkbox" id="box" checked><span>x</span></label>',
    async run(p) {
      await p.js('document.querySelector("#box").focus({ focusVisible: true })');
      for (const forced of [false, true]) {
        await p.mode({ forced });
        check(await p.css("#chip", "outline-style") === "solid", `the chip shows the keyboard focus of its box${forced ? " in contrast mode" : ""}`);
      }
    },
  },
  copy_flash: {
    page: "index.html",
    html: '<div style="position: relative; width: 90px; height: 60px"><button class="tile" id="plain">A</button></div>'
      + '<div style="position: relative; width: 90px; height: 60px"><button class="tile tinted" id="tint" style="background: rgb(37, 99, 235); border-color: rgb(37, 99, 235); color: #fff">A</button></div>',
    async run(p) {
      const look = (id) => p.js(`(() => { const e = document.querySelector("${id}"); const a = getComputedStyle(e, "::after"); const own = getComputedStyle(e); document.getAnimations().forEach((x) => { if (x instanceof CSSTransition) x.finish(); }); return JSON.stringify([a.content, a.backgroundColor, a.boxShadow, own.borderTopColor, own.backgroundImage, own.backgroundColor]); })()`);
      const flash = (id, on) => p.js(`document.querySelector("${id}").classList.toggle("copied", ${on})`);
      for (const style of ["", "tile-style-gradient"]) {
        await p.js(`document.body.className = "${style}"`);
        for (const id of ["#plain", "#tint"]) {
          await flash(id, false);
          const rest = await p.js(`getComputedStyle(document.querySelector("${id}"), "::after").content`);
          await flash(id, true);
          const lit = await p.js(`getComputedStyle(document.querySelector("${id}"), "::after").content`);
          check(rest === "none" && lit !== "none", `${id} ${style} flashes on top of its fill`);
        }
        await p.js(`document.body.className = "${style} noflag-copyFlash"`);
        for (const id of ["#plain", "#tint"]) {
          await flash(id, false);
          await p.hover(id);
          const rest = await look(id);
          await flash(id, true);
          check(await look(id) === rest, `${id} ${style} is left alone with the flash switched off`);
          await p.hover(null);
        }
      }
    },
  },
  tour_and_hotkey_rows: {
    page: "index.html",
    html: '<span class="tour-count" id="count">2 / 6</span><div style="width: 460px">'
      + ["N".repeat(60), "Short"].map((name, i) => `<div class="hotkeys-row"><span class="hotkeys-row-name">${name}</span><span class="clear-wrap" id="wrap${i}"><input class="modal-input" id="key${i}" value="Ctrl+Shift+F12" style="padding-right: 34px"></span><button class="ghost-btn">x</button></div>`).join("")
      + "</div>",
    async run(p) {
      check(await p.css("#count", "opacity") === "1", "the step counter of the tour is not faded");
      const [a, b, cut] = await p.js('[document.querySelector("#wrap0").offsetWidth, document.querySelector("#wrap1").offsetWidth, document.querySelector("#key0").scrollWidth - document.querySelector("#key0").clientWidth]');
      check(a === b && cut <= 0, `the hotkey fields are equally wide and uncut (${a}, ${b}, cut ${cut})`);
    },
  },
  placeholder_window: {
    page: "vars.html",
    html: '<div class="vars-card" id="card"><button class="vars-btn vars-btn-primary" id="copy">Copy</button><input class="vars-input" id="in"><button class="vars-btn" id="plain">x</button>'
      + '<div class="vars-choice"><button type="button" class="vars-choice-btn" id="choice">a</button></div></div>'
      + '<div class="menu" id="menu">m</div><div class="launcher-card" id="launch">l</div><div class="tray-menu-card" id="tray"><div class="tray-menu-head" id="head">H</div></div>',
    async run(p) {
      const token = (name) => p.js(`(() => { const d = document.body.appendChild(document.createElement("i")); d.style.color = "var(${name})"; const c = getComputedStyle(d).color; d.remove(); return c; })()`);
      for (const theme of THEMES) {
        await p.js(`document.documentElement.dataset.theme = "${theme}"`);
        const card = over(rgba(await token("--menu-bg")), [255, 255, 255, 1]);
        await p.hover("#copy");
        const hovered = ratio(rgba(await p.css("#copy", "color")), over(rgba(await p.css("#copy", "background-color")), card));
        check(hovered >= 4.5, `${theme}: the hovered Copy button is readable (${hovered.toFixed(2)})`);
        await p.hover(null);
        const done = ratio(rgba(await token("--pill-fg")), over(rgba(await token("--pill-ok")), card));
        check(done >= 4.5, `${theme}: the copied confirmation is readable (${done.toFixed(2)})`);
        for (const id of ["#in", "#plain"]) {
          const edge = ratio(rgba(await p.css(id, "border-top-color")), card);
          check(edge >= 3, `${theme}: the outline of ${id} can be seen (${edge.toFixed(2)})`);
        }
      }
      await p.mode({ forced: true });
      for (const id of ["#card", "#menu", "#launch", "#tray"]) check(await p.css(id, "outline-style") === "solid", `${id} keeps an edge in contrast mode`);
      const [arrow, fill] = await p.js('[getComputedStyle(document.querySelector("#choice"), "::after").backgroundColor, getComputedStyle(document.querySelector("#choice")).backgroundColor]');
      check(ratio(rgba(arrow), over(rgba(fill), [0, 0, 0, 1])) >= 3, `the arrow of the choice field shows in contrast mode (${arrow} on ${fill})`);
    },
  },
  zoom_buttons: {
    page: "video.html",
    html: '<div class="ve-preview-zoom" id="pill"><button class="icon-btn" id="zoom">x</button></div>',
    async run(p) {
      for (const theme of ["light", "ocean"]) {
        await p.js(`document.documentElement.dataset.theme = "${theme}"`);
        await p.hover("#zoom");
        const pill = over(rgba(await p.css("#pill", "background-color")), [255, 255, 255, 1]);
        const seen = ratio(rgba(await p.css("#zoom", "color")), over(rgba(await p.css("#zoom", "background-color")), pill));
        check(seen >= 3, `${theme}: a hovered zoom button keeps its icon (${seen.toFixed(2)})`);
      }
    },
  },
  ruler_at_large_text: {
    page: "video.html",
    html: '<div class="ve-track"><div class="ve-ruler" id="ruler"><span class="ve-tick" id="tick">0:10</span></div><div class="ve-sel" id="sel"></div></div>',
    async run(p) {
      await p.js('document.documentElement.style.setProperty("--text-scale", "2")');
      const [r, t, s] = await p.js('["#ruler", "#tick", "#sel"].map((id) => { const b = document.querySelector(id).getBoundingClientRect(); return [b.top, b.bottom]; })');
      check(t[1] <= r[1] + 0.5, `the time label stays inside the ruler at 200 % text (${t[1]} / ${r[1]})`);
      check(Math.abs(s[0] - r[1]) <= 1, `the selection starts below the ruler at 200 % text (${s[0]} / ${r[1]})`);
    },
  },
  select_focus_manager: {
    page: "manager.html",
    html: '<label class="mm-field"><select id="sel"><option>a</option></select></label>'
      + '<div class="mm-grid"><div class="mm-tile selected" id="one" tabindex="0">1</div><div class="mm-tile selected" id="two" tabindex="0">2</div></div>',
    async run(p) {
      await p.js('document.querySelector("#sel").focus({ focusVisible: true })');
      check(await p.css("#sel", "outline-style") === "solid", "a focused filter list has a ring");
      await p.js('document.querySelector("#one").focus({ focusVisible: true })');
      for (const forced of [false, true]) {
        await p.mode({ forced });
        const look = (id) => p.js(`(() => { const c = getComputedStyle(document.querySelector("${id}")); return c.outlineStyle + c.outlineWidth + c.outlineOffset; })()`);
        check(await look("#one") !== await look("#two"), `the focused tile stands out among chosen ones${forced ? " in contrast mode" : ""}`);
      }
    },
  },
  select_focus_camera: {
    page: "camera.html",
    html: '<label class="field"><select id="sel" class="field"><option>a</option></select></label>',
    async run(p) {
      await p.js('document.querySelector("#sel").focus({ focusVisible: true })');
      check(await p.css("#sel", "outline-style") === "solid", "a focused list of the camera window has a ring");
    },
  },
  picker_hint: {
    page: "snip.html",
    html: "",
    async run(p) {
      const real = fs.readFileSync(path.join(UI, "snip.html"), "utf8");
      const body = /<body[^>]*>([\s\S]*)<\/body>/.exec(real)[1];
      // Scripts put in through innerHTML never run, so only the markup counts here.
      await p.run((html) => { document.body.innerHTML = html; document.body.className = "pick"; }, body);
      const boxes = async () => p.js('(() => { const h = document.querySelector("#snip-hint"), k = document.querySelector("#pick-history"); h.classList.remove("hidden"); k.classList.remove("hidden"); h.textContent = "Ein langer Hinweis zum Aufnehmen einer Farbe ".repeat(3); k.innerHTML = "<button class=pick-history-item></button>"; const a = h.getBoundingClientRect(), b = k.getBoundingClientRect(); return [a.top, a.width, b.bottom, innerWidth]; })()');
      for (const scale of [1, 2]) {
        await p.js(`document.documentElement.style.setProperty("--text-scale", "${scale}")`);
        const [top, width, bottom, view] = await boxes();
        check(bottom <= top && width > view * 0.55, `the colour history stands above the hint at text size ${scale} (${bottom} / ${top}, hint ${width} of ${view})`);
      }
    },
  },
};

// What the sheets and pages have to say without any browser.
function checkSources() {
  const read = (rel) => fs.readFileSync(path.join(UI, rel), "utf8").replace(/\r/g, "");
  const styles = fs.readdirSync(path.join(UI, "styles")).filter((n) => n.endsWith(".css"));
  const bare = (rel) => read(rel).replace(/\/\*[\s\S]*?\*\//g, "");
  for (const name of styles) {
    const css = bare(`styles/${name}`);
    for (const [, body] of css.matchAll(/\{([^{}]*)\}/g)) {
      check(!/(?:^|;)\s*(?:row|column)-gap\s*:[\s\S]*;\s*gap\s*:/.test(body), `${name}: a row or column gap is not wiped by a later gap (${body.trim().slice(0, 60)})`);
    }
    check(!/--surface-hover|--hl-font-px|\.lib-section|field-inline|\.snip-edit-context \.swatch/.test(css), `${name}: no rule or name without a user`);
  }
  check(!/field-inline/.test(read("expertMenuControls.js")), "no comment names the dropped inline field");
  check(!/^\.ve-muted\s*\{/m.test(bare("styles/video.css")), "the muted text class has one home");
  check(!/\b(8|16) themes|:has\(\) is avoided/.test(styles.map((n) => read(`styles/${n}`)).join("\n")), "comments count the themes right");
  check(!/head-toggle\.active|lib-type\.active/.test(bare("styles/camera.css")), "camera.css has no rule for elements of the main window");
  const bar = /\.rec-bar \{[^}]*box-shadow: 0 calc\((\d+)px[^)]*\) calc\((\d+)px/.exec(bare("styles/recbar.css"));
  check(!bar || Number(bar[1]) + Number(bar[2]) <= 8, "the shadow of the recording bar fits the margin of its window");
  check(!/\.ve-sel \{[^}]*rgba\(/.test(bare("styles/video.css")), "the timeline selection follows the accent");
  for (const name of ["floating.css"]) {
    for (const [, sel, value] of bare(`styles/${name}`).matchAll(/(\.tray-menu-head|\.launcher-hint|\.[\w-]*(?:key|hint)[\w-]*)\s*\{[^}]*?opacity:\s*(0?\.\d+)/g)) {
      check(Number(value) >= 0.65, `${name}: ${sel} is not dimmed below a readable level (${value})`);
    }
  }
  const html = read("index.html");
  const aria = (id) => new RegExp(`id="${id}"[^>]*data-i18n-aria="(\\w+)"`).exec(html)?.[1];
  check(aria("qg-cols") && aria("qg-cols") !== aria("qg-rows"), "columns and rows of the quick grid have their own names");
  for (const [tag] of html.matchAll(/<[^>]*role="(?:progressbar|tabpanel)"[^>]*>/g)) {
    check(/aria-label(ledby)?=|data-i18n-aria=/.test(tag), `it has a name: ${tag}`);
  }
  for (const [tag] of html.matchAll(/<button[^>]*id="library-tab-\w+"[^>]*>/g)) check(/aria-controls="library-panel-/.test(tag), `the tab names its panel: ${tag}`);
  check(/<div class="field[^"]*">\s*<span id="theme-edit-target-label"/.test(html) && /id="theme-edit-target"[^>]*aria-labelledby="theme-edit-target-label"/.test(html), "the theme editor's list has only its label as a name");
}

// A colour or size taken from a name nobody defines drops the whole declaration.
function checkDefinedNames() {
  const texts = { css: "", code: "" };
  for (const rel of fs.readdirSync(UI, { recursive: true }).map(String)) {
    const kind = /\.css$/.test(rel) ? "css" : /\.(js|html)$/.test(rel) ? "code" : "";
    if (kind) texts[kind] += fs.readFileSync(path.join(UI, rel), "utf8").replace(/\/\*[\s\S]*?\*\//g, "") + "\n";
  }
  const defined = new Set([...(texts.css + texts.code).matchAll(/(--[\w-]+)\s*:|["'`](--[\w-]+)["'`]/g)].map((m) => m[1] || m[2]));
  const used = new Set([...texts.css.matchAll(/var\((--[\w-]+)\s*\)/g)].map((m) => m[1]));
  const lost = [...used].filter((name) => !defined.has(name));
  check(used.size > 20 && !lost.length, `every name a stylesheet uses without a fallback is defined (missing: ${lost.join(", ")})`);
}

let child = null;
function killBrowser() {
  if (!child) return;
  try { execFileSync("taskkill", ["/PID", String(child.pid), "/T", "/F"], { stdio: "ignore", windowsHide: true }); } catch { /* already gone */ }
  child = null;
}

async function removeFolder(folder) {
  for (let i = 0; i < 20; i++) {
    try { fs.rmSync(folder, { recursive: true, force: true }); return; } catch { await sleep(250); }
  }
}
// On a busy machine a closing browser keeps its folder longer than a run waits: the next one takes it.
function removeOldFolders() {
  for (const name of fs.readdirSync(os.tmpdir()).filter((n) => n.startsWith("ps-style-"))) {
    const folder = path.join(os.tmpdir(), name);
    try { if (Date.now() - fs.statSync(folder).mtimeMs > 10 * 60000) fs.rmSync(folder, { recursive: true, force: true }); } catch { /* still in use */ }
  }
}

async function connect(browser, work) {
  const profile = path.join(work, "profile");
  child = spawn(browser, [...headlessArgs(browser), "--disable-gpu", "--remote-debugging-port=0", `--user-data-dir=${profile}`,
    "--no-first-run", "--allow-file-access-from-files", "about:blank"], { stdio: "ignore", windowsHide: true });
  const portFile = path.join(profile, "DevToolsActivePort");
  let lines = [];
  for (let i = 0; i < 300 && lines.length < 2; i++) {
    await sleep(100);
    try { lines = fs.readFileSync(portFile, "utf8").trim().split("\n"); } catch { /* not up yet */ }
  }
  if (lines.length < 2) throw new Error("the browser did not open its debugging port");
  const ws = new WebSocket(`ws://127.0.0.1:${lines[0].trim()}${lines[1].trim()}`);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error("websocket")); });
  let next = 0;
  const open = new Map();
  ws.onmessage = (ev) => {
    const msg = JSON.parse(ev.data);
    const call = msg.id && open.get(msg.id);
    if (!call) return;
    open.delete(msg.id);
    if (msg.error) call.rej(new Error(msg.error.message)); else call.res(msg.result);
  };
  return (method, params = {}, sessionId) => new Promise((res, rej) => {
    const id = ++next;
    open.set(id, { res, rej });
    ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
  });
}

async function openPage(send, work, name, group) {
  const window = fs.readFileSync(path.join(UI, group.page), "utf8");
  const links = [...window.matchAll(/<link rel="stylesheet" href="([^"]+)"/g)]
    .map((m) => `<link rel="stylesheet" href="${pathToFileURL(path.join(UI, m[1])).href}">`).join("");
  const file = path.join(work, `${name}.html`);
  fs.writeFileSync(file, `<!doctype html><html data-theme="dark"><meta charset="utf-8">${links}<body>${group.html}</body></html>`);
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  const call = (method, params) => send(method, params, sessionId);
  const js = async (expression) => {
    const out = await call("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (out.exceptionDetails) throw new Error(out.exceptionDetails.exception?.description || out.exceptionDetails.text);
    return out.result.value;
  };
  // Runs a function in the page; its values travel as arguments, never as part of the code.
  const run = async (fn, ...values) => {
    const { result: page } = await call("Runtime.evaluate", { expression: "globalThis" });
    const out = await call("Runtime.callFunctionOn", {
      functionDeclaration: String(fn), objectId: page.objectId, returnByValue: true,
      arguments: values.map((value) => ({ value })),
    });
    if (out.exceptionDetails) throw new Error(out.exceptionDetails.exception?.description || out.exceptionDetails.text);
    return out.result.value;
  };
  await call("Emulation.setFocusEmulationEnabled", { enabled: true });
  await call("Page.navigate", { url: pathToFileURL(file).href });
  for (let i = 0; ; i++) {
    if (await js("document.readyState === 'complete' && document.styleSheets.length > 0").catch(() => false)) break;
    if (i > 200) throw new Error(`${name}: the page never loaded`);
    await sleep(50);
  }
  return {
    js,
    run,
    // Contrast mode, the system's reduced motion, the app's own animations switch.
    async mode({ forced = false, reduced = false, still = false } = {}) {
      await call("Emulation.setEmulatedMedia", { features: [
        { name: "forced-colors", value: forced ? "active" : "none" },
        { name: "prefers-reduced-motion", value: reduced ? "reduce" : "no-preference" },
      ] });
      await js(`document.body.classList.toggle("noflag-animations", ${still})`);
    },
    // Contrast mode: the element carries the system's selection colour, its neighbour does not.
    async selected(selector, neighbour) {
      await this.mode({ forced: true });
      const light = await js(`(() => { const d = document.body.appendChild(document.createElement("div")); d.style.cssText = "forced-color-adjust: none; background: Highlight"; const c = getComputedStyle(d).backgroundColor; d.remove(); return c; })()`);
      check(await this.css(selector, "background-color") === light, `${selector} shows as selected in contrast mode`);
      if (neighbour) check(await this.css(neighbour, "background-color") !== light, `${neighbour} does not show as selected in contrast mode`);
    },
    // The value a running transition ends at.
    css: (selector, property) => run((sel, prop) => {
      document.getAnimations().forEach((a) => { if (a instanceof CSSTransition) a.finish(); });
      return getComputedStyle(document.querySelector(sel)).getPropertyValue(prop);
    }, selector, property),
    async hover(selector) {
      const at = selector && await run((sel) => {
        const b = document.querySelector(sel).getBoundingClientRect();
        return { x: b.left + b.width / 2, y: b.top + b.height / 2 };
      }, selector);
      await call("Input.dispatchMouseEvent", { type: "mouseMoved", ...(at || { x: 1, y: 1 }) });
    },
  };
}

// The two ways to have no animations, both ending in the same picture.
const STILL = [["the app's switch", { still: true }], ["reduced motion", { reduced: true }]];

async function main() {
  const wanted = process.argv.slice(2);
  const browser = findBrowser();
  if (!browser) {
    console.log(process.env.CI ? "page_style_check: no Chromium browser found on a CI runner" : "page_style_check: SKIP, no Chromium browser found");
    return process.env.CI ? 1 : 0;
  }
  checkDefinedNames();
  checkSources();
  removeOldFolders();
  const work = fs.mkdtempSync(path.join(os.tmpdir(), "ps-style-"));
  try {
    const send = await connect(browser, work);
    for (const [name, group] of Object.entries(groups)) {
      if (wanted.length && !wanted.includes(name)) continue;
      const page = await openPage(send, work, name, group);
      const before = problems.length;
      await group.run(page);
      for (let i = before; i < problems.length; i++) problems[i] = `${name}: ${problems[i]}`;
    }
    // A closed browser lets go of its profile folder, a killed one keeps it for a while.
    const gone = new Promise((res) => child.once("exit", res));
    send("Browser.close").catch(() => {});
    await Promise.race([gone, sleep(5000)]);
  } finally {
    killBrowser();
    await removeFolder(work);
  }
  for (const p of problems) console.log("FAIL", p);
  console.log(problems.length ? `page_style_check: ${problems.length} problem(s)` : "page_style_check: ok");
  return problems.length ? 1 : 0;
}

setTimeout(() => { console.log("page_style_check: deadline exceeded"); killBrowser(); process.exit(1); }, LIMIT_MS).unref();
process.exitCode = 1; // a run that never reaches its end fails
main().then((code) => process.exit(code), (e) => { console.log(`page_style_check: ${e.stack || e}`); killBrowser(); process.exit(1); });
