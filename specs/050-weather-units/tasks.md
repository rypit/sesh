---
description: "Task list for spec 050: a forecast in metric or imperial units"
---

# Tasks: A forecast in metric or imperial units

**Input**: `specs/050-weather-units/` (spec, plan)

**Tests**: test-first (the constitution). `weather/` is `crates/sesh-gateway/src/features/weather/`. Run one `cargo test` process at a time.

## Phase 1: The agent asks for the person's units (US1)

- [x] T001 [US1] `weather/tests.rs`, failing: the test's Open-Meteo answers in the units it is asked for and names them in `daily_units`. A forecast with `units: "imperial"` asks `temperature_unit=fahrenheit` and `precipitation_unit=inch` and returns `units: "imperial"` with `max_f`, `min_f`, `precipitation_in` and no metric name; with `units: "metric"`, or none, the request holds neither parameter and the result says `units: "metric"` with today's names; `units: "kelvin"` is a 400 and nothing is sent (FR-001, FR-003, FR-004).
- [x] T002 [US1] `weather/tests.rs`, failing: a reply in other units than asked, and one that names none, is a 502 with the fixed words and no number (FR-005). `request` and `days_of`'s unit test takes the units.
- [x] T003 [US1] `weather/client.rs`: `request`, `days_of` and `forecast` take the units; the reply's `daily_units` are checked (plan D3 to D5). `weather/mod.rs`: `Units`, the `units` argument, the tool's words (plan D1, D6). T001 and T002 pass.

## Phase 2: The operator's default (US2)

- [x] T004 [US2] `weather/tests.rs`, failing: with `[features.weather] units = 1` a forecast with no `units` is imperial and one with `units: "metric"` is metric; with `units = 0.5` it is metric; `check_settings` refuses `units = 2` (FR-002). No coordinate is in the audit log after these calls (FR-009).
- [x] T005 [US2] `weather/mod.rs`: the `units` setting and its reading (plan D2). T004 passes.

## Phase 3: The fake

- [x] T006 `crates/sesh-stub-llm/src/fakes/weather.rs`, its test failing first: asked for Fahrenheit and inches, the plain forecast's 13.7 °C is 56.7 °F and its 3.2 mm is 0.126 inch, and `daily_units` names what was sent; asked for nothing, the numbers are as before with `°C` and `mm` named; the lighthouse's date still carries its instruction (FR-008).

## Phase 4: The words and the gate

- [x] T007 `docs/architecture/solutions-architecture.md` (the weather row says the units and whose default they are); `README.md` and `AGENTS.md` say nothing of units and stay.
- [x] T008 The tool list: `the_whole_tool_list_fits_a_turn` passes and the growth is within SC-004; the conformance walk passes untouched (FR-007, FR-009). Measured: 85 tools, 38,407 bytes of 40,960; the argument is 85 bytes and the description 41 more, 126 in all.
- [ ] T009 `make check`. Done on the Mac this was written on: fmt, clippy, every workspace test (`--no-fail-fast`), the npm check, the diagram check, Compose validation and the guards. Not passed there: `secrets::tests::one_rotation_at_a_time_and_a_stale_lock_is_taken_over`, which reads `/proc` and so fails on macOS with or without this change, and `cargo deny`, which is not installed there. CI runs both.
- [ ] T010 CI: `household_stack` and `eval_stack` (the stub's forecast through the changed seam and fake). Not run locally: a live install runs on the machine this was written on.
- [ ] T011 The person decides the follow-up in the spec's Assumptions (the owner's own `units` as the forecast's default; a setting that is a word).
