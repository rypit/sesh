# Analysis: spec 118 (spec kit's analyze step)

Run 2026-12-24 over spec.md, plan.md, tasks.md, research.md,
data-model.md and contracts/outside.md, against the constitution.

| Requirement | Tasks |
| --- | --- |
| FR-001 | T003, T004, T005, T010 |
| FR-002 | T007, T015 |
| FR-003 | T003, T006 |
| FR-004 | T011, T014, T015 |
| FR-005 | T013, T016, T017 |
| FR-006 | T017 (kept untouched; the egress port's, the browser's and `news`' own tests stay as they are) |
| FR-007 | T003, T009, T024 |
| FR-008 | T003, T007, T008 |
| FR-009 | T001, T010, T029 (the stack groups in CI) |
| FR-010 | T021, T022, T023 |
| FR-011 | T023, T025 |
| FR-012 | T002 |
| FR-013 | T013 |
| SC-001 | T013, T014 |
| SC-002 | T012 |
| SC-003 | T010, T024, T029 |
| SC-004 | T026 |
| SC-005 | T027 (the pull request's diff: lines added are tests, the check, the ADR and documents) |

Every requirement has a task; every task maps to a requirement or a
story (T001 is FR-009's "before"; T028 and T029 are the workflow's).

Constrained fields: two, both removals. `Schedule.page_digest` and
`Schedule.seen_digest` (data-model.md) are cited by T007 and T008;
`Outside service.at` (data-model.md) by T016.

Findings, fixed (in the file named, by the step that owns it):

1. Coverage gap (medium), tasks.md: SC-001 (a site that records its
   requests hears from the gateway only through the egress port) had no
   task that names it. T014 now asserts that the recording service
   hears nothing from a refused call, and T013 says why the structure
   check holds SC-001 (no request by a whole address exists).
2. Inconsistency (low), research.md and plan.md: the plan said a crate
   might leave the feature's manifest with the digest. The digest uses
   `sesh_core::util::sha256_hex` and the core's `text::strip_tags`,
   which others call; R5 and the Technical Context now say no manifest
   changes.

Findings, left as they are:

3. Wording (low), spec.md SC-005: "no line of code is added but tests
   and the new check". D4 renames one field in each declaration
   (`hosts: Hosts::At("…")` to `at: "…"`); lines change, none is added.
   The pull request's choices say so.
4. Ordering (low), tasks.md: US2 cannot be built before US1, though
   both are P1: the feature's reader is the public reach's only caller.
   The Dependencies section says so; the stories stay independently
   testable once built.

Constitution: no principle is touched for the worse; I, II, VI and X
are strengthened (plan.md, Constitution Check). The ADR the change
needs has its task (T002) and is written there, not ahead of it.

No critical finding. Ready for the checklist step, then implement.
