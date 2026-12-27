// signin.js's pure parts: WebAuthn's bytes as base64url, devices, refusals.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fromB64url, toB64url, requestOptions, creationOptions, assertionJSON, deviceName, handheld, refusal, passwordProblem } from "../js/signin.js";

test("base64url both ways, at every length", () => {
  for (let n = 0; n < 40; n++) {
    const b = Uint8Array.from({ length: n }, (_, i) => (i * 37 + 251) & 255);
    const s = toB64url(b);
    assert.match(s, /^[A-Za-z0-9_-]*$/);
    assert.deepEqual(fromB64url(s), b);
    assert.equal(toB64url(b.buffer), s);
  }
});

test("options' challenge and credential ids become bytes", () => {
  const get = requestOptions({ publicKey: { challenge: "AQID", rpId: "sesh.example", allowCredentials: [{ type: "public-key", id: "BAU" }] } });
  assert.deepEqual(get.challenge, Uint8Array.of(1, 2, 3));
  assert.deepEqual(get.allowCredentials[0].id, Uint8Array.of(4, 5));
  assert.equal(get.rpId, "sesh.example");
  const make = creationOptions({ publicKey: { challenge: "AQID", user: { id: "Bg", name: "sam", displayName: "Sam" }, excludeCredentials: [] } });
  assert.deepEqual(make.user.id, Uint8Array.of(6));
  assert.equal(make.user.name, "sam");
});

test("an assertion is written back as base64url", () => {
  const j = assertionJSON({ id: "abc", type: "public-key", rawId: Uint8Array.of(1).buffer,
    response: { authenticatorData: Uint8Array.of(2).buffer, clientDataJSON: Uint8Array.of(3).buffer, signature: Uint8Array.of(4).buffer, userHandle: null },
    getClientExtensionResults: () => ({}) });
  assert.deepEqual(j, { id: "abc", rawId: "AQ", type: "public-key", response: { authenticatorData: "Ag", clientDataJSON: "Aw", signature: "BA", userHandle: null }, extensions: {} });
});

test("a device is named from its browser", () => {
  assert.equal(deviceName("Mozilla/5.0 (iPhone; CPU iPhone OS 18_2 like Mac OS X)"), "iPhone");
  assert.equal(deviceName("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)"), "Mac");
  assert.equal(deviceName("Mozilla/5.0 (Linux; Android 15; Pixel 9) Mobile"), "Android phone");
  assert.equal(deviceName("Mozilla/5.0 (Windows NT 10.0; Win64; x64)"), "Windows PC");
  assert.equal(deviceName(""), "Browser");
});

test("a refused sign-in never says which part was wrong", () => {
  assert.equal(refusal({ status: 401, data: { error: "signin" } }), "That user name and password don't match.");
  assert.equal(refusal({ status: 429, data: { retry_after: 8 } }), "Too many tries. Wait 8 seconds, then try again.");
  assert.equal(refusal({ status: 429, data: { retry_after: 1 } }), "Too many tries. Wait 1 second, then try again.");
});

test("a new password has at least 12 characters", () => {
  assert.equal(passwordProblem("short"), "Use at least 12 characters.");
  assert.equal(passwordProblem("twelve chars"), null);
});

test("a phone or a tablet is drawn as one, a computer as a screen", () => {
  for (const n of ["iPhone", "iPad", "Android phone", "Android tablet"]) assert.equal(handheld(n), true, n);
  for (const n of ["Mac", "Windows PC", "Linux computer", "Chromebook", "Browser", "", undefined]) assert.equal(handheld(n), false, String(n));
});
