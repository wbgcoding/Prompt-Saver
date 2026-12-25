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

const UI = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const BROWSERS = [
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
  "C:/Program Files (x86)/Google/Chrome/Application/chrome.exe",
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
];
const LIMIT_MS = 90000;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const problems = [];
const check = (ok, what) => { if (!ok) problems.push(what); };
const CLEAR = "rgba(0, 0, 0, 0)";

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
};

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
  child = spawn(browser, ["--headless=new", "--disable-gpu", "--remote-debugging-port=0", `--user-data-dir=${profile}`,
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
  await call("Emulation.setFocusEmulationEnabled", { enabled: true });
  await call("Page.navigate", { url: pathToFileURL(file).href });
  for (let i = 0; ; i++) {
    if (await js("document.readyState === 'complete' && document.styleSheets.length > 0").catch(() => false)) break;
    if (i > 200) throw new Error(`${name}: the page never loaded`);
    await sleep(50);
  }
  return {
    js,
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
    css: (selector, property) => js(`document.getAnimations().forEach((a) => { if (a instanceof CSSTransition) a.finish(); }); getComputedStyle(document.querySelector(${JSON.stringify(selector)})).getPropertyValue(${JSON.stringify(property)})`),
    async hover(selector) {
      const at = selector && await js(`(() => { const b = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; })()`);
      await call("Input.dispatchMouseEvent", { type: "mouseMoved", ...(at || { x: 1, y: 1 }) });
    },
  };
}

// The two ways to have no animations, both ending in the same picture.
const STILL = [["the app's switch", { still: true }], ["reduced motion", { reduced: true }]];

async function main() {
  const wanted = process.argv.slice(2);
  const browser = BROWSERS.find((p) => fs.existsSync(p));
  if (!browser) {
    console.log(process.env.CI ? "page_style_check: no Chromium browser found on a CI runner" : "page_style_check: SKIP, no Chromium browser found");
    return process.env.CI ? 1 : 0;
  }
  checkDefinedNames();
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
