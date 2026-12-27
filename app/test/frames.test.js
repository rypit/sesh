// frames.js frames cards and takes only their two messages
// (contracts/card-messages.md).
import { test } from "node:test";
import assert from "node:assert/strict";
import { Frames, accept } from "../js/frames.js";
import { fakeDocument } from "./fakedom.js";

function setup() {
  const posted = [];
  const win = { innerHeight: 800 };
  const frames = new Frames({ doc: fakeDocument(), win, answer: async (code) => { posted.push(code); return { status: 204 }; } });
  const f = frames.make({ id: "c1", address: "https://cards.example:7002/c/abc" });
  f.contentWindow = { name: "card one" };
  const g = frames.make({ id: "c2", address: "https://cards.example:7002/c/def" });
  g.contentWindow = { name: "card two" };
  return { frames, f, g, posted, win };
}

test("a frame is sandboxed without its own origin", () => {
  const { f } = setup();
  assert.equal(f.tagName, "IFRAME");
  assert.equal(f.getAttribute("sandbox"), "allow-scripts allow-forms allow-popups");
  assert.ok(!f.getAttribute("sandbox").includes("allow-same-origin"));
  assert.equal(f.getAttribute("src"), "https://cards.example:7002/c/abc");
  assert.equal(f.getAttribute("referrerpolicy"), "no-referrer");
});

test("only an http or https card address is framed", () => {
  const { frames } = setup();
  assert.equal(frames.make({ id: "x", address: "javascript:alert(1)" }), null);
  assert.equal(frames.make({ id: "x", address: "data:text/html,hi" }), null);
  assert.equal(frames.make({ id: "x", address: "/api/signout" }), null);
});

test("a height from a frame the page made sets that frame's height, capped at the viewport", () => {
  const { frames, f, g } = setup();
  assert.deepEqual(accept({ source: f.contentWindow, data: { type: "sesh:height", height: 412.5 } }, frames.list()),
    { kind: "height", frame: f, height: 412.5 });
  frames.handle({ source: g.contentWindow, data: { type: "sesh:height", height: 5000 } });
  assert.equal(g.style.props.get("height"), "800px");
  assert.equal(f.style.props.get("height"), undefined);
  frames.handle({ source: f.contentWindow, data: { type: "sesh:height", height: 300 } });
  assert.equal(f.style.props.get("height"), "300px");
});

test("a message from anything but a frame the page made is ignored", () => {
  const { frames, f } = setup();
  for (const source of [null, undefined, {}, { name: "card one" }, globalThis]) {
    assert.equal(accept({ source, data: { type: "sesh:height", height: 100 } }, frames.list()), null);
    assert.equal(accept({ source, data: { type: "sesh:answer", code: "abc" } }, frames.list()), null);
  }
  frames.handle({ source: {}, data: { type: "sesh:height", height: 100 } });
  assert.equal(f.style.props.get("height"), undefined);
});

test("a height must be a finite number", () => {
  const { frames, f } = setup();
  for (const height of ["100", NaN, Infinity, -Infinity, null, undefined, {}, [100]]) {
    assert.equal(accept({ source: f.contentWindow, data: { type: "sesh:height", height } }, frames.list()), null, String(height));
  }
  assert.equal(accept({ source: f.contentWindow, data: { type: "sesh:height", height: -5 } }, frames.list()).height, 0);
});

test("an answer's code is at most 64 of A-Z a-z 0-9 _ -", () => {
  const { frames, f } = setup();
  const ok = (code) => accept({ source: f.contentWindow, data: { type: "sesh:answer", code } }, frames.list());
  assert.deepEqual(ok("Ab9_-x"), { kind: "answer", frame: f, code: "Ab9_-x" });
  assert.ok(ok("a".repeat(64)));
  for (const code of ["", "a".repeat(65), "a b", "a/b", "a.b", "é", "<x>", "a\n", 12, null, undefined, ["a"], { toString: () => "a" }]) {
    assert.equal(ok(code), null, JSON.stringify(code));
  }
});

test("only the two types are taken", () => {
  const { frames, f } = setup();
  for (const data of [null, "sesh:answer", 5, [], { type: "iframe:height", height: 10 }, { type: "input:prompt:submit", text: "yes" },
    { type: "sesh:navigate", url: "https://x" }, { type: "SESH:HEIGHT", height: 5 }, { height: 5 }]) {
    assert.equal(accept({ source: f.contentWindow, data }, frames.list()), null, JSON.stringify(data));
  }
});

test("an answer is posted once, with only its code", async () => {
  const { frames, f, posted } = setup();
  await frames.handle({ source: f.contentWindow, data: { type: "sesh:answer", code: "k1", extra: "ignored" } });
  assert.deepEqual(posted, ["k1"]);
});

test("a frame's colour scheme follows the page's theme; a card's change reloads it", () => {
  const { frames, f, g } = setup();
  frames.scheme("dark");
  assert.equal(f.style.props.get("color-scheme"), "dark");
  assert.equal(g.style.props.get("color-scheme"), "dark");
  const h = frames.make({ id: "c3", address: "https://cards.example:7002/c/ghi" });
  assert.equal(h.style.props.get("color-scheme"), "dark");
  frames.scheme("light");
  assert.equal(f.style.props.get("color-scheme"), "light");
});

test("a card's change draws it again in a new frame, its height kept", () => {
  // A card's address carries its secret after `#`: set again on the same
  // frame it only moves to the fragment, and the card isn't drawn again.
  const doc = fakeDocument();
  const frames = new Frames({ doc, win: { innerHeight: 800 }, answer: async () => ({ status: 204 }) });
  const address = "https://cards.example:7002/c/abc#k=secret";
  const f = frames.make({ id: "c1", address });
  const box = doc.createElement("div");
  box.appendChild(f);
  frames.scheme("dark");
  f.style.setProperty("height", "412px");
  f.isConnected = true;
  frames.reload("c1");
  const g = box.childNodes[0];
  assert.notEqual(g, f);
  assert.equal(g.getAttribute("src"), address);
  assert.equal(g.getAttribute("sandbox"), "allow-scripts allow-forms allow-popups");
  assert.equal(g.style.props.get("height"), "412px");
  assert.equal(g.style.props.get("color-scheme"), "dark");
  assert.deepEqual(frames.list(), [g]);
});

test("a frame no longer on the page is forgotten", () => {
  const { frames, f, g } = setup();
  f.isConnected = false;
  g.isConnected = true;
  frames.prune();
  assert.deepEqual(frames.list(), [g]);
  assert.equal(accept({ source: f.contentWindow, data: { type: "sesh:answer", code: "a" } }, frames.list()), null);
});
