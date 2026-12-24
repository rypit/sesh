# Analysis: spec 117 (spec kit's analyze step)

Run 2026-12-23 over spec.md, plan.md, tasks.md, data-model.md and the
contracts, against the constitution (4.1.0).

| Requirement | Tasks |
| --- | --- |
| FR-001 | T006, T007, T008, T010, T011, T012 |
| FR-002 | T006, T007, T008, T010, T014 |
| FR-003 | T006, T009, T011 |
| FR-004 | T006, T009, T010 |
| FR-005 | T006, T009, T010 |
| FR-006 | T006, T011 |
| FR-007 | T005, T006 |
| FR-008 | T010 (the tests kept at 1), T018 |
| FR-009 | T006, T018, T023 |
| FR-010 | T018, T023 |
| FR-011 | T006, T009, T018 |
| FR-012 | T019, T024 |
| FR-013 | T018 (one run stopped alone), T019, T021, T026, T028 |
| FR-014 | none: it forbids building something; no task adds a lock between runs but FR-015's |
| FR-015 | T020, T025 |
| FR-016 | T022, T027 |
| FR-017 | T029, T030, T031, T032 |
| FR-018 | T030, T031 |
| FR-019 | T031 (the gate's own tests untouched) |
| FR-020 | T003, T004, T006, T007 |
| FR-021 | T006, T034, T035 |
| FR-022 | T034, T035 |
| FR-023 | T033, T035 |
| FR-024 | T013, T015 |
| FR-025 | T014, T015, T016, T017 |
| FR-026 | T014, T015 |
| FR-027 | T014 |
| FR-028 | T002, T036 |
| SC-001 | T018 |
| SC-002 | T009 |
| SC-003 | T033, T034 |
| SC-004 | T030 |
| SC-005 | T001, T013, T016, T038 |
| SC-006 | T014 |
| SC-007 | T006, T014 |
| SC-008 | T021, T028 |
| SC-009 | T037, T039 |

Every requirement but FR-014 has a task; every task maps to a
requirement or a story (T001 and T038 are the counts SC-005 asks for;
T037 and T039 are SC-009).

Constrained fields: one. `Settings.runs_at_once` (data-model.md,
Settings: a whole number, 1 to 8, default 3) is cited by T005 with the
same bounds and default.

Findings, fixed (in the file named, by the step that owns it):

1. Inconsistency (high), spec.md: User Story 3 said a failed call of
   the tool that takes long work "writes its line twice". On main the
   rule is written at two callers; no line is given twice. The story,
   its scenario 4 and FR-018 now say what is so.
2. Inconsistency (high), spec.md: User Story 3's scenario 2 asked for
   the cut label "any of the ways". A script's own call and a look are
   never cut to a room (the script reads its call whole). The scenario
   now says one rule decides both.
3. Inconsistency (medium), spec.md: SC-005 counted 127 calls of the
   removed pass; there are 131 (130 in tests and the test stack's
   route).
4. Coverage (medium), tasks.md: three edge cases had no named
   assertion: the limit lowered below the runs in progress, a missed
   wake-up found at the next look, and one run stopped by its limit
   while its siblings go on. T006 and T018 now name them.
5. Coverage (medium), tasks.md: User Story 2's scenario 7 and SC-007
   (after a restart the first chat and the first pass go by the stored
   rows) had no test. T014 now has it.
6. Underspecification (medium), tasks.md and plan.md: T008's check
   said "the insert of a run's row" is only in `slot.rs`, but a queued
   follow-up's row is inserted where an answer is taken. It now says a
   row written `running` and the move from queued to running.
7. Underspecification (medium), tasks.md: T028 did not say how a
   stack test sees two runs in progress together. It now reads the
   runs' rows: started by the same pass, the first not ended before
   the second started.
8. Coverage (low), plan.md: the fourth structure check (the waits) was
   in tasks.md (T033) and not in plan.md D13. Added.

Left as they are, on purpose:

- FR-004 and FR-005 overlap (a chat makes runs give way; none starts
  while it waits): the first is about runs in progress, the second
  about runs not yet started. Both are needed to say there is no gap
  between them.
- The story order in tasks.md is not the priority order: User Story 5
  (P3) is built before User Story 1 (P1), because a run must be
  claimed before it is spawned for several runs of an agent to be
  recovered one by one. tasks.md says so at its head.
- "As today" is used where the behaviour is pinned by a test that is
  kept (made way, a restart's recovery); each such test is named in
  tasks.md.

No conflict with the constitution. Unmapped tasks: none.

Metrics: 28 functional requirements, 9 success criteria, 39 tasks;
coverage 27 of 28 requirements with a task (FR-014 by design);
ambiguities left: 0; duplications: 0; critical issues: 0.
