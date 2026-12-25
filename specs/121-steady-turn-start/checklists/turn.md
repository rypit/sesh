# Turn Requirements Checklist: A chat turn that starts the same way each time

**Purpose**: check that the requirements for a steady turn start are complete, clear and testable before building (reviewer, before the pull request)
**Created**: 2026-12-25
**Feature**: [spec.md](../spec.md)

## Completeness

- [x] CHK001 Is every part of a turn's request (system text, history, context, time, notices, latest message) given a place? [Completeness, Spec FR-006 to FR-009]
- [x] CHK002 Is the cut defined both with the model's limit known and without? [Completeness, Spec Edge Cases, FR-003]
- [x] CHK003 Is what the agent gets in place of the found lines said? [Completeness, Spec FR-001, FR-011]
- [x] CHK004 Is a background run's request covered as well as a chat's? [Completeness, Spec FR-010, US2 scenario 3, US4 scenario 3]
- [x] CHK005 Are the turns that still read again named (a cut moving, memory changing, the latest exchange)? [Completeness, Spec Assumptions, Edge Cases]

## Clarity

- [x] CHK006 Is "share" defined so that it doesn't change with the context or the conversation? [Clarity, Spec Key Entities; research R3]
- [x] CHK007 Is "back to half" stated as a bound a test can check (at most half the share after a move)? [Clarity, Spec FR-003]
- [x] CHK008 Is "the same place with the same words" for the context tied to nothing it holds changing and the cut not moving? [Clarity, Spec FR-008]
- [x] CHK009 Is the order of the latest message's opening (time, notices, words) unambiguous, also for a one-message chat? [Clarity, Spec Edge Cases; contracts/turn.md]

## Consistency

- [x] CHK010 Do the owner's three answers (Clarifications) match FR-003, FR-007 and FR-008 and US3, US4? [Consistency]
- [x] CHK011 Does the spec keep the context out of the system text everywhere it moves it (F8)? [Consistency, Spec US3 scenario 3, FR-008]
- [x] CHK012 Do the latest-message and first-message rules agree with "the latest message is always kept" and "a cut history starts at one of the person's messages"? [Consistency, Spec FR-005]

## Acceptance Criteria Quality

- [x] CHK013 Is SC-001 measurable without the owner's machine (9 turns in 10, over a simulated chat)? [Measurability, Spec SC-001]
- [x] CHK014 Is SC-004 marked as the owner's check on his machine, apart from what the tests prove? [Measurability, Spec SC-004]

## Scenario and Edge Case Coverage

- [x] CHK015 Is a single message larger than the share covered? [Edge Case]
- [x] CHK016 Is a history that opens with a posted result (not the person's) covered? [Edge Case]
- [x] CHK017 Is an edited earlier message named as outside sesh's reach? [Edge Case]
- [x] CHK018 Is a chat whose memory changes every turn covered? [Edge Case]

## Security and Trust

- [x] CHK019 Is the risk of a notice imitated in the person's text considered, and is it said that nothing rests on a notice? [Security; research R5]
- [x] CHK020 Is it said that the runtime's cut and placing carry no guarantee of the gateway's? [Security; plan Constitution I]

## Dependencies & Assumptions

- [x] CHK021 Is the reliance on the server's own prefix cache stated as an assumption, with what happens on a server without one? [Assumption; plan Constitution IX]
- [x] CHK022 Is the chat app's unchanged history and system text stated as an assumption, with the operator's part when it isn't? [Assumption]
- [x] CHK023 Is the need for an ADR named, with what it amends? [Dependency; plan Constitution Check, research R8]

## Notes

- Reviewed in this session against spec.md, plan.md, research.md,
  data-model.md, contracts/turn.md and tasks.md: every item passes.
