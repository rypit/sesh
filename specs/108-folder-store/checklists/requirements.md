# Specification Quality Checklist: Each person has a folder

**Purpose**: check the spec is complete and testable before building.
**Created**: 2026-12-22 **Feature**: [spec.md](../spec.md)

## Content quality

- [x] Written from what the person and the owner see and do; how is in the plan.
- [x] Every mandatory section is filled.
- [x] What is in and out of this spec is said (spec, "What this spec covers").

## Requirement completeness

- [ ] No open questions remain. **Open**: the three open choices in plan.md
      wait for the owner; the spec marks its proposed answers as such.
- [x] Each requirement is testable and named by a task (checklists/analysis.md).
- [x] Success criteria are measurable and compare with main on the same model (SC-001, SC-002), speed and memory use (RAM) alike, with no pass bar (the owner's choice).
- [x] Every user story has an independent test and acceptance scenarios.
- [x] Edge cases are listed, each with a task.
- [x] Assumptions are written down (the model, "current main", the turn budget).

## The owner's rules

- [x] Built through speckit: spec, clarifications, plan, research, data model, contracts, tasks, analysis, this checklist.
- [x] The benchmark against main is designed in from the start and lands on main first (US1, Phase 2).
- [x] Open WebUI stays the chat; nothing here changes how a chat reaches the gateway.
- [x] Every Doc decision of 2026-12-22 is carried over or listed as out of scope (checklists/analysis.md, "The Doc's decisions").
- [x] No word "taint"; the project name is lowercase.

## Constitution

- [x] Each principle is checked in plan.md, with the repository boundary of ADR 0003.
- [x] Each adopted component (gix, the calendar parser, gitleaks's rules) is reached by one module, with a component map task (T011).
- [x] Each isolation rule has a negative test task (T012, T013, T017).
- [x] An ADR is planned (T001), since the storage boundary and the component map change.
- [x] Sharing amends principle IV: T100 (constitution MAJOR, ADR 0105) comes before its code.
