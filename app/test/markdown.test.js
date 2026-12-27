// markdown.js draws a safe subset of markdown as DOM nodes (research R10).
import { test } from "node:test";
import assert from "node:assert/strict";
import { parse, draw } from "../js/markdown.js";
import { fakeDocument, html, walk } from "./fakedom.js";

const out = (src) => html(draw(src, fakeDocument()));
const TAGS = new Set(["P", "BR", "EM", "STRONG", "CODE", "PRE", "UL", "OL", "LI", "A"]);
const ATTRS = new Set(["href", "rel", "target", "start"]);

function safe(src) {
  const frag = draw(src, fakeDocument());
  for (const n of walk(frag)) {
    if (n.nodeType !== 1) continue;
    assert.ok(TAGS.has(n.tagName), `unexpected element ${n.tagName} for ${JSON.stringify(src)}`);
    for (const k of n.attributes.keys()) assert.ok(ATTRS.has(k), `unexpected attribute ${k}`);
    if (n.tagName === "A") {
      assert.match(n.getAttribute("href"), /^https?:\/\//);
      assert.equal(n.getAttribute("rel"), "noopener noreferrer");
      assert.equal(n.getAttribute("target"), "_blank");
    }
  }
  return html(frag);
}

test("paragraphs and line breaks", () => {
  assert.equal(out("one\ntwo\n\nthree"), "<p>one<br></br>two</p><p>three</p>");
});

test("emphasis, strong and inline code", () => {
  assert.equal(out("a *b* **c** _d_ `e*f*`"), "<p>a <em>b</em> <strong>c</strong> <em>d</em> <code>e*f*</code></p>");
  assert.equal(out("**bold *both* here**"), "<p><strong>bold <em>both</em> here</strong></p>");
});

test("snake_case and lone stars stay text", () => {
  assert.equal(out("a_b_c and 2 * 3 * 4"), "<p>a_b_c and 2 * 3 * 4</p>");
});

test("fenced code keeps its text whole", () => {
  assert.equal(out("before\n```js\nlet a = '<b>';\n\n*x*\n```\nafter"),
    '<p>before</p><pre class="code"><code>let a = \'&lt;b&gt;\';\n\n*x*</code></pre><p>after</p>');
});

test("an unclosed fence runs to the end as code", () => {
  assert.equal(out("```\nstill coming"), '<pre class="code"><code>still coming</code></pre>');
});

test("bullet and numbered lists", () => {
  assert.equal(out("- one\n- *two*\n\n1. a\n2. b"), "<ul><li>one</li><li><em>two</em></li></ul><ol><li>a</li><li>b</li></ol>");
  assert.equal(out("3. c\n4. d"), '<ol start="3"><li>c</li><li>d</li></ol>');
  assert.equal(out("text\n- item"), "<p>text</p><ul><li>item</li></ul>");
});

test("headings are bold lines", () => {
  assert.equal(out("# Title\nbody"), '<p class="h"><strong>Title</strong></p><p>body</p>');
});

test("links open apart with no referrer", () => {
  assert.equal(safe("see [the docs](https://example.com/a?b=1) now"),
    '<p>see <a href="https://example.com/a?b=1" rel="noopener noreferrer" target="_blank">the docs</a> now</p>');
  assert.equal(safe("at https://example.com/x."),
    '<p>at <a href="https://example.com/x" rel="noopener noreferrer" target="_blank">https://example.com/x</a>.</p>');
});

test("only http and https become links", () => {
  for (const src of ["[x](javascript:alert(1))", "[x](JaVaScRiPt:alert(1))", "[x](data:text/html,<script>alert(1)</script>)",
    "[x](vbscript:msgbox)", "[x](//evil.example)", "[x](/api/signout)", "[x]( javascript:alert(1))", "[x](java\tscript:alert(1))"]) {
    const h = safe(src);
    assert.ok(!h.includes("<a"), `${src} drew a link: ${h}`);
  }
  assert.equal(out("[x](javascript:alert(1))"), "<p>[x](javascript:alert(1))</p>");
});

test("hostile markup is text", () => {
  assert.equal(safe("<script>alert(1)</script>"), "<p>&lt;script&gt;alert(1)&lt;/script&gt;</p>");
  assert.equal(safe('<img src=x onerror="alert(1)">'), "<p>&lt;img src=x onerror=&quot;alert(1)&quot;&gt;</p>");
  safe('[<img src=x onerror=alert(1)>](https://a.example/"onmouseover="x)');
  safe("**<iframe src=x>**");
  safe("- <svg onload=alert(1)>\n1. `</code><script>`");
});

test("no image is ever drawn", () => {
  assert.equal(safe("![a cat](https://example.com/cat.png)"),
    '<p><a href="https://example.com/cat.png" rel="noopener noreferrer" target="_blank">a cat</a></p>');
  assert.equal(safe("![a cat](data:image/png;base64,AAAA)"), "<p>![a cat](data:image/png;base64,AAAA)</p>");
});

test("unclosed marks come out as text", () => {
  assert.equal(out("**half"), "<p>**half</p>");
  assert.equal(out("*half"), "<p>*half</p>");
  assert.equal(out("`half"), "<p>`half</p>");
  assert.equal(out("[half](x.example"), "<p>[half](x.example</p>");
  assert.equal(out("[half"), "<p>[half</p>");
});

test("the tree holds no markup, only text and known kinds", () => {
  const tree = parse("# h\n\n*a* [b](https://c.example) `d`\n\n- e");
  const kinds = new Set();
  const visit = (n) => { kinds.add(n.t); for (const c of n.c || []) visit(c); for (const i of n.items || []) i.forEach(visit); };
  tree.forEach(visit);
  for (const k of kinds) assert.ok(["p", "h", "pre", "ul", "ol", "text", "br", "em", "strong", "code", "a"].includes(k), k);
});

test("very long or deeply marked input stays fast", () => {
  const t = Date.now();
  draw("*".repeat(20000) + "[".repeat(5000) + "`".repeat(5000), fakeDocument());
  draw("**a ".repeat(3000), fakeDocument());
  assert.ok(Date.now() - t < 2000);
});
