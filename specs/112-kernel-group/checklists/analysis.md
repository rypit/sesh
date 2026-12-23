# Analysis: spec 112 (spec kit's analyze step)

Run 2026-12-23 over spec.md, plan.md, tasks.md, data-model.md and the
contracts, against the constitution (4.1.0).

| Requirement | Tasks |
| --- | --- |
| FR-001 | T003, T006 |
| FR-002 | T004, T005, T007, T008 |
| FR-003 | T003, T006, T008 |
| FR-004 | T003, T006, T007, T008, T030 |
| FR-005 | T029, T031, T032 (an operation: T030 only, see finding 2) |
| FR-006 | T029, T032 |
| FR-007 | T029, T031 |
| FR-008, FR-009 | T018, T020 |
| FR-010 | T020, T021 |
| FR-011 | T019, T021, T022 |
| FR-012, FR-013 | T023, T025 |
| FR-014 | T023, T025, T027 |
| FR-015 | T024, T025, T026, T027 |
| FR-016 to FR-018 | T010, T013 |
| FR-019 | T011, T014, T015 |
| FR-020 | T012, T016 |
| FR-021 | T017 |
| FR-022 | T034 |
| FR-023 | T012, T024, T030 |
| SC-001 | T004, T005 |
| SC-002 | T030 |
| SC-003 | T018 |
| SC-004 | T023, T024 |
| SC-005 | T011, T012 |
| SC-006 | T009, T017, T022, T028, T033, T036, T037 |

| Field | Defined | Implemented in |
| --- | --- | --- |
| `Ask.State`, `Ask.Ending`, `Ask.Stands`, `Ask.Shown`, `Ask.Said` | data-model.md "Ask" | T006 (cited), tested by T003 |
| `ListRow.State` | data-model.md "List row" | T031 (cited), tested by T029 |
| `Confirmation.Status`, `Confirmation.Repeat`, `Confirmation.Stands` | data-model.md "Confirmation" | T032 (cited), tested by T029 |

Every requirement has a task and every task but T001 (the baseline)
and T038 (the merge) maps to one. No conflict with a principle: the
plan's Constitution Check holds after the design.

Findings, fixed:

1. Coverage (high): the data model's types were cited only in each
   story's goal, not in the task that writes them. T006, T031 and T032
   now cite them.
2. Inconsistency (medium): FR-005 asked an operation's state to "fail
   the read" on a word outside its set, but no code reads an
   operation's state into the gateway, and the plan (D2) rightly
   changes nothing there. FR-005 now says "wherever a row's state is
   read", and a clarification says what an operation gets (its place
   in the check).
3. Coverage (medium): the edge case "code cancelled inside a context
   keeps nothing and wakes nobody" had no test. Added to T023.
4. Terminology (medium): the plan called the entry a stored call
   settles `Entry`, the name of the audit log's row and of a run's
   entry. It is `Settles` now, in the plan, the data model, the
   contract and the tasks.
5. Measurability (low): SC-004 said the worker is woken "within a
   second"; what can be seen is that it is woken as the commit
   returns. Reworded.

Left as they are, on purpose:

- SC-002, SC-004 and SC-005 count places in the code. That is the
  outcome asked for; the structural checks measure it.
- US2 scenario 6 and FR-021 say what does not change. They are there
  so that a reader of "a read carries on" doesn't loosen the action
  path.
- The stories are not independent in the code (they share
  `kernel/mod.rs`); tasks.md says the order and why.
