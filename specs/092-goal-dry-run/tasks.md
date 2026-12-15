# Tasks: Collect a goal's likely approvals before it runs

For D1 A, D2 A, D3 as written, D4 both:

- [x] T001 Tests first (kernel): a rule bound to a goal decides only in that goal's runs and its follow-ups, not in another goal's, a schedule's or a chat's, and lapses as any rule (FR-004)
- [x] T002 `policy.rs`: a rule's `run_source`; `decide` takes the run's source; the kernel's gate reads it from the run
- [x] T003 Tests first (unit): what a plan may name; the reply kept only where it parses, never wider, at most 10 (FR-002)
- [x] T004 `core/plans.rs`: the `plan-approvals` purpose, the `plans` table, making a plan once and posting its card by a note (FR-001)
- [x] T005 Tests first (goal and schedule): the card is posted; a goal's first run waits for the answer or an hour, a schedule's doesn't; nothing waits when no plan can be made (FR-001, FR-003, FR-005)
- [x] T006 `RunSource::fresh`; goals and schedules list theirs that never ran; the scheduler plans them before what is due
- [x] T007 The core's `plan` card and its answer in the chat (`core/answers.rs`): bound rules, audited as the person's, once (FR-003, FR-004)
- [x] T008 The card's fixtures (hostile in the conformance walk); `make screenshots`
- [x] T009 ADR 0088; contracts/core.md
