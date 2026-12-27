// Switching dictation off ends the running session: applyFlags (ui/expertMenuRegistry.js) stops
// it when dictation goes off, and a session the hotkey started also when the hotkey goes off.
//
// The real source text of the session helpers is extracted and run in a vm.
// Run:  node tests/ui/voice_switch_off_check.js      Exit: 0 = clean, 1 = problems.
const path = require("path");
const vm = require("vm");

const src = require(path.join(__dirname, "..", "ui_sources.js")).mainWindowSource().replace(/\r\n/g, "\n");
function extractBlock(marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find in the main window source (text changed?): ${marker}`);
  const braceStart = src.indexOf("{", start);
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces after: ${marker}`);
}
const code = [
  extractBlock("async function startVoice(target, btn) {"),
  extractBlock("async function stopVoice() {"),
  extractBlock("function endVoiceUi() {"),
  extractBlock('listen("voice-hotkey-toggle", () => {') + ");",
  extractBlock("function applyFlags() {"),
].join("\n");

async function session(fromHotkey, flags) {
  const sent = [];
  const handlers = {};
  const classes = { classList: { contains: () => true, toggle() {} } };
  const sb = {
    modal: {}, voiceState: "idle", voiceSessionId: null, voiceToken: 0, voiceTargetEl: null, voiceActiveBtn: null,
    voiceInterim: null, voiceArmCancelled: false, voiceResolvedLang: "", voicePrev: null, voiceHotkeyHold: null,
    voiceModalSession: 0, modalSession: 0, voiceByHotkey: false,
    voiceHotkeyBuffer: { value: "" },
    listen: (name, fn) => { handlers[name] = fn; },
    invoke: (cmd) => {
      sent.push(cmd);
      return Promise.resolve(cmd === "voice_start" ? { id: 7, lang: "en-US" } : null);
    },
    setVoiceBtnState() {}, resetVoiceDot() {}, hideVoiceLoad() {}, flushVoiceHotkeyHold() {},
    routeVoiceError() {}, recordToolUsage() {}, voiceInterimAt: () => -1,
    txt: () => "", val: () => 0,
    flag: (key) => flags[key] ?? true,
    optFlag: () => false, demoActive: () => false,
    document: { body: classes }, $: () => classes, ALL_FLAG_KEYS: [], OPT_FLAG_KEYS: [],
    voiceSupport: { supported: true }, fitCache: { clear() {} }, inputEl: {}, prompts: [], captureUi: null,
    chainMode: false, chainLock: false,
    primeCaptureSettings() {}, deferVoiceSupport() {}, autoGrow() {}, refreshCustomThemes() {}, applyValues() {},
    refreshClipInbox() {}, applyBarToggleTips() {}, syncBannerStack() {}, renderLibrary() {},
    Date,
  };
  vm.createContext(sb);
  vm.runInContext(code, sb);
  if (fromHotkey) handlers["voice-hotkey-toggle"]();
  else sb.startVoice({ value: "" }, {});
  await new Promise((r) => setImmediate(r));
  sb.applyFlags();
  await new Promise((r) => setImmediate(r));
  return { sb, stops: sent.filter((c) => c === "voice_stop").length };
}

const problems = [];
const finished = require("../finish_guard.js")();
(async () => {
  const cases = [
    ["button session, dictation off", false, { voice: false }, 1],
    ["hotkey session, dictation off", true, { voice: false }, 1],
    ["hotkey session, hotkey off", true, { voiceHotkey: false }, 1],
    ["button session, hotkey off", false, { voiceHotkey: false }, 0],
    ["button session, both on", false, {}, 0],
    ["hotkey session, both on", true, {}, 0],
  ];
  for (const [label, fromHotkey, flags, want] of cases) {
    const { stops } = await session(fromHotkey, flags);
    if (stops !== want) problems.push(`${label}: ${stops} stop call(s), expected ${want}`);
  }
  // The mark of the hotkey session ends with it: the next button session keeps running.
  const { sb } = await session(true, {});
  sb.endVoiceUi();
  if (sb.voiceState !== "idle" || sb.voiceByHotkey !== false) {
    problems.push(`after the session: state ${sb.voiceState}, hotkey mark ${sb.voiceByHotkey}`);
  }
  finished();
  if (problems.length) {
    console.error("voice_switch_off_check: " + problems.length + " problem(s)");
    for (const p of problems) console.error("  - " + p);
    process.exit(1);
  }
  console.log("voice_switch_off_check: clean");
})();
