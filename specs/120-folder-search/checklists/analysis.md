# Analysis: spec 120 (spec kit's analyze step)

Run on 2026-12-25 over spec.md, plan.md, tasks.md, research.md,
data-model.md and contracts/search.md, against the constitution.

| Requirement | Tasks |
| --- | --- |
| FR-001 | T003, T007, T010, T012, T018 |
| FR-002 | T005, T006, T007, T010, T012 |
| FR-003 | T002, T003, T020 |
| FR-004 | T006, T014, T016 |
| FR-005 | T008, T010, T011 |
| FR-006 | T014, T015 |
| FR-007 | T014, T015 |
| FR-008 | T009, T012, T013 |
| FR-009 | T016, T017, T018 |
| FR-010 | T008, T009, T016, T020 |
| FR-011 | T020 |
| FR-012 | T008, T009, T011, T013, T016, T018 |
| FR-013 | T008, T009, T014, T016, T020 |
| FR-014 | T019, T020, T021, T022 |
| FR-015 | T020 |
| FR-016 | T014, T023 |
| FR-017 | T020 (status per kind); the conformance walk (no content in the audit log) |
| FR-018 | T005, T007 (each `about` names the file, schedule id or skill) |

| Success criterion | Tasks |
| --- | --- |
| SC-001 | T020 |
| SC-002 | T020 |
| SC-003 | T020, T022 |
| SC-004 | T006, T014, T016 |
| SC-005 | none directly: a search reads the same candidate counts as today (plan, Performance Goals); measured on the owner's Mac |
| SC-006 | none in CI: the recall benchmark is the owner's to run on his Mac, as spec 119 left it |

## Findings

| Id | Category | Severity | Where | Finding | Done |
| --- | --- | --- | --- | --- | --- |
| A1 | Coverage | Medium | FR-018, data-model | A memory result's `about` named its page but not the file `memory.read` takes | data-model: `about` carries `file` (plan) |
| A2 | Coverage | Low | FR-010 | `schedule-other` and `skill-other` were tested only through the library's test | tasks T008, T009 test them (tasks) |
| A3 | Coverage | Low | FR-017 | per-kind counts in the status had no test | tasks T020 checks the status (tasks) |
| A4 | Coverage | Low | SC-005, SC-006 | no CI task measures speed or recall | left to the owner's Mac; noted above |
| A5 | Constitution | None | all | every principle passes; no ADR is needed (plan) | |

No duplication, ambiguity or terminology drift found: "label" in the
spec is "kind" in the code throughout, as research R2 maps them.
