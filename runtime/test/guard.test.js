import { test } from "node:test";
import assert from "node:assert/strict";
import { forbiddenInputs } from "../guard.mjs";

test("an optional SDK module in the bundle is named; the core and the stubbed email entry are not", () => {
  const inputs = (...p) => ({ inputs: Object.fromEntries(p.map((x) => [x, {}])) });
  assert.deepEqual(
    forbiddenInputs(inputs(
      "node_modules/agents/dist/index.js",
      "node_modules/agents/dist/mcp/client.js",
      "node_modules/agents/dist/email.js",
      "node_modules/agents/dist/email-send.js",
      "src/agent.js",
    )),
    [],
  );
  assert.deepEqual(
    forbiddenInputs(inputs(
      "node_modules/agents/dist/browser-tool-DOqT1oSD.js",
      "node_modules/agents/dist/webfetch/ai-sdk.js",
      "node_modules/agents/dist/skills.js",
      "node_modules/agents/dist/harness/container/runtime.js",
      "node_modules/agents/dist/experimental/channels/telegram.js",
    )),
    ["browser-tool-DOqT1oSD.js", "webfetch/ai-sdk.js", "skills.js", "harness/container/runtime.js", "experimental/channels/telegram.js"],
  );
});
