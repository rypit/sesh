# Specification Quality Checklist: Agents that know who they are and who they help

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
  - an agent's id and display name are split, and the display name
    defaults to `sesh`;
  - identity is configuration from the operator, written by the
    gateway, never memory;
  - agents are configurable, with defaults that need no configuration;
  - nothing extracts facts in the background: a memory is still one
    explicit call by the model.
- Assumed, and open to change in `/speckit-clarify`:
  - the agent may mark a fact for the profile itself (the alternative:
    only the person does);
  - the operator, not the person, sets the display name, persona and
    user settings;
  - the limits (20 profile facts, 2,000 characters, a 500-character
    persona, a 32-character display name).
- Whether the relay can add the gateway's memory note to a chat reply
  is for planning to confirm.
- sesh's own components (the `memory` connector, the relay, the chat
  app, `sesh` commands) are named, as earlier specs name them.
