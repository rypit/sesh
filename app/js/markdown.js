// markdown.js: draws words safely (specs/123-own-chat-app, research R10).
//
// A reply's markdown is read into a small tree of known kinds (parse),
// and the tree is drawn with createElement and text nodes only (render):
// no markup is ever read from a reply. Paragraphs, line breaks, *em*,
// **strong**, `code` and fenced code, - and 1. lists, # headings drawn as
// bold lines, and links. Only an http or https address becomes a link,
// opened apart with no referrer; anything else stays text, an image is
// never drawn (its address becomes a link), and an unclosed mark is text.
//
// `el` is the page's one way to build an element: words go in as text.

const MAX_DEPTH = 4;

/** Builds an element: `props.class`, `props.text`, other props as attributes. */
export function el(doc, tag, props, ...children) {
  const n = doc.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k === "class") n.className = v;
    else if (k === "text") n.textContent = String(v);
    else if (k === "on") for (const [ev, f] of Object.entries(v)) n.addEventListener(ev, f);
    else n.setAttribute(k, v === true ? "" : String(v));
  }
  for (const c of children.flat()) {
    if (c === null || c === undefined || c === false) continue;
    n.appendChild(typeof c === "string" ? doc.createTextNode(c) : c);
  }
  return n;
}

/** An http or https address, written out by the URL parser, or null. */
export function safeHref(raw) {
  if (typeof raw !== "string" || !/^https?:\/\/[^\s]+$/i.test(raw)) return null;
  try {
    const u = new URL(raw);
    return u.protocol === "http:" || u.protocol === "https:" ? u.href : null;
  } catch {
    return null;
  }
}

// ---------- blocks ----------

const FENCE = /^ {0,3}(`{3,}|~{3,})(.*)$/;
const HEADING = /^ {0,3}(#{1,6})[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$/;
const BULLET = /^[ \t]*[-*+][ \t]+(.*)$/;
const NUMBER = /^[ \t]*(\d{1,9})[.)][ \t]+(.*)$/;

/** Reads markdown into a tree of blocks: p, h, pre, ul, ol. */
export function parse(src) {
  const lines = String(src ?? "").replace(/\r\n?/g, "\n").split("\n");
  const blocks = [];
  let para = null;
  let list = null;
  const close = () => {
    if (para) blocks.push({ t: "p", c: inline(para.join("\n"), 0, false) });
    para = null;
  };
  const endList = () => {
    if (list) blocks.push({ t: list.t, start: list.start, items: list.items.map((l) => inline(l.join("\n"), 0, false)) });
    list = null;
  };
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const f = FENCE.exec(line);
    if (f) {
      close(); endList();
      const mark = f[1];
      const body = [];
      let j = i + 1;
      for (; j < lines.length; j++) {
        const m = /^ {0,3}(`{3,}|~{3,})[ \t]*$/.exec(lines[j]);
        if (m && m[1][0] === mark[0] && m[1].length >= mark.length) break;
        body.push(lines[j]);
      }
      blocks.push({ t: "pre", text: body.join("\n") });
      i = j;
      continue;
    }
    if (/^[ \t]*$/.test(line)) { close(); endList(); continue; }
    const h = HEADING.exec(line);
    if (h) { close(); endList(); blocks.push({ t: "h", c: inline(h[2], 0, false) }); continue; }
    const b = BULLET.exec(line);
    const n = b ? null : NUMBER.exec(line);
    if (b || n) {
      close();
      const t = b ? "ul" : "ol";
      if (!list || list.t !== t) { endList(); list = { t, start: n ? Number(n[1]) : 1, items: [] }; }
      list.items.push([b ? b[1] : n[2]]);
      continue;
    }
    if (list && /^[ \t]+\S/.test(line)) { list.items[list.items.length - 1].push(line.trim()); continue; }
    endList();
    (para ||= []).push(line);
  }
  close(); endList();
  return blocks;
}

// ---------- inline ----------

const isSpace = (c) => c === undefined || /\s/.test(c);
const isWord = (c) => c !== undefined && /[\p{L}\p{N}]/u.test(c);

function runAt(s, i) {
  let k = i;
  while (s[k] === s[i]) k++;
  return k - i;
}

// Finds where a run of exactly `k` delimiters `ch` closes an emphasis
// opened at `from`, or -1.
function closer(s, from, ch, k) {
  let j = s.indexOf(ch, from);
  while (j !== -1) {
    const r = runAt(s, j);
    if (r === k && !isSpace(s[j - 1]) && (ch !== "_" || !isWord(s[j + r]))) return j;
    j = s.indexOf(ch, j + r);
  }
  return -1;
}

// Reads `[label](address)` at `i`: {end, label, href} or null.
function link(s, i) {
  const close = s.indexOf("](", i + 1);
  if (close === -1) return null;
  const label = s.slice(i + 1, close);
  if (label.includes("[") || label.includes("\n")) return null;
  let depth = 0;
  let j = close + 2;
  for (; j < s.length; j++) {
    const c = s[j];
    if (c === "(") depth++;
    else if (c === ")") { if (depth === 0) break; depth--; }
    else if (/\s/.test(c)) return null;
  }
  if (j >= s.length) return null;
  const raw = s.slice(close + 2, j);
  const href = safeHref(raw);
  return href ? { end: j + 1, label, raw, href } : null;
}

const AUTO = /^https?:\/\/[^\s<>"'`]+/i;

function inline(s, depth, inLink) {
  const out = [];
  let text = "";
  const flush = () => { if (text) out.push({ t: "text", v: text }); text = ""; };
  const push = (n) => { flush(); out.push(n); };
  let i = 0;
  while (i < s.length) {
    const c = s[i];
    if (c === "\n") { push({ t: "br" }); i++; continue; }
    if (c === "`") {
      const k = runAt(s, i);
      let j = s.indexOf("`".repeat(k), i + k);
      while (j !== -1 && runAt(s, j) !== k) j = s.indexOf("`".repeat(k), j + runAt(s, j));
      if (j === -1) { text += s.slice(i, i + k); i += k; continue; }
      let v = s.slice(i + k, j).replace(/\n/g, " ");
      if (/^ .* $/.test(v) && v.trim()) v = v.slice(1, -1);
      push({ t: "code", v });
      i = j + k;
      continue;
    }
    if ((c === "*" || c === "_") && depth < MAX_DEPTH) {
      const k = runAt(s, i);
      const opens = k <= 3 && !isSpace(s[i + k]) && (c !== "_" || !isWord(s[i - 1]));
      const j = opens ? closer(s, i + k + 1, c, k) : -1;
      if (j === -1) { text += s.slice(i, i + k); i += k; continue; }
      const inner = inline(s.slice(i + k, j), depth + 1, inLink);
      push(k === 1 ? { t: "em", c: inner } : k === 2 ? { t: "strong", c: inner } : { t: "strong", c: [{ t: "em", c: inner }] });
      i = j + k;
      continue;
    }
    if (!inLink && (c === "[" || (c === "!" && s[i + 1] === "["))) {
      const at = c === "!" ? i + 1 : i;
      const l = link(s, at);
      if (!l) { text += c; i++; continue; }
      const label = l.label.trim() ? inline(l.label, depth + 1, true) : [{ t: "text", v: l.raw }];
      push({ t: "a", href: l.href, c: label });
      i = l.end;
      continue;
    }
    if (!inLink && (c === "h" || c === "H") && !isWord(s[i - 1]) && s[i - 1] !== "/") {
      const m = AUTO.exec(s.slice(i, i + 2048));
      if (m) {
        const raw = m[0].replace(/[.,;:!?)\]}'"*_]+$/, "");
        const href = safeHref(raw);
        if (href) { push({ t: "a", href, c: [{ t: "text", v: raw }] }); i += raw.length; continue; }
      }
    }
    text += c;
    i++;
  }
  flush();
  return out;
}

// ---------- drawing ----------

function drawInline(doc, nodes, into) {
  for (const n of nodes) {
    if (n.t === "text") into.appendChild(doc.createTextNode(n.v));
    else if (n.t === "br") into.appendChild(doc.createElement("br"));
    else if (n.t === "code") into.appendChild(el(doc, "code", { text: n.v }));
    else if (n.t === "em" || n.t === "strong") drawInline(doc, n.c, into.appendChild(doc.createElement(n.t)));
    else if (n.t === "a") {
      const safe = safeHref(n.href);
      if (!safe) { drawInline(doc, n.c, into); continue; }
      drawInline(doc, n.c, into.appendChild(el(doc, "a", { href: safe, rel: "noopener noreferrer", target: "_blank" })));
    }
  }
  return into;
}

/** Draws a tree from `parse` into a fragment of `doc`. */
export function render(blocks, doc) {
  const frag = doc.createDocumentFragment();
  for (const b of blocks) {
    if (b.t === "p") frag.appendChild(drawInline(doc, b.c, doc.createElement("p")));
    else if (b.t === "h") frag.appendChild(el(doc, "p", { class: "h" }, drawInline(doc, b.c, doc.createElement("strong"))));
    else if (b.t === "pre") frag.appendChild(el(doc, "pre", { class: "code" }, el(doc, "code", { text: b.text })));
    else if (b.t === "ul" || b.t === "ol") {
      const l = el(doc, b.t, b.t === "ol" && b.start !== 1 ? { start: b.start } : {});
      for (const item of b.items) l.appendChild(drawInline(doc, item, doc.createElement("li")));
      frag.appendChild(l);
    }
  }
  return frag;
}

/** Reads and draws markdown: a fragment of `doc`. */
export function draw(src, doc = globalThis.document) {
  return render(parse(src), doc);
}
