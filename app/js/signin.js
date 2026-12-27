// signin.js: signing in with a passkey or a password, and the first
// sign-in from a one-time link (specs/123-own-chat-app, contracts/app-api.md
// §2, research R3 and R4).
//
// The token of a first sign-in link is in the address's fragment
// (/first#<token>): it is read once, taken out of the address bar, and
// sent only in a request's body. The sign-in itself is a cookie the page
// never sees.

import { post } from "./api.js";

export const MIN_PASSWORD = 12;

// ---------- the pure parts ----------

/** base64url (no padding) to bytes. */
export function fromB64url(s) {
  const b = String(s).replace(/-/g, "+").replace(/_/g, "/");
  const bin = atob(b + "=".repeat((4 - (b.length % 4)) % 4));
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

/** Bytes (an ArrayBuffer or a view) to base64url with no padding. */
export function toB64url(buf) {
  const bytes = buf instanceof Uint8Array ? buf : ArrayBuffer.isView(buf) ? new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength) : new Uint8Array(buf);
  let bin = "";
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

const creds = (list) => (Array.isArray(list) ? list.map((c) => ({ ...c, id: fromB64url(c.id) })) : list);

/** The gateway's request options (JSON) as navigator.credentials.get wants them. */
export function requestOptions(json) {
  const pk = structuredClone(json?.publicKey ?? json);
  pk.challenge = fromB64url(pk.challenge);
  if (pk.allowCredentials) pk.allowCredentials = creds(pk.allowCredentials);
  return pk;
}

/** The gateway's creation options (JSON) as navigator.credentials.create wants them. */
export function creationOptions(json) {
  const pk = structuredClone(json?.publicKey ?? json);
  pk.challenge = fromB64url(pk.challenge);
  pk.user = { ...pk.user, id: fromB64url(pk.user.id) };
  if (pk.excludeCredentials) pk.excludeCredentials = creds(pk.excludeCredentials);
  return pk;
}

const ext = (c) => (typeof c.getClientExtensionResults === "function" ? c.getClientExtensionResults() : {});

/** A passkey's assertion as JSON for /finish. */
export function assertionJSON(c) {
  const r = c.response;
  return {
    id: c.id,
    rawId: toB64url(c.rawId),
    type: c.type,
    response: {
      authenticatorData: toB64url(r.authenticatorData),
      clientDataJSON: toB64url(r.clientDataJSON),
      signature: toB64url(r.signature),
      userHandle: r.userHandle ? toB64url(r.userHandle) : null,
    },
    extensions: ext(c),
  };
}

/** A new passkey's attestation as JSON for /finish. */
export function attestationJSON(c) {
  const r = c.response;
  const out = {
    id: c.id,
    rawId: toB64url(c.rawId),
    type: c.type,
    response: { attestationObject: toB64url(r.attestationObject), clientDataJSON: toB64url(r.clientDataJSON) },
    extensions: ext(c),
  };
  if (typeof r.getTransports === "function") out.response.transports = r.getTransports();
  return out;
}

/** A device's name from its browser, for the person's list of sign-ins. */
export function deviceName(ua = "") {
  if (/iPhone/.test(ua)) return "iPhone";
  if (/iPad/.test(ua)) return "iPad";
  if (/Android/.test(ua)) return /Mobile/.test(ua) ? "Android phone" : "Android tablet";
  if (/CrOS/.test(ua)) return "Chromebook";
  if (/Macintosh|Mac OS X/.test(ua)) return "Mac";
  if (/Windows/.test(ua)) return "Windows PC";
  if (/Linux/.test(ua)) return "Linux computer";
  return "Browser";
}

/** Whether a device name from `deviceName` is a phone or a tablet. */
export function handheld(name = "") {
  return /^(iPhone|iPad|Android)/.test(name);
}

/** What to say when a sign-in is refused. */
export function refusal(r) {
  if (r.status === 401) return "That user name and password don't match.";
  if (r.status === 429) {
    const s = Math.max(1, Math.ceil(Number(r.data?.retry_after) || 1));
    return `Too many tries. Wait ${s} second${s === 1 ? "" : "s"}, then try again.`;
  }
  if (r.status === 0) return "sesh can't be reached. Check your connection and try again.";
  if (r.status === 403) return null;
  return "That didn't work. Try again.";
}

/** Why a new password can't be used, or null. */
export function passwordProblem(p) {
  return [...String(p)].length < MIN_PASSWORD ? `Use at least ${MIN_PASSWORD} characters.` : null;
}

// ---------- the screens ----------

const device = () => deviceName(globalThis.navigator?.userAgent || "");
const passkeys = () => !!globalThis.PublicKeyCredential && !!globalThis.navigator?.credentials;

function say(el, words) {
  el.textContent = words || "";
  el.hidden = !words;
}

function busy(buttons, on) {
  for (const b of buttons) b.disabled = on;
}

/** A passkey refused or put away by the person: nothing to say. */
const cancelled = (e) => e?.name === "NotAllowedError" || e?.name === "AbortError";

/** Signs in with a passkey: true when signed in. */
export async function passkeySignin(err) {
  const begin = await post("/api/signin/passkey/begin");
  if (!begin.ok) { say(err, refusal(begin)); return false; }
  let c;
  try {
    c = await navigator.credentials.get({ publicKey: requestOptions(begin.data) });
  } catch (e) {
    say(err, cancelled(e) ? "" : "This device couldn't use a passkey. Try your password.");
    return false;
  }
  if (!c) return false;
  const r = await post("/api/signin/passkey/finish", { assertion: assertionJSON(c), device: device() });
  if (!r.ok) { say(err, r.status === 401 ? "That passkey isn't one sesh knows. Try your password." : refusal(r)); return false; }
  return true;
}

/** Binds the sign-in screen; `done` runs once the person is signed in. */
export function mountSignin(done) {
  const form = document.getElementById("signin-form");
  const err = document.getElementById("signin-err");
  const pk = document.getElementById("signin-passkey");
  const buttons = [pk, form.querySelector("button")];
  let wait = 0;
  if (!passkeys()) pk.hidden = true;
  pk.addEventListener("click", async () => {
    say(err, "");
    busy(buttons, true);
    try { if (await passkeySignin(err)) done(); } finally { busy(buttons, false); }
  });
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (Date.now() < wait) return;
    const user = form.user.value.trim();
    const password = form.password.value;
    if (!user || !password) { say(err, "Enter your user name and password."); return; }
    say(err, "");
    busy(buttons, true);
    try {
      const r = await post("/api/signin/password", { user, password, device: device() });
      if (r.ok) { form.password.value = ""; done(); return; }
      say(err, refusal(r));
      if (r.status === 429) wait = Date.now() + 1000 * (Number(r.data?.retry_after) || 1);
    } finally {
      busy(buttons, false);
    }
  });
}

/** Clears what was typed, for a sign-out. */
export function resetSignin() {
  const form = document.getElementById("signin-form");
  form.password.value = "";
  say(document.getElementById("signin-err"), "");
}

/**
 * The first sign-in at /first#<token>. `done` runs once signed in;
 * `show(name)` shows a screen.
 */
export async function startFirst(done, show) {
  const token = decodeURIComponent((location.hash || "").slice(1)).trim();
  history.replaceState(null, "", "/first");
  const open = document.getElementById("first-open");
  const ended = document.getElementById("first-ended");
  const end = () => { open.hidden = true; ended.hidden = false; show("first"); };
  if (!/^[A-Za-z0-9_-]{16,128}$/.test(token)) return end();
  const check = await post("/api/first/check", { token });
  if (check.status === 403) return;
  if (!check.ok || typeof check.data?.user !== "string") return end();
  const user = check.data.user;
  document.getElementById("first-title").textContent = `Welcome, ${user}`;
  const form = document.getElementById("first-form");
  form.user.value = user;
  const err = document.getElementById("first-err");
  const pk = document.getElementById("first-passkey");
  const buttons = [pk, form.querySelector("button")];
  const finish = (r) => {
    if (r.ok) { history.replaceState(null, "", "/"); done(); return; }
    if (r.status === 410) end();
    else say(err, r.status === 0 ? refusal(r) : "That didn't work. Try again.");
  };
  if (!passkeys()) pk.hidden = true;
  pk.addEventListener("click", async () => {
    say(err, "");
    busy(buttons, true);
    try {
      const begin = await post("/api/first/passkey/begin", { token });
      if (!begin.ok) return finish(begin);
      let c;
      try {
        c = await navigator.credentials.create({ publicKey: creationOptions(begin.data) });
      } catch (e) {
        say(err, cancelled(e) ? "" : "This device couldn't make a passkey. Set a password instead.");
        return;
      }
      if (c) finish(await post("/api/first/passkey/finish", { token, attestation: attestationJSON(c), device: device() }));
    } finally {
      busy(buttons, false);
    }
  });
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const password = form.password.value;
    const problem = passwordProblem(password);
    if (problem) { say(err, problem); return; }
    say(err, "");
    busy(buttons, true);
    try {
      finish(await post("/api/first/password", { token, password, device: device() }));
    } finally {
      busy(buttons, false);
    }
  });
  open.hidden = false;
  ended.hidden = true;
  show("first");
}
