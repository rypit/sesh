# Requirements Checklist: the operation record and the proof of a step

**Purpose**: Check the requirements of spec 105 are complete, clear and testable before building
**Created**: 2026-12-21
**Feature**: [spec.md](../spec.md)

## Completeness

- [x] CHK001 Is every way a change ends (done, refused, asked to connect or confirm, commit failed, restart) given a state? [Spec FR-002, Edge Cases]
- [x] CHK002 Is who may get past the hold stated (the person, the operator)? [Spec FR-004]
- [x] CHK003 Is which providers carry an id named, and what happens with none? [Spec FR-005, US3]
- [x] CHK004 Is how long records are kept stated? [Spec FR-008]

## Clarity

- [x] CHK005 Is "the same call" defined (owner, feature, action, digest)? [Spec FR-004]
- [x] CHK006 Is "looked at the result" defined (a read after the change, in the step, that brought something new)? [Spec FR-006, Clarifications]
- [x] CHK007 Is "reaches outside" defined as phase 1 defines it? [Spec Assumptions]

## Safety and privacy

- [x] CHK008 Is it stated that the record keeps no call content? [Spec FR-001, Edge Cases]
- [x] CHK009 Is the record under the owner's row-level security? [Spec FR-008]
- [x] CHK010 Is it stated that the hold only refuses more and never the person? [Spec FR-004, Plan Constitution Check]

## Measurability

- [x] CHK011 Can each success criterion be checked by a test without a real provider? [Spec SC-001 to SC-005]
