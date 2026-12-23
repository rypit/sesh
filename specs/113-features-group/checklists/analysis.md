# Analysis: spec 113 (spec kit's analyze step)

Run 2026-12-23 over spec.md, plan.md, tasks.md, data-model.md and the
contracts, against the constitution (4.1.0).

| Requirement | Tasks |
| --- | --- |
| FR-001 | T005, T007 |
| FR-002 | T006, T013 |
| FR-003 | T004, T008, T010, T011, T012 |
| FR-004 | T005, T011, T012 |
| FR-005 | T005, T011, T013, T035 |
| FR-006 | T004, T015, T037 (the stack groups) |
| FR-007 | T006, T014 |
| FR-008 | T003, T015 |
| FR-009 | T015 |
| FR-010 | T017, T020 |
| FR-011, FR-012 | T016, T017 |
| FR-013 | T016, T017 |
| FR-014 | T022, T025 |
| FR-015 | T021, T024 |
| FR-016 | T021, T026 |
| FR-017 | T022, T025, T027 |
| FR-018 | T023 |
| FR-019 | T028 |
| FR-020, FR-021 | T029, T030, T031 |
| FR-022 | T030, T031 |
| FR-023 | T001, T033 |
| FR-024 | T029, T032, T033 |
| FR-025 | T034 |
| FR-026 | T036, T037 |
| FR-027 | T002 |
| SC-001 | T004, T015, T020, T028, T033 |
| SC-002 | T003, T015 |
| SC-003 | T020 |
| SC-004 | T027, T028 |
| SC-005 | T001, T033 |
| SC-006 | T037 |
| SC-007 | T001, T033 |

| Field | Defined | Implemented in |
| --- | --- | --- |
| `runs.started_by`, `runs.feature` | data-model.md "`runs`" | T007 (cited) |
| Settings `script_secs`, `script_calls` | data-model.md "Settings" | T013 (cited), read by T011 |
| `Runs.sittings`, `Runs.latest_only` | data-model.md "`Runs`" | T006 (cited) |
| `Outside.tools`, `Outside.services` | data-model.md "`Outside`" | T024 (cited) |
| `Feature.id`, `Feature.about` | data-model.md "`Feature`" | T030 (cited), checked by T029 |

Constitution: no conflict. Principle X asks that a change which
weakens or removes a check amend the constitution: none is weakened
(the check that the core names no feature loses an exception; the walk
gains three checks), so the constitution is not amended.

Findings, fixed:

1. Coverage (medium): FR-009 (the core's fixed words stay) had no
   task. T015 now compares them with main's and reads the two lines
   that moved word for word.
2. Coverage (medium): FR-023 names the commands and an agent's tools
   among what must be the same; T001 and T033 compared only the
   printed features and the schema. Both now dump and compare the
   commands and a fully granted agent's tools too.
3. Coverage (medium): FR-016 and story 3's second scenario (sheets and
   slides may call only the one Drive tool) had no test. T021 gains
   one.
4. Coverage (low): FR-013 (`began_under` stays) and SC-003 (at most
   eight questions) had no explicit check. T016 and T020 name them.
5. Citations (high by the kit's rule, small here): three tasks named a
   section of data-model.md where the kit asks for the field. T006,
   T013, T024, T029 and T030 now cite `Entity.field` with its
   constraint.
6. Underspecification (low): T009 said the identity check's lists were
   "read again". It now says what stays (the lists and planted cases)
   and what changes (the callers pass the line).
7. Inconsistency (low): plan D7 said a registry check at start refuses
   an empty id. There is none at start; the conformance walk holds
   every id to `valid_feature_id`. The plan says so now.
8. Inconsistency (low): plan D11 built story 3 first while tasks.md
   follows the spec's order. The plan follows the spec's order now;
   story 3 depends on neither story 1 nor 2.

Left as it is:

- Stories 1 and 4 each touch every declaration (`in_step`, then the
  parts). Doing both in one pass would save a second edit of 26 files
  and cost story 1 its checkpoint; the script of T031 makes the second
  pass cheap.
- The spec names sesh's own parts (the core, the conformance walk,
  `make check`): they are its subject.
