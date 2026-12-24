# Analysis: spec 116 (spec kit's analyze step)

Run 2026-12-23 over spec.md, plan.md, tasks.md, data-model.md and the
contracts, against the constitution (4.1.0).

| Requirement | Tasks |
| --- | --- |
| FR-001 | T007, T008, T009, T025 |
| FR-002 | T007, T008 |
| FR-003 | T003, T008, T010, T026 |
| FR-004 | T005, T007, T008 |
| FR-005 | T009 |
| FR-006 | T009, T028 |
| FR-007 | T005, T008, T009 |
| FR-008 | T012 |
| FR-009 | T003, T025 |
| FR-010 | T003, T013 |
| FR-011 | T017, T022, T026, T038 |
| FR-012 | T019, T020, T021, T022, T023, T024, T028 |
| FR-013 | T004, T017, T029 |
| FR-014 | T018, T019, T029 |
| FR-015 | T025, T026 |
| FR-016 | T037 |
| FR-017 | T014 |
| FR-018 | T014, T015 |
| FR-019 | T040 |
| FR-020 | T007, T016 |
| FR-021 | T007, T009, T015 |
| FR-022 | T027 |
| FR-023 | T030, T031, T033, T034, T035 |
| FR-024 | T006, T011 |
| FR-025 | T033, T034 |
| FR-026 | T032 |
| SC-001 | T012 |
| SC-002 | T014 |
| SC-003 | T040 |
| SC-004 | T037 |
| SC-005 | T036 |
| SC-006 | T019, T029 |
| SC-007 | T035 |
| SC-008 | T042 |

Every requirement has a task; every task maps to a requirement or a
story (T001 and T002 are what T014, T037 and T041 compare against and
hand on; T039 and T042 are the whole change's checks).

Constrained fields: none. data-model.md adds no stored field; its
tables are the crates and what each may depend on, which T003 to T005
check as written.

Findings, fixed:

1. Coverage (medium): FR-011 (what the core offers features is
   decided, not incidental) had no task that shows it. T038 now lists
   every item whose visibility or condition changed, with the test
   that uses it. Fixed in tasks.md by the tasks step.
2. Inconsistency (low): the plan's step 4 says the principle checks'
   readers are counted against main's count; no task did. T001 records
   the count and T011 compares it. Fixed in tasks.md.
3. Underspecification (medium): the spec did not say how the walk over
   every feature gets each feature's seed, which the plan's trial
   found exists only in a feature's own test build. A clarification,
   FR-014, SC-006 and an edge case now say it. Fixed in spec.md by the
   clarify step.
4. Consistency (low): contracts/short-names.md left a feature's
   `seed.rs` out of what the principle checks read. Nothing needs that;
   it is read as code. Fixed by the plan step.

Left as they are, on purpose:

- FR-008, FR-009 and FR-010 overlap: the first two say what the build
  refuses, the third that a check reads the manifests. The compiler
  holds the first two only while the manifests are right, so the check
  is what holds them over time. The older check that reads the source
  for a feature's name in a string or in SQL stays too
  (contracts/layout.md): the compiler does not see those.
- The spec's Input quotes what the owner settled, "the registry crate
  or the gateway's tests"; the clarification chose the first for all
  of them. FR-012 says the chosen one.
- US1 and US2 are both P1 and neither is mergeable before US3, where
  the tests build again. tasks.md says so under Implementation
  Strategy; it is one pull request.
- US5 and T036 add no code: the rebuild is read off the layout once.
- The spec says "the crate that lists the features" and "the list";
  the plan and the code say `sesh-features` and `REGISTRY`. Key
  Entities defines the spec's words.
- The image's manifests stage (research R9) and each feature crate's
  `testing` switch (research R5) are more than a move. Both are in the
  plan's Complexity Tracking and go to the owner as choices.

No constitution conflict. Principle X is the one this change leans
on: no check is dropped or weakened, each reader of source is shown
to read what it read (T006, T011), and five checks are added for the
layout (T003 to T006, and the guard of T029). No principle changes,
so no amendment.

Metrics: 26 functional requirements, 8 success criteria, 42 tasks;
coverage 100%; ambiguities 0; duplications 0 (one overlap kept,
above); critical 0.
