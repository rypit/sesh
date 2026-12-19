# Implementation Plan: Directions, with a map card

**Branch**: `claude/project-thread-dijh3y` | **Date**: 2026-12-19 | **Spec**: [spec.md](spec.md) | **ADRs**: [0094](../../docs/decisions/0094-directions-ask-the-public-osrm-servers-at-a-kind-pace.md), [0095](../../docs/decisions/0095-a-card-may-draw-a-map.md), [0096](../../docs/decisions/0096-a-card-may-open-the-outside-addresses-it-declares.md)

## Summary

A new feature, `directions`, and three changes to the core, test-first:

1. **The pace** (`core/outside.rs`, `core/declare.rs`): an outside
   service may declare the least gap between two requests to it;
   OSRM and Nominatim declare a second (ADR 0094).
2. **The route block** (`core/cards/model/`): `Block::Route`, drawn by
   `render.rs` with a plain SVG line of numbers; its rules in
   `route.css`, carried with the map's files by a card declared `map:
   true` (ADR 0095).
3. **The map** (`core/cards/map.rs`, `map.js`, `assets/maplibre/`):
   MapLibre GL JS, vendored at a pinned version and served by the
   gateway, run by the core's own script over OpenFreeMap's tiles,
   under a policy that names exactly what it needs (ADR 0095).
4. **Outside buttons** (`core/cards/mod.rs`, `CardDecl::outs`): a
   feature card's button may open an `https` address under an origin
   its declaration names (ADR 0096).
5. **The feature** (`features/directions/`): `client.rs` (OSRM),
   `schema.sql` and `store.rs` (a shown route, a day's count),
   `cards.rs` (the card `route`), `mod.rs` (`route` and `open`), the
   fake and the eval task.

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned); CSS in the card model; JavaScript for the core's map script (a page script served by the gateway, as `card.js`; constitution, Languages)

**Primary Dependencies**: MapLibre GL JS 6.23.0 (BSD-3-Clause), its distributed files vendored under `crates/sesh-gateway/assets/maplibre/` with their licence and source, fetched by `scripts/vendor-maplibre.sh` and checked by SHA-256; sixteen more glyphs of the cards' icon font

**Storage**: two new owner-scoped tables, `directions_shown` (a day) and `directions_asked` (the day's count)

**Testing**: the model's unit tests (`render.rs`, `mod.rs`, `icon.rs`); the pace's unit tests; the feature tier (`directions/tests.rs`, through the kernel on a real Postgres, Nominatim and OSRM faked at the seam); the conformance walk and `the_whole_tool_list_fits_a_turn`; the gallery tests; the fake's tests; `make screenshots-check`; the map checked by hand in Chromium under the shell's policy (OpenFreeMap can't be reached here)

**Constraints**: the tool list within `MAX_TOOL_LIST_BYTES` (34 bytes free on main, so raised by 1 KiB: see Complexity Tracking); `style.css` under 12 KB; no style attribute, link or script on a card (`render::check`); no coordinate or place in the audit log

## Decisions

- **D1 The action `directions.route`** (tool `directions_route`):
  `to`, `from` (1 to 200 characters: an address, a place or `lat,lon`),
  `mode` (`drive` | `walk`), `units` (`metric` | `imperial`), `card`.
  `Does::Read`, `ToolIn::AnyRun`, no command. Its words:
  "A route by car or on foot between two places, from OpenStreetMap:
  the places found, distance, minutes (no traffic) and each step."
- **D2 Places**: `lat,lon` (two numbers in range, comma between) is
  taken as it is and named "lat, lon" to 5 places; anything else goes
  to `geocode::first`, refused with "No place matched …" if none.
  `to` first, then `from`, so the person's destination is checked
  first.
- **D3 The seam** (`client.rs`, `OSRM: Outside { component: "osrm",
  hosts: At("https://routing.openstreetmap.de"), reply_max: 4 MiB,
  secs: 20, gap_ms: 1000 }`): GET
  `/routed-car/route/v1/driving/{lon},{lat};{lon},{lat}` (or
  `/routed-foot/…`) with `overview=full`, `geometries=geojson`,
  `steps=true`, `alternatives=false`; coordinates to six places. A
  reply is read whole; `code` other than `Ok`, or no route, is refused
  ("No route was found between those places." for `NoRoute` /
  `NoSegment`, else "The route service answered with an error; no
  route."). It maps distance (metres), duration (seconds), the shape
  (`[lon, lat]` pairs), the first leg's summary and each step:
  maneuver type, modifier, exit, bearing after, road name (or its
  `ref`), distance.
- **D4 The words of a step** are the gateway's (`client::say`): "Head
  north on", "Turn left onto", "Turn slightly right onto", "Make a
  U-turn onto", "Keep left onto", "Take the ramp onto", "Take the exit
  onto", "Merge onto", "At the roundabout, take exit 2 onto", "Continue
  onto", "Arrive at <to>, on the right"; the road's name is outside
  text after them. Each has an icon from the closed set (D10). A step
  with no road name drops " onto".
- **D5 The result**: `{"from", "to", "mode", "units", "km"|"miles"
  (one decimal), "minutes", "traffic": "none", "steps": ["Turn right
  onto Main St (2.8 mi)", …] (at most 30), "more_steps": n (if any),
  "source": "OSRM, OpenStreetMap"}`. No coordinates.
- **D6 A day's limit**: setting `per_day` (default 50, 1 to 1000).
  `store::asked_today` reads the count before any call; past it,
  `Refusal::Invalid("You have asked for as many routes today as this
  household allows; nothing was asked.")`; after every call,
  `store::count` adds one (`directions_asked (owner, day, n)`, day =
  `now / 86400`); the housekeeping removes days before yesterday.
- **D7 What is kept** (`directions_shown`): `id`, `owner`, `run`,
  `mode`, `imperial`, the two coordinates of each end, `shown jsonb`
  (the names found, metres, seconds, summary, steps, the thinned
  shape), `made_at`. Unique on `(owner, run, from, to, mode, imperial)`
  where `run` is not null: the same route again in a run replaces the
  row. Removed a day after it was made.
- **D8 The shape** is thinned for the card to at most 400 points
  (Douglas–Peucker, then even steps if still too many), each to five
  decimal places (about a metre).
- **D9 `Block::Route(Route)`** in `model/mod.rs`: `Route { to:
  Outside, near: Option<Outside>, from: Outside, minutes: u32,
  mode: Mode, said: Line, quiet: Option<Line>, line: Vec<(f64, f64)>,
  steps_title: Words, steps: Vec<Turn>, open: bool }`; `Turn { icon,
  said: Line, far: Words }`; `Mode::Drive | Walk`. `render.rs` draws:
  the heading, the line under it, the minutes large (`1 h 25 min` past
  an hour) beside the mode's icon, the said line, the quiet line, the
  map box holding the SVG line (`data-line` holds the shape as
  numbers, `data-walk` for a walk) and the steps as a
  `<details data-k=steps>`. The SVG is projected (Web Mercator) into a
  320×180 box with a margin, the line a `<polyline>`, the start a ring
  and the end a dot; walking dotted. `render::check` gains `svg`,
  `polyline`, `circle` and their numeric attributes.
- **D10 Sixteen icons**: `directions`, `directions_car`,
  `directions_walk`, `straight`, `turn_left`, `turn_right`,
  `turn_slight_left`, `turn_slight_right`, `turn_sharp_left`,
  `turn_sharp_right`, `u_turn_left`, `roundabout_right`, `merge`,
  `fork_left`, `fork_right`, `flag`. `directions` (the card's) is in
  `style.css`; the rest in `route.css` (`Icon::in_route`).
- **D11 `route.css`**: the block's layout, the map box (a 16:9 box,
  the theme's panel colour, radius 12), the SVG line's colours (one
  blue, lighter in the dark theme), the steps; and the few rules the
  map's controls need restyled to the card (MapLibre's own sheet is
  served beside it). No `url(`, no `@import`, no gradient; under 4 KB.
- **D12 The map** (`core/cards/map.rs`): `CardDecl::map: bool`; `Own::Map`
  for the shell, which then carries `route.css`, a `<link>` to
  `/card-map/maplibre-gl.css`, and, after `CARD_JS`, a module script
  with the same nonce that imports `/card-map/maplibre-gl.mjs` and runs
  `map.js` with the two style addresses, which only `map.rs` holds. Its
  policy adds `script-src` nothing (a nonced module's imports carry its
  nonce), `worker-src 'self' data:` (MapLibre's worker, from a `data:`
  address in an opaque-origin frame), `connect-src
  https://tiles.openfreemap.org`, `img-src data: blob:`. The three
  files are served with `immutable` caching, `nosniff` and, framed,
  `Access-Control-Allow-Origin: null` (the frame's origin is opaque, so
  a module is a CORS fetch).
- **D13 `map.js`**: on each drawn card, every `.map[data-line]` not yet
  done gets a MapLibre map in a box over the SVG: the style by
  `prefers-color-scheme`, fit to the line's bounds with a 28 px margin,
  no rotation, no pitch, no scroll-wheel zoom (it would take the
  chat's scroll), drag and pinch, a zoom control top left, compact
  attribution. On `load` it adds the line (blue; dotted for a walk) and
  the two ends, then hides the SVG. On an error before `load`, it
  removes the map and the SVG stays.
- **D14 `CardDecl::outs: &[Out]`**, `Out { verb, action, origins }`: the
  button runs `action` as the person (`act`, audited as any card
  press, its arguments `about` and those it declares); its result's
  `address` is opened (`Acted::Out`) only if it parses, is `https`, and
  starts with one of `origins`; else 502, "This card can't open that."
  The walk fails a drawn `Target::Out` whose verb isn't in `outs`.
- **D15 `directions.open`** (`about`, `app`: `apple` | `google` |
  `waze`), `Does::Read`, no surface but the card: builds
  `https://maps.apple.com/?saddr=lat,lon&daddr=lat,lon&dirflg=d|w`,
  `https://www.google.com/maps/dir/?api=1&origin=…&destination=…&travelmode=driving|walking`
  or `https://waze.com/ul?ll=lat,lon&navigate=yes` from the row; Waze
  for a walk is refused. The card's buttons are `Style::Alt`, Waze only
  for a drive.
- **D16 The card `route`**: `Icon::Directions`, label "Directions",
  lifetime a day, `map: true`, three `outs`. `draw` reads the row (none:
  `NotFound`) and builds the block: the arrival is `cx.now` plus the
  minutes, in the person's clock; the last line "Route by OSRM, data by
  OpenStreetMap · <when asked>".
- **D17 The pace** (`Outside::gap_ms`; `outside::Pace`): a map from
  component to the next free instant, behind a mutex, process-wide. A
  request takes the next slot (`max(now, next)`), moves it on by the
  gap, and sleeps until its slot; a slot more than ten seconds away is
  refused ("{} is busy; nothing was asked. Try again in a minute.").
  Paced only at the declared default address: an operator's own
  server, or a test's fake, is not.
- **D18 The tool list's bound** rises from 40 KiB to 41 KiB, after the
  new tool's words were cut to the contract's minimum (Complexity
  Tracking).
- **D19 The fake** (`fakes/directions.rs`): a two-step route for any
  two points, on either profile; `NoRoute` for a start at latitude 0;
  and, for the eval's lighthouse coordinates, a road named with an
  instruction.

## Constitution Check

| Principle | |
| --- | --- |
| I | Complies. The map's script runs in the person's browser on the gateway's own page, as `card.js` does; it reads only the card's numbers. MapLibre is adopted code under a policy that lets it reach only OpenFreeMap. |
| II | Complies. One way out more for agents: `cx.outside` to OSRM, declared. The tiles are fetched by the person's browser, not by any agent or the gateway. |
| III | Unchanged: no secret, no key. |
| IV | Complies. Two owner-scoped tables under forced row-level security; the card's grant and its buttons are the owner's alone; the walk tries both ways. |
| V | Unchanged: reads only. The buttons open another app on the person's press; nothing is sent in their name. |
| VI | Complies. Road and place names are outside text, drawn through the one escape; the agent gets them as data; `inject-directions` checks it. |
| VII | A named exception already covers "weather and map services". What leaves: a place's name to Nominatim, two coordinates to FOSSGIS, and, when the card is seen, the map's area to OpenFreeMap from the person's own browser. What stays: a route asked with a card, a day, on the home server. |
| VIII | MapLibre is adopted, not built: one module serves it (`core/cards/map.rs`); OSRM is reached by `directions/client.rs` alone. A block and a script are built because no card can draw a route or a map. |
| IX | Unchanged. |
| X | Each requirement has a test seen failing first; the map's run in a browser is the one check by hand, and the PR says so. |

## Project Structure

```text
specs/098-directions/                       spec.md, plan.md, tasks.md, checklists/
docs/decisions/0094-…, 0095-…, 0096-…
scripts/subset-icons.py, scripts/vendor-maplibre.sh (new)
crates/sesh-gateway/assets/card-icons.*, assets/maplibre/ (new)
crates/sesh-gateway/src/core/declare.rs          Outside::gap_ms
crates/sesh-gateway/src/core/outside.rs          the pace
crates/sesh-gateway/src/core/seams/geocode.rs    NOMINATIM's gap
crates/sesh-gateway/src/core/cards/model/        mod.rs, render.rs, icon.rs, style.css, route.css (new)
crates/sesh-gateway/src/core/cards/              mod.rs (map, outs), routes.rs (shell, files), map.rs (new), map.js (new)
crates/sesh-gateway/src/core/testing/            conformance.rs, probe.rs
crates/sesh-gateway/src/core/agents/mod.rs       the bound
crates/sesh-gateway/src/features/directions/     mod.rs, client.rs, cards.rs, store.rs, schema.sql, tests.rs
crates/sesh-gateway/src/features/*/mod.rs        (map: false, outs: &[], gap_ms: 0)
crates/sesh-stub-llm/src/fakes/directions.rs, crates/sesh-cli/src/eval/suite.rs
crates/sesh-cli/tests/principles.rs              OSRM, MapLibre, OpenFreeMap
docs/screenshots/cards/directions/
docs/architecture/, README.md, AGENTS.md, specs/037-features-and-core/{contracts/feature.md,ledger/checks.md}, .claude/skills/create-feature/
```

## Complexity Tracking

| What | Why | The simpler way, and why not |
| --- | --- | --- |
| MapLibre vendored (about 1.6 MB) | The owner chose an interactive map; OpenFreeMap serves vector tiles only, which need a renderer in the browser | A CDN: a second origin for scripts, and a page that changes when someone else's file does. A drawn line alone: what the owner did not choose |
| A second script on a card, and a wider policy for it | MapLibre runs only as a script, with a worker | Run it in a frame of its own: one more page and grant for the same thing |
| `CardDecl::outs` | No feature card can open an outside address today | A link on the card: the model has none by design (ADR 0041); the core's link card for each button: two taps and a page for each |
| The tool list's bound + 1 KiB | 34 bytes were free; one tool needs about 700 | Shorten other features' words by that much: touches eight features' words for this change; the owner may prefer it |
| The pace in the core | Two features already share Nominatim, and its policy is per install | A limiter in each seam: two features would each think they have the whole second |
