# Analysis: spec 119 (spec kit's analyze step)

Run 2026-12-24 over spec.md, plan.md, tasks.md, research.md,
data-model.md and contracts/ (folder, memory, schedule), against the
constitution.

| Requirement | Tasks |
| --- | --- |
| FR-001 | T007, T010, T012, T029 |
| FR-002 | T004, T007, T013, T062 |
| FR-003 | T013, T016 |
| FR-004 | T009, T010, T031 |
| FR-005 | T011, T033 |
| FR-006 | T009, T010 |
| FR-007 | T019, T035 |
| FR-008 | T014, T019 |
| FR-009 | T025, T026 |
| FR-010 | T020, T026 |
| FR-011 | T020, T022, T027 |
| FR-012 | T021, T027 |
| FR-013 | T021 |
| FR-014 | T020, T026, T031 |
| FR-015 | T024, T028 |
| FR-016 | T022, T027 |
| FR-017 | T011, T031, T034 |
| FR-018 | T023, T027 |
| FR-019 | T031, T032, T033, T034 |
| FR-020 | T012, T018, T029 |
| FR-021 | T037, T040, T042 |
| FR-022 | T036, T041 |
| FR-023 | T036 (missed times of a repeating schedule: the tests on main, kept) |
| FR-024 | T037, T045 |
| FR-025 | T037, T042 |
| FR-026 | T044 |
| FR-027 | T038, T042 |
| FR-028 | T038, T043 |
| FR-029 | T039 |
| FR-030 | T039, T042 |
| FR-031 | T042, T051, T053 |
| FR-032 | T047, T052 |
| FR-033 | T048, T050, T051 |
| FR-034 | T048, T051 |
| FR-035 | T049, T050, T053 |
| FR-036 | T049 |
| FR-037 | T049, T053 |
| FR-038 | T049, T054 |
| FR-039 | T054 |
| FR-040 | T049 |
| FR-041 | T056, T058, T059 |
| FR-042 | T056, T057 |
| FR-043 | T057, T059 |
| FR-044 | T024, T047, T055, T060 (and the check on main that the context heading is one text everywhere) |
| FR-045 | T046, T062 (kept untouched: the kernel's tests that a background run's change asks whatever its request says) |
| SC-001 | T024 |
| SC-002 | T002, T060, T066 |
| SC-003 | T029 |
| SC-004 | T011, T031, T035 |
| SC-005 | T055 |
| SC-006 | T047, T066 |
| SC-007 | T038, T045 |
| SC-008 | T004, T013, T050, T062 |
| SC-009 | T032, T033, T034 |
| SC-010 | T044 |

Every requirement has a task; every task maps to a requirement or a
story (T001 is the "before"; T003 is the decision's record; T030 and
T046 keep the conformance walk untouched; T061, T063 to T065 are the
workflow's).

Constrained fields (data-model.md) and the tasks that cite them:
`folder_changes.origin`, `folder_changes.kind`, `folder_versions.text`
(T006); "A header" (T005); "Memory files" for an entry's length and
stamp (T020); "A schedule's files" for the header keys (T036);
`schedules.approved`, `schedules.paused_why`, `schedules.ended_by`
(T040); "`state.md`" for its cap (T048);
`schedule_run_ends.outcome`, `schedule_run_ends.note` (T051).

Constitution: no conflict. The plan's check passes each principle; the
one that carries the most weight here is VI, and each way a file's
words reach an agent has a test or an eval task (T024, T047, T055,
T060). Principle X: each isolation rule has a negative test (T004,
T013, T050, T062). The ADR is named by the plan and written in T003,
before any code.

Findings, fixed (in the file named, by the step that owns it):

1. Inconsistency (high), spec.md: the edge case "a person is removed"
   and FR-007 said the folder is removed with the person "as their
   memory is today". On main `sesh user remove` removes no data; the
   operator runs `memory forget_all`. Both now say the operator removes
   the folder with one command; T019 adds `sesh folder remove`.
2. Coverage gap (medium), tasks.md: FR-011's "an agent MUST NOT be
   able to replace a file whole" had no test. T022 now asserts no tool
   of an agent's takes a whole file's text.
3. Coverage gap (medium), tasks.md: FR-014's "no agent or person edits
   a list" had no test. T031 now refuses an `edit` of `INDEX.md`.
4. Coverage gap (medium), tasks.md: SC-004 names a backup taken after
   a forget. T035 now checks one.
5. Coverage gap (medium), contracts/schedule.md and tasks.md: the edge
   case that the person can forget a line of a schedule's state or log
   had no action. The contract gains "The person's forget" and T054
   builds it.
6. Coverage gap (low), tasks.md: the edge case of a long-term file
   edited past its limit on the server said the page tells the person.
   T032 now asserts it.
7. Underspecification (medium), contracts/schedule.md: the header's
   `on` and the record's `paused` could disagree. The contract now
   says `on` is the person's switch and moves `approved`, and a pause
   the gateway makes stays in the record.
8. Inconsistency (low), plan.md: the scope listed the doctor; no
   requirement or task touches it (the directory is made on first
   write, as for files). Removed from the plan.
9. Citation (low), tasks.md: the state's cap and the log note's length
   were not cited to data-model.md. T048 and T051 now cite them.

Findings, left as they are:

10. Ambiguity (low), spec.md SC-007 and SC-009: "under a minute" and
    "two taps" are judged by hand on the cards; no automated test
    counts taps. The card tests assert the buttons exist.
11. Measurement (medium), spec.md SC-002 and SC-006: both need a real
    model. The stub proves the mechanics (T002, T047, T055); the
    numbers are the owner's to run on his Mac (T066), as for specs
    104 and 108.
12. Size (medium): 66 tasks rewrite two features and add a core
    store. tasks.md splits delivery into three pull requests by story
    so each leaves CI green.

Not folded in, and named in spec.md under Assumptions, because the
owner parked them or has not chosen: something that groups schedules
into one piece of work; background upkeep of memory (specs/109);
scripts as detectors; feature events; recipes, a job's plan and sent
files in the folder.
