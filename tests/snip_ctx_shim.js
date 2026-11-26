// The screenshot editor's parts reach each other through one `ctx` object (ui/snipEditorKernel.js).
// The extracted-source checks run single functions in a vm without it, so this gives them a ctx that
// reads and writes the vm's own globals: ctx.name is then whatever the test defined as `name`.
module.exports = "var ctx = new Proxy({}, { get: (_, k) => globalThis[k], set: (_, k, v) => { globalThis[k] = v; return true; } });";
