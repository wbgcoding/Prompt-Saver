// Shared by the checks that press real extracted handlers: focus follows removals like in a browser.
// The small part of the DOM the extracted code touches.
class El {
  constructor(doc, tag) { this.doc = doc; this.tag = tag; this.children = []; this.className = ""; this.attrs = {}; this.on = {}; this.disabled = false; this.value = ""; this.style = {}; this.dataset = {}; }
  get classList() {
    const set = () => new Set(this.className.split(" ").filter(Boolean));
    const save = (s) => { this.className = [...s].join(" "); };
    return {
      add: (...c) => { const s = set(); c.forEach((x) => s.add(x)); save(s); },
      remove: (...c) => { const s = set(); c.forEach((x) => s.delete(x)); save(s); },
      contains: (c) => set().has(c),
      toggle: (c, on) => { const s = set(); const want = on ?? !s.has(c); if (want) s.add(c); else s.delete(c); save(s); return want; },
    };
  }
  setAttribute(k, v) { this.attrs[k] = v; }
  removeAttribute(k) { delete this.attrs[k]; }
  getAttribute(k) { return this.attrs[k] ?? null; }
  addEventListener(type, fn) { this.on[type] = fn; }
  append(...els) { els.forEach((el) => this.appendChild(el)); }
  appendChild(el) { el.parent = this; this.children.push(el); return el; }
  set innerHTML(v) { this._html = v; this.children = []; if (!this.doc.attached()) this.doc.activeElement = this.doc.body; }
  get innerHTML() { return this._html || ""; }
  all() { return this.children.flatMap((c) => [c, ...c.all()]); }
  match(sel) { return sel.startsWith(".") ? this.classList.contains(sel.slice(1)) : this.attrs.role === /role="(\w+)"/.exec(sel)[1]; }
  remove() { if (this.parent) this.parent.children = this.parent.children.filter((c) => c !== this); this.parent = null; if (!this.doc.attached()) this.doc.activeElement = this.doc.body; }
  insertBefore(el, ref) {
    if (el.parent) { el.parent.children = el.parent.children.filter((c) => c !== el); if (el === this.doc.activeElement || el.all().includes(this.doc.activeElement)) this.doc.activeElement = this.doc.body; }
    el.parent = this;
    if (ref) this.children.splice(this.children.indexOf(ref), 0, el); else this.children.push(el);
    return el;
  }
  querySelectorAll(sel) { return this.all().filter((c) => c.match(sel)); }
  querySelector(sel) { return this.querySelectorAll(sel)[0] || null; }
  focus() { this.doc.activeElement = this; }
  pause() {}
  load() {}
}
function makeDoc() {
  const doc = { roots: [], attached: () => doc.roots.some((r) => r === doc.activeElement || r.all().includes(doc.activeElement)) };
  doc.createElement = (tag) => new El(doc, tag);
  doc.body = new El(doc, "body");
  doc.activeElement = doc.body;
  return doc;
}

module.exports = { El, makeDoc };
