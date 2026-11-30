import { test } from "node:test";
import assert from "node:assert/strict";
import ingress from "../src/ingress.js";
import { sameKey, bearer } from "../src/keys.js";

const agent = () => {
  const seen = [];
  return { seen, fetch: async (req) => (seen.push([req.method, new URL(req.url).pathname, req.headers.get("authorization")]), new Response("agent")) };
};

test("the key is compared whole, and an unset key refuses everyone", () => {
  assert.ok(sameKey("abc", "abc"));
  assert.ok(!sameKey("abd", "abc"));
  assert.ok(!sameKey("ab", "abc"));
  assert.ok(!sameKey("", ""));
  assert.ok(!sameKey(null, "abc"));
  assert.equal(bearer(new Request("http://x/", { headers: { authorization: "Bearer k1" } })), "k1");
  assert.equal(bearer(new Request("http://x/")), null);
});

test("only the chat relay's requests with the agent's key reach the agent, without the key", async () => {
  const a = agent();
  const env = { AGENT: a, SESH_API_KEY: "k1" };
  const req = (path, method = "GET", key) =>
    new Request(`http://runtime:8642${path}`, { method, headers: key ? { authorization: `Bearer ${key}` } : {}, body: method === "POST" ? "{}" : undefined });
  assert.equal((await ingress.fetch(req("/health"), env)).status, 200);
  assert.equal((await ingress.fetch(req("/v1/models"), env)).status, 401);
  assert.equal((await ingress.fetch(req("/v1/models", "GET", "wrong"), env)).status, 401);
  assert.equal((await ingress.fetch(req("/v1/toolsets", "GET", "k1"), env)).status, 404);
  assert.equal((await ingress.fetch(req("/v1/chat/completions", "GET", "k1"), env)).status, 404);
  assert.equal(a.seen.length, 0, "nothing reached the agent");
  await ingress.fetch(req("/v1/models", "GET", "k1"), env);
  await ingress.fetch(req("/v1/chat/completions", "POST", "k1"), env);
  assert.deepEqual(a.seen, [
    ["GET", "/v1/models", null],
    ["POST", "/v1/chat/completions", null],
  ]);
  assert.equal((await ingress.fetch(req("/v1/models", "GET", "k1"), { AGENT: a, SESH_API_KEY: "" })).status, 401);
});
