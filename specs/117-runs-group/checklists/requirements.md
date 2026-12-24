# Specification Quality Checklist: The runs group: one place decides which runs an agent is in, and its jobs run side by side

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-23
**Feature**: [spec.md](../spec.md)

## Content Quality

- [x] No implementation details (languages, frameworks, APIs)
- [x] Focused on user value and business needs
- [x] Written for non-technical stakeholders
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [x] Scope is clearly bounded
- [x] Dependencies and assumptions identified

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [x] No implementation details leak into specification

## Notes

- The readers of this spec are the owner and the coding sessions that
  work on sesh, and most of the change is to how the gateway is built,
  so it uses sesh's own words for its parts (the chat listener, the
  scheduler, the agent's runtime, a run, a sitting, the gate, the test
  stack), as specs 105 to 114 do. It names no module, type, function
  or test file; those are the plan's.
- No [NEEDS CLARIFICATION] marker was needed: the owner settled the
  shape in the review (five questions "Yes", then parallel jobs, "Yes
  but default to 3"). What his answers leave open has a default in the
  requirements and is asked in the clarify step: the limit's bounds
  and that it is one number for the install; that one piece of work
  never has two runs at once; what happens to a call that names no run
  when several are going; that an agent's one browser is used by one
  run at a time; and that the eval's gateway stays at one run at a
  time.
- First pass: two items failed and were fixed. "Requirements are
  testable": FR-023 said "a slow look" with no number; it now says no
  more often than every two seconds, and SC-003 measures it.
  "Scope is clearly bounded": the spec did not say whether a place
  that comes free is filled at once; Assumptions now says it is
  filled at the next pass, as an agent's next run is today.
- Second pass: all items pass.
