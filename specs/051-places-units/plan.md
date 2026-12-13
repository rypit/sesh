# Implementation Plan: Places nearby in kilometres or miles

**Branch**: `places-imperial-units` | **Date**: 2026-12-12 | **Spec**: [spec.md](spec.md) | **ADR**: none (spec, Assumptions)

## Summary

One feature, its fake and the words that describe it, test-first:

1. **The seam** (`crates/sesh-gateway/src/features/places/client.rs`):
   `nearby` takes the units and gives each place its distance from
   home; `distance_km` is one pure function.
2. **The action** (`features/places/mod.rs`): the `units` argument, a
   closed choice of the feature's own; `radius` in place of
   `radius_km`; the `units` setting; the tool's words.
3. **The fake** (`crates/sesh-stub-llm/src/fakes/places.rs`): a search
   by kind answers a place a known distance from the stub's home.

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned)

**Primary Dependencies**: none new

**Storage**: none; the feature keeps nothing

**Testing**: the feature tier (`features/places/tests.rs`: through the kernel on a real Postgres, Nominatim faked at the seam); the fake's unit test; the conformance walk and `the_whole_tool_list_fits_a_turn`, untouched; `household_stack` and `eval_stack` in CI (the stub's search by name through the changed seam and fake)

**Constraints**: the tool list within `MAX_TOOL_LIST_BYTES`; no coordinate or distance in the audit log; nothing in the core changes

## Decisions

- **D1 The feature's own `Units`**, in `mod.rs`:
  `#[serde(rename_all = "lowercase")] enum Units { Metric, Imperial }`,
  `Deserialize + JsonSchema`, as `google_mail`'s `In` is. Not
  `sesh_core::Units` (the users file's type, with no schema), and not
  shared with `weather`: a feature names no other feature. The two
  are held together by their specs and by each one's test of the two
  words.
- **D2 The setting is `units`**, a number named as the argument is: `default: 0.0, min: 0.0, max:
  1.0`; imperial when `cx.settings.get("units") == 1.0`, exactly as
  specs/050 D2. `Setting` is a number and stays one.
- **D3 The radius** is converted once, in the handler: `radius *
  units.km()` (1 or 1.609344), or 2 km when left out. `nearby_request`
  still takes kilometres and is unchanged, so a metric request is
  byte for byte today's.
- **D4 The distance**: `client::distance_km(a, b)`, the haversine
  formula over a sphere of 6371.0088 km. `places(body, max, from)`
  takes `from: Option<((f64, f64), Units)>`: `None` for `geocode`
  (today's three fields), the home and the units for `nearby`, which
  adds one field named by `Units::distance()` (`distance_km` or
  `distance_mi`), rounded to two decimals, null without coordinates.
- **D5 The result** of `nearby`: `[{name, latitude, longitude,
  distance_km | distance_mi}]`, in the service's order.
- **D6 The words.** `about`: "Places of one kind near home, e.g.
  cafe, pharmacy, supermarket (up to 10): name, coordinates and
  distance_km or distance_mi from home." `radius`: "How far from
  home, in km or miles by `units` (2 km if left out)." `units`: "The
  household's if left out." (the words specs/050 gives the same
  argument). The choices are listed by the schema.
- **D7 The fake**: a search by kind (`amenity`) answers a place at
  59.916, 10.762, which is 0.94 km (0.59 miles) from the stub's home
  (`compose::STUB_HOME`, 59.91, 10.75). A search by name answers as
  before.

## Constitution Check

| Principle | |
| --- | --- |
| I, III | Unchanged: no secret, no new trusted input; a distance is the gateway's own number from two pairs of coordinates. |
| II | Complies. The same one way out (`cx.outside`, Nominatim), asked nothing new; the default is the operator's, declared as a setting. |
| IV | Complies. `units` is not a scope: it reaches nobody's data (spec, Assumptions). The owner is derived as before, and the home is the operator's, never an argument. |
| V | Unchanged: a read. |
| VI | Complies. The feature reads no memory and nothing an agent wrote; the preference arrives only as a checked argument of two values. |
| VII | Unchanged: the map service is already a named exception, and is sent nothing more. |
| VIII | Complies. No dependency, no new module; Nominatim is still reached by `client.rs` alone; nothing is built in the core. |
| IX | Unchanged. |
| X | Each requirement has a feature test seen failing first; the audit check is kept and extended to coordinates and distances. |

## Project Structure

```text
specs/051-places-units/         spec.md, plan.md, tasks.md, checklists/
crates/sesh-gateway/src/features/places/   mod.rs, client.rs, tests.rs
crates/sesh-stub-llm/src/fakes/places.rs
specs/037-features-and-core/ledger/checks.md  (the new tests' line)
```

## Complexity Tracking

None.
