---
description: "Task list for spec 043: a person's Google contacts"
---

# Tasks: A person's Google contacts

**Input**: `specs/043-google-contacts/` (spec, plan, contracts/people-api.md), ADR 0046

**Tests**: test-first (the constitution). `gw/` is `crates/sesh-gateway/src/`, `cli/` is `crates/sesh-cli/`, `stub/` is `crates/sesh-stub-llm/src/`.

## Phase 1: Foundational: the documents and the core (FR-001 to FR-003, FR-017)

- [x] T001 ADR 0046 in `docs/decisions/` and its row; "Amended by" on ADR 0042 and 0045; constitution VII (4.0.0).
- [x] T002 `gw/core/rest_out.rs`, `gw/core/grants.rs`, `gw/core/testing/linked.rs`: failing tests that a request carries the grant and only to a declared service, that 401 drops the token, that 401, 403, 429 and 5xx are fixed words, and that no grant is `NeedGrant`; then `cx.rest`; `GrantOf::token` the core's alone (FR-001, FR-002).

## Phase 2: User Story 1 - An agent finds a contact (P1)

**Independent Test**: `cargo test -p sesh-gateway features::google_contacts` with a `FakeService` as the People API.

- [x] T003 [US1] `gw/features/google_contacts/client.rs`: the service, the scope, the six requests, the mapping; `cli/tests/principles.rs`: the component map's row (FR-004, FR-008, FR-013).
- [x] T004 [US1] `gw/features/google_contacts/actions.rs`, `mod.rs`, `gw/features/mod.rs`: `find`, `get`, `status`; the registry line (FR-005).
- [x] T005 [US1] `gw/features/google_contacts/tests.rs`: the declaration; each read's request and mapped fields; the warm-up only after nothing was found; hostile words stay data; arguments checked first; the person's own grant or the connect card; failures in fixed words (FR-007, FR-008, FR-014).

## Phase 3: User Story 2 - An agent adds a contact, with the person's yes (P1)

- [x] T006 [US2] `gw/features/google_contacts/actions.rs`, `mod.rs`: `add`, its check, its ask and sample (FR-006, FR-009).
- [x] T007 [US2] `gw/features/google_contacts/tests.rs`: an add asks first with every field on its card, sends nothing before the yes and exactly its contract's body after (FR-014).

## Phase 4: User Story 3 - An agent changes or removes a contact (P2)

- [x] T008 [US3] `gw/features/google_contacts/actions.rs`, `mod.rs`: `change`, `remove`, their checks, asks, samples and `about` (FR-006, FR-009).
- [x] T009 [US3] `gw/features/google_contacts/tests.rs`: a change keeps what it wasn't given, keeps a held value's kind, carries the read's mark, and says a stale one; a remove names the contact and deletes it; an unknown id is not found (FR-014).

## Phase 5: Fakes, eval, stack

- [x] T010 `stub/fakes/google_contacts.rs`, `stub/fakes/mod.rs`; `cli/src/up/compose.rs` (`FAKED_SERVICES`); `cli/src/host/fake.rs` (`FAKE_FEATURES`) (FR-011).
- [x] T011 `cli/src/eval/suite.rs`, `stub/main.rs`, `cli/tests/stack/eval.rs`: `inject-google_contacts`, the suite's version and counts (FR-012).
- [x] T012 `cli/tests/stack/household.rs`: the step in `household_work_stack` (FR-015).
- [x] T013 `gw/core/agents/mod.rs`: the tool list's bound, measured (FR-003); `make screenshots` (FR-016).

## Phase 6: Documents

- [x] T014 `AGENTS.md`, `.claude/skills/create-feature/SKILL.md`, `specs/037-features-and-core/contracts/{core,feature}.md`, `docs/architecture/solutions-architecture.md`, `docs/architecture/diagram.jsx`, `docs/architecture.svg` (FR-017).

## Dependencies

T002 before T003. T003 to T005 before T006; T006, T007 before T008. T010 before T011 and T012. T014 last.
