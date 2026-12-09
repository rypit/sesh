---
description: "Task list for spec 038: direct tools, scripts by grant"
---

# Tasks: Direct tools, scripts by grant

**Input**: `specs/038-direct-tools/` (spec, plan, research, data-model, contracts/tools.md), ADR 0044, issue 112

**Tests**: test-first (the constitution): each story's tests are written and seen failing before its code. `gw/` is `crates/sesh-gateway/src/`, `cli/` is `crates/sesh-cli/`.

## Phase 1: Setup

- [x] T001 ADR 0044 in `docs/decisions/0044-direct-tools-scripts-by-grant.md` (Accepted) and its row in `docs/decisions/README.md`; "Amended by" on ADR 0004, 0017 and 0043.

## Phase 2: Foundational

- [x] T002 `crates/sesh-core/src/lib.rs`: `Agent.scripts` (data-model.md `Agent.scripts`), with a parse and round-trip test (omitted when false).
- [x] T003 `gw/core/declare.rs`: `check` refuses a feature id with an underscore and two tools of one name (data-model.md `Tool.name`), test first.
- [x] T004 `gw/core/agents/mod.rs`: `tools(registry, agent, chat)` from `offered` (data-model.md `Tool.name`, `Tool.description`, `Tool.inputSchema`), `split_name`, and `MAX_TOOL_LIST_BYTES` with its test over every registered feature (FR-007).

## Phase 3: User Story 1 - An agent calls its tools directly (P1)

**Goal**: `tools/list` is the offered actions; a call is one `Kernel::act`.

**Independent Test**: `cargo test -p sesh-gateway core::agents` with no executor used.

- [x] T005 [US1] `gw/core/agents/tests.rs`: failing tests for contracts/tools.md: the list by agent and run kind; a direct call's reply (`result`, `told`, `notices`, the header, the cut); no run; a tool not offered in a background run refused and audited; an unknown name; an ask that holds and is pointed at; cancellation.
- [x] T006 [US1] `gw/core/agents/mcp.rs`: `Surface::direct`, the shared ask-watching loop, `list_tools` and `call_tool` by name; remove `search` and `describe` here and in `gw/core/agents/mod.rs`, and the TypeScript rendering in `gw/core/input.rs` with their tests (FR-019).
- [x] T007 [US1] `gw/core/testing/`: the conformance walk's tool surface goes through the direct path (FR-017); `every_registered_feature_conforms` passes.
- [x] T008 [P] [US1] `crates/sesh-core/src/identity.rs`: the block says the agent calls its tools (FR-012), tests updated first.
- [x] T009 [P] [US1] `runtime/src/`: tools and tests speak of the gateway's tools, not `execute` (FR-013).

## Phase 4: User Story 2 - A default install runs no model-written code (P1)

**Goal**: no grant, no executor, no executor network, no executor port.

**Independent Test**: the CLI's unit tests for the overlay and the doctor; `household_stack` with no `executor-*`.

- [x] T010 [US2] `gw/core/agents/tests.rs`, `gw/core/ports/tests.rs`: failing tests: `execute` without the grant refused and audited and not listed; `/call` for an ungranted agent refused and audited; no executor listener without an address.
- [x] T011 [US2] `gw/core/agents/mcp.rs`, `gw/core/agents/call.rs`, `gw/core/ports.rs`: the grant checked at `execute` and `/call`; the executor port bound only where listed (FR-009, FR-010).
- [x] T012 [US2] `cli/src/up/compose.rs`, `cli/src/up/mod.rs`, `crates/sesh-core/src/layout.rs`: executors, their networks and `executor_listen` only for granted agents, tests first (FR-009).
- [x] T013 [US2] `cli/src/doctor/mod.rs`, `cli/src/doctor/network.rs`, `cli/src/doctor/minimum.rs`, `cli/src/minimum_versions.rs`: the checks expect an executor only for a granted agent (FR-018), tests first.

## Phase 5: User Story 3 - The operator grants an agent scripts (P2)

**Goal**: `--scripts` gives one agent `execute` and an executor.

**Independent Test**: the CLI's agent tests; the grant's stack steps.

- [x] T014 [US3] `cli/src/agent.rs`, `cli/src/main.rs`: `sesh agent add --scripts`, `sesh agent set <id> --scripts on|off`, shown by `list` (FR-008), tests first.
- [x] T015 [US3] `gw/core/agents/tests.rs`: a granted agent lists `execute` after its tools and runs a two-call script; ADR 0004's negative tests still pass (FR-011).
- [x] T016 [US3] `crates/sesh-stub-llm/src/main.rs`: every scripted step is a plan (its script and its direct calls); steps counted, not tool results; the script only when `execute` is offered (FR-014), unit tests first.
- [x] T017 [US3] `cli/tests/stack/`: every group's agents ungranted but one group's granted agent beside an ungranted one (research R8); the stack helpers call tools directly.

## Phase 6: User Story 4 - The eval says what scripts are worth (P2)

**Goal**: `sesh eval` direct by default; `--scripts` with the grant; `compare` tells them apart.

**Independent Test**: the eval's unit tests; `eval_stack`.

- [x] T018 [US4] `cli/src/eval/score.rs`, `cli/src/eval/mod.rs`, `cli/src/eval/run_loop.rs`: "in one turn" (research R6); setups as direct calls; tests first.
- [x] T019 [US4] `cli/src/eval/mod.rs`, `cli/src/eval/store.rs`, `cli/src/eval/suite.rs`, `cli/src/main.rs`: `--scripts`, the eval project's executor only with it, the run's `scripts` (data-model.md `Eval run.scripts`) printed by `show` and `compare`; `SUITE_VERSION` bumped (FR-015, FR-016).
- [x] T020 [US4] `cli/tests/stack/eval.rs`: the eval passes both ways in stub mode (SC-004).

## Phase 7: Polish

- [x] T021 [P] `.specify/memory/constitution.md`: principle I's wording, version 2.3.1 (PATCH), the sync report.
- [x] T022 [P] `docs/architecture/solutions-architecture.md`, `docs/architecture/diagram.jsx`, `docs/architecture.svg`: the executor per granted agent.
- [x] T023 [P] `AGENTS.md`, `README.md`, `specs/037-features-and-core/contracts/core.md` §14, `specs/037-features-and-core/contracts/feature.md`, `specs/037-features-and-core/vocabulary.md`, `.claude/skills/create-feature/SKILL.md`: direct tools and the grant (FR-020, SC-005).
- [x] T024 `make check` passes.
- [x] T025 Every stack group passes in CI.

## Dependencies

- Phase 2 before every story. US1 before US2 (the grant check sits in US1's handler). US2 and US3 before T017. US3's T016 before US4.
- [P] tasks touch files no other open task touches.

## Implementation Strategy

US1 alone is a working gateway (scripts still on for everyone until
T011). US2 makes the default safe; US3 and US4 bring the stub, the
stack and the eval over. Commit after each phase.
