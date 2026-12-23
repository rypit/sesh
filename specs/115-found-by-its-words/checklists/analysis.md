# Analysis: spec 115 (spec kit's analyze step)

Run 2026-12-23 over spec.md, plan.md, tasks.md, data-model.md and the
contract, against the constitution (4.1.0).

| Requirement | Tasks |
| --- | --- |
| FR-001 | T003 (the rule's test, failing first), T004 |
| FR-002 | T004 (words and phrases come from what is written with the passage; research R2), T003 (meaning alone and no answer are both "not found"), T012 (a second run gives the same lines) |
| FR-003 | T005 |
| FR-004 | T008, T010 |
| FR-005 | T009, T010 |
| FR-006 | T005 (a row found only by meaning is named), T008 (only the photo and its checksum change) |
| FR-007 | T006 (its unit test holds the lines), T007 (read in a real failure) |
| FR-008 | T004 (the step's calls and comparison are untouched), T010 (a difference is explained, never run again) |
| FR-009 | T008 |
| FR-010 | T002 |
| SC-001 | T010, T012 for the pull request's runs; the 40 runs on main come after the merge and have no task |
| SC-002 | done before the tasks: research R4 (30 runners, 7 processor models, 90 reads); T010 adds the stack's own read |
| SC-003 | T007 |
| SC-004 | T006, T007 |
| SC-005 | T011, T012 |

Constrained fields: `real.found`'s meaning and the photo's row
(data-model.md "The manifest's row") are cited by T004, T005 and T009;
`Found`'s two new fields by T006.

Findings, fixed:

1. Coverage (medium): FR-007 had only the real failure (T007) to show
   its lines, which is seen once and then never again. T006 now has a
   unit test of the lines, not ignored, so `make check` holds them.
2. Inconsistency (low): the plan's Summary said the step is seen failing
   "then passing" without saying which push shows which; tasks.md's
   Implementation Strategy and T007 against T010 now say so, and
   quickstart.md step 4 gives both expected results.
3. Underspecification (low): tasks.md did not say what happens if the
   real services give the new photo another result than the probe
   read. T010 now says the row records what they give and the pull
   request explains it.

Left as they are, on purpose:

- User Story 3's Independent Test says "make a row's record wrong on
  purpose". T007 is that test without a throwaway commit: on the old
  photo the row's record (`found = true`) is the wrong one.
- FR-002 has no test that runs the search with and without the
  stand-in model's vectors at the stack tier: the step cannot hold that
  work back. The rule's test covers both outcomes of it (an answer by
  meaning alone, and no answer), and research R2 records the
  reproduction at the feature tier.
- SC-001's 40 runs on main can only be counted after the merge; the
  pull request says so.
- The stand-in models' buckets and a stub stack's floor are not
  changed (spec Assumptions; research R3): no requirement asks for it.

No conflict with the constitution: no principle is touched, and
principle X's check is strengthened, not weakened (plan, Constitution
Check).
