---
description: "Task list for spec 042: one client a person, for every grant at an authority"
---

# Tasks: One client a person, for every grant at an authority

**Input**: `specs/042-one-client-a-person/` (spec, plan), ADR 0045 d7

**Tests**: test-first (the constitution). `gw/` is `crates/sesh-gateway/src/`, `cli/` is `crates/sesh-cli/`.

## Phase 1: User Story 1 - A person types their client once (P1)

**Independent Test**: `cargo test -p sesh-gateway core::grants`.

- [x] T001 [US1] `gw/core/testing/linked.rs`: two more test features with a grant, one at `linked_thing`'s authority and one at another; `linked_many()`.
- [x] T002 [US1] `gw/core/grants/tests.rs`: a failing test that a client saved on one feature's card is there for another at the same authority, for no other person and no other authority, and that the second's consent is its own (FR-001 to FR-003).
- [x] T003 [US1] `gw/core/credentials.rs`, `gw/core/grants.rs`: `client_key(authority, owner)`; `grant_keys` takes the grant. `gw/core/testing/conformance.rs` and the three Google features' tests store the client where it now is.

## Phase 2: User Story 2 - Forgetting the client is said plainly (P2)

- [x] T004 [US2] `gw/core/grants/tests.rs`: a failing test that Disconnect is one feature's, and that Forget the client disconnects every feature at that authority (revoked, audited by owner and feature), leaves another authority's and another person's alone, and says so on the card (FR-004).
- [x] T005 [US2] `gw/core/grants.rs`, `gw/core/cards/connect.rs`: `grant_forget_client`; the confirmation's words.

## Phase 3: The stack and the documents

- [x] T006 `cli/tests/stack/support.rs`, `cli/tests/stack/household.rs`: sam's client is typed once; Docs and Mail connect with Connect alone, and typing one again is refused (FR-007).
- [x] T007 [P] `docs/decisions/0045-google-returns-through-its-mcp-servers.md` (d7), `AGENTS.md`, `specs/037-features-and-core/contracts/core.md`, `docs/architecture/solutions-architecture.md` (FR-008).
- [x] T008 `cli/src/eval/mod.rs`: the eval types its person's client once; `make screenshots`; `make check`; `household_work_stack` locally; the stack groups in CI.
