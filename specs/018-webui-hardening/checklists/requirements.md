# Specification Quality Checklist: Open WebUI hardening

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-11-30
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

- As in earlier sesh specs, the spec names sesh's own components and
  commands (the chat relay, `sesh up`, `sesh doctor`, `agent-main`) and
  the Open WebUI version it pins: they are the product's vocabulary, not
  implementation choices. How images are blocked (a page policy or
  rewriting in the relay) is left to the plan.
- Research done while writing the spec, against the Open WebUI v0.13.5
  package and its frontend source maps: the message renderer shows every
  markdown image with `allowExternal` (US3's premise holds); terminals,
  machines and Tether have no on/off switch (machines and terminals are
  admin-added connections, `MACHINE_CONNECTIONS`; Tether's tools need
  tool servers); Open WebUI can set a content-security policy from its
  environment (`CONTENT_SECURITY_POLICY`).
- No clarification questions were needed: Automations, Notes, Calendar,
  Tether models and links have recorded defaults in Assumptions.
- Revised after review: people keep writing their own skills (text, never
  run). What is turned off is the model's built-in tools that create or
  change skills (`create_skill`, `update_skill_files`, offered per model
  entry under `builtinTools.skills`), and skill sharing. With the
  built-in skill tools off, Open WebUI v0.13.5 puts a person's skill text
  straight into the prompt (`utils/middleware.py`, the skills block). The
  relay also removes any tools Open WebUI offers in a request to an agent
  (FR-006b).
