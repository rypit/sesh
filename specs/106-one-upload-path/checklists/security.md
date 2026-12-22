# Security and privacy checklist: One path for every file in sesh

**Purpose**: requirements quality for the parts of spec 106 that cross a trust boundary
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## The converter (untrusted)

- [x] CHK001 Is the converter's reach specified (network, secrets, filesystem)? [Completeness, contracts/converter.md §Limits, research R3]
- [x] CHK002 Is every field the gateway keeps from it named and typed? [Clarity, data-model.md, plan D4]
- [x] CHK003 Are its refusals mapped to the gateway's own words, never its text? [Clarity, contracts/converter.md, spec FR-006]
- [x] CHK004 Are size, pixel, page and time limits stated with numbers? [Measurability, spec Clarify scan]
- [x] CHK005 Is "nothing in a file runs" stated for macros and PDF JavaScript? [Coverage, spec US2 scenario 7]

## The store

- [x] CHK006 Is the bytes' ownership stated: the entry under the owner policy, the bytes in a folder the core picks from the transaction's owner? [Consistency, plan D1]
- [x] CHK007 Is another owner's id required to answer as an unknown one, in every action? [Coverage, spec FR-013]
- [x] CHK008 Is what the chat app is still asked (deleted or not; showing a handed-over file) bounded? [Clarity, spec FR-002]

## Location

- [x] CHK009 Is it stated where coordinates may and may not appear (summary, index, logs, audit)? [Completeness, spec FR-008, FR-012, data-model.md]
- [x] CHK010 Is the outbound strip required and its failure handled (nothing passed on)? [Edge case, contracts/converter.md §strip]
- [x] CHK011 Are place names explicitly out of scope, with no lookup outside? [Scope, spec Assumptions]

## Removal

- [x] CHK012 Is every Paperless artefact listed for removal, including its credential? [Completeness, research R6, spec FR-011]

## Notes

- Run 2026-12-22 with spec kit's checklist step; every item is answered by a section named beside it.
