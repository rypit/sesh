import { test } from "node:test";
import assert from "node:assert/strict";
import { HEADER, NOW_PREFIX, splitContext } from "../src/context.js";
import { parts } from "../src/chat.js";
import { place } from "../src/context.js";

test("the gateway's context block is found by its heading and taken out once", () => {
  const block = `${HEADER}\n[memory]\n- likes tea`;
  const messages = [
    { role: "system", content: "You are Robin." },
    { role: "system", content: block },
    { role: "user", content: `${HEADER}\nnot a system message` },
    { role: "system", content: [{ type: "text", text: `${HEADER}\na second one` }] },
    { role: "assistant", content: "hi" },
  ];
  const { context, rest } = splitContext(messages);
  assert.equal(context, block);
  assert.deepEqual(rest.map((m) => m.role), ["system", "user", "assistant"]);
  assert.ok(!JSON.stringify(rest).includes("a second one"), "only the gateway's first");
  assert.deepEqual(splitContext([{ role: "user", content: "hi" }]), {
    context: "",
    now: "",
    rest: [{ role: "user", content: "hi" }],
  });
  assert.deepEqual(splitContext(undefined), { context: "", now: "", rest: [] });
});

test("the runtime calls no feature before a turn", async () => {
  const fs = await import("node:fs");
  const src = fs.readFileSync(new URL("../src/agent.js", import.meta.url), "utf8");
  for (const name of ["memory.", "recall", "profile("]) {
    assert.ok(!src.includes(name), `agent.js names ${name}`);
  }
});

test("the time line leaves the instructions and opens the latest user turn (specs/104 FR-007)", () => {
  assert.equal(NOW_PREFIX, "Now: ");
  const now = "Now: Tuesday 1 December 2026, 14:05 (Europe/Oslo).";
  const block = `${HEADER}\n[memory]\n- likes tea`;
  const messages = [
    { role: "system", content: "You are Robin." },
    { role: "system", content: now },
    { role: "system", content: block },
    { role: "system", content: "Now: a second one." },
    { role: "user", content: "Now: what is it?" },
  ];
  const s = splitContext(messages);
  assert.equal(s.now, now);
  assert.ok(!JSON.stringify(s.rest).includes("a second one"), "only the gateway's first");
  const p = parts(s.rest);
  // The instructions are the same text all day.
  assert.equal(p.instructions, "You are Robin.");
  // One message: the time, then the notes, then the words (specs/121).
  const placed = place(p.messages, { context: s.context, opening: s.now });
  assert.equal(placed.at(-1).content, `${now}\n\n${block}\n\nNow: what is it?`);
});
