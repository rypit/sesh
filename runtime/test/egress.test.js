import { test } from "node:test";
import assert from "node:assert/strict";
import egress from "../src/egress.js";
import { route, outgoing } from "../src/routes.js";

test("only the gateway's agent port and the router are routes out", () => {
  assert.equal(route("http://gateway:7000/mcp").service, "GATEWAY");
  assert.equal(route("http://litellm:4000/v1/chat/completions").service, "LITELLM");
  for (const u of [
    "http://gateway:7001/call", // the executor port
    "http://gateway/mcp",
    "https://gateway:7000/mcp",
    "http://user:pw@gateway:7000/mcp",
    "http://127.0.0.1:7000/",
    "http://example.com/",
    "http://infisical:8080/",
    "http://open-webui:8080/",
    "http://169.254.169.254/latest/meta-data/",
    "not a url",
  ]) {
    assert.equal(route(u), null, u);
  }
  assert.equal(route("http://GATEWAY:7000/mcp").service, "GATEWAY", "names are case-blind");
});

test("each route gets its own credential and nothing the agent set", async () => {
  const r = outgoing(
    new Request("http://gateway:7000/mcp", {
      method: "POST",
      headers: { authorization: "Bearer forged", cookie: "x=1", "content-type": "application/json" },
      body: "{}",
    }),
    "tok",
  );
  assert.equal(r.headers.get("authorization"), "Bearer tok");
  assert.equal(r.headers.get("cookie"), null);
  assert.equal(r.headers.get("content-type"), "application/json");
  assert.equal(await r.text(), "{}");
});

test("a refused host gets 403 and reaches no service", async () => {
  const seen = [];
  const svc = (name) => ({ fetch: async (req) => (seen.push([name, req.url, req.headers.get("authorization")]), new Response("ok")) });
  const env = { GATEWAY: svc("gw"), LITELLM: svc("llm"), SESH_GATEWAY_TOKEN: "tok", SESH_ROUTER_KEY: "rk" };
  assert.equal((await egress.fetch(new Request("http://example.com/x"), env)).status, 403);
  assert.equal(seen.length, 0);
  await egress.fetch(new Request("http://litellm:4000/v1/models"), env);
  await egress.fetch(new Request("http://gateway:7000/mcp"), env);
  assert.deepEqual(seen, [
    ["llm", "http://litellm:4000/v1/models", "Bearer rk"],
    ["gw", "http://gateway:7000/mcp", "Bearer tok"],
  ]);
});
