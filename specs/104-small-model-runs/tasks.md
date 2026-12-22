---
description: "Task list for spec 104: runs that fit a small local model"
---

# Tasks: Runs that fit a small local model

**Input**: `specs/104-small-model-runs/` (spec, plan, checklists), ADR 0100

**Tests**: test-first (the constitution): each task's test fails before its code. Run one `cargo test` process at a time.

## Phase 1: Setup

- [x] T001 ADR 0100 in `docs/decisions/` and its row in `docs/decisions/README.md` (plan D1 to D5).

## Phase 2: User Story 5 - A slow step isn't a failed step (P2, smallest first)

- [x] T002 [US5] `crates/sesh-gateway/src/features/job/tests.rs`, failing first: `a_sitting_cut_short_by_its_limit_gets_another_sitting` (scenarios 1, 2).
- [x] T003 [US5] `features/job/source.rs` `ended`: `End::Limit` within the try's sittings keeps the note and returns (FR-009). T002 passes.

## Phase 3: User Story 1 - A chat doesn't wait behind background work (P1)

- [x] T004 [US1] `core/runs/tests.rs`, failing first: `a_chat_makes_its_agents_background_run_make_way` (the run ends `made_way` within 2 s; another agent's run goes on; scenarios 1, 4).
- [x] T005 [US1] `core/tables.rs` (`runs.end_state` takes `made_way`), `core/runs/status.rs` (its words), `core/runs/mod.rs` (`End::MadeWay`, `make_way`, `way_for`), `core/runs/scheduler.rs` (`go` races the notify), `core/relay/mod.rs` (calls `make_way` before waiting). T004 passes (FR-001).
- [x] T006 [US1] `features/job/tests.rs`, failing first: `a_step_that_made_way_is_no_try` (scenario 2); `features/job/source.rs` handles `End::MadeWay` as a sitting that waited (FR-002). Passes.
- [x] T007 [US1] `features/schedule/tests.rs`, failing first: `a_scheduled_run_that_made_way_posts_nothing` (scenario 3); the schedule's source handles `MadeWay` as `Limit` (FR-003). Passes.
- [x] T007a [US1] `core/runs/tests.rs`: `what_a_job_listed_before_it_made_way_is_its_one_ask`; the made-way path closes a job's list as a reply does (specs/100). Passes.

## Phase 4: User Story 2 - One person's job doesn't hold up another's (P1)

- [x] T008 [US2] `core/runs/tests.rs`, failing first: `a_pass_starts_another_agents_run_while_one_is_in_progress` (scenarios 1, 2).
- [x] T009 [US2] `core/runs/scheduler.rs` (`pass`), `core/deferred.rs` (the supervisor's loop calls it). T008 passes (FR-004).

## Phase 5: User Story 3 - A job step sees only its tools (P2)

- [x] T010 [US3] `core/runs/tests.rs` and `core/seams/runtime.rs` tests, failing first: `a_jobs_run_names_its_steps_tools` (Final Review none; a `do` step the reads, its change and `execute`; a chat's and a schedule's none named) and `the_tools_header_goes_with_a_named_list` (scenarios 1 to 3).
- [x] T011 [US3] `core/runs/source.rs` (`Tools`, `RunSource::tools`), `core/runs/scheduler.rs` (`RunRequest.tools`), `core/seams/runtime.rs` (`x-sesh-tools`), `features/job/source.rs` (its answer). T010 passes (FR-005).
- [x] T012 [US3] `runtime/test/tools.test.js`, failing first: only the named tools are kept; no header keeps all. `runtime/src/tools.js`, `agent.js`. Passes (FR-006, scenario 4 rests on the existing refusal tests).

## Phase 6: User Story 4 - The prompt's fixed part stays the same (P2)

- [x] T013 [US4] `crates/sesh-core/src/identity.rs` tests, failing first: `the_identity_block_holds_no_time` and `the_time_line`; `identity::now`, `NOW_PREFIX`. Passes.
- [x] T014 [US4] `runtime/test/chat.test.js`, failing first: the time line opens the latest user turn and leaves the instructions; `runtime/src/chat.js`, `context.js`. principles.rs: the JS prefix is `sesh_core::NOW_PREFIX`. Passes (FR-007).
- [x] T015 [US4] `core/seams/runtime.rs` and `core/relay` tests, failing first: a run's and a chat's messages carry the time line apart from the identity block, and a job's `so_far` is in the user message (FR-007, FR-008); `run_messages`, the relay. Passes.
- [x] T016 [US4] `crates/sesh-cli/src/eval/run_loop.rs`, `crates/sesh-stub-llm/src/main.rs`: read the time line where it is now; their tests pass.

## Phase 7: Polish

- [x] T017 `docs/architecture/solutions-architecture.md` (runs and the scheduler), `AGENTS.md` (the scheduler's sentence), specs/093's FR text where it says a background run blocks a chat.
- [ ] T018 `cargo fmt`, clippy, `cargo test --workspace`, `npm test` in `runtime/`; CI: every stack group.
- [ ] T019 The owner: `sesh eval` on the reference Mac (SC-006).

## Dependencies

- T001 first. Phases 2 to 6 are independent of each other except T006 and T007, which need T005's `End::MadeWay`, and T015, which needs T013.
