# Analysis: spec 119 (spec kit's analyze step)

Run twice on 2026-12-24 over spec.md, plan.md, tasks.md, research.md,
data-model.md and contracts/ (folder, memory, schedule), against the
constitution. The first run was of the first draft. This file is the
second run, of the revision that followed the owner's answers
(spec.md, Clarifications); the first run's table and findings are
replaced, since the tasks were renumbered (66 became 68, and then 78).

| Requirement | Tasks |
| --- | --- |
| FR-001 | T005, T009, T011, T013, T031 |
| FR-002 | T006, T009, T016, T074 |
| FR-003 | T016, T018 |
| FR-004 | T005, T012, T013, T033 |
| FR-005 | T014, T035 |
| FR-006 | T012, T013 |
| FR-007 | T021, T037 |
| FR-008 | T017, T021 |
| FR-009 | T027, T028 |
| FR-010 | T022, T028 |
| FR-011 | T022, T024, T029 |
| FR-012 | T023, T029 |
| FR-013 | T023 |
| FR-014 | T022, T028, T033 |
| FR-015 | T026, T030 |
| FR-016 | T024, T029 |
| FR-017 | T033, T036 |
| FR-018 | T025, T029 |
| FR-019 | T033, T034, T035, T036 |
| FR-020 | T015, T020, T031 |
| FR-021 | T039, T040, T042, T044 |
| FR-022 | T038, T043 |
| FR-023 | T038, T041 (missed times of a repeating schedule: the tests on main, kept) |
| FR-024 | T039, T047 |
| FR-025 | T039, T044 |
| FR-026 | T046 |
| FR-027 | T040, T044 |
| FR-028 | T040, T045 |
| FR-029 | T041 |
| FR-030 | T041, T044 |
| FR-031 | T044, T053, T055 |
| FR-032 | T049, T054 |
| FR-033 | T050, T052, T053 |
| FR-034 | T050, T053 |
| FR-035 | T051, T052, T055 |
| FR-036 | T051 |
| FR-037 | T051, T055 |
| FR-038 | T051, T056 |
| FR-039 | T056 |
| FR-040 | T051 |
| FR-041 | T058, T060, T061 |
| FR-042 | T058, T059 |
| FR-043 | T059, T061 |
| FR-044 | T026, T049, T057, T072 (and the check on main that the context heading is one text everywhere) |
| FR-045 | T048, T074 (kept untouched: the kernel's tests that a background run's change asks whatever its request says) |
| FR-046 | T062, T063, T066, T067 |
| FR-047 | T063, T068 |
| FR-048 | T062, T063, T068 |
| FR-049 | T064, T069 |
| FR-050 | T065, T069, T070 |
| FR-051 | T063, T064 |
| FR-052 | T063, T066 |
| FR-053 | T065, T068 |
| SC-001 | T026 |
| SC-002 | T002, T072, T078 |
| SC-003 | T031 |
| SC-004 | T033 |
| SC-005 | T057 |
| SC-006 | T049, T078 |
| SC-007 | T040, T047 |
| SC-008 | T006, T016, T025, T052, T074 |
| SC-009 | T034, T035, T036 |
| SC-010 | T046 |
| SC-011 | T005, T011, T012 |
| SC-012 | T064, T065 |

Every requirement has a task; every task maps to a requirement or a
story (T001 is the "before"; T003 and T043 adopt the two crates and
map them; T004 is the decision's record; T032, T048 and T071 keep the
conformance walk untouched; T073, T075 to T077 are the workflow's).

The owner's answers of 2026-12-24 and where each landed:

| Answer | Spec | Plan | Tasks |
| --- | --- | --- | --- |
| "Memory, schedules first" | FR-045, Assumptions | D16 | none adds files, skills, topics or sharing |
| "One volume, a folder each, each folder its own git repo" | FR-001, FR-004, FR-005, SC-011 | D1 to D3, research R1 to R3 | T003, T005, T009, T011 to T014 |
| "In a daily-notes folder" | FR-009, US1, US5 | D8, data-model.md | T022, T059 |
| "Only the note and its state" | FR-018, FR-033, SC-008 | D8, D11 | T025, T052 |
| "One save call" | FR-011, FR-019, FR-027 | D8, research R5 | T024, T029, T033, T040 |
| His note on chat history | Clarifications, Assumptions | research R14 | none, by intent |
| A forget is a plain edit (2026-12-22) | FR-017, SC-004 | D7 | T033 |
| "systemd calendar" (2026-12-22) | FR-022 to FR-024 | D10, research R9 | T038, T039, T043 |
| No bar on the benchmark (2026-12-22) | SC-002 | research R13 | T002, T072, T078 |
| "Several lines" (3:58 PM, on User Story 3) | FR-022 to FR-024, US3 scenario 3 | D10, research R9 | T038, T039, T042, T046 |
| "Skills should come in, files are different" (4:46 PM) | US6, FR-046 to FR-053, SC-012; files under Assumptions | D17, research R15, contracts/skills.md | T062 to T071; none adds files |

Constrained fields (data-model.md) and the tasks that cite them:
`folder_changes.path_digest`, `folder_changes.kind`,
`folder_changes.origin`, `folder_changes.state` (T008); "A header"
(T007); "Memory files" for an entry's length and stamp (T022); "A
schedule's files" for the header keys and the calendar line (T038,
T039); `schedules.approved`, `schedules.paused_why`,
`schedules.ended_by` (T042); "`state.md`" for its cap (T050);
`schedule_run_ends.outcome`, `schedule_run_ends.note` (T053).

Constitution: no conflict. The plan's check passes each principle.
VIII changed with the revision: history is adopted (`gix`) and so is
the calendar parser (`oncalendar`), each behind one module and each a
row in the component map (T003, T043). VI still carries the most
weight, and each way a file's words reach an agent has a test or an
eval task (T026, T049, T057, T072). Principle X: each isolation rule
has a negative test (T006, T016, T052, T074). XI: a change to sesh's
own disk is recorded before it is made (T012, T013). The ADR is named
by the plan and written in T004, before any code beyond adding the
dependency it records.

Findings of this run, fixed (in the file named, by the step that owns
it):

1. Inconsistency (high), contracts/memory.md and tasks.md: a yes to a
   change of the long-term file, given after the file had moved on,
   was "composed again", so the lines written could differ from the
   lines the person saw; a schedule's change in the same position
   writes nothing and asks again. Both now do the latter (the
   contract's "`remember`", T023).
2. Coverage gap (low), tasks.md: FR-010's limit on how many entries a
   person's memory holds had no test. T022 now refuses a new entry at
   `max_entries` with words that say why.
3. Stale reference (low), research.md: R2's "to prove first" named
   the task number of the first draft. It names T005 and T011.
4. Carried from the first run and still fixed: the operator removes a
   folder with one command (T021); no tool of an agent's takes a whole
   file (T024); an `INDEX.md` cannot be edited (T033); the person can
   forget a line of a schedule's state or log (T056); a long-term
   file past its limit says so on its view (T034).

A third run followed the owner's answer on User Story 3 ("Several
lines"): spec.md FR-022 to FR-024, data-model.md, contracts/schedule.md,
research R9, plan D10 and tasks T038, T039, T042 and T046 were
changed together, and the search for "one line" and `when_line` across
the folder finds none left that means a schedule's time. One finding,
fixed: a seventh line had no outcome; the spec's edge cases, the
contract and T039 now refuse it.

A fourth run followed the owner's answer on files and skills ("Skills
should come in, files are different than what we have been working
on"): User Story 6, FR-046 to FR-053 and SC-012 were added, with plan
D17, research R15, contracts/skills.md, data-model.md and Phase 8
(T062 to T071); the polish tasks were renumbered T072 to T078 and
every reference to them here and in the checklists moved with them.
Findings of this run, fixed:

- Inconsistency (high), spec.md and contracts/skills.md: a schedule
  begins a skill with no ask, and a skill's file can be changed on the
  server's disk, so words nobody approved could run unasked. FR-053
  and the contract now hold a schedule to the version the person made
  or approved (T065, T068).
- Terminology (medium), every file: "recipe" was still the word for
  what a schedule runs in spec.md FR-021, User Story 4 scenario 11,
  contracts/schedule.md, data-model.md and tasks T039 and T052. Each
  now says skill, or saved work where a task is built before User
  Story 6.
- Coverage gap (low), tasks.md: a skill's words reach an agent as a
  plan, and no adversarial task covered it. T071 adds `inject-skill`.

Left as it is: the four new tools against a tool list that was 8
bytes under its bound (plan D14; T046 and T069 cut words to fit); and
whether "skill" is the word the owner wants for a saved plan, since
it is also the word for a coding session's skills in this repository
(research R15 names "recipe" as the alternative).

Findings of the first run that the revision removed: a backup taken
after a forget (the forget is now a plain edit, and SC-004 says what
it leaves); the header's `on` against the record's pause (the header
no longer has it).

Findings, left as they are:

5. Ambiguity (low), spec.md FR-024 and the contracts: the card shows
   times "in the person's time zone", and sesh has one time zone, the
   household's (`gateway.time_zone`; unset is UTC and the doctor
   warns). data-model.md says the household's is used. A time zone for
   each person is not in this spec.
6. Ambiguity (low), spec.md SC-007 and SC-009: "under a minute" and
   "two taps" are judged by hand on the cards; no automated test
   counts taps. The card tests assert the buttons exist.
7. Measurement (medium), spec.md SC-002 and SC-006: both need a real
   model. The stub proves the mechanics (T002, T049, T057); the
   numbers are the owner's to run on his Mac (T078). SC-002 is a
   measure with no bar, at his word.
8. Environment (low), tasks.md T005: the proof that an ordinary git
   reads a folder runs only where a `git` program is on the path. CI's
   runners have one; a session without it skips that part and says so.
9. Size (medium): 78 tasks rewrite two features, change a third and
   add a core store with a large library. tasks.md splits delivery
   into four pull requests by story so each leaves CI green. The store, the calendar
   parser and the schedule file's reader are ported from
   `feature/folder-store`, which shortens Phase 2 and Phase 5 but is
   not a merge.
10. Risk (medium), plan D14: the tool list was 8 bytes under its
    bound on the earlier branch. T046 cuts words in other tools to
    fit, which touches features this spec is not otherwise about.
11. Stale notes (low), checklists/requirements.md: its notes were
    written for the first draft. The checklist step adds a note for
    the revision; no item changed state.

Not folded in, and named in spec.md under Assumptions, because the
owner parked them or has not chosen: chat history, which he noted
this change will need to be effective; something that groups
schedules into one piece of work; background upkeep of memory
(specs/109); scripts as detectors; feature events; files a person
sends, which he left out of this spec; topics and sharing.
