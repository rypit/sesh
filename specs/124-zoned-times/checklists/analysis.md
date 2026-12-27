# Analysis: spec 124 (spec kit's analyze step)

Run on 2026-12-27 over spec.md, plan.md, tasks.md, research.md,
data-model.md, the four contracts and quickstart.md, against the
constitution.

## Findings, and what was done

| ID | Severity | Finding | Done |
| --- | --- | --- | --- |
| H1 | High | FR-033 let a location leave only for a question's weather or map request; research R6 also sends it to name the town | FR-033 names the town lookup |
| M1 | Medium | a time in the hour the clocks skip was an edge case with no requirement or task | FR-041; T003 and T033 test it |
| M2 | Medium | `whereabouts.town` and `whereabouts.zone_set` were not cited by a task | T024, T041, T042 cite them |
| L1 | Low | User Story 7 asked for the age always; FR-031 past an hour | the story says past an hour |
| L2 | Low | FR-009 said every request; the contract leaves sign-in out | FR-009 leaves sign-in out |
| L3 | Low | FR-007 (dates stay dates) had no task | T050 |

The owner said "Fix them" (2026-12-27, 2:32 PM ET).

## Coverage

Every FR-001 to FR-041 and SC-001 to SC-007 has at least one task
(the map is the FR and SC numbers each task names). No task is
unmapped. Constitution: no conflict; the threat model's new data is
ADR 0118's (T002).
