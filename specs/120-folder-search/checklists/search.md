# Search Requirements Checklist: Search across each person's folder

**Purpose**: check that the requirements for labelled search are complete, clear and testable before building
**Created**: 2026-12-25
**Feature**: [spec.md](../spec.md)

## Completeness

- [x] CHK001 Is every file of a person's folder either given a label or named as left out? [Completeness, Spec FR-001, FR-011]
- [x] CHK002 Is what a result names (page, schedule, skill, day, time) said for each label? [Completeness, Spec FR-002]
- [x] CHK003 Are files that no longer read as their kind covered? [Edge Case, Spec FR-005, Edge Cases]
- [x] CHK004 Is an ended schedule's place in search said? [Completeness, Spec US2 scenario 5]
- [x] CHK005 Is every way a file changes (action, run, edit, hand edit, recovery) required to keep search in step? [Completeness, Spec FR-012]

## Clarity

- [x] CHK006 Is "memory line" one label, with the page named, and is that consistent across the spec? [Clarity, Clarifications]
- [x] CHK007 Is the grouping of a schedule's three labels defined so a search can name all three? [Clarity, Spec FR-003]
- [x] CHK008 Is it unambiguous that before a turn and recall stay memory lines only? [Clarity, Spec FR-004]

## Consistency

- [x] CHK009 Do the acceptance scenarios of US3 and US4 agree with FR-004 on what comes before a turn? [Consistency]
- [x] CHK010 Does the owner's choice to index state and log (Clarifications) match FR-006 and FR-007? [Consistency]

## Measurability

- [x] CHK011 Can SC-001 to SC-004 be checked by a test with no real model? [Measurability]
- [ ] CHK012 Can SC-005 be measured in CI? [Measurability, Gap: measured on the owner's Mac only]
- [ ] CHK013 Can SC-006 be measured in CI? [Measurability, Gap: the recall benchmark needs a real model]

## Security and isolation

- [x] CHK014 Is a negative test required for each new label across two people? [Coverage, Spec FR-015]
- [x] CHK015 Is it required that results are data and the tool's words say who wrote each label? [Spec FR-016]
- [x] CHK016 Is it required that no passage, title or query reaches the audit log? [Spec FR-017]
- [x] CHK017 Is it said that being searchable gives no agent a new way to write? [Assumptions]

## Notes

- CHK012 and CHK013 stay open: both are the owner's to run on his Mac, as spec 119's benchmark was.
