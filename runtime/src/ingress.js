// The agent runtime's front door (specs/019 research.md R1, contracts/
// runtime.md). Reached only from the gateway's chat relay. It holds the
// agent's API key, checks it, and passes the request on without it to
// the agent worker, which holds no secret.

import { bearer, sameKey } from "./keys.js";

const json = (status, body) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });

export default {
  async fetch(request, env) {
    const { pathname } = new URL(request.url);
    if (pathname === "/health") return new Response("ok");
    const known =
      (pathname === "/v1/models" && request.method === "GET") ||
      (pathname === "/v1/chat/completions" && request.method === "POST");
    if (!known) return json(404, { error: { message: "not found" } });
    if (!sameKey(bearer(request), env.SESH_API_KEY)) {
      return json(401, { error: { message: "this runtime needs its API key" } });
    }
    const inner = new Request(request);
    inner.headers.delete("authorization");
    return env.AGENT.fetch(inner);
  },
};
