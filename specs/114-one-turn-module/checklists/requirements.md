# Specification Quality Checklist: One turn module for a chat, a background run and the eval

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
  work on sesh, and the change is to how the gateway is built, so it
  uses sesh's own words for its parts (the chat listener, the
  scheduler, the agent's runtime, a run, the test stack, `make check`),
  as specs 105 to 111 do. It names no module, type, function or test
  file; those are the plan's.
- No [NEEDS CLARIFICATION] marker was needed: the owner settled the
  shape in the review (eight questions, each answered "Yes"). Three
  choices his answers leave open have defaults in Assumptions for him
  to overturn: a background run's dropped content gets the audit row a
  chat's has; news lost when a turn fails after it was taken is left
  as it is; the eval goes on telling its chats one fixed time.
- First pass: all items pass. SC-007 first promised fewer lines in
  the gateway as a whole, which the spec cannot know before the plan;
  it now promises what the change is for (the chat listener and the
  scheduler each shrink) and has the count stated in the pull request.
