// Unreadable prompts are announced: the real renderPromptsLockedBanner of ui/expertMenuLive.js in a
// node vm shows the banner with the count and hides it again, the banner ranks behind the read-only
// one, and ui/errors.js maps the refusal codes to their own texts.
// Run:  node tests/ui/prompts_locked_banner_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { pathToFileURL } = require("url");

const ui = path.join(__dirname, "..", "..", "ui");
const src = fs.readFileSync(path.join(ui, "expertMenuLive.js"), "utf8").replace(/\r\n/g, "\n");
const problems = [];
const check = (ok, msg) => { if (!ok) problems.push(msg); };

function extractBlock(marker) {
  const start = src.indexOf(marker);
  if (start === -1) return null;
  let depth = 0;
  for (let i = src.indexOf("{", src.indexOf(")", start)); i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  return null;
}

async function main() {
  const block = extractBlock("export function renderPromptsLockedBanner(");
  if (!block) check(false, "no banner for unreadable prompts in expertMenuLive.js");
  else {
    let hidden = true, shown = "";
    const sandbox = {
      $: (id) => ({ classList: { toggle: (_, v) => { if (id === "prompts-locked-banner") hidden = v; } } }),
      setStatusText: (_, key, token, value) => { shown = `${key}:${token}=${value}`; },
      syncBannerStack() {},
    };
    vm.createContext(sandbox);
    vm.runInContext(block.replace(/^export /, "") + "\nthis.__fn = renderPromptsLockedBanner;", sandbox);
    sandbox.__fn({ promptsLocked: true, unreadableRows: 3 });
    check(!hidden && shown === "promptsLockedMsg:n=3", `locked status must show the banner (hidden=${hidden}, text=${shown})`);
    sandbox.__fn({ promptsLocked: true, unreadableRows: 1 });
    check(!hidden && shown === "promptsLockedMsgOne:n=1", `one unreadable prompt has its own text (text=${shown})`);
    for (const status of [{ promptsLocked: false, unreadableRows: 0 }, { promptsLocked: true, unreadableRows: 0 }, null]) {
      hidden = false;
      sandbox.__fn(status);
      check(hidden, `no banner expected for ${JSON.stringify(status)}`);
    }
  }
  check(/"data-dir-readonly-banner", "prompts-locked-banner"/.test(src), "the banner ranks directly after the read-only one");
  const { errMessage } = await import(pathToFileURL(path.join(ui, "errors.js")).href);
  const t = (k) => "K:" + k;
  check(errMessage("prompts-locked", t) === "K:errPromptsLocked", "prompts-locked has its own text");
  check(errMessage("export-prompts-locked", t) === "K:errExportPromptsLocked", "export-prompts-locked has its own text");
  for (const p of problems) console.log("FAIL " + p);
  console.log(problems.length ? `${problems.length} problem(s)` : "prompts locked banner: clean");
  process.exitCode = problems.length ? 1 : 0;
}
main();
