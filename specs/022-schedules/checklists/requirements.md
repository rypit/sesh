# Specification Quality Checklist: Schedules

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-01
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

- Decided on 2026-12-01:
  - a scheduled run may make any change, asking as a chat does;
  - every schedule ends within 90 days, with an offer to extend a week
    before;
  - the chat is the surface for everything a schedule produces, with
    no separate inbox; the person chooses, when approving, between the
    chat they asked in and their main chat with that agent;
  - quiet hours, set by each person for themselves, hold a scheduled
    run's notifications, approval requests included, unless the person
    marked that schedule to ignore them.
- The gateway writing into Open WebUI's chats was verified against the
  pinned version (research R1), and its cost accepted.
- sesh's own components (the `schedule` connector, ntfy, the approvals
  listener, `sesh` commands) are named, as earlier specs name them.
- Testing on a real model is out of scope: the feature is accepted on
  the stub model (decided 2026-12-01). Issue #70 comes last.
