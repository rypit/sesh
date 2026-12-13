---
description: "Task list for spec 051: places nearby in kilometres or miles"
---

# Tasks: Places nearby in kilometres or miles

**Input**: `specs/051-places-units/` (spec, plan)

**Tests**: test-first (the constitution). `places/` is `crates/sesh-gateway/src/features/places/`. Run one `cargo test` process at a time.

## Phase 1: The agent asks in the person's units (US1)

- [x] T001 [US1] `places/tests.rs`, failing: nearby with `radius: 1, units: "imperial"` asks the box 1.609 km around home and returns each place with `distance_mi` and no `distance_km`; with `units: "metric"`, or none, the box is the radius in kilometres and each place has `distance_km` and no `distance_mi`; no radius is the 2 km box in either; `units: "nautical"` and `radius_km` are a 400 and nothing is sent; `geocode`'s places have no distance (FR-001 to FR-003, FR-005, FR-006).
- [x] T002 [US1] `places/tests.rs`, failing: `distance_km`'s unit test (a known pair, the same point, a place without coordinates is null); `places` takes where from and the units (FR-005).
- [x] T003 [US1] `places/client.rs`: `distance_km`, `places(body, max, from)`, `nearby` takes the units (plan D3 to D5). `places/mod.rs`: `Units`, the `units` and `radius` arguments, the tool's words (plan D1, D6). T001 and T002 pass.

## Phase 2: The operator's default (US2)

- [x] T004 [US2] `places/tests.rs`, failing: with `[features.places] imperial = 1` a search with no `units` reads its radius as miles and returns `distance_mi`, and one with `units: "metric"` returns `distance_km`; with `imperial = 0.5` it is metric; `check_settings` refuses `imperial = 2` and a word (FR-004). No coordinate and no distance is in the audit log after these calls (FR-010).
- [x] T005 [US2] `places/mod.rs`: the `imperial` setting and its reading (plan D2). T004 passes.

## Phase 3: The fake

- [x] T006 `crates/sesh-stub-llm/src/fakes/places.rs`, its test failing first: a search by kind answers a place at 59.916, 10.762; a search by name answers as before; the café's name still carries its instruction (FR-009).

## Phase 4: The words and the gate

- [x] T007 `specs/037-features-and-core/ledger/checks.md`: the new tests beside L-OTH-019. `README.md`, `AGENTS.md` and `docs/architecture/solutions-architecture.md` name no unit for places and stay.
- [x] T008 The tool list: `the_whole_tool_list_fits_a_turn` passes and the growth is within SC-004; the conformance walk passes untouched (FR-008, FR-010).
- [x] T009 `make check`. On the Mac this was written on, all of it but two: `cargo deny` is not installed there (no dependency changes; CI runs it), and `secrets::tests::one_rotation_at_a_time_and_a_stale_lock_is_taken_over` fails there with or without this change (`alive` reads `/proc`, which macOS has none of); CI, on Linux, runs both.
- [ ] T010 CI: `household_stack` and `eval_stack` (the stub's search through the changed seam and fake). Not run locally: a live install runs on the machine this was written on.
- [ ] T011 The person decides the follow-ups in the spec's Assumptions (the owner's own `units` as the default of `places` and `weather`; a setting that is a word).
