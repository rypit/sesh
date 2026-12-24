# Specification Quality Checklist: A folder for each person: what sesh knows and what it is asked to do on a schedule are plain files

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-24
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
  work on sesh, so it uses sesh's own words for its parts (the
  gateway, an agent, a run, a chat, a card, an ask, a schedule, a
  recipe, the audit log), as specs 105 to 118 do. It names the files
  in a person's folder (`MEMORY.md`, `people/`, `topics/`, `notes/`,
  `schedules/<name>/schedule.md`, `state.md`, `log.md`) because the
  person reads them and their names are part of what is asked for. It
  names no module, table, type, function, crate or test file; those
  are the plan's. How earlier versions are kept, where the folder sits
  on the server and what the agent's tools are called are left to the
  plan on purpose.
- No [NEEDS CLARIFICATION] marker is used. The owner settled the
  direction ("folder structure should be the primary way it stores
  and remembers things", "work like muse", "Start from main", a fresh
  spec from the research). The choices his words leave open each have
  a default in the spec and are listed under Assumptions; the largest
  are put in the clarify step and then to him with the comparison
  against specs/108: whether a change to the long-term file asks,
  whether something groups schedules into one piece of work, whether
  the gateway writes the day's ledger, and whether recipes and sent
  files move into the folder.
- First pass: two items failed and were fixed.
  - "Scope is clearly bounded": the first draft did not say whether
    files a person sends, recipes and a job's plan move into the
    folder. Assumptions now says they stay where they are and names
    it as the owner's choice.
  - "Requirements are testable and unambiguous": "a run may write its
    state" did not say what happens to a state larger than a run can
    be handed. FR-032 and FR-033 now give a cap, and the edge cases
    say an over-large state is refused and the old one stands.
- Second pass: all items pass.
- What rests on Muse's own account of itself is marked unverified
  under Assumptions, and no requirement depends on it.
- Revision of 2026-12-24, after the owner's answers (spec.md,
  Clarifications): all items were checked again and none changed
  state. The folder's names are now `memory/MEMORY.md`,
  `memory/people/`, `memory/subjects/`, `memory/daily-notes/` and
  `schedules/<name>/`. Three things the first note left to the plan
  are now in the spec because the owner chose them in words: the
  folder is a directory on the gateway's one volume, its history is
  git, and a schedule says when in systemd's calendar format. They
  are named as what the person and the operator see (a folder, a
  history an ordinary git reads, a line in a file they can open), and
  the spec still names no module, table, type, function, crate or
  test file.
- Second revision of 2026-12-24: User Story 6 (skills) was added at
  the owner's word and files left out at his word; all items were
  checked again and none changed state. The folder's names now
  include `skills/<name>.md`.
