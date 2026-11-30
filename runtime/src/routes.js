// Where the agent runtime may go, and with which credential (specs/019
// research.md R1). Used by the egress worker; kept apart so workerd sees
// only handlers in the entry module.

/** Host and port → the service binding and the credential it gets. */
export const ROUTES = {
  "gateway:7000": { service: "GATEWAY", key: "SESH_GATEWAY_TOKEN" },
  "litellm:4000": { service: "LITELLM", key: "SESH_ROUTER_KEY" },
};

/** Where a request may go, or null. Only plain http to the two hosts. */
export function route(url) {
  let u;
  try {
    u = new URL(url);
  } catch {
    return null;
  }
  if (u.protocol !== "http:" || u.username || u.password) return null;
  const port = u.port || "80";
  return ROUTES[`${u.hostname.toLowerCase()}:${port}`] ?? null;
}

/** The request as it may leave: the route's credential, nothing else's. */
export function outgoing(request, key) {
  const r = new Request(request);
  r.headers.delete("authorization");
  r.headers.delete("cookie");
  if (key) r.headers.set("authorization", `Bearer ${key}`);
  return r;
}
