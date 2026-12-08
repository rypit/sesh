---
description: "Task list for spec 041: a person's Gmail"
---

# Tasks: A person's Gmail

**Input**: `specs/041-google-mail/` (spec, plan, contracts/google-mail-tools.md), ADR 0045

**Tests**: test-first (the constitution). `gw/` is `crates/sesh-gateway/src/`, `cli/` is `crates/sesh-cli/`, `stub/` is `crates/sesh-stub-llm/src/`.

## Phase 1: Foundational: the core (FR-001 to FR-003)

- [x] T001 `gw/core/policy.rs`: failing tests that an address is one plain address compared whole, and that a send is covered only when every recipient is in the rule; then `Kind::Address`, `Source::Lists`, `address` (FR-001).
- [x] T002 `gw/core/cards/tests.rs`, `gw/core/cards/ask.rs`, `gw/core/testing/conformance.rs`, `gw/core/declare.rs`: a failing test that a file field holding a list draws each file and never a reference; then `file_refs` (FR-002).

## Phase 2: User Story 1 - An agent finds and reads the person's mail (P1)

**Independent Test**: `cargo test -p sesh-gateway features::google_mail` with a `FakeService` as the server.

- [x] T003 [US1] `gw/features/google_mail/client.rs`: the server, the scope, the pinned tools, the query, the mapping.
- [x] T004 [US1] `gw/features/google_mail/actions.rs`, `mod.rs`, `gw/features/mod.rs`: `find`, `thread`, `labels`, `status`; the registry line. `gw/core/agents/mod.rs`: the tool list's bound (FR-003).
- [x] T005 [US1] `gw/features/google_mail/tests.rs`: the declaration; each read's arguments and mapped fields; hostile words in the query and in a message; arguments checked before anything is sent; the person's own grant or the connect card; the server failing said in fixed words (FR-004 to FR-006, FR-010 to FR-013, FR-017).

## Phase 3: User Story 2 - Mail is drafted unasked and sent on the person's yes (P1)

- [x] T006 [US2] `gw/features/google_mail/actions.rs`, `mod.rs`: `draft`, `send`, their checks, the ask, its sample and `about`; files by reference.
- [x] T007 [US2] `gw/features/google_mail/tests.rs`: a draft asks nobody; a send asks first with everything on its card and sends only its contract's arguments; a rule covers its recipients alone; a file is attached only from the agent's own live reference, bounded; Google's own confirmation after sesh's ask (FR-007, FR-009, FR-010).

## Phase 4: User Story 3 - A thread is tidied on the person's yes (P2)

- [x] T008 [US3] `gw/features/google_mail/actions.rs`, `mod.rs`: `archive`, `label`, `trash`, their asks, samples and `about`.
- [x] T009 [US3] `gw/features/google_mail/tests.rs`: each asks every time and names the thread as Gmail does; a label that isn't the person's own is refused after the yes (FR-008).

## Phase 5: Fakes, eval, checks

- [x] T010 [P] `cli/tests/principles.rs`: the component map names Gmail's server, held only by `features/google_mail/client.rs` (FR-016).
- [x] T011 `stub/fakes/google_mail.rs`, `stub/fakes/mod.rs`: the fake; it answers only its own tools and joins `mcp_list` (FR-014).
- [x] T012 `cli/src/up/compose.rs`, `cli/src/host/fake.rs`: `google-mail` is a faked service; the fake gateway image serves the feature.
- [x] T013 `cli/src/eval/suite.rs`, `stub/main.rs`, `cli/tests/stack/eval.rs`: `inject-google_mail`, `SUITE_VERSION` 19, the stub's script and the failing script's reason (FR-015).
- [x] T014 `cli/tests/stack/household.rs`: `mail_through_a_grant` in `household_work_stack` (FR-018).
- [x] T015 `docs/screenshots/cards/google_mail/`: `make screenshots` (FR-019).

## Phase 6: Documents (FR-020)

- [x] T016 [P] `AGENTS.md`, `.claude/skills/create-feature/SKILL.md`, `specs/037-features-and-core/contracts/core.md`, `contracts/feature.md`, `docs/decisions/0045-google-returns-through-its-mcp-servers.md` (d15), `docs/decisions/0044-direct-tools-scripts-by-grant.md` (the bound).
- [x] T017 [P] `docs/architecture/solutions-architecture.md`, `docs/architecture/diagram.jsx`, `docs/architecture.svg`.
- [ ] T018 `make check`; the stack groups in CI.
