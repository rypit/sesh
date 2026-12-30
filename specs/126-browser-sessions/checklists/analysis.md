# Analysis: spec 126 (spec kit's analyze step)

Run on 2026-12-30 over spec.md, plan.md, tasks.md, research.md,
data-model.md, the two contracts and quickstart.md, against the
constitution.

## Findings, and what was done

| ID | Severity | Finding | Done |
| --- | --- | --- | --- |
| M1 | Medium | FR-004 and FR-019 say an agent is never given the picture, the site or the address, and no task tested it | T010 tests that nothing the agent is given at or after an end holds them |
| M2 | Medium | the edge case "an agent removed since" had no task | T006 refuses a grant whose agent is no longer its owner's |
| M3 | Medium | a run ending while the person is in control was an edge case with no test | T010 tests the hand-back and the window's `ended` |
| M4 | Medium | FR-015's "nobody has watched it" didn't say what watching is | FR-015 and the Clarifications say it: a card or larger window of it open on any device of the person's |
| L1 | Low | FR-016 (a site the person drove on after starting again) rested on today's takeover test alone | T029 tests it after `again` |
| L2 | Low | SC-002's three seconds had no number behind it in a task | T010 holds the tender's period to at most 2 seconds |
| L3 | Low | T010 said "after a run ends" without the ways a run ends (FR-002) | T010 names finished, failed and cancelled |

The findings were in the thread's own artifacts and are fixed through
the skills that own them (the spec by clarify, the tasks by tasks).

## Coverage

Every FR-001 to FR-021 and SC-001 to SC-008 has at least one task:
FR-001 T003 to T005; FR-002 T010, T015, T016, T025; FR-003 T010, T015;
FR-004 T010, T011; FR-005 T012, T019; FR-006 T004, T006, T011; FR-007
T023, T025; FR-008 T011, T014, T017, T018; FR-009 T011; FR-010 T021,
T037; FR-011 T006, T012; FR-012 T023 to T026; FR-013 T023, T025;
FR-014 T027, T031, T033; FR-015 T028, T032; FR-016 T029; FR-017 T027;
FR-018 T027; FR-019 T010, T023; FR-020 T009, T022, T041; FR-021 T004
to T007. SC-001 and SC-003 T011; SC-002 T010, T016; SC-004 T023;
SC-005 T027; SC-006 T028, T030; SC-007 T037; SC-008 T012. No task is
unmapped. Every field of `sessions` in data-model.md is cited by T003
(and `sessions.persons` by T027, `sessions.site`, `sessions.address`
and `sessions.picture` by T010).

Constitution: no conflict. The kept picture and address are new
household data in the gateway's store and ADR 0119's (T002).
