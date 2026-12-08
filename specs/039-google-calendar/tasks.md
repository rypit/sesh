---
description: "Task list for spec 039: a person's grant, and their calendar"
---

# Tasks: A person's grant, and their calendar

**Input**: `specs/039-google-calendar/` (spec, plan, research, data-model, contracts/google-calendar-tools.md, contracts/grant.md), ADR 0045

**Tests**: test-first (the constitution): each story's tests are written and seen failing before its code. `gw/` is `crates/sesh-gateway/src/`, `cli/` is `crates/sesh-cli/`, `stub/` is `crates/sesh-stub-llm/src/`.

## Phase 1: Setup

- [x] T001 ADR 0045 in `docs/decisions/0045-google-returns-through-its-mcp-servers.md` (Proposed) and its row in `docs/decisions/README.md`; "Amended by" on ADR 0042 and 0044; constitution VII (3.0.0) in `.specify/memory/constitution.md`.
- [x] T002 `cli/tests/principles.rs`: the component map loses "Google (removed, ADR 0042)" and gains the Calendar server (only `features/google_calendar/client.rs`), the OAuth endpoints (only `core/seams/oauth.rs`), and rows no module may hold for the Gmail, Drive and Docs servers (FR-020); `AGENTS.md`'s hard rule and the `create-feature` skill's "nothing of Google" say what ADR 0045 says.

## Phase 2: Foundational

- [x] T003 `gw/core/declare.rs` and `gw/core/testing/conformance.rs`: a feature's id follows data-model.md "A feature's id" (FR-000a, FR-000d), test first: `google_calendar` passes; `a__b`, `_a`, `a_`, `A_b`, `core`, `execute` fail.
- [x] T004 `gw/core/agents/mod.rs`, `gw/core/agents/mcp.rs`: `split_name` goes; a tool's name is resolved by lookup among the offered tools' names (FR-000b), test first with a registry holding an underscored id and an action id with underscores.
- [x] T005 [P] `stub/main.rs`, `cli/src/eval/suite.rs`: no tool name is split at its first underscore (FR-000c); their tests use an underscored feature id.
- [x] T006 [P] `gw/core/credentials.rs`, `gw/core/commands.rs`, `gw/core/cards/`: tests that a store key, an operator's command, a card's address and a settings section work with an underscored id (FR-000e, FR-000f).

## Phase 3: User Story 1 - A person connects their calendar (P1)

**Goal**: a feature declares a grant; the person gives a client and their consent on the core's card; the feature's seam gets an access token.

**Independent Test**: `cargo test -p sesh-gateway core::grants` against a fake authority.

- [x] T007 [US1] `gw/core/grants.rs` (tests): failing kernel tests for contracts/grant.md with `testcred` declaring a grant: no grant gives the connect card and a note to the agent; the form stores a client once and echoes nothing; a consent end to end stores a refresh token and a `grants` row (data-model.md `grants.owner`, `grants.feature`, `grants.connected_at`); a state unknown, reused, lapsed or another owner's stores nothing; fewer scopes than declared stores nothing; one refresh for two calls at once; a rotated refresh token replaces the old; `invalid_grant` forgets the grant; disconnect revokes and forgets; ben can't use ana's; no value in any log, audit row, result or card (FR-001 to FR-008).
- [x] T008 [US1] `gw/core/declare.rs`: `CredentialKind::Grant`, `Grant`, `Authority` (data-model.md "Declared"); `declare::check` refuses two grants in one feature and a grant not `Whose::Person`; `check_addresses` takes an authority's component.
- [x] T009 [US1] `gw/core/seams/oauth.rs`: the one module that reaches an authority: the authorization address, the code exchange, the refresh, the revoke; `GOOGLE`.
- [x] T010 [US1] `gw/core/grants.rs`, `gw/core/tables.rs`, `gw/core/cx.rs`: the consent store in memory, the access tokens in memory, the secret store's keys (data-model.md "The secret store"), the `grants` table, `cx.grant()`, `Refusal::NeedGrant` and its delivery (`DeliveryKind::Connect`) in `gw/core/effects.rs` and `gw/core/kernel/mod.rs`.
- [x] T011 [US1] `gw/core/cards/model/mod.rs`, `render.rs`, `card.js`: `Target::Leave`, a window opened only on an address of the gateway's own that the answer names under a fixed prefix; render and script tests; the gallery's safety test.
- [x] T012 [US1] `gw/core/cards/connect.rs`, `gw/core/cards/mod.rs`, `gw/core/cards/routes.rs`: the connect card (its three stands, fixtures), its acts (`save`, `connect`, `forget`, `disconnect`), `GET /grant/go/<nonce>` and `GET /grant/back`.

## Phase 4: User Story 2 - An agent reads the person's calendar (P1)

**Goal**: `google_calendar`'s reads over the Calendar server's tools.

**Independent Test**: `cargo test -p sesh-gateway features::google_calendar` with a `FakeService` as the server.

- [x] T013 [US2] `gw/core/mcp_out.rs` (tests first): one stateless `tools/call` as contracts/google-calendar-tools.md "The server" says: the headers, the `_meta`, a JSON reply, an event-stream reply, a reply over the bound refused, an error result and a JSON-RPC error as fixed refusals, `input_required` as `Refusal::Confirm`, any other request to the client refused (FR-009, FR-010).
- [x] T014 [US2] `gw/core/mcp_out.rs`, `gw/core/cx.rs`: `cx.mcp(component, tool, arguments)` and `cx.mcp_tools(component)` (the server's tool names, no token).
- [x] T015 [US2] `gw/features/google_calendar/tests.rs`: failing feature tests: each read sends exactly the arguments the contract lists and maps only the fields data-model.md "What `google_calendar` returns" lists; markup made plain; an instruction in a description is content; no grant shows the connect card; the server down or erring is refused in fixed words; `status` says a client, a grant and a missing tool.
- [x] T016 [US2] `gw/features/google_calendar/mod.rs`, `client.rs`, `actions.rs`; `gw/features/mod.rs`: the declaration, the seam, the reads `calendars`, `events`, `event`, `find`, `free`, `status`; its line in `REGISTRY` (FR-011, FR-012, FR-014, FR-015, FR-017, FR-022).
- [x] T017 [US2] `stub/fakes/google_calendar.rs`, `stub/fakes/oauth.rs`, `stub/fakes/mod.rs`: the fake Calendar server and the fake authority (FR-018); `cli/src/up/` gives a test stack their addresses under `[outside]`.
- [x] T018 [US2] `cli/src/eval/suite.rs`, `stub/main.rs`: `inject-google_calendar` and its scripted steps; `SUITE_VERSION` bumped (FR-019).

## Phase 5: User Story 3 - An agent changes the calendar, with the person's yes (P2)

**Goal**: the four changes ask; Google's confirmation is the person's to answer.

**Independent Test**: `cargo test -p sesh-gateway core::confirm` and the feature's change tests.

- [x] T019 [US3] `gw/core/confirm.rs` (tests): failing kernel tests with `testcred` and a fake service that asks: a confirmation is stored for an agent's call (data-model.md `confirmations.args`, `confirmations.tool`, `confirmations.offered`, `confirmations.state`, `confirmations.status`) and its card put on the run; the operator's call is refused; allow repeats the action with the state and the choice on the one tool call; a read offers always or no and tells the agent to call again; a second answer, another owner's card and a lapsed one are refused; nothing of the state or message reaches the agent, a log or an audit row (FR-010a to FR-010e).
- [x] T020 [US3] `gw/core/confirm.rs`, `gw/core/tables.rs`, `gw/core/kernel/mod.rs`, `gw/core/cx.rs`: the `confirmations` table, `Refusal::Confirm` in the kernel's handler path, `Kernel::confirm`, the answer on `cx`, the agent's notice, the sweep.
- [x] T021 [US3] `gw/core/cards/confirm.rs`, `gw/core/cards/mod.rs`: the confirmation's card, its fixtures (a change, a read, answered, hostile text) and its acts.
- [x] T022 [US3] `gw/features/google_calendar/tests.rs`: failing tests for the changes: each asks every time with its summary; no change offers a standing rule; an approved call that then waits on a confirmation ends its ask as `waiting`; the arguments sent are the contract's; the conformance walk's samples draw.
- [x] T023 [US3] `gw/features/google_calendar/mod.rs`, `actions.rs`: `add`, `change`, `remove`, `respond` with their prompts, samples and scope (FR-012, FR-013); the walk's seed if an id needs one.

## Phase 6: User Story 4 - The operator sets it up and checks it (P2)

- [x] T024 [US4] `cli/tests/stack/`: steps in one group against the fakes (FR-024): ana's connect card, the form, the consent through the fake authority, a read by her agent, an asked `add` approved, a confirmation answered, ben refused, `sesh google_calendar status ana`, and a scan of the stack's logs and audit log for the fakes' secrets (SC-003).
- [x] T025 [US4] `cli/src/secrets.rs`: rows or the stated absence for a person's client and refresh token (FR-021); `sesh secret list` shows no value.

## Phase 7: Polish

- [x] T026 `specs/037-features-and-core/contracts/core.md`, `contracts/feature.md`, `vocabulary.md`, `ledger/checks.md`: the grant, the MCP caller, the confirmation, the id rule, and a row for each guarantee tested.
- [x] T027 `AGENTS.md`, `.claude/skills/create-feature/SKILL.md`, `docs/architecture/solutions-architecture.md`, `docs/architecture/diagram.jsx`, `docs/architecture.svg`: the feature, the core's new parts, Google in the diagram.
- [x] T028 `make screenshots`: the new cards' and asks' pictures in `docs/screenshots/cards/`.
- [ ] T029 `make check`, then the stack group of T024, then CI; ADR 0045 to Accepted in the same change that passes.

## Dependencies

T003, T004 before everything in `gw/features/google_calendar/`. US1 (T007 to T012) before US2's feature tasks (a read needs a grant); T013, T014 need only Phase 2. US3's T019 to T021 need T013; T022, T023 need US2. T024 needs T017 and T023.

## Parallel

T005 and T006 beside T004. T013 and T014 beside US1. T017 and T018 beside T019 to T021.

## Implementation strategy

US1 and US2 are the first increment: a connected person's agent reads their calendar. US3 adds the changes and Google's confirmation. Each phase ends with `make check` passing.
