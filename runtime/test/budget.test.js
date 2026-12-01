import { test } from "node:test";
import assert from "node:assert/strict";
import {
  CUT_LINE,
  NO_ROOM,
  cutTo,
  fitMemory,
  limitFrom,
  newest,
  plan,
  replyReserve,
  tokens,
  toolRoom,
} from "../src/budget.js";

const msg = (role, content) => ({ role, content });
const chat = (n, size) =>
  Array.from({ length: n }, (_, i) => msg(i % 2 ? "assistant" : "user", `${i} ${"x".repeat(size)}`));

test("tokens are estimated from bytes, as the gateway counts (specs/029)", () => {
  assert.equal(tokens(""), 1);
  assert.equal(tokens("abc"), 2);
  assert.equal(tokens("x".repeat(300)), 101);
  // Bytes, not characters: three bytes each here.
  assert.equal(tokens("中".repeat(100)), 101);
  assert.equal(tokens(undefined), 1);
});

test("the limit comes from the environment, or there is none", () => {
  assert.equal(limitFrom("32768"), 32768);
  for (const none of [undefined, "", "abc", "0", "100"]) assert.equal(limitFrom(none), undefined);
});

test("an eighth of the window is kept for the reply, within bounds", () => {
  assert.equal(replyReserve(4096), 512);
  assert.equal(replyReserve(1024), 256);
  assert.equal(replyReserve(128000), 4096);
});

test("a long conversation is cut to the newest that fits, the latest always (FR-003)", () => {
  const messages = chat(200, 600);
  const p = plan({ limit: 4096, instructions: "You are sesh.", toolsText: "{}", messages });
  assert.ok(!p.tooLong);
  assert.ok(p.messages.length > 1 && p.messages.length < 200);
  assert.equal(p.messages.at(-1), messages.at(-1));
  assert.equal(p.messages[0].role, "user", "a cut chat starts at a person's message");
  const sent = p.messages.reduce((n, m) => n + tokens(m.content), 0);
  const fixed = tokens("You are sesh.") + tokens("{}") + replyReserve(4096);
  assert.ok(sent <= (4096 - fixed) / 2, "the conversation takes at most half of what is left");
  assert.ok(fixed + sent + p.toolRoom <= 4096, "FR-002: within the limit");
  assert.ok(p.toolRoom > 1000, "the rest is for tool results");
});

test("a larger window is sent far more of the conversation (SC-002)", () => {
  const messages = chat(400, 3000);
  const small = plan({ limit: 8192, instructions: "", toolsText: "", messages });
  const large = plan({ limit: 128000, instructions: "", toolsText: "", messages });
  assert.ok(large.messages.length >= 10 * small.messages.length, `${large.messages.length} vs ${small.messages.length}`);
  // A short chat is sent whole, starting wherever it starts.
  const whole = [msg("assistant", "a posted result"), msg("user", "what about it?")];
  assert.deepEqual(plan({ limit: 4096, instructions: "", toolsText: "", messages: whole }).messages, whole);
  // Never more than the ceiling of messages.
  assert.equal(newest(chat(1000, 1), 1e9).length, 400);
});

test("a message that can't fit is too long, and one that just fits is sent alone (FR-006)", () => {
  const big = [msg("user", "old"), msg("assistant", "older"), msg("user", "x".repeat(30000))];
  assert.deepEqual(plan({ limit: 2048, instructions: "sys", toolsText: "{}", messages: big }), { tooLong: true });
  // The fixed parts alone can exceed a tiny window.
  const tools = "t".repeat(9000);
  assert.ok(plan({ limit: 2048, instructions: "", toolsText: tools, messages: [msg("user", "hi")] }).tooLong);
  // A long latest message that fits is kept even past half the room.
  const fits = [msg("user", "old question"), msg("assistant", "old answer"), msg("user", "y".repeat(3600))];
  const p = plan({ limit: 2048, instructions: "", toolsText: "", messages: fits });
  assert.deepEqual(p.messages, [fits[2]]);
  assert.ok(p.toolRoom >= 0);
});

test("memory gives way in order: recalled facts, then the profile (FR-005)", () => {
  const format = (p, r) => [...p, ...r].map((f) => `- ${f}`).join("\n");
  const profile = ["lives in Tromsø", "is vegetarian"];
  const recalled = ["r1 ".repeat(40), "r2 ".repeat(40), "r3 ".repeat(40)];
  assert.equal(fitMemory(profile, recalled, 1000, format), format(profile, recalled));
  const some = fitMemory(profile, recalled, 100, format);
  assert.ok(some.includes("vegetarian") && some.includes("r1") && !some.includes("r3"), some);
  const onlyProfile = fitMemory(profile, recalled, 20, format);
  assert.equal(onlyProfile, format(profile, []));
  assert.equal(fitMemory(profile, recalled, 8, format), format(["lives in Tromsø"], []));
  assert.equal(fitMemory(profile, recalled, 1, format), "");
});

test("a tool result takes at most half of what is left, and says when it was cut (FR-004)", () => {
  const room = toolRoom(3000);
  // One that fits is unchanged.
  assert.equal(room.take("a short result"), "a short result");
  const before = room.left();
  const first = room.take("é".repeat(60000));
  assert.ok(first.endsWith(CUT_LINE));
  assert.ok(tokens(first) <= before / 2 + 1, "half of what was left");
  assert.ok(!first.includes("�"), "cut at a character boundary");
  // A second large one gets less, and still some.
  const second = room.take("b".repeat(60000));
  assert.ok(second.endsWith(CUT_LINE) && second.length < first.length);
  assert.ok(second.startsWith("bbbb"));
  // Until nothing is left: a note, and the turn goes on.
  let last = second;
  for (let i = 0; i < 12; i++) last = room.take("c".repeat(60000));
  assert.equal(last, NO_ROOM);
  assert.ok(room.left() >= 0);
  assert.equal(toolRoom(0).take("anything long enough to need room ".repeat(20)), NO_ROOM);
});

test("a turn on a small model with two large results still has room to answer (SC-001)", () => {
  const messages = chat(300, 400);
  const p = plan({ limit: 4096, instructions: "i".repeat(600), toolsText: "t".repeat(1500), messages });
  const room = toolRoom(p.toolRoom);
  const results = [room.take("r".repeat(60000)), room.take("s".repeat(60000))];
  const total =
    tokens("i".repeat(600)) +
    tokens("t".repeat(1500)) +
    p.messages.reduce((n, m) => n + tokens(m.content), 0) +
    results.reduce((n, r) => n + tokens(r), 0);
  assert.ok(total + replyReserve(4096) <= 4096, `${total}`);
  assert.equal(cutTo("añb", 1), "");
  assert.equal(cutTo("short", 100), "short");
});
