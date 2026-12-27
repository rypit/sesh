// times.js writes the gateway's UTC moments in the browser's zone and
// clock style (research R12).
import { test } from "node:test";
import assert from "node:assert/strict";
import { moment, resolveZone, settings, clock, dayName, group, shortDate, usedWhen, dragOffset } from "../js/times.js";

const sp = (s) => s.replace(/[\u202f\u00a0]/g, " ");
const AT = "2026-12-27T19:05:00Z";
const NY = { zone: "America/New_York" };
const LIS = { zone: "Europe/Lisbon" };
const US = { locale: "en-US" };
const GB = { locale: "en-GB" };

test("one moment in two zones and two clock styles", () => {
  assert.equal(sp(clock(AT, { ...NY, ...US })), "2:05 PM");
  assert.equal(sp(clock(AT, { ...NY, ...GB })), "14:05");
  assert.equal(sp(clock(AT, { ...LIS, ...US })), "7:05 PM");
  assert.equal(sp(clock(AT, { ...LIS, ...GB })), "19:05");
});

test("a browser that gives no zone, or a zone no one knows, means UTC", () => {
  assert.deepEqual(resolveZone(undefined), { zone: "UTC", given: false });
  assert.deepEqual(resolveZone(""), { zone: "UTC", given: false });
  assert.deepEqual(resolveZone("Nope/Zone"), { zone: "UTC", given: false });
  assert.deepEqual(resolveZone("Europe/Lisbon"), { zone: "Europe/Lisbon", given: true });
  const s = settings({ zone: undefined, locale: "en-GB" });
  assert.equal(s.zone, "UTC");
  assert.equal(s.given, false);
  assert.equal(clock(AT), "19:05");
  settings({ zone: "America/New_York", locale: "en-GB" });
  assert.equal(clock(AT), "14:05");
});

test("days are counted in the zone, not in UTC", () => {
  const now = "2026-12-27T12:00:00Z";
  const late = "2026-12-27T03:00:00Z";
  assert.equal(dayName(late, now, { ...NY, ...US }), "Yesterday");
  assert.equal(dayName(late, now, { ...LIS, ...US }), "Today");
  assert.equal(dayName("2026-12-22T15:00:00Z", now, { ...LIS, ...US }), "Tue, Dec 22");
  assert.equal(dayName("2025-12-22T15:00:00Z", now, { ...LIS, ...US }), "Dec 22, 2025");
});

test("the chat list groups by day, then by month", () => {
  const now = "2026-12-27T12:00:00Z";
  const o = { ...LIS, ...US };
  assert.equal(group("2026-12-27T08:00:00Z", now, o), "Today");
  assert.equal(group("2026-12-26T08:00:00Z", now, o), "Yesterday");
  assert.equal(group("2026-12-03T08:00:00Z", now, o), "December");
  assert.equal(group("2026-11-03T08:00:00Z", now, o), "November");
  assert.equal(group("2025-11-03T08:00:00Z", now, o), "November 2025");
  assert.equal(group("2027-01-01T00:30:00Z", "2027-01-01T12:00:00Z", { ...NY, ...US }), "Yesterday");
});

test("dates in Account", () => {
  const o = { ...LIS, ...US };
  assert.equal(shortDate("2026-12-27T08:00:00Z", o), "Dec 27");
  assert.equal(usedWhen("2026-12-27T08:00:00Z", "2026-12-27T12:00:00Z", o), "today");
  assert.equal(usedWhen("2026-12-26T08:00:00Z", "2026-12-27T12:00:00Z", o), "yesterday");
  assert.equal(usedWhen("2026-12-20T08:00:00Z", "2026-12-27T12:00:00Z", o), "Dec 20");
});

test("a time that isn't one is written as nothing", () => {
  assert.equal(clock("not a time", LIS), "");
  assert.equal(clock(undefined, LIS), "");
  assert.equal(dayName("", "2026-12-27T12:00:00Z", LIS), "");
});

test("a drag shows the times up to 64 pixels, leftward only", () => {
  assert.equal(dragOffset(-10), 0);
  assert.equal(dragOffset(0), 0);
  assert.equal(dragOffset(30), 30);
  assert.equal(dragOffset(200), 64);
  assert.equal(dragOffset(NaN), 0);
});

test("an RFC 9557 time reads as its moment, its zone named only", () => {
  // specs/124: the gateway sends the offset and the zone it was made in.
  const z = moment("2026-12-27T14:05:00-05:00[America/New_York]");
  assert.equal(z.toISOString(), "2026-12-27T19:05:00.000Z");
  assert.equal(sp(clock("2026-12-27T14:05:00-05:00[America/New_York]", { ...LIS, ...GB })), "19:05");
  assert.equal(moment("2026-12-27T14:05:00-05:00[Bad"), null);
});
