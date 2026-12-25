# Analysis: spec 121 (spec kit's analyze step)

Run on 2026-12-25 over spec.md, plan.md, tasks.md, research.md,
data-model.md and contracts/turn.md, against the constitution.

| Requirement | Tasks |
| --- | --- |
| FR-001 | T011, T013 |
| FR-002 | T011 |
| FR-003 | T005, T006, T008, T009 |
| FR-004 | T005, T008 |
| FR-005 | T005, T007, T010 |
| FR-006 | T021, T023 |
| FR-007 | T021, T023, T024, T030 |
| FR-008 | T016, T017, T018, T019, T020 |
| FR-009 | T016, T021 |
| FR-010 | T021, T030 |
| FR-011 | T012, T014 |
| SC-001 | T006 |
| SC-002 | T021 |
| SC-003 | T011, T016 |
| SC-005 | T006 |

SC-004 is the owner's check on his machine (quickstart.md).

## Findings

| ID | Category | Severity | Location | Summary | Done |
| --- | --- | --- | --- | --- | --- |
| C1 | Coverage | MEDIUM | tasks.md T021 | FR-010 (a background run's request placed the same way) had no test of its own | T021 now covers it (tasks step) |
| A1 | Ambiguity | LOW | tasks.md T015 | Conditional wording on spec 119's contract | Left: spec 119 is history; T015 changes it only where read as current |
| I1 | Terminology | LOW | plan.md, contracts/turn.md | "opening" used for the latest message's start | Defined in data-model.md |

No CRITICAL or HIGH finding; no conflict with the constitution. ADR
0116 is named in plan.md and written in T025.

Metrics: 11 functional requirements, 5 success criteria, 30 tasks,
every requirement with at least one task. T030 (the eval harness places
the notices as the runtime does) was added during the build.
