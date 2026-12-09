---
description: "Task list for spec 040: a person's Google Drive files and documents"
---

# Tasks: A person's Google Drive files and documents

**Input**: `specs/040-google-docs/` (spec, plan, contracts/google-docs-tools.md), ADR 0045

**Tests**: test-first (the constitution). `gw/` is `crates/sesh-gateway/src/`, `cli/` is `crates/sesh-cli/`, `stub/` is `crates/sesh-stub-llm/src/`.

## Phase 1: Foundational: a read's answer at the service (FR-001)

- [x] T001 `gw/core/confirm/tests.rs`, `gw/core/testing/linked.rs`: a failing test that nothing is read on a read's answer, that the agent's next same call carries it once and no other call does, and that the card offers "Allow once" when the service offers no tool-wide answer (`Asks::PeeksOnce`).
- [x] T002 `gw/core/tables.rs`, `gw/core/confirm.rs`, `gw/core/kernel/mod.rs`: an allowed read keeps its state; `confirm::take` in its own transaction before an agent's read of a feature with a grant; the sweep clears a lapsed state.
- [x] T003 `docs/decisions/0045-google-returns-through-its-mcp-servers.md` d9 says so.

## Phase 2: User Story 1 - An agent finds and reads the person's files (P1)

**Independent Test**: `cargo test -p sesh-gateway features::google_docs` with a `FakeService` as each server.

- [x] T004 [US1] `gw/features/google_docs/tests.rs`: the declaration; each read's arguments and mapped fields; the query's escaping with hostile words; arguments checked before anything is sent; the person's own grant or the connect card; the servers failing said in fixed words; a shared file's read waiting for the person (FR-003, FR-004, FR-007 to FR-011, FR-015).
- [x] T005 [US1] `gw/features/google_docs/client.rs`: the two servers, the scopes, the pinned tools, the query, the mapping, the window.
- [x] T006 [US1] `gw/features/google_docs/actions.rs`, `mod.rs`, `gw/features/mod.rs`: `find`, `recent`, `read`, `status`; the registry line.

## Phase 3: User Story 2 - A document is written only on the person's yes (P1)

- [x] T007 [US2] `gw/features/google_docs/tests.rs`: every change asks first and sends only its contract's arguments; the edit's card names the document as Drive does; only a Google Doc out of the trash is edited; Google's own confirmation after sesh's ask (FR-005, FR-006).
- [x] T008 [US2] `gw/features/google_docs/actions.rs`, `mod.rs`: `create`, `append`, `replace`, their checks, asks, samples and `about`.

## Phase 4: Fakes, eval, checks

- [x] T009 [P] `cli/tests/principles.rs`: the component map names Drive's and Docs' servers, held only by `features/google_docs/client.rs`; Gmail's markers stay held by none (FR-014).
- [x] T010 `stub/fakes/google_docs.rs`, `stub/fakes/mod.rs`, `stub/fakes/google_calendar.rs`: the fake of both servers; each fake answers only its own tools and `mcp_list` lists them all (FR-012).
- [x] T011 `cli/src/up/compose.rs`, `cli/src/host/fake.rs`: `google-drive` and `google-docs` are faked services; the fake gateway image serves the feature.
- [x] T012 `cli/src/eval/suite.rs`, `stub/main.rs`, `cli/tests/stack/eval.rs`: `inject-google_docs`, `SUITE_VERSION` 18, the stub's script and the failing script's reason (FR-013).
- [x] T013 `cli/tests/stack/household.rs`: `drive_files_through_a_grant` in `household_work_stack` (FR-016).
- [x] T014 `docs/screenshots/cards/google_docs/`: `make screenshots` (FR-017).

## Phase 5: Documents (FR-018)

- [x] T015 [P] `AGENTS.md`, `.claude/skills/create-feature/SKILL.md`, `specs/037-features-and-core/contracts/core.md`, `contracts/feature.md`.
- [x] T016 [P] `docs/architecture/solutions-architecture.md`, `docs/architecture/diagram.jsx`, `docs/architecture.svg`.
- [x] T017 `make check`; the stack groups in CI.
