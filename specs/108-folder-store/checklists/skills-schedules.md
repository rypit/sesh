# Requirements Checklist: skills and schedules as files (pull request 3)

**Purpose**: check that what US6, US7 and FR-040 to FR-049 ask is
complete, clear and testable before building (speckit-checklist).
**Created**: 2026-12-22 **Feature**: [spec.md](../spec.md)

## Completeness

- [x] CHK001 Is what a skill's file holds said, part by part, with its limits? [FR-044, contracts/folder.md]
- [x] CHK002 Is it said who may save, read, change and remove a skill, and which of those ask? [FR-041, FR-044, FR-045, contracts/tools.md]
- [x] CHK003 Is it said where a skill's counts live and when they go? [FR-045]
- [x] CHK004 Is every key of a schedule's file named, with which are required and which exclude each other? [FR-048, contracts/folder.md]
- [x] CHK005 Is it said what of a schedule stays in Postgres, and why it is not in the file? [Clarifications, research R13]
- [x] CHK006 Is what happens to the file at each end of a schedule's life said (cancelled, end date, a one-off's firing)? [FR-047]
- [x] CHK007 Is the unreadable-file case covered for both a skill and a schedule? [US6 scenario 5, US7 scenarios 2 and 6]
- [x] CHK008 Is it said what the approval card shows for a new schedule and for a change to one? [US7 scenarios 4 and 5]

## Clarity

- [x] CHK009 Is "the version the person approved" defined so a test can check it? [FR-046: the blob the yes wrote]
- [x] CHK010 Is "too often" a number the operator sets, with how it is checked? [FR-048: `min_minutes`, the next times when written]
- [x] CHK011 Are the daylight-saving rules stated as behaviour, not by naming the library? [FR-049]
- [x] CHK012 Is "a file that is no plan" bounded by a contract, not left to the parser? [contracts/folder.md, research R12]
- [x] CHK013 Is "in any run" spelled out for an agent's edit (a chat's, a schedule's, a job's)? [US6 scenario 3, T063]

## Consistency

- [x] CHK014 Do the spec, the contracts and the data model agree on the schedule row's new columns and reasons? [data-model.md]
- [x] CHK015 Does every place that said recipe for this spec's behaviour now say skill? [analysis, finding 3]
- [x] CHK016 Do the contract's file examples obey the contract's own rules (`run` and a body, the comment)? [analysis, finding 6]
- [x] CHK017 Is the tool list's bound accounted for by the new tools? [analysis, finding 7]

## Coverage of the unhappy paths

- [x] CHK018 A stale version, a `find` that isn't there or is there twice, for both edits? [contracts/tools.md, Refusals]
- [x] CHK019 Two names that make one file name, and a name of no letters? [Edge cases]
- [x] CHK020 A removed skill that a schedule still names? [US6 scenario 6]
- [x] CHK021 A restart between a one-off's firing and its run's end? [Edge cases]
- [x] CHK022 Another person's skill or schedule, from every surface? [FR-060]

## The owner's rules

- [x] CHK023 Schedules say when in systemd's calendar format, with a `tz:` line (owner, 2026-12-22).
- [x] CHK024 No `plans/` folder; a job's plan stays in its record (owner, 2026-12-22).
- [x] CHK025 Built as if fresh: the old tables' columns go, nothing is carried over, no alias for recipe.
- [x] CHK026 Cards fit one phone screen and keep the plain look; pictures are made again.
- [x] CHK027 No word "taint"; the project name is lowercase.
- [ ] CHK028 The ten choices of plan.md are the owner's to read; the pull request stays a draft until he has.

## Open

CHK028 only.
