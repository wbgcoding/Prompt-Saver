// The window's warnings around a restore whose content cannot be read, and around an adoption
// that left the attachments in the old folder. Run with: node tests/safety_messages_check.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ui = path.join(__dirname, "..", "ui");

function load(file, head, names, stubs) {
  const source = fs.readFileSync(path.join(ui, file), "utf8").replace(/\r\n/g, "\n");
  const from = source.indexOf(head);
  assert(from >= 0, `${head} is gone from ${file}`);
  const code = source.slice(from, source.indexOf("\n}", from) + 2).replace("export ", "");
  const used = source.match(/^function unreadableRowsText[\s\S]*?\n\}/m);
  return new Function(...names, `let restoreBusy = false;\n${used ? used[0] : ""}\n${code}\nreturn ${head.match(/function (\w+)/)[1]};`)(...stubs);
}

async function restoreQuestion(contents) {
  let asked;
  const stubs = {
    invoke: async () => contents(),
    t: (key) => key,
    LANG: "en",
    confirmDialog: async (o) => { asked = o.message; return false; },
    $: () => null, errToast: () => {}, withTaskbarBusy: async () => {}, val: () => 5,
  };
  await load("backups.js", "export async function restoreBackup(", Object.keys(stubs), Object.values(stubs))("x");
  return asked;
}

async function adoption(kept) {
  const shown = { dialogs: [], toasts: 0, reloaded: false };
  const stubs = {
    invoke: async (cmd) => (cmd === "takeover_offer" ? { path: "p", size: 1, prompts: 1 } : cmd === "takeover_apply" ? (kept && { path: kept, backupsOnly: false }) : "new"),
    t: (key) => `${key} {path}`,
    LANG: "en",
    fmtBytes: () => "1 B",
    confirmDialog: async () => true,
    infoDialog: async (title, message) => { shown.dialogs.push(`${title} ${message}`); },
    toast: () => { shown.toasts += 1; },
    errToast: () => {},
    reloadEverything: async () => { shown.reloaded = true; },
    $: () => ({ checked: true }),
    TAKEOVER_SVG: "",
  };
  await load("settingsPanel.js", "export async function offerTakeover(", Object.keys(stubs), Object.values(stubs))();
  return shown;
}

const finished = require("./finish_guard.js")();
(async () => {
  assert((await restoreQuestion(() => { throw new Error("busy"); })).includes("backupRestoreUnchecked"));
  assert(!(await restoreQuestion(() => ({ unreadable: 0 }))).includes("backupRestoreUnchecked"));

  const left = await adoption("C:\\old");
  assert(left.reloaded && left.toasts === 0);
  assert(left.dialogs.length === 1 && left.dialogs[0].includes("takeoverFilesKept") && left.dialogs[0].includes("C:\\old"));
  const whole = await adoption(null);
  assert(whole.dialogs.length === 0 && whole.toasts === 1);
  finished();
  console.log("safety messages ok");
})().catch((e) => { console.error(e); process.exit(1); });
