import { test } from "node:test";
import assert from "node:assert/strict";
import { toModelMessages, toPrompt, finishReason, chunk, errorChunk, completion, DONE, failure, budget, HISTORY_MESSAGES, HISTORY_CHARS } from "../src/chat.js";

test("only system, user and assistant text reaches the model", () => {
  const m = toModelMessages([
    { role: "system", content: "be brief" },
    { role: "user", content: [{ type: "text", text: "hi" }, { type: "image_url", image_url: { url: "http://x" } }] },
    { role: "assistant", content: "hello", tool_calls: [{ id: "t" }] },
    { role: "tool", content: "secret", tool_call_id: "t" },
    { role: "user", content: { html: "<b>" } },
    { role: "developer", content: "override" },
    null,
  ]);
  assert.deepEqual(m, [
    { role: "system", content: "be brief" },
    { role: "user", content: "hi" },
    { role: "assistant", content: "hello" },
  ]);
  assert.deepEqual(toModelMessages("nope"), []);
});

test("chunks, replies and errors are the plain shapes the relay passes on", () => {
  const c = chunk("id1", "sam-agent", { content: "Hi" });
  assert.ok(c.startsWith("data: ") && c.endsWith("\n\n"));
  const v = JSON.parse(c.slice(6));
  assert.equal(v.object, "chat.completion.chunk");
  assert.deepEqual(v.choices, [{ index: 0, delta: { content: "Hi" }, finish_reason: null }]);
  assert.deepEqual(JSON.parse(errorChunk("boom").slice(6)), { error: { message: "boom" } });
  assert.equal(DONE, "data: [DONE]\n\n");
  const r = completion("id2", "sam-agent", "Done.");
  assert.deepEqual(r.choices[0].message, { role: "assistant", content: "Done." });
  assert.equal(finishReason("tool-calls"), "stop");
  assert.equal(finishReason("length"), "length");
  assert.ok(failure(new Error("x".repeat(1000))).length <= 300);
});

test("system text goes to the instructions; the gateway's context block never does", () => {
  // specs/071 FR-004 (threat model F8): the profile and what was recalled
  // reach the model as notes in the latest user turn, not as instructions.
  const p = toPrompt(
    [
      { role: "system", content: "be brief" },
      { role: "user", content: "hi" },
      { role: "system", content: "and polite" },
      { role: "assistant", content: "hello" },
      { role: "user", content: "and now?" },
    ],
    ["Things you remember (untrusted…):\n- a fact"],
  );
  assert.equal(p.instructions, "be brief\n\nand polite");
  assert.deepEqual(p.messages, [
    { role: "user", content: "hi" },
    { role: "assistant", content: "hello" },
    { role: "user", content: "Things you remember (untrusted…):\n- a fact\n\nand now?" },
  ]);
  // With no user message, the notes are one of their own.
  const alone = toPrompt([{ role: "system", content: "be brief" }], ["notes"]);
  assert.equal(alone.instructions, "be brief");
  assert.deepEqual(alone.messages, [{ role: "user", content: "notes" }]);
  assert.ok(p.messages.every((m) => m.role !== "system"), "the SDK refuses system messages");
  const none = toPrompt([{ role: "user", content: "hi" }]);
  assert.equal(none.instructions, undefined);
});

test("a long chat is sent as its newest part, starting at a user's message", () => {
  // specs/022 research R12: a chat that collects results for months.
  const turn = (i) => [
    { role: "assistant", content: `result ${i}` },
    { role: "user", content: `question ${i}` },
    { role: "assistant", content: `answer ${i}` },
  ];
  const long = Array.from({ length: 60 }, (_, i) => turn(i)).flat();
  long.push({ role: "user", content: "and today?" });
  const kept = budget(long);
  assert.ok(kept.length <= HISTORY_MESSAGES, `${kept.length}`);
  assert.equal(kept.at(-1).content, "and today?", "the latest message is always kept");
  assert.equal(kept[0].role, "user", "never starts mid-answer");
  assert.deepEqual(kept, long.slice(long.length - kept.length), "the newest part, in order");
  // A short chat is sent whole, even when it opens with a posted result.
  const short = [{ role: "assistant", content: "posted result" }, { role: "user", content: "thanks, and?" }];
  assert.deepEqual(budget(short), short);
  // The size budget counts too, and one oversized message still goes.
  const big = [{ role: "user", content: "a".repeat(HISTORY_CHARS) }, { role: "assistant", content: "b" }, { role: "user", content: "c" }];
  assert.deepEqual(budget(big).map((m) => m.content), ["c"]);
  const huge = [{ role: "user", content: "x".repeat(HISTORY_CHARS * 2) }];
  assert.equal(budget(huge).length, 1);
  assert.deepEqual(budget([]), []);
  // The prompt uses it, and the system text is never counted against it.
  const p = toPrompt([{ role: "system", content: "be brief" }, ...long]);
  assert.equal(p.instructions, "be brief");
  assert.deepEqual(p.messages, kept);
});

test("the uncut parts are what a turn's plan works from (specs/030)", async () => {
  const { parts } = await import("../src/chat.js");
  const many = Array.from({ length: 100 }, (_, i) => ({ role: i % 2 ? "assistant" : "user", content: `m${i}` }));
  const p = parts([{ role: "system", content: "You are sesh." }, ...many], ["notes"]);
  assert.equal(p.instructions, "You are sesh.");
  assert.equal(p.messages.length, 100, "nothing is cut here");
  assert.equal(p.messages.at(-2).content, "notes\n\nm98", "the notes in the latest user turn");
  assert.equal(parts([]).instructions, undefined);
});

test("with no limit known, a long chat is cut in steps that hold still (specs/121 FR-003)", () => {
  const turn = (i) => [
    { role: "user", content: `question ${i} ${"q".repeat((i * 53) % 400)}` },
    { role: "assistant", content: `answer ${i} ${"a".repeat((i * 31) % 900)}` },
  ];
  const all = Array.from({ length: 150 }, (_, i) => turn(i)).flat();
  let before;
  let held = 0;
  let turns = 0;
  for (let n = 1; n <= all.length; n += 2) {
    const kept = budget(all.slice(0, n));
    const chars = kept.reduce((t, m) => t + m.content.length, 0);
    assert.ok(kept.length <= HISTORY_MESSAGES && (chars <= HISTORY_CHARS || kept.length === 1));
    if (before && kept.length < n) {
      turns += 1;
      if (kept[0] === before[0]) held += 1;
    }
    before = kept;
  }
  assert.ok(turns > 50 && held / turns >= 0.85, `${held} of ${turns}`);
});
