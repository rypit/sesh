import { test } from "node:test";
import assert from "node:assert/strict";
import { HEADER, NOTICES_HEADER, NOW_PREFIX, splitContext } from "../src/context.js";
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
    notices: "",
    rest: [{ role: "user", content: "hi" }],
  });
  assert.deepEqual(splitContext(undefined), { context: "", now: "", notices: "", rest: [] });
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

test("the notices leave the system text and open the latest turn after the time (specs/121 FR-006, FR-007, FR-010)", () => {
  assert.equal(NOTICES_HEADER, "Notices from the gateway:");
  const now = "Now: Tuesday 1 December 2026, 14:05 (Europe/Oslo).";
  const told = `${NOTICES_HEADER}\n- Your owner declined mail.send; don't retry it.`;
  const chat = (extra) => [
    { role: "system", content: "You are Robin." },
    { role: "system", content: now },
    ...extra,
    { role: "user", content: "hi" },
    { role: "assistant", content: "hello" },
    { role: "user", content: "and now?" },
  ];
  const withNews = splitContext(chat([
    { role: "system", content: told },
    { role: "system", content: `${NOTICES_HEADER}\n- a second one` },
  ]));
  const without = splitContext(chat([]));
  assert.equal(withNews.notices, told);
  assert.ok(!JSON.stringify(withNews.rest).includes("a second one"), "only the gateway's first");
  // The instructions of a turn with news are those of a turn without.
  assert.equal(parts(withNews.rest).instructions, parts(without.rest).instructions);
  assert.equal(parts(withNews.rest).instructions, "You are Robin.");
  // The latest turn: the time, the notices, the words.
  const opening = [withNews.now, withNews.notices].filter(Boolean).join("\n\n");
  const placed = place(parts(withNews.rest).messages, { opening });
  assert.equal(placed.at(-1).content, `${now}\n\n${told}\n\nand now?`);
  assert.equal(placed[0].content, "hi", "said once, in the latest turn");
  // A background run's request: one user message, the same rules.
  const run = splitContext([
    { role: "system", content: "IDENTITY" },
    { role: "system", content: now },
    { role: "system", content: "Do the schedule's work." },
    { role: "system", content: told },
    { role: "user", content: "check the ferry" },
  ]);
  assert.equal(parts(run.rest).instructions, "IDENTITY\n\nDo the schedule's work.");
  assert.equal(
    place(parts(run.rest).messages, { opening: [run.now, run.notices].join("\n\n") })[0].content,
    `${now}\n\n${told}\n\ncheck the ferry`,
  );
});

test("the agent's opening carries the notices after the time", async () => {
  const fs = await import("node:fs");
  const src = fs.readFileSync(new URL("../src/agent.js", import.meta.url), "utf8");
  assert.ok(/\[now, notices\]/.test(src), "agent.js opens the latest turn with the time, then the notices");
});
