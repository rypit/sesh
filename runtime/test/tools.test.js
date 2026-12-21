import { test } from "node:test";
import assert from "node:assert/strict";
import { TOOL_TIMEOUT_MS, SCRIPT_DEADLINE_MS, LONGEST_WAIT_MS, RUN_HEADER, TOOLS_HEADER, gatewayTools, namedOf, only, runOf, withTimeout } from "../src/tools.js";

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
  tool_sesh_weather_forecast: { description: "run", inputSchema: { s: 1 }, execute: async () => assert.fail("the SDK's own call, with its 60 s default") },
  tool_sesh_news_latest: { description: "find", inputSchema: { s: 2 }, execute: async () => assert.fail("not this one") },
});

test("the timeout allows the script and the longest wait (specs/021 R6)", () => {
  assert.ok(TOOL_TIMEOUT_MS > SCRIPT_DEADLINE_MS + LONGEST_WAIT_MS);
  assert.equal(TOOL_TIMEOUT_MS, 300_000);
});

test("each gateway tool calls MCP with the longer timeout", async () => {
  const mcp = fakeMcp({ content: [{ type: "text", text: "ok" }] });
  const tools = withTimeout(sdkTools(), mcp);
  assert.deepEqual(Object.keys(tools), ["tool_sesh_weather_forecast", "tool_sesh_news_latest"]);
  assert.equal(tools.tool_sesh_weather_forecast.description, "run");
  assert.deepEqual(tools.tool_sesh_weather_forecast.inputSchema, { s: 1 });
  const r = await tools.tool_sesh_weather_forecast.execute({ code: "async () => 1" });
  assert.deepEqual(r, { content: [{ type: "text", text: "ok" }] });
  assert.deepEqual(mcp.calls, [
    { params: { serverId: "sesh", name: "weather_forecast", arguments: { code: "async () => 1" } }, options: { timeout: TOOL_TIMEOUT_MS } },
  ]);
});

test("an error reply is thrown with its text, as the SDK does", async () => {
  const mcp = fakeMcp({ isError: true, content: [{ type: "text", text: "approval_pending" }] });
  const tools = withTimeout(sdkTools(), mcp);
  await assert.rejects(tools.tool_sesh_news_latest.execute({ query: "x" }), /approval_pending/);
  const bare = withTimeout(sdkTools(), fakeMcp({ isError: true, content: [] }));
  await assert.rejects(bare.tool_sesh_weather_forecast.execute({}), /Tool call failed/);
});

test("a tool from anywhere else is left out", () => {
  const tools = withTimeout({ ...sdkTools(), tool_other_x: { execute: async () => 1 } }, fakeMcp({}));
  assert.ok(!("tool_other_x" in tools));
});

// The SDK can leave a restored connection "connected" with no tools
// loaded (its discovery failed); a turn must not run without them.
function loadingMcp(loads) {
  let n = 0;
  const seen = [];
  return {
    seen,
    getAITools: () => (loads[Math.min(n, loads.length - 1)] ? sdkTools() : {}),
    discoverIfConnected: async (id) => {
      seen.push(`discover ${id}`);
      n += 1;
    },
    callTool: async () => ({ content: [] }),
    step: () => {
      n += 1;
    },
  };
}

test("loaded tools are returned as they are", async () => {
  const mcp = loadingMcp([true]);
  const tools = await gatewayTools(mcp, async () => assert.fail("no reconnect needed"));
  assert.deepEqual(Object.keys(tools), ["tool_sesh_weather_forecast", "tool_sesh_news_latest"]);
  assert.deepEqual(mcp.seen, []);
});

test("an empty tool list is discovered again", async () => {
  const mcp = loadingMcp([false, true]);
  const tools = await gatewayTools(mcp, async () => assert.fail("discovery was enough"));
  assert.deepEqual(Object.keys(tools), ["tool_sesh_weather_forecast", "tool_sesh_news_latest"]);
  assert.deepEqual(mcp.seen, ["discover sesh"]);
});

test("if discovery does not load them, the connection is made again", async () => {
  const mcp = loadingMcp([false, false, true]);
  let again = 0;
  const tools = await gatewayTools(mcp, async () => {
    again += 1;
    mcp.step();
  });
  assert.equal(again, 1);
  assert.deepEqual(Object.keys(tools), ["tool_sesh_weather_forecast", "tool_sesh_news_latest"]);
});

test("a turn never runs without the gateway's tools", async () => {
  const mcp = loadingMcp([false]);
  await assert.rejects(
    gatewayTools(mcp, async () => {}),
    /gateway's tools could not be loaded/,
  );
});

test("a turn's tool results share its room and say when they were cut (specs/030 FR-004)", async () => {
  const { toolRoom, CUT_LINE } = await import("../src/budget.js");
  const big = { content: [{ type: "text", text: "z".repeat(60000) }, { type: "image", data: "x" }] };
  const room = toolRoom(2000);
  const tools = withTimeout(sdkTools(), fakeMcp(big), room);
  const r = await tools.tool_sesh_weather_forecast.execute({});
  assert.ok(r.content[0].text.endsWith(CUT_LINE));
  assert.ok(r.content[0].text.length < 4000);
  assert.deepEqual(r.content[1], { type: "image", data: "x" }, "other parts are left as they are");
  // A result that fits is unchanged, and without a room nothing is cut.
  const small = { content: [{ type: "text", text: "ok" }] };
  assert.deepEqual(await withTimeout(sdkTools(), fakeMcp(small), toolRoom(2000)).tool_sesh_weather_forecast.execute({}), small);
  const whole = await withTimeout(sdkTools(), fakeMcp(big)).tool_sesh_weather_forecast.execute({});
  assert.equal(whole.content[0].text.length, 60000);
  // An error is still thrown, uncut.
  const bad = fakeMcp({ isError: true, content: [{ type: "text", text: "approval_pending" }] });
  await assert.rejects(withTimeout(sdkTools(), bad, toolRoom(2000)).tool_sesh_news_latest.execute({}), /approval_pending/);
});

test("each call names the turn's run, as the gateway named it (ADR 0078)", async () => {
  const mcp = fakeMcp({ content: [] });
  const tools = withTimeout(sdkTools(), mcp, undefined, "1042");
  await tools.tool_sesh_news_latest.execute({ query: "x" });
  assert.deepEqual(mcp.calls, [
    {
      params: { serverId: "sesh", name: "news_latest", arguments: { query: "x" }, _meta: { "sesh/run": "1042" } },
      options: { timeout: TOOL_TIMEOUT_MS },
    },
  ]);
  // gatewayTools passes it on to every tool it loads; without a run, a
  // call names none.
  const calls = [];
  const m = {
    ...loadingMcp([true]),
    callTool: async (params) => {
      calls.push(params);
      return { content: [] };
    },
  };
  await (await gatewayTools(m, async () => {}, undefined, "7")).tool_sesh_weather_forecast.execute({});
  await (await gatewayTools(m, async () => {})).tool_sesh_weather_forecast.execute({});
  assert.deepEqual(calls[0]._meta, { "sesh/run": "7" });
  assert.ok(!("_meta" in calls[1]));
});

test("the run is read from the gateway's header, digits only", () => {
  assert.equal(RUN_HEADER, "x-sesh-run");
  const h = (v) => new Headers(v === undefined ? {} : { [RUN_HEADER]: v });
  assert.equal(runOf(h("1042")), "1042");
  assert.equal(runOf(h(undefined)), undefined);
  assert.equal(runOf(h("1042; drop")), undefined);
  assert.equal(runOf(h("")), undefined);
  assert.equal(runOf(h("9".repeat(20))), undefined);
});

test("a run that names its tools is offered only those (specs/104 FR-006)", () => {
  const h = (v) => new Headers(v === undefined ? {} : { [TOOLS_HEADER]: v });
  assert.equal(TOOLS_HEADER, "x-sesh-tools");
  const tools = { tool_sesh_weather_forecast: { d: 1 }, tool_sesh_news_latest: { d: 2 } };
  // No header: every tool, as in a chat.
  assert.equal(namedOf(h()), undefined);
  assert.deepEqual(only(tools, namedOf(h())), tools);
  // A list: those alone, by the gateway's names.
  const one = only(tools, namedOf(h('["weather_forecast","job_start"]')));
  assert.deepEqual(Object.keys(one), ["tool_sesh_weather_forecast"]);
  // An empty list: none (Final Review only replies).
  assert.deepEqual(only(tools, namedOf(h("[]"))), {});
  // What isn't a list of names offers none rather than all.
  assert.deepEqual(only(tools, namedOf(h("not json"))), {});
  assert.deepEqual(only(tools, namedOf(h('{"weather_forecast":1}'))), {});
  assert.deepEqual(only(tools, namedOf(h("[1]"))), {});
});
