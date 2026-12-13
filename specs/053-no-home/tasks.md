---
description: "Task list for spec 053: no home"
---

# Tasks: No home

**Input**: `specs/053-no-home/` (spec, plan)

**Tests**: test-first (the constitution). Run one `cargo test` process at a time.

## Phase 1: The agent gives the point (US1)

- [x] T001 [US1] `places/tests.rs`, `weather/tests.rs`, failing: every call passes `latitude` and `longitude`; the service is asked about that point; a call without both, with one, out of bounds or as text is a 400 and nothing is sent; the point is not in the audit log (FR-001).
- [x] T002 [US1] `places/`, `weather/mod.rs`: the arguments and their words (plan D1, D2, D6). T001 passes.

## Phase 2: Nobody sets a home (US2)

- [x] T003 [US2] Failing: `units` is each feature's only setting; `check_settings` refuses `latitude` and `longitude` (FR-002).
- [x] T004 [US2] Failing: `users.toml`'s `home` is refused; the identity block has no "Home"; `user set` has no home (FR-003). Then `sesh-core`, `identity.rs`, `user.rs`, `main.rs` (plan D3, D4).
- [x] T005 [US2] `up/mod.rs`'s test, failing: stub mode gives no feature a latitude or longitude; `compose.rs`, `principles.rs`, the eval, the stub (FR-004, plan D4, D5).

## Phase 3: The words and the gate

- [x] T006 `README.md`, `docs/architecture/solutions-architecture.md`, the ledger (L-OTH-014, L-OTH-019, L-MDL-028).
- [x] T007 `make check`: `the_whole_tool_list_fits_a_turn` and the conformance walk pass untouched (FR-005, FR-006).
- [x] T008 [US1] `places/tests.rs`, `weather/tests.rs`, failing: a `place` is found and searched or forecast in the same call; the result says what was found; no match and both forms are refused; a name is looked up whole (FR-007 to FR-009).
- [x] T009 [US1] `locate` in each `client.rs`, the arguments, ADR 0051, the component map, the fakes, the stub's scripts and the eval prompts (plan D7). T008 passes.
- [x] T010 [US1] `core/seams/geocode.rs` and its test; the conformance walk's shared-service rule and its rogue case, failing first; weather's test asks the whole name of the shared lookup. Open-Meteo's geocoding removed (ADR 0051 revised).
- [ ] T011 CI: `household_stack` and `eval_stack`.
