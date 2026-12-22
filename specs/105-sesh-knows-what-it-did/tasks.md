---
description: "Task list for spec 105: sesh knows what it did"
---

# Tasks: sesh knows what it did

**Input**: `specs/105-sesh-knows-what-it-did/` (spec, plan, checklists), ADR 0101

**Tests**: test-first (the constitution): each task's test fails before its code. Run one `cargo test` process at a time.

## Phase 1: Setup

- [x] T001 ADR 0101 in `docs/decisions/` and its row in `docs/decisions/README.md` (plan D1 to D5).

## Phase 2: User Story 1 - A change made outside is never forgotten (P1)

- [x] T002 [US1] `core/kernel/tests.rs`, failing first: `an_outside_change_is_recorded_before_it_runs_and_settled_after` (a probe feature that reaches outside: done after, failed on a refusal, no record for a read or a local feature; scenarios 1, 4, edge case 3). That the record is committed before the handler is shown by `a_failed_commit_leaves_the_record_unknown` (it outlives the rollback). Edge case 2 (asked to connect or confirm: failed) is by the code only: the probe has no grant to ask for.
- [x] T003 [US1] `core/tables.rs` (`operations`, owner, forced RLS), `core/operations.rs` (`start`, `settle`), `core/kernel/mod.rs` (`handler` starts and settles). T002 passes (FR-001, FR-002).
- [x] T004 [US1] `core/kernel/tests.rs`, failing first: `a_restart_turns_a_started_change_unknown_and_tells_its_agent_once` (scenario 2) and the commit-failure case reads unknown (scenario 3). `operations::recover`, `Kernel::recover`, `Kernel::notices` (`UNKNOWN_OPERATION`). Passes (FR-003).

## Phase 3: User Story 2 - An unknown change isn't made again blindly (P1)

- [x] T005 [US2] `core/kernel/tests.rs`, failing first: `an_agents_call_like_an_unknown_one_is_held_for_a_day` (scenarios 1 to 4). `operations::held`, `Kernel::path`, the setting `unknown_hold_secs`. Passes (FR-004).

## Phase 4: User Story 4 - A browser step isn't done until the agent looked (P1)

- [x] T006 [US4] `features/job/proof.rs` tests, failing first: `a_do_step_whose_tool_doesnt_confirm_needs_a_look` (scenarios 1 to 3).
- [x] T007 [US4] `core/takes.rs` (`Made.confirms`), `features/job/proof.rs` (`made` takes the calls; `Why::NotLooked`; `Proof::Do.looked`), `features/job/source.rs` (both callers). T006 passes; the job feature's tests pass (FR-006).

## Phase 5: User Story 3 - What a provider made is named (P2)

- [x] T008 [US3] `core/kernel/tests.rs`, failing first: `a_changes_provider_id_is_kept_on_its_record_and_entry` (scenarios 1, 2).
- [x] T009 [US3] `core/cx.rs` (`Outcome.made`), `core/runs/mod.rs` (`run_entries.made`), `core/tables.rs`, `core/kernel/mod.rs`. T008 passes.
- [x] T010 [US3] Each feature's tests, failing first, then its handler: `google_mail` draft and send, `google_calendar` add and change, `google_contacts` add and change, `google_docs` create, `docs` upload carry the provider's id (FR-005).

## Phase 6: User Story 5 - The principle is written down (P2)

- [x] T011 [US5] `.specify/memory/constitution.md`: XI, its checks (the tests of T002, T004, T005, T006), Sync Impact Report, 4.1.0 (FR-007).

## Phase 7: Polish

- [x] T012 `prune_runs` removes ended records with the runs (FR-008): `ended_records_go_with_the_runs`.
- [x] T013 `docs/architecture/solutions-architecture.md` (the kernel's flow), `AGENTS.md` (the core's list: `core/operations.rs`).
- [x] T014 `cargo fmt`, clippy, `cargo test --workspace`; CI: every stack group.

## Phase 8: User Story 6 - A payment page's outcome is noted (P1)

- [x] T015 [US6] `features/browser/evidence.rs` tests, failing first: `a_confirmation_page_gives_its_number_and_that_it_went_through`, `a_declined_page_says_it_failed_in_the_gateways_words`, `a_plain_page_gives_its_site_and_title` (scenarios 1 to 3).
- [x] T016 [US6] `features/browser/evidence.rs`, `features/browser/actions.rs` (`finish` sets `made`; a kept download says so), `core/kernel/mod.rs` (`made` kept only for a change); a browser click's record carries its page's site (`features/browser/tests.rs`). T015 passes (FR-009).
- [x] T017 [US6] `features/job/page.rs` test, failing first, then the step's page (`DO_LINE`): a `do` step's page asks for what shows the change was made (scenario 4, FR-010).

## Dependencies

- T001 first. T003 before T004 and T005. T009 before T010. T006 and T007 are independent of the record. T011 last but one.

## Analyze (2026-12-21, evening)

- US6 added on the owner's word: FR-009 has T015 and T016, FR-010 has T017. No conflict with FR-006 (the look) or the constitution: the gateway notes wording, it doesn't judge it.

## Analyze (2026-12-21)

- Coverage: every FR has a task (FR-001/002 T002-T004, FR-003 T004, FR-004 T005, FR-005 T008-T010, FR-006 T006-T007, FR-007 T011, FR-008 T003 and T012); every SC has a test (SC-001 T004, SC-002 T004, SC-003 T005, SC-004 T006, SC-005 T011 with CI).
- Found and fixed: the edge cases on a call that only asks to connect or confirm were in no task; T002 now holds them.
- Constitution: no conflict; XI is added, not bent.
