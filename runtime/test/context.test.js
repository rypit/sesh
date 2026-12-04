import { test } from "node:test";
import assert from "node:assert/strict";
import { HEADER, splitContext } from "../src/context.js";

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
    rest: [{ role: "user", content: "hi" }],
  });
  assert.deepEqual(splitContext(undefined), { context: "", rest: [] });
});

test("the runtime calls no feature before a turn", async () => {
  const fs = await import("node:fs");
  const src = fs.readFileSync(new URL("../src/agent.js", import.meta.url), "utf8");
  for (const name of ["memory.", "recall", "profile("]) {
    assert.ok(!src.includes(name), `agent.js names ${name}`);
  }
});
