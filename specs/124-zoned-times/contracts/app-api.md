# Contract: what the chat app's API adds (`/api`)

Spec 123's `contracts/app-api.md` holds; this adds to it. Every time in
a body is now RFC 9557 (`2026-12-27T14:11:00-05:00[America/New_York]`)
where spec 123 said RFC 3339 in UTC; the page shows each in the
browser's zone as before (spec 123 FR-034).

## 1. Every request

- The page sends `X-Sesh-Zone: <IANA name>` (from
  `Intl.DateTimeFormat().resolvedOptions().timeZone`) on every request
  but §2's sign-in routes.
- The gateway reads it after the checks of spec 123 §1. A name jiff's
  tz database knows, that differs from the owner's kept zone, becomes
  the owner's zone (`zone_from: page`), audited as the step
  `zone_set` with no name. An unknown or missing name changes nothing
  and is never an error.

## 2. Where the person is

| Route | Body | Answer |
|---|---|---|
| `GET /api/whereabouts` | — | `{zone, zone_given, location_on, location: {lat, lon, accuracy_m, town, taken} \| null}` |
| `POST /api/whereabouts` | `{lat, lon, accuracy}` | 204; 409 `{"error":"off"}` when location is off; 400 for a point off the globe or an accuracy below 0 |
| `DELETE /api/whereabouts/location` | — | 204; the location is cleared, the switch stays |
| `PUT /api/whereabouts/location_on` | `{on: bool}` | 204; `false` clears the location in the same step |

- The owner is the sign-in's; no route takes an owner.
- A point is never echoed into the audit log, the gateway's log, an
  effect or a notice; refusals are audited with no content.

## 3. Account (spec 123 §3)

`GET /api/me` adds `zone` and `zone_given`. The Account view shows the
zone sesh is using ("from this browser", "set by the operator", or
"none given yet; using UTC"), and, when on, the kept location's town,
its age and accuracy, with **Clear** and a **Use my location** switch.

## 4. The page

- On open, unless `location_on` is false: `navigator.geolocation.
  watchPosition(ok, err, {enableHighAccuracy: false, maximumAge:
  600000})`. `ok` posts when the point moved more than 100 m from the
  last post or ten minutes passed; nothing is posted while
  `document.hidden`. `err` with `PERMISSION_DENIED` stops the watch for
  the page's life and posts nothing.
- Turning the switch off stops the watch at once.
