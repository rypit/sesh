// stream.js reads a reply's server-sent events (contracts/app-api.md §5).
import { test } from "node:test";
import assert from "node:assert/strict";
import { Events, readEvents, toEvent, start, step } from "../js/stream.js";

const enc = new TextEncoder();
const SAMPLE =
  ": a comment\r\n" +
  "event: started\ndata: {}\n\n" +
  'event: thinking\r\ndata: {"text":"Sam asks — the café\'s 日本 menu 🌧️"}\r\n\r\n' +
  'event: text\rdata: {"text":"Pack a shell.\\n- shoes"}\r\r' +
  'event: card\ndata:{"id":"c1","address":"https://cards.example/c/1"}\n\n' +
  "event: text\ndata: {\"text\":\ndata: \"two lines\"}\n\n" +
  'event: ended\ndata: {"how":"done","n":12}\n\n';
const WANT = [
  { event: "started", data: "{}" },
  { event: "thinking", data: '{"text":"Sam asks — the café\'s 日本 menu 🌧️"}' },
  { event: "text", data: '{"text":"Pack a shell.\\n- shoes"}' },
  { event: "card", data: '{"id":"c1","address":"https://cards.example/c/1"}' },
  { event: "text", data: '{"text":\n"two lines"}' },
  { event: "ended", data: '{"how":"done","n":12}' },
];

function readAll(chunks) {
  const p = new Events();
  const got = [];
  for (const c of chunks) got.push(...p.push(c));
  got.push(...p.end());
  return got;
}

test("events read whole in one piece", () => {
  assert.deepEqual(readAll([enc.encode(SAMPLE)]), WANT);
});

test("events read the same split at every byte, inside UTF-8 and CRLF too", () => {
  const bytes = enc.encode(SAMPLE);
  for (let i = 0; i <= bytes.length; i++) {
    assert.deepEqual(readAll([bytes.slice(0, i), bytes.slice(i)]), WANT, `split at ${i}`);
  }
  for (let i = 1; i < bytes.length - 1; i += 7) {
    assert.deepEqual(readAll([bytes.slice(0, i), bytes.slice(i, i + 1), bytes.slice(i + 1)]), WANT, `three pieces at ${i}`);
  }
});

test("events read the same one byte at a time", () => {
  const bytes = enc.encode(SAMPLE);
  assert.deepEqual(readAll([...bytes].map((b) => Uint8Array.of(b))), WANT);
});

test("an event cut off before its blank line is not given", () => {
  assert.deepEqual(readAll([enc.encode('event: text\ndata: {"text":"half"}\n')]), []);
});

test("readEvents reads a ReadableStream", async () => {
  const bytes = enc.encode(SAMPLE);
  const body = new ReadableStream({
    start(c) { for (let i = 0; i < bytes.length; i += 5) c.enqueue(bytes.slice(i, i + 5)); c.close(); },
  });
  const got = [];
  await readEvents(body, (e) => got.push(e));
  assert.deepEqual(got.map((e) => e.type), ["started", "thinking", "text", "card", "text", "ended"]);
  assert.equal(got[1].thinking, undefined);
  assert.equal(got[1].text, "Sam asks — the café's 日本 menu 🌧️");
});

test("toEvent takes only known events with the right shapes", () => {
  assert.deepEqual(toEvent({ event: "text", data: '{"text":"a"}' }), { type: "text", text: "a" });
  assert.equal(toEvent({ event: "text", data: '{"text":5}' }), null);
  assert.equal(toEvent({ event: "text", data: "not json" }), null);
  assert.equal(toEvent({ event: "tool", data: '{"name":"x"}' }), null);
  assert.equal(toEvent({ event: "card", data: '{"id":"c","address":"javascript:alert(1)"}' }), null);
  assert.deepEqual(toEvent({ event: "file", data: '{"id":"f","name":"a.pdf","type":"application/pdf","size":10}' }),
    { type: "file", id: "f", name: "a.pdf", mime: "application/pdf", size: 10 });
  assert.deepEqual(toEvent({ event: "ended", data: '{"how":"stopped","n":3}' }), { type: "ended", how: "stopped", n: 3 });
  assert.equal(toEvent({ event: "ended", data: '{"how":"exploded","n":3}' }).how, "failed");
});

test("a reply goes typing, thinking, answering, ended", () => {
  let s = start(1000);
  assert.equal(s.phase, "typing");
  s = step(s, { type: "started" }, 1100);
  assert.equal(s.phase, "typing");
  s = step(s, { type: "thinking", text: "hmm " }, 2000);
  s = step(s, { type: "thinking", text: "ok" }, 4000);
  assert.equal(s.phase, "thinking");
  assert.equal(s.thinking, "hmm ok");
  assert.equal(s.thinkFrom, 2000);
  s = step(s, { type: "text", text: "Pack " }, 16000);
  assert.equal(s.phase, "answering");
  assert.equal(s.thinkFor, 14);
  s = step(s, { type: "text", text: "light." }, 16500);
  s = step(s, { type: "card", id: "c1", address: "https://c.example/1" }, 17000);
  s = step(s, { type: "card", id: "c1", address: "https://c.example/1" }, 17000);
  s = step(s, { type: "file", id: "f1", name: "a.pdf", mime: "application/pdf", size: 3 }, 17000);
  s = step(s, { type: "ended", how: "done", n: 9 }, 18000);
  assert.deepEqual([s.phase, s.text, s.cards.length, s.files.length, s.how, s.n], ["ended", "Pack light.", 1, 1, "done", 9]);
});

test("a reply with no thinking never shows a thinking line", () => {
  let s = step(start(0), { type: "text", text: "hi" }, 10);
  assert.equal(s.thinkFrom, null);
  assert.equal(s.thinkFor, null);
  s = step(s, { type: "ended", how: "done", n: 1 }, 20);
  assert.equal(s.thinkFor, null);
});

test("a reply stopped while thinking keeps how long it thought", () => {
  let s = step(start(0), { type: "thinking", text: "a" }, 1000);
  s = step(s, { type: "ended", how: "stopped", n: 2 }, 3600);
  assert.equal(s.thinkFor, 3);
});
