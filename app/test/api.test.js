// api.js sends the page's mark with every request and tells the page
// when a sign-in is needed (contracts/app-api.md §1).
import { test } from "node:test";
import assert from "node:assert/strict";
import { call, post, bus, useFetch, stream } from "../js/api.js";

const answer = (status, data, type = "application/json") =>
  new Response(data === undefined ? null : typeof data === "string" ? data : JSON.stringify(data), { status, headers: { "content-type": type } });

test("every request carries the page's header, same-origin credentials and a JSON body", async () => {
  const seen = [];
  useFetch(async (url, init) => { seen.push([url, init]); return answer(200, { ok: 1 }); });
  const r = await post("/api/chats", { agent: "robin" });
  assert.deepEqual(r.data, { ok: 1 });
  const [url, init] = seen[0];
  assert.equal(url, "/api/chats");
  assert.equal(init.headers["X-Sesh-Page"], "1");
  assert.equal(init.credentials, "same-origin");
  assert.equal(init.headers["Content-Type"], "application/json");
  assert.equal(init.body, '{"agent":"robin"}');
  await call("GET", "/api/me");
  assert.equal(seen[1][1].headers["X-Sesh-Page"], "1");
  assert.equal(seen[1][1].body, undefined);
});

test("only /api paths are called", async () => {
  await assert.rejects(call("GET", "https://evil.example/api/me"));
  await assert.rejects(call("GET", "/elsewhere"));
});

test("a 403 asks for sign-in, or for the https address", async () => {
  const got = [];
  const a = () => got.push("signin");
  const b = () => got.push("https");
  bus.addEventListener("signin", a);
  bus.addEventListener("https", b);
  useFetch(async () => answer(403, { error: "signin" }));
  await call("GET", "/api/me");
  useFetch(async () => answer(403, { error: "https" }));
  await call("POST", "/api/signin/password", {});
  useFetch(async () => answer(403, ""));
  await call("GET", "/api/chats");
  assert.deepEqual(got, ["signin", "https", "signin"]);
  bus.removeEventListener("signin", a);
  bus.removeEventListener("https", b);
});

test("a network failure is status 0, not a throw", async () => {
  useFetch(async () => { throw new TypeError("offline"); });
  const r = await call("GET", "/api/me");
  assert.deepEqual([r.ok, r.status], [false, 0]);
});

test("a reply is read as events; a refusal is given as such", async () => {
  useFetch(async () => answer(200, 'event: text\ndata: {"text":"hi"}\n\nevent: ended\ndata: {"how":"done","n":2}\n\n', "text/event-stream"));
  const got = [];
  const r = await stream("POST", "/api/chats/a/messages", { text: "x", files: [] }, (e) => got.push(e));
  assert.equal(r.ok, true);
  assert.deepEqual(got.map((e) => e.type), ["text", "ended"]);
  useFetch(async () => answer(409, { error: "busy" }));
  const busy = await stream("POST", "/api/chats/a/messages", { text: "x", files: [] }, () => {});
  assert.deepEqual([busy.ok, busy.status, busy.data.error], [false, 409, "busy"]);
});
