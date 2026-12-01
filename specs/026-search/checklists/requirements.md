# Specification Quality Checklist: Search across everything a person has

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

- Decided by the household on 2026-12-01: one search for all kinds of
  thing, full text and meaning combined, with reranking; files and
  memories first, more later.
- Recorded under Assumptions rather than left open: memory moves onto
  the index in this feature; `memory.recall` stays; mail, calendar,
  feeds and web pages aren't copied into the index; no stemming; search returns passages and doesn't
  write answers.
- Added by the household on 2026-12-01: an item may carry an optional
  time to live, after which it is left out of results and pruned.
- Decided by the household on 2026-12-01: the inference layer serves
  the embedding and reranking models, behind aliases; sesh's own
  embedding container is removed; this feature depends on specs/025.
- The targets in SC-001, SC-002 and SC-005 are first guesses to be
  confirmed against the fixture set in the plan.
- Numbering: `main` holds up to `specs/024`, ADR 0031 and schema step 6
  (checked 2026-12-01, no open pull requests); 025 with ADR 0032 is the model channel; this feature takes 026,
  ADR 0033 and step 7; files is 027, ADR 0034, step 8.
