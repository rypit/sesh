// Several turns of one agent at once (specs/117 FR-013, research R7): an
// agent may have several background runs in progress, so its runtime is
// asked for several turns at once. What a turn keeps is its own; what
// the turns share is the one connection to the gateway, made once.

import { test } from "node:test";
import assert from "node:assert/strict";
import { TOOL_TIMEOUT_MS, gatewayTools, once, only, withTimeout } from "../src/tools.js";

const sdkTools = () => ({
  tool_sesh_weather_forecast: { description: "run", inputSchema: {}, execute: async () => assert.fail("the SDK's own call") },
  tool_sesh_news_latest: { description: "find", inputSchema: {}, execute: async () => assert.fail("the SDK's own call") },
});

/** A gate a test opens: calls wait at it, so turns interleave as the test says. */
function gate() {
  let open;
  const opened = new Promise((r) => (open = r));
  return { opened, open };
}

/** One MCP client for every turn: each call waits at its own gate, then echoes what it was asked. */
function sharedMcp() {
  const calls = [];
  return {
    calls,
    getAITools: sdkTools,
    callTool: async (params, options) => {
      const g = gate();
      calls.push({ params, options, open: g.open });
      await g.opened;
      return { content: [{ type: "text", text: `${params.name} for ${params._meta?.["sesh/run"]}` }] };
    },
  };
}

/** A turn's room: it counts what the turn's results took. */
function room() {
  const took = [];
  return { took, take: (text) => (took.push(text), text) };
}

test("turns at once each name their own run on every call", async () => {
  const mcp = sharedMcp();
  const rooms = [room(), room(), room()];
  const turns = await Promise.all(
    ["1001", "1002", "1003"].map((run, i) => gatewayTools(mcp, async () => assert.fail("no reconnect"), rooms[i], run)),
  );
  // Their calls interleaved over the one client: 1001, 1002, 1003, then
  // 1001 again, answered in another order.
  const replies = [
    turns[0].tool_sesh_news_latest.execute({ q: "a" }),
    turns[1].tool_sesh_news_latest.execute({ q: "b" }),
    turns[2].tool_sesh_weather_forecast.execute({ q: "c" }),
    turns[0].tool_sesh_weather_forecast.execute({ q: "d" }),
  ];
  assert.equal(mcp.calls.length, 4);
  for (const i of [3, 1, 0, 2]) mcp.calls[i].open();
  const got = (await Promise.all(replies)).map((r) => r.content[0].text);
  assert.deepEqual(got, ["news_latest for 1001", "news_latest for 1002", "weather_forecast for 1003", "weather_forecast for 1001"]);
  assert.deepEqual(
    mcp.calls.map((c) => [c.params._meta["sesh/run"], c.params.name, c.params.arguments.q, c.options.timeout]),
    [
      ["1001", "news_latest", "a", TOOL_TIMEOUT_MS],
      ["1002", "news_latest", "b", TOOL_TIMEOUT_MS],
      ["1003", "weather_forecast", "c", TOOL_TIMEOUT_MS],
      ["1001", "weather_forecast", "d", TOOL_TIMEOUT_MS],
    ],
  );
  // Each turn's results spent its own room and no other's.
  assert.deepEqual(rooms[0].took, ["weather_forecast for 1001", "news_latest for 1001"]);
  assert.deepEqual(rooms[1].took, ["news_latest for 1002"]);
  assert.deepEqual(rooms[2].took, ["weather_forecast for 1003"]);
});

test("a turn's named tools are its own, whatever another turn names", () => {
  const mcp = sharedMcp();
  const all = withTimeout(sdkTools(), mcp, room(), "1001");
  const step = only(withTimeout(sdkTools(), mcp, room(), "1002"), new Set(["news_latest"]));
  const none = only(withTimeout(sdkTools(), mcp, room(), "1003"), new Set());
  assert.deepEqual(Object.keys(all), ["tool_sesh_weather_forecast", "tool_sesh_news_latest"]);
  assert.deepEqual(Object.keys(step), ["tool_sesh_news_latest"]);
  assert.deepEqual(Object.keys(none), []);
  // Keeping one turn to its tools took nothing from another's.
  assert.deepEqual(Object.keys(all), ["tool_sesh_weather_forecast", "tool_sesh_news_latest"]);
});

test("callers at once share one call in flight", async () => {
  let made = 0;
  const g = gate();
  const connect = once(async (who) => {
    made += 1;
    await g.opened;
    return `connected for ${who}`;
  });
  const first = connect("a");
  const second = connect("b");
  const third = connect("c");
  await Promise.resolve();
  assert.equal(made, 1);
  g.open();
  // Every caller gets the one call's result: the first caller's.
  assert.deepEqual(await Promise.all([first, second, third]), ["connected for a", "connected for a", "connected for a"]);
  assert.equal(made, 1);
});

test("once it has settled, the next caller makes a new call", async () => {
  let made = 0;
  const connect = once(async () => (made += 1));
  assert.equal(await connect(), 1);
  assert.equal(await connect(), 2);
  assert.equal(made, 2);
});

test("a call that failed fails every caller that shared it, and is not kept", async () => {
  let made = 0;
  const connect = once(async () => {
    made += 1;
    if (made === 1) throw new Error("the gateway is away");
    return "connected";
  });
  const [a, b] = await Promise.allSettled([connect(), connect()]);
  assert.equal(a.status, "rejected");
  assert.equal(b.status, "rejected");
  assert.match(a.reason.message, /away/);
  assert.equal(made, 1);
  assert.equal(await connect(), "connected");
  assert.equal(made, 2);
  // A function that throws before it awaits anything fails its callers the same way.
  const broken = once(() => {
    throw new Error("at once");
  });
  await assert.rejects(broken(), /at once/);
  await assert.rejects(broken(), /at once/);
});

test("two turns that find no tools reconnect once", async () => {
  // The SDK left the connection with nothing discovered: both turns
  // discover again, then both ask to reconnect, at once.
  let loaded = false;
  let reconnects = 0;
  const g = gate();
  const mcp = {
    getAITools: () => (loaded ? sdkTools() : {}),
    discoverIfConnected: async () => {},
    callTool: async () => assert.fail("no call here"),
  };
  const reconnect = once(async () => {
    reconnects += 1;
    await g.opened;
    loaded = true;
  });
  const turns = [gatewayTools(mcp, reconnect, room(), "1001"), gatewayTools(mcp, reconnect, room(), "1002")];
  await new Promise((r) => setImmediate(r));
  g.open();
  const [a, b] = await Promise.all(turns);
  assert.equal(reconnects, 1);
  assert.equal(Object.keys(a).length, 2);
  assert.equal(Object.keys(b).length, 2);
});
