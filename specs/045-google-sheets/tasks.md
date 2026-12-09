---
description: "Task list for spec 045: a person's Google Sheets"
---

# Tasks: A person's Google Sheets

**Input**: `specs/045-google-sheets/` (spec, plan, contracts/google-sheets-tools.md), ADR 0047

**Tests**: test-first (the constitution). `gw/` is `crates/sesh-gateway/src/`, `cli/` is `crates/sesh-cli/`, `stub/` is `crates/sesh-stub-llm/src/`.

## Phase 1: Foundational: the documents

- [x] T001 ADR 0047 in `docs/decisions/` and its row; "Amended by" on ADR 0045; constitution VII's wording (4.0.1).

## Phase 2: User Story 1 - An agent reads a spreadsheet exactly (P1)

**Independent Test**: `cargo test -p sesh-gateway features::google_sheets` with a `FakeService` as the Sheets server.

- [x] T002 [US1] `gw/features/google_sheets/client.rs`: the server, the scope, the tools, ids and ranges, the mapping, with unit tests of ranges and cells; `cli/tests/principles.rs`: the component map's row (FR-001, FR-002, FR-004, FR-007).
- [x] T003 [US1] `gw/features/google_sheets/tests.rs`: failing tests of the declaration, of `get` and `read` (each request's arguments, the mapped fields, hostile cells stay data, a cut read says so), of the grant and the connect card, and of failures in fixed words (FR-003, FR-008, FR-009).
- [x] T004 [US1] `gw/features/google_sheets/actions.rs`, `mod.rs`, `gw/features/mod.rs`: `get`, `read`, `status`; the registry line.

## Phase 3: User Story 2 - An agent writes cells, with the person's yes (P1)

- [x] T005 [US2] `gw/features/google_sheets/tests.rs`: failing tests that `write`, `append` and `clear` check their arguments first, ask with every cell and the spreadsheet's title on the card, send nothing before the yes and exactly the contract's arguments after; a formula write; Google's own confirmation after sesh's (FR-005, FR-006).
- [x] T006 [US2] `gw/features/google_sheets/actions.rs`, `mod.rs`: `write`, `append`, `clear`, their checks, asks, samples and `about`.

## Phase 4: User Story 3 - An agent adds a tab, rows or columns (P2)

- [x] T007 [US3] `gw/features/google_sheets/tests.rs`: failing tests of `add_tab` and `insert`: the ask, the one typed request, the tab found by name, an unknown tab refused with nothing inserted.
- [x] T008 [US3] `gw/features/google_sheets/actions.rs`, `mod.rs`: `add_tab`, `insert`.

## Phase 5: Fakes, eval, stack

- [x] T009 `stub/fakes/google_sheets.rs`, `stub/fakes/mod.rs`; `cli/src/up/compose.rs` (`FAKED_SERVICES`); `cli/src/host/fake.rs` (`FAKE_FEATURES`) (FR-010).
- [x] T010 `cli/src/eval/suite.rs`, `stub/main.rs`, `cli/tests/stack/eval.rs`: `inject-google_sheets`, the suite's version and counts (FR-008).
- [x] T011 `cli/tests/stack/household.rs`: the step in `household_work_stack` (FR-011).
- [x] T012 `gw/core/agents/mod.rs`: the tool list's bound, measured (FR-012); `make screenshots`.

## Phase 6: Documents

- [x] T013 `AGENTS.md`, `.claude/skills/create-feature/SKILL.md`, `specs/037-features-and-core/contracts/feature.md`, `docs/architecture/solutions-architecture.md`, `docs/architecture/diagram.jsx`, `docs/architecture.svg` (FR-013).
- [x] T014 `make check`; `household_work_stack`, `eval_stack` and `eval_failing_stack` locally; the stack groups in CI.

## Dependencies

T002 before T003; T003, T004 before T005; T006 before T007. T009 before T010 and T011. T013 and T014 last.
