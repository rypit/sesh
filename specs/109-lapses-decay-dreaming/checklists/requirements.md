# Specification Quality Checklist: Passing facts lapse, search favours what is newer, and a nightly dream suggests what to do

**Purpose**: check the spec is complete and testable before planning.
**Created**: 2026-12-25 **Feature**: [spec.md](../spec.md)

## Content quality

- [x] Written from what the person and the owner see and do; how is in the plan.
- [x] Built on main as specs/119 and specs/120 left it; nothing they settled is reopened.
- [x] Every mandatory section is filled.
- [x] What is in and out is said, with why learned dates and feature notes are out.

## Requirement completeness

- [ ] No open questions remain. **Open**: the proposed answers in the
      spec's 2026-12-25 session wait for the owner (plan, "Choices for
      the owner", eight left after the owner's answer on lapsed entries).
- [x] Each requirement is testable.
- [x] Success criteria are measured beside main with no bar, as the owner asked on 2026-12-22.
- [x] Every user story has an independent test and acceptance scenarios.
- [x] Edge cases are listed.
- [x] Assumptions are written down.

## The owner's rules

- [x] Written through speckit.
- [x] Mechanisms first: storage is specs/119's; this spec adds only an until day to the stamp, a weight to search and a kind of run.
- [x] A background run writes only the day's note and its state: a dream writes nothing; the person's tick makes each change.
- [x] Open WebUI stays the chat.
- [x] No word "taint"; the project name is lowercase.
