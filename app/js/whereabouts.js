// whereabouts.js: where the person is, kept by sesh as their last known
// location while they allow it (specs/124 user story 7,
// contracts/app-api.md §2 and §4). The browser asks them once; sesh keeps
// one point, no history. Turning it off in Account stops the watch and
// clears the point.

import { del, post, put } from "./api.js";

/** Metres moved before a new point is sent. */
export const MOVED_M = 100;
/** Milliseconds before the same point is sent again. */
export const AGAIN_MS = 10 * 60 * 1000;

/** The distance between two points, in metres (haversine). */
export function metres(a, b) {
  const r = 6371000;
  const rad = (x) => (x * Math.PI) / 180;
  const dLat = rad(b.lat - a.lat);
  const dLon = rad(b.lon - a.lon);
  const h = Math.sin(dLat / 2) ** 2 + Math.cos(rad(a.lat)) * Math.cos(rad(b.lat)) * Math.sin(dLon / 2) ** 2;
  return 2 * r * Math.asin(Math.min(1, Math.sqrt(h)));
}

/**
 * Whether a point is sent: never while the page is hidden; the first one;
 * one that moved more than MOVED_M from the last sent; or after AGAIN_MS.
 */
export function shouldSend(last, point, now, hidden) {
  if (hidden) return false;
  if (!last) return true;
  return metres(last, point) > MOVED_M || now - last.at >= AGAIN_MS;
}

/** What a geolocation error means for the watch: stop for good, or keep it. */
export function onError(err) {
  return err?.code === 1 ? "stop" : "keep";
}

/** The location's state as Account says it (FR-032). */
export function stateOf(w, refused) {
  if (!w || w.location_on === false) return "off";
  if (refused) return "refused";
  return w.location ? "kept" : "none";
}

let watch = null;
let last = null;
let refused = false;

/** Whether the browser refused this page its location. */
export const browserRefused = () => refused;

/** Starts watching where the person is, unless off or refused. */
export function start(w, geo = globalThis.navigator?.geolocation, doc = globalThis.document) {
  if (watch !== null || refused || !geo || w?.location_on === false) return;
  watch = geo.watchPosition(
    async (p) => {
      const point = { lat: p.coords.latitude, lon: p.coords.longitude, at: Date.now() };
      if (!shouldSend(last, point, point.at, !!doc?.hidden)) return;
      last = point;
      await post("/api/whereabouts", { lat: point.lat, lon: point.lon, accuracy: p.coords.accuracy ?? 0 });
    },
    (err) => {
      if (onError(err) === "stop") {
        refused = true;
        stop(geo);
      }
    },
    { enableHighAccuracy: false, maximumAge: 600000 },
  );
}

/** Stops the watch at once. */
export function stop(geo = globalThis.navigator?.geolocation) {
  if (watch !== null && geo) geo.clearWatch(watch);
  watch = null;
}

/** Turns location on or off; off stops the watch and clears the point. */
export async function turn(on) {
  if (!on) stop();
  last = null;
  return put("/api/whereabouts/location_on", { on });
}

/** Clears the kept point; the switch stays on. */
export async function clear() {
  last = null;
  return del("/api/whereabouts/location");
}
