# Analysis: spec 110 (spec kit's analyze step)

Run 2026-12-23 over spec.md, plan.md, tasks.md, data-model.md and the
contracts, against the constitution (4.1.0).

| Requirement | Tasks |
| --- | --- |
| FR-001 to FR-007 | T006, T007 |
| FR-008 | T010 |
| FR-009 to FR-013 | T008, T009 |
| FR-014 | T009 (a `cargo test` of the workspace, which `make check` and CI already run; no job added) |
| FR-015 | T011, T012, T013 |
| FR-016 | T003, T004 |
| FR-017 | T011, T012, T013 |
| FR-018 | T015 |
| FR-019 | T003, T004, T005 |
| FR-020 | T005, T014 |
| FR-021 to FR-026 | T011 |
| FR-027 to FR-029 | T012 |
| FR-030 to FR-032 | T013, T001 |
| FR-033 | T002 |
| SC-001 | T006, T007 |
| SC-002, SC-003 | T008, T009 |
| SC-004 | T009 (main), T016 (the two unmerged specs) |
| SC-005, SC-008 | T016 |
| SC-006 | T003, T004 |
| SC-007 | T005 (`no_upstream_skill_is_in_the_repository`), plan D4 |

| Field | Defined | Implemented in |
| --- | --- | --- |
| `Pin.repository`, `Pin.commit`, `Pin.path` | data-model.md "Pin" | T004 (cited), checked by T003 and T005 |

Findings, fixed:

1. Coverage (medium): SC-004 named two specs on unmerged branches and
   no task looked at them. Added to T016.
2. Coverage (low): the three skills' words (FR-021 to FR-032) have no
   executable check; they are read against `contracts/skills.md`.
   T016 said steps 1 to 4 of the quickstart; it now says 1 to 5.
3. Inconsistency (low): FR-016 said a refused fetch leaves "nothing
   new" in place, the plan (D3) and `contracts/pin.md` that it leaves no
   fetched folder for that skill at all (an older copy is removed too,
   so it is never read as the pin's). The spec now says what the plan
   does.
4. Coverage (high, by the skill's rule on constrained fields): no task
   cited the pin's fields. T004 now cites `Pin.repository`,
   `Pin.commit` and `Pin.path`.

Left as they are, on purpose:

- US3 (the "done" rule) has no test: it is about what a session says in
  its report, which no check in the repository can read. tasks.md says
  so.
- The check cannot tell a hand-made spec that copies every heading
  from a speckit-made one. The spec's edge cases say so; the rule in
  `AGENTS.md` is what covers it.

No constitution conflict. Principle VI is the one this change leans on
(outside text a coding session follows); the plan's Constitution Check
says how a pin and a sesh skill bound it, and ADR 0106 (T002) records
it. No principle's text changes, so no amendment and no version bump.
