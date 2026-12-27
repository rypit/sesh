// A tiny stand-in for `document`, enough for the page's drawing code to
// run under `node --test`: elements keep their tag, attributes and
// children, and `html()` writes them back out with every text escaped.
class Node {
  constructor(doc) { this.ownerDocument = doc; this.childNodes = []; this.parentNode = null; }
  appendChild(c) {
    if (c.nodeType === 11) { for (const k of [...c.childNodes]) this.appendChild(k); return c; }
    if (c.parentNode) c.parentNode.removeChild(c);
    c.parentNode = this; this.childNodes.push(c); return c;
  }
  append(...cs) { for (const c of cs) this.appendChild(typeof c === "string" ? this.ownerDocument.createTextNode(c) : c); }
  replaceWith(n) {
    const p = this.parentNode;
    if (!p) return;
    if (n.parentNode) n.parentNode.removeChild(n);
    p.childNodes[p.childNodes.indexOf(this)] = n;
    n.parentNode = p; this.parentNode = null;
  }
  removeChild(c) { this.childNodes = this.childNodes.filter((k) => k !== c); c.parentNode = null; return c; }
  get textContent() { return this.childNodes.map((c) => c.textContent).join(""); }
  set textContent(v) { this.childNodes = []; if (v !== "") this.appendChild(this.ownerDocument.createTextNode(String(v))); }
}
class Text extends Node {
  constructor(doc, v) { super(doc); this.nodeType = 3; this.data = String(v); }
  get textContent() { return this.data; }
  set textContent(v) { this.data = String(v); }
}
class Element extends Node {
  constructor(doc, tag) { super(doc); this.nodeType = 1; this.tagName = tag.toUpperCase(); this.attributes = new Map(); this.className = ""; this.style = { props: new Map(), setProperty(k, v) { this.props.set(k, v); }, getPropertyValue(k) { return this.props.get(k) ?? ""; }, removeProperty(k) { this.props.delete(k); } }; }
  setAttribute(k, v) { this.attributes.set(k, String(v)); }
  getAttribute(k) { return this.attributes.has(k) ? this.attributes.get(k) : null; }
  set innerHTML(_v) { throw new Error("innerHTML is never used"); }
  set outerHTML(_v) { throw new Error("outerHTML is never used"); }
  insertAdjacentHTML() { throw new Error("insertAdjacentHTML is never used"); }
}
class Fragment extends Node { constructor(doc) { super(doc); this.nodeType = 11; } }

export function fakeDocument() {
  const doc = {
    createElement: (t) => new Element(doc, t),
    createTextNode: (v) => new Text(doc, v),
    createDocumentFragment: () => new Fragment(doc),
  };
  return doc;
}

const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

export function html(n) {
  if (n.nodeType === 3) return esc(n.data);
  const inner = n.childNodes.map(html).join("");
  if (n.nodeType === 11) return inner;
  const t = n.tagName.toLowerCase();
  let a = n.className ? ` class="${esc(n.className)}"` : "";
  for (const [k, v] of n.attributes) a += ` ${k}="${esc(v)}"`;
  return `<${t}${a}>${inner}</${t}>`;
}

export function* walk(n) {
  yield n;
  for (const c of n.childNodes) yield* walk(c);
}
