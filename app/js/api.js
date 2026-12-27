// api.js: the page's one way to the gateway (specs/123-own-chat-app,
// contracts/app-api.md).
//
// Every request goes to /api on the page's own origin with the header
// `X-Sesh-Page: 1`, `credentials: "same-origin"` and a JSON body. The
// sign-in is an HttpOnly cookie the page never reads. A 403 from any
// route means no sign-in (the page shows sign-in) or, with
// `{"error":"https"}`, plain http off the host (the page says to use the
// https address); both are told on `bus`.

import { readEvents, toEvent } from "./stream.js";

/** "signin" and "https" events: the page must show that screen. */
export const bus = new EventTarget();

let fetcher = (...a) => globalThis.fetch(...a);
/** For tests: the fetch the page uses. */
export function useFetch(f) {
  fetcher = f;
}

// The browser's zone, sent with every request but signing in, so the
// person's zone in sesh is where they are (specs/124 contracts/app-api.md
// §1). An IANA name, or nothing when the browser gives none.
let zoneOf = () => {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || "";
  } catch {
    return "";
  }
};
/** For tests: the zone the page says it is in. */
export function useZone(f) {
  zoneOf = f;
}

/** Whether `path` signs in, which carries no zone: nobody is known yet. */
export const signsIn = (path) => path.startsWith("/api/signin/") || path.startsWith("/api/first/");

async function body(res) {
  const type = res.headers?.get?.("content-type") || "";
  if (!type.includes("json")) return null;
  try {
    return await res.json();
  } catch {
    return null;
  }
}

/**
 * Makes one request: {ok, status, data, res}; status 0 when the network
 * failed. With `raw`, a successful answer's body is left unread.
 */
export async function call(method, path, payload, { signal, raw = false } = {}) {
  if (typeof path !== "string" || !path.startsWith("/api/")) throw new Error("not an /api path");
  const headers = { "X-Sesh-Page": "1" };
  const zone = signsIn(path) ? "" : zoneOf();
  if (zone && /^[A-Za-z0-9_+\-/]{1,64}$/.test(zone)) headers["X-Sesh-Zone"] = zone;
  let b;
  if (payload instanceof FormData) b = payload;
  else if (payload !== undefined) {
    headers["Content-Type"] = "application/json";
    b = JSON.stringify(payload);
  }
  let res;
  try {
    res = await fetcher(path, { method, headers, body: b, credentials: "same-origin", cache: "no-store", redirect: "error", signal });
  } catch (e) {
    if (e?.name === "AbortError") throw e;
    return { ok: false, status: 0, data: null, res: null };
  }
  if (raw && res.ok) return { ok: true, status: res.status, data: null, res };
  const data = await body(res);
  if (res.status === 403) bus.dispatchEvent(new Event(data?.error === "https" ? "https" : "signin"));
  return { ok: res.ok, status: res.status, data, res };
}

export const get = (path, o) => call("GET", path, undefined, o);
export const post = (path, payload, o) => call("POST", path, payload ?? {}, o);
export const patch = (path, payload, o) => call("PATCH", path, payload, o);
export const put = (path, payload, o) => call("PUT", path, payload, o);
export const del = (path, o) => call("DELETE", path, undefined, o);

/** A path segment from an id the gateway gave. */
export const seg = (id) => encodeURIComponent(String(id));

/**
 * Posts and reads the answer as server-sent events, calling `on` with each
 * known event. Gives {ok, status, data} for a refusal, {ok: true, dropped}
 * once the stream ends (dropped when the connection broke).
 */
export async function stream(method, path, payload, on, { signal, known = toEvent } = {}) {
  const r = await call(method, path, payload, { signal, raw: true });
  if (!r.ok) return r;
  try {
    await readEvents(r.res.body, on, known);
    return { ok: true, status: r.status, dropped: false };
  } catch (e) {
    if (e?.name === "AbortError" && signal?.aborted) throw e;
    return { ok: true, status: r.status, dropped: true };
  }
}

/** Sends one file to sesh's store: {ok, status, data: {id, name, type, size}}. */
export function upload(file, o) {
  const f = new FormData();
  f.append("file", file, file.name);
  return call("POST", "/api/files", f, o);
}

/** A file of the person's, as a Blob (a link can't carry the page's header). */
export async function fileBlob(id) {
  const r = await call("GET", `/api/files/${seg(id)}`, undefined, { raw: true });
  return r.ok ? r.res.blob() : null;
}
