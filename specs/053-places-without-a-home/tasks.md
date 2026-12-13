---
description: "Task list for spec 053: places without a home"
---

# Tasks: Places without a home

**Input**: `specs/053-places-without-a-home/` (spec, plan)

**Tests**: test-first (the constitution). `places/` is `crates/sesh-gateway/src/features/places/`. Run one `cargo test` process at a time.

## Phase 1: The agent gives the point (US1)

- [x] T001 [US1] `places/tests.rs`, failing: every `nearby` call passes `latitude` and `longitude`; a search around (0, 0) asks the box around (0, 0); a call without both, with one, out of bounds or as text is a 400 and nothing is sent; the point is not in the audit log (FR-001 to FR-003).
- [x] T002 [US1] `places/mod.rs`, `places/client.rs`: the arguments, no home (plan D1, D2). T001 passes.

## Phase 2: No home to set (US2)

- [x] T003 [US2] `places/tests.rs`, failing: `units` is the only setting; `check_settings` refuses `latitude` and `longitude` under `places` (FR-004).
- [x] T004 [US2] `up/mod.rs`'s test, failing: stub mode gives `weather` a home and `places` nothing; `compose.rs`'s `stub_home`, `principles.rs` (FR-005, plan D3).

## Phase 3: The words and the gate

- [x] T005 The fake's comments, `README.md`, `docs/architecture/solutions-architecture.md`, `specs/037-features-and-core/ledger/checks.md` (L-OTH-019).
- [x] T006 `make check`: `the_whole_tool_list_fits_a_turn` and the conformance walk pass untouched (FR-006, FR-007).
- [ ] T007 CI: `household_stack` and `eval_stack`.
- [ ] T008 The person decides the follow-up: the same change for `weather`.
