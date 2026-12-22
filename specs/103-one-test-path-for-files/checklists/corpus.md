# Requirements Quality Checklist: the corpus and its one test path

**Purpose**: unit tests for the spec's English: are the requirements on the corpus, the one test and the real services complete, clear and consistent?
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## Completeness

- [x] CHK001 Is every group of fixture named, with at least the kinds a person sends (photos from a phone, office files, scans)? [FR-004]
- [x] CHK002 Is every step a file takes in sesh today named in the one test, from arrival to the audit log? [FR-005]
- [x] CHK003 Is what happens to a file the real services refuse said (Open WebUI at upload, Paperless at filing)? [Edge Cases, US3 scenarios 2, 3]
- [x] CHK004 Is how a new kind of file is added said? [US2, quickstart]
- [x] CHK005 Are the owner's own asks (metadata, OCR) traced to rows that record today's behaviour? [SC-001, US2 scenario 3, data-model.md]

## Clarity

- [x] CHK006 Is "the same steps" defined as one list, the same for every row? [FR-005]
- [x] CHK007 Are the corpus's limits numbers (256 KB, 2 MB)? [FR-002]
- [x] CHK008 Is what `real` holds, and when it is checked or only printed, exact? [FR-008, data-model.md]

## Consistency

- [x] CHK009 Does FR-009 (no behaviour changes) agree with every task touching only tests, fixtures, the script and the fake router? [FR-009, tasks.md]
- [x] CHK010 Do the spec, plan and research agree on where the real services run (`household_stack`) and why? [Assumptions, plan D3, research R4]
- [x] CHK011 Do the counts agree everywhere (28 files, 3 made, 31 rows)? [SC-003, plan, data-model.md]

## Acceptance criteria quality

- [x] CHK012 Can SC-002 be checked by one edit and one run? [quickstart "See a difference"]
- [x] CHK013 Is the stack step's cost to CI measured and said? [plan Performance Goals]

## Notes

- CHK013 found the stack step makes `household_stack` the longest group (about 17 minutes for a pull request); said in the plan and in the stack tests' table, and listed for the owner in the pull request.
