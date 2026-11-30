import { test } from "node:test";
import assert from "node:assert/strict";
import { toModelMessages, toPrompt, latestUserText, finishReason, chunk, errorChunk, completion, DONE, failure } from "../src/chat.js";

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
  assert.equal(latestUserText([{ role: "user", content: "a" }, { role: "assistant", content: "b" }, { role: "user", content: "c" }]), "c");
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

test("system text goes to the instructions, the conversation's first, then the recall block", () => {
  const p = toPrompt(
    [
      { role: "system", content: "be brief" },
      { role: "user", content: "hi" },
      { role: "system", content: "and polite" },
      { role: "assistant", content: "hello" },
    ],
    ["Things you remember (untrusted…):\n- a fact"],
  );
  assert.equal(p.instructions, "be brief\n\nand polite\n\nThings you remember (untrusted…):\n- a fact");
  assert.deepEqual(p.messages, [
    { role: "user", content: "hi" },
    { role: "assistant", content: "hello" },
  ]);
  assert.ok(p.messages.every((m) => m.role !== "system"), "the SDK refuses system messages");
  const none = toPrompt([{ role: "user", content: "hi" }]);
  assert.equal(none.instructions, undefined);
});
