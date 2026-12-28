// whereabouts.js decides when a point is sent and stops on a refusal
// (specs/124 T044, contracts/app-api.md §4).
import { test } from "node:test";
import assert from "node:assert/strict";
import { metres, shouldSend, onError, stateOf, start, stop, browserRefused, MOVED_M, AGAIN_MS } from "../js/whereabouts.js";
import { useFetch, useZone } from "../js/api.js";

const at = (lat, lon, ms) => ({ lat, lon, at: ms });

test("a point is sent first, after 100 m, or after ten minutes, never while hidden", () => {
  const a = at(38.8462, -77.3064, 0);
  assert.equal(shouldSend(null, a, 0, false), true);
  assert.equal(shouldSend(null, a, 0, true), false, "hidden");
  const near = at(38.8466, -77.3064, 1000); // ~44 m
  assert.ok(metres(a, near) < MOVED_M);
  assert.equal(shouldSend(a, near, 1000, false), false);
  const far = at(38.848, -77.3064, 1000); // ~200 m
  assert.equal(shouldSend(a, far, 1000, false), true);
  assert.equal(shouldSend(a, near, AGAIN_MS, false), true, "ten minutes on");
  assert.equal(shouldSend(a, far, 1000, true), false, "hidden");
});

test("the browser's refusal stops the watch; other errors keep it", () => {
  assert.equal(onError({ code: 1 }), "stop");
  assert.equal(onError({ code: 2 }), "keep");
  assert.equal(onError({ code: 3 }), "keep");
});

test("Account's four states", () => {
  assert.equal(stateOf({ location_on: false }), "off");
  assert.equal(stateOf({ location_on: true, location: null }), "none");
  assert.equal(stateOf({ location_on: true, location: { town: "Fairfax" } }), "kept");
  assert.equal(stateOf({ location_on: true }, true), "refused");
});

test("a watch posts the point, and a refusal clears it for good", async () => {
  const posted = [];
  useZone(() => "");
  useFetch(async (url, init) => { posted.push([url, init.method, init.body]); return new Response(null, { status: 204 }); });
  let ok, err;
  let cleared = 0;
  const geo = { watchPosition: (o, e) => { ok = o; err = e; return 7; }, clearWatch: (id) => { cleared += id; } };
  start({ location_on: false }, geo, { hidden: false });
  assert.equal(ok, undefined, "off: no watch");
  start({ location_on: true }, geo, { hidden: false });
  await ok({ coords: { latitude: 38.85, longitude: -77.31, accuracy: 30 } });
  assert.deepEqual(posted[0].slice(0, 2), ["/api/whereabouts", "POST"]);
  assert.deepEqual(JSON.parse(posted[0][2]), { lat: 38.85, lon: -77.31, accuracy: 30 });
  err({ code: 1 });
  assert.equal(cleared, 7);
  assert.equal(browserRefused(), true);
  start({ location_on: true }, geo, { hidden: false });
  stop(geo);
});
