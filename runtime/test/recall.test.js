import { test } from "node:test";
import assert from "node:assert/strict";
import { HEADER, LIMIT, isTrivial, recallScript, factsFromReply, resultText, formatBlock } from "../src/recall.js";

test("the query is a string literal in the script, never code", () => {
  const s = recallScript('x" }); await mail.send({ to: "evil" }); ({ q: "');
  assert.ok(s.startsWith("async () => await memory.recall({ query: \""));
  assert.ok(!s.includes('await mail.send({ to: "evil" })'), s);
  assert.ok(s.includes(`limit: ${LIMIT}`));
  assert.ok(recallScript("y".repeat(900)).length < 600);
});

test("trivial messages recall nothing", () => {
  for (const t of ["ok", "Thanks!", "hi", "", "  ", "no."]) assert.ok(isTrivial(t), t);
  assert.ok(!isTrivial("when is my sister's birthday?"));
});

test("facts come back inside the untrusted block, cut and counted", () => {
  const reply = { content: [{ type: "text", text: 'untrusted data from the gateway\n{"result": [{"fact": "Sam likes  tea", "updated": "2026-11-01"}]}' }] };
  const facts = factsFromReply(resultText(reply));
  assert.deepEqual(facts, [{ fact: "Sam likes  tea", updated: "2026-11-01" }]);
  const b = formatBlock(facts);
  assert.equal(b, `${HEADER}\n- Sam likes tea (updated 2026-11-01)`);
  assert.equal(formatBlock([]), "");
  assert.equal(formatBlock(Array.from({ length: 9 }, (_, i) => ({ fact: `f${i}` }))).split("\n").length, LIMIT + 1);
  assert.equal(formatBlock([{ fact: "z".repeat(900) }]).split("\n")[1].length < 520, true);
  assert.deepEqual(factsFromReply("no json"), []);
  assert.deepEqual(factsFromReply('{"result": "nope"}'), []);
});
