# Requirements Checklist: builds that match

**Purpose**: Unit tests for the requirements' wording: are the stamp, the check and `make setup` specified completely and testably?
**Created**: 2026-12-27
**Feature**: [spec.md](../spec.md)

## Completeness

- [x] CHK001 Is every image the check covers named, for setup, up, eval and the doctor? [Completeness, research R5, contracts/build-check.md]
- [x] CHK002 Is what `make setup` does on a failed build stated? [Completeness, FR-002, contracts/make-setup.md]
- [x] CHK003 Is stub mode's path through `make setup` stated? [Completeness, FR-003]
- [x] CHK004 Is the stamp of a build with no git stated? [Edge Case, data-model.md Build stamp]

## Clarity

- [x] CHK005 Is "match" defined exactly, including `none`? [Clarity, data-model.md]
- [x] CHK006 Are the refusal's words given, with both stamps and the fix? [Clarity, contracts/build-check.md]
- [x] CHK007 Is "before changing anything" testable (no file written, no container started)? [Measurability, SC-002, T015]

## Consistency

- [x] CHK008 Do the spec's edge cases and the tasks cover the same places the rule applies? [Consistency, analysis A1]
- [x] CHK009 Does the CI label use the same stamp the test binary computes? [Consistency, research R6]

## Scenario coverage

- [x] CHK010 Is an image that isn't on the machine covered (not a mismatch)? [Coverage, data-model.md Mismatch]
- [x] CHK011 Is a stub install built with only some images covered? [Coverage, research R5]

## Notes

- Checked items were found answered in the artifacts named.
