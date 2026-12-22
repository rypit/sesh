# Requirements Quality Checklist: runs, sittings and the prompt

**Purpose**: unit tests for the spec's English: are the requirements on runs, sittings and what reaches the model complete, clear and consistent?
**Created**: 2026-12-21
**Feature**: [spec.md](../spec.md)

## Completeness

- [x] CHK001 Is every way a run can end named, with what a job does on each? [Completeness, Spec §Key Entities, FR-002, FR-009]
- [x] CHK002 Is it said what happens to a tool call in flight when a run makes way? [Edge Cases]
- [x] CHK003 Is it said which runs make way (only the chatting agent's own background run)? [FR-001, US1 scenario 4]
- [x] CHK004 Is every step kind's tool list stated, including `wait` (no model)? [FR-005, Edge Cases]
- [x] CHK005 Is the agent without scripts covered for `execute`? [Edge Cases]

## Clarity

- [x] CHK006 Is "at once" for making way measurable? [SC-001: within 2 s in the harness]
- [x] CHK007 Is "the reads" defined (read actions, and changes that only read in a job)? [Plan D3]
- [x] CHK008 Is the place of the time line exact (opens the latest user turn, before the context block)? [FR-007, Plan D4]

## Consistency

- [x] CHK009 Do FR-002 and the edge case on repeated making way agree (not a try, not one of the try's sittings, counted in the job's sittings)? [FR-002, Edge Cases, Clarifications]
- [x] CHK010 Does FR-004 keep "one background run per agent and none during that agent's chat" from specs/093 and AGENTS.md? [Consistency]
- [x] CHK011 Does FR-006 leave the gateway's refusal as the control, as constitution I requires? [Constitution I]

## Acceptance criteria quality

- [x] CHK012 Can SC-004 be checked without a model (two system prompts compared byte for byte)? [Measurability]
- [x] CHK013 Is SC-006 marked as the owner's, not CI's? [Measurability]

## Dependencies and assumptions

- [x] CHK014 Is the assumption that dropping the request stops the runtime's turn written down, with where it is confirmed? [Assumptions; runtime/src/agent.js passes `request.signal` to `streamText`]
- [x] CHK015 Is the prompt-cache gain marked as inferred, not measured? [Assumptions, checklists/requirements.md Notes]
