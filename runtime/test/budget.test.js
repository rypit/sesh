import { test } from "node:test";
import assert from "node:assert/strict";
import {
  CUT_LINE,
  NO_ROOM,
  cutTo,
  fitContext,
  limitFrom,
  steadyCut,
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
  assert.ok(steadyCut(chat(1000, 1), { room: 1e9, step: 1e9 }).length <= 400);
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

test("the context block keeps its heading and gives way from its end (FR-005)", () => {
  const block = ["HEADER:", "[memory]", "- lives in Tromsø", "x ".repeat(200), "[library]", "- y"].join("\n");
  assert.equal(fitContext(block, 10000), block);
  const some = fitContext(block, 20);
  assert.ok(some.startsWith("HEADER:\n[memory]\n- lives in Tromsø"), some);
  assert.ok(!some.includes("[library]"), "whole lines, from the end");
  assert.equal(fitContext(block, 3), "HEADER:");
  assert.equal(fitContext(block, 1), "");
  assert.equal(fitContext("", 100), "");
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

// specs/121: a cut that holds still from one turn to the next, so the
// model's server can keep what it already read of a long chat.

/** A chat of `n` messages, sizes varied but fixed by position. */
const varied = (n) =>
  Array.from({ length: n }, (_, i) => msg(i % 2 ? "assistant" : "user", `${i} ${"w".repeat(40 + ((i * 37) % 300))}`));

const sizeOf = (ms) => ms.reduce((t, m) => t + tokens(m.content), 0);

test("a chat that fits is sent whole by the steady cut (FR-005)", () => {
  const short = [msg("assistant", "a posted result"), msg("user", "what about it?")];
  assert.deepEqual(steadyCut(short, { room: 1000, step: 500 }), short);
  assert.deepEqual(steadyCut([], { room: 10, step: 5 }), []);
});

test("past its room the cut holds still until the kept part no longer fits, then moves once (FR-003, FR-004)", () => {
  const all = varied(300);
  const room = 2000;
  const step = 1000;
  let before;
  let moves = 0;
  for (let n = 2; n <= all.length; n += 2) {
    const messages = all.slice(0, n);
    const kept = steadyCut(messages, { room, step });
    // The same arguments give the same result.
    assert.deepEqual(steadyCut(messages, { room, step }), kept);
    assert.equal(kept.at(-1), messages.at(-1), "the latest is always kept");
    assert.ok(sizeOf(kept) <= room, `turn ${n}: ${sizeOf(kept)} over ${room}`);
    if (kept.length < messages.length) assert.equal(kept[0].role, "user", "a cut chat starts at a person's message");
    if (before && before[0] !== kept[0]) {
      moves += 1;
      // It moved because the kept part would no longer fit.
      const stayed = messages.slice(messages.indexOf(before[0]));
      assert.ok(sizeOf(stayed) > room, `turn ${n}: moved while ${sizeOf(stayed)} still fit`);
      // And far enough: about half the room, give or take the newest
      // exchange and the messages a cut point lands on and skips to reach
      // a person's message.
      const newest = sizeOf(messages.slice(-2));
      const biggest = Math.max(...messages.map((m) => tokens(m.content)));
      assert.ok(sizeOf(kept) <= room - step + newest + 2 * biggest, `turn ${n}: kept ${sizeOf(kept)} after a move`);
    }
    before = kept;
  }
  assert.ok(moves > 3 && moves < 40, `${moves} moves`);
});

test("the message count is cut in steps too, and a message larger than the room goes alone", () => {
  const tiny = Array.from({ length: 1001 }, (_, i) => msg(i % 2 ? "assistant" : "user", "x"));
  const kept = steadyCut(tiny, { room: 1e9, step: 1e9, max: 400 });
  assert.ok(kept.length <= 400 && kept.length >= 200, `${kept.length}`);
  assert.deepEqual(steadyCut(tiny.slice(0, 1002 - 1), { room: 1e9, step: 1e9, max: 400 })[0], kept[0]);
  const big = [msg("user", "old"), msg("assistant", "older"), msg("user", "y".repeat(9000))];
  assert.deepEqual(steadyCut(big, { room: 100, step: 50 }), [big[2]]);
});

test("over a long chat, nearly every turn keeps the request before its last exchange (SC-001, SC-005)", () => {
  const all = varied(400);
  const instructions = "i".repeat(3000);
  const toolsText = "t".repeat(15000);
  const limit = 16384;
  const fixed = tokens(instructions) + tokens(toolsText) + replyReserve(limit);
  const share = Math.floor((limit - fixed) / 2);
  let past = 0;
  let kept = 0;
  let before;
  for (let n = 1; n <= all.length; n += 2) {
    const messages = all.slice(0, n);
    const p = plan({ limit, instructions, toolsText, messages });
    assert.ok(sizeOf(p.messages) <= share, `turn ${n}: the history is never over its share`);
    if (p.messages.length < messages.length && before) {
      past += 1;
      // The request before this turn's new messages is the one sent last turn.
      const prior = before.slice(0, -1);
      if (prior.every((m, i) => p.messages[i] === m)) kept += 1;
    }
    before = p.messages;
  }
  assert.ok(past > 50, `${past} turns past the share`);
  assert.ok(kept / past >= 0.9, `${kept} of ${past} turns kept the start`);
});

test("the plan places the context at the start of the kept history and the opening at the latest (specs/121 FR-008)", () => {
  const all = varied(301);
  const instructions = "i".repeat(600);
  const toolsText = "t".repeat(3000);
  const limit = 8192;
  const context = ["HEADER:", ...Array.from({ length: 40 }, (_, i) => `- line ${i} ${"c".repeat(30)}`)].join("\n");
  const opening = "Now: Friday.\n\nNotices from the gateway:\n- one";
  const p = plan({ limit, instructions, toolsText, messages: all, context, opening });
  assert.ok(!p.tooLong);
  assert.equal(p.messages[0].role, "user");
  assert.ok(p.messages[0].content.startsWith("HEADER:\n- line 0"), p.messages[0].content.slice(0, 40));
  assert.ok(p.messages.at(-1).content.startsWith(opening));
  assert.ok(!p.messages.at(-1).content.includes("HEADER:"), "the context is not in the latest");
  // The context within a quarter of the window, whole lines from its start.
  const placed = p.messages[0].content.split("\n\n")[0];
  assert.ok(tokens(placed) <= limit / 4 && context.startsWith(placed));
  // Within the limit, with room for tool results.
  const fixed = tokens(instructions) + tokens(toolsText) + replyReserve(limit);
  assert.ok(fixed + sizeOf(p.messages) + p.toolRoom <= limit + 4, `${fixed} ${sizeOf(p.messages)} ${p.toolRoom}`);
  assert.ok(p.toolRoom > 0);
});

test("a longer context moves no cut point (specs/121 research R3)", () => {
  const all = varied(400);
  const base = { limit: 16384, instructions: "i".repeat(600), toolsText: "t".repeat(6000) };
  const small = "HEADER:\n- a";
  const larger = `HEADER:\n${Array.from({ length: 12 }, (_, i) => `- fact ${i}`).join("\n")}`;
  let same = 0;
  let turns = 0;
  for (let n = 101; n <= all.length; n += 2) {
    const messages = all.slice(0, n);
    const a = plan({ ...base, messages, context: small });
    const b = plan({ ...base, messages, context: larger });
    turns += 1;
    // The plain first kept message: the context comes off its front.
    const strip = (m) => m.content.split("\n\n").slice(1).join("\n\n");
    if (strip(a.messages[0]) === strip(b.messages[0])) same += 1;
  }
  assert.ok(same / turns >= 0.9, `${same} of ${turns}`);
});
