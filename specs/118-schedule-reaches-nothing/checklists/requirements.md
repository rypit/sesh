# Specification Quality Checklist: A schedule reaches nothing outside: the gateway's page watcher is removed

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
  work on sesh, and the change removes a part of the gateway, so it
  uses sesh's own words for its parts (a feature, its declaration, the
  core, the scheduler, the egress port, the browser, the stub, the
  stack groups), as specs 105 to 117 do. It names `schedule`, `news`,
  `job`, `library` and `memory` because the owner's ask is about which
  features reach what. It names no module, type, function or test
  file; those are the plan's.
- No [NEEDS CLARIFICATION] marker is used. The owner settled the
  removal in the thread ("should be deleted", "Split it"). The two
  choices his words leave open each have a default under Assumptions
  and are put to him in the clarify step: whether the core's "any
  public host" goes with its only user, and whether a scheduled run is
  handed what it reported last time in this change, in the next, or
  not at all.
- First pass: one item failed and was fixed. "Scope is clearly
  bounded": the spec did not say whether the rule for a public address
  (used by the egress port, the browser and `news`) is touched; FR-006
  and story 2's scenario 6 now say it stays.
- Second pass: all items pass.
