# Analysis: spec 125 (spec kit's analyze step)

Run on 2026-12-27 over spec.md, plan.md, tasks.md, research.md,
data-model.md and contracts/, against the constitution.

| Requirement | Tasks |
| --- | --- |
| FR-001 | T007, T008 |
| FR-002 | T007, T008 |
| FR-003 | T007, T008 |
| FR-004 | T001, T002, T003, T004, T006, T009, T010 |
| FR-005 | T011 to T018 |
| FR-006 | T019, T020 |
| FR-007 | T021 |
| SC-001 | T008 |
| SC-002 | T013 to T020 |
| SC-003 | T014, T016 |

## Findings

| ID | Category | Severity | Location | Summary | Done |
| --- | --- | --- | --- | --- | --- |
| A1 | Coverage | MEDIUM | spec.md Edge Cases; tasks.md | The edge case holds the rule "wherever sesh's own images run", but no task covered `sesh eval`, which starts its own stack from the same images | T017, T018 added (tasks step); contracts/build-check.md names eval (plan step) |
| A2 | Consistency | LOW | data-model.md, research R2 | The dirty hash covers untracked files that aren't ignored; ignored build output (`target/`, `.ci/`) is left out on purpose, so CI's compile steps don't change the stamp | Kept; research R2 says so |
| A3 | Underspecification | LOW | research R3 | A plain `cargo install` after an edit that changes neither `.git/HEAD` nor `.git/index` can keep a stale dirty hash in the command; the check then refuses and names `make setup`, which sets the stamp | Kept: it fails safe |

No constitution conflict: the plan adds no network path, secret, route
or component reach (plan.md, Constitution Check).
