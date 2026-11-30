import { test } from "node:test";
import assert from "node:assert/strict";
import { TOOL_TIMEOUT_MS, SCRIPT_DEADLINE_MS, LONGEST_WAIT_MS, withTimeout } from "../src/tools.js";

function fakeMcp(reply) {
  const calls = [];
  return {
    calls,
    callTool: async (params, options) => {
      calls.push({ params, options });
      return reply;
    },
  };
}

const sdkTools = () => ({
  tool_sesh_execute: { description: "run", inputSchema: { s: 1 }, execute: async () => assert.fail("the SDK's own call, with its 60 s default") },
  tool_sesh_search: { description: "find", inputSchema: { s: 2 }, execute: async () => assert.fail("not this one") },
});

test("the timeout allows the script and the longest wait (specs/021 R6)", () => {
  assert.ok(TOOL_TIMEOUT_MS > SCRIPT_DEADLINE_MS + LONGEST_WAIT_MS);
  assert.equal(TOOL_TIMEOUT_MS, 300_000);
});

test("each gateway tool calls MCP with the longer timeout", async () => {
  const mcp = fakeMcp({ content: [{ type: "text", text: "ok" }] });
  const tools = withTimeout(sdkTools(), mcp);
  assert.deepEqual(Object.keys(tools), ["tool_sesh_execute", "tool_sesh_search"]);
  assert.equal(tools.tool_sesh_execute.description, "run");
  assert.deepEqual(tools.tool_sesh_execute.inputSchema, { s: 1 });
  const r = await tools.tool_sesh_execute.execute({ code: "async () => 1" });
  assert.deepEqual(r, { content: [{ type: "text", text: "ok" }] });
  assert.deepEqual(mcp.calls, [
    { params: { serverId: "sesh", name: "execute", arguments: { code: "async () => 1" } }, options: { timeout: TOOL_TIMEOUT_MS } },
  ]);
});

test("an error reply is thrown with its text, as the SDK does", async () => {
  const mcp = fakeMcp({ isError: true, content: [{ type: "text", text: "approval_pending" }] });
  const tools = withTimeout(sdkTools(), mcp);
  await assert.rejects(tools.tool_sesh_search.execute({ query: "x" }), /approval_pending/);
  const bare = withTimeout(sdkTools(), fakeMcp({ isError: true, content: [] }));
  await assert.rejects(bare.tool_sesh_execute.execute({}), /Tool call failed/);
});

test("a tool from anywhere else is left out", () => {
  const tools = withTimeout({ ...sdkTools(), tool_other_x: { execute: async () => 1 } }, fakeMcp({}));
  assert.ok(!("tool_other_x" in tools));
});
