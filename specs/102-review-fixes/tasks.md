---
description: "Task list for spec 102: fixes from the architectural reviews"
---

# Tasks: Fixes from the architectural reviews

**Input**: `specs/102-review-fixes/` (spec, plan, checklists), ADR 0099

**Tests**: test-first (the constitution). Run one `cargo test` process at a time.

## Phase 1: A job's script calls (FR-001, FR-002)

- [x] T001 `core/agents/tests.rs`, failing first: `in_a_jobs_run_a_scripts_calls_take_no_place_in_the_sitting` (six calls with a sitting of four, all made, none counted; a closed sitting still refuses them). Failed on main: the fifth call was refused.
- [x] T002 `core/agents/observe.rs`, `core/agents/call.rs`: `Tool::from_script`; `reserve`. T001 and the chat test pass.

## Phase 2: An unknown outcome (FR-003, FR-004)

- [x] T003 `core/kernel/tests.rs`, failing first: `a_failed_commit_after_a_change_that_reaches_outside_says_the_outcome_is_unknown`, `an_approved_change_whose_commit_failed_settles_as_unknown`, `a_feature_reaches_outside_by_what_it_declares`.
- [x] T004 `core/kernel/mod.rs`: `reaches_outside`, `UNKNOWN_OUTCOME`, the run entry, the stored call. T003 passes.

## Phase 3: Deferred leases (FR-005)

- [x] T005 `core/deferred.rs` tests, failing first: `work_running_past_its_lease_is_due_again_without_a_restart` (US3 scenarios 1, 2) and `a_handler_that_runs_past_its_lease_is_stopped_and_tried_again` (US3 scenario 3; the probe's `slow…` item).
- [x] T006 `core/tables.rs` (`claimed_at`), `core/kernel/mod.rs` (`deferred_lease_secs`), `core/deferred.rs` (`claim`, `run_item`). T005 passes.

## Phase 4: Open WebUI's bumps (FR-006)

- [x] T007 `crates/sesh-cli/src/webui.rs` test `the_switch_list_is_read_from_the_pinned_open_webui`; `.github/dependabot.yml`.

## Phase 5: The words (FR-007)

- [x] T008 ADR 0099; the status lines of ADRs 0020, 0030, 0043, 0074, 0089, 0098; `docs/decisions/README.md`; `docs/architecture/solutions-architecture.md`; `AGENTS.md`.
- [ ] T009 `make check`; CI: every stack group.
