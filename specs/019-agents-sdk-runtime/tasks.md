---
description: "Task list for feature 019: Agents SDK runtime"
---

# Tasks: Agents SDK runtime

**Input**: `specs/019-agents-sdk-runtime/` (spec, plan, research, data-model, contracts, quickstart)

**Tests**: required (constitution X). Each unit test is written failing first, and each stack step before the code it checks.

## Phase 1: Setup

- [x] T001 ADR `docs/decisions/0027-agents-sdk-runtime.md` (supersedes 0012, amends 0002 and 0015; research R1-R12) and constitution 2.2.0 (technology constraints, with a sync report) in `.specify/memory/constitution.md`.
- [x] T002 The `runtime/` package: `package.json` with exact pins (plan Technical Context), `npm install` for the lockfile, `audit-ignore.toml`; `deny.toml` allows MIT-0 and CC-BY-4.0; `scripts/npm-check.py` covers `runtime/` (licences, Node version, advisories) and its source imports (research R5).

## Phase 2: Foundational

- [x] T003 `runtime/` workers, tests first (`node --test`, research R13): `src/egress.js` (two hosts, credentials per host, 403 otherwise), `src/ingress.js` (API key, routes, `/health`), `src/chat.js` (message conversion, SSE framing, the non-streamed reply), `src/recall.js` (data-model.md "Recall block"), `src/shims/*`; then `src/agent.js` (the `Agent`: the MCP server without headers, URL-mode elicitation only, the router's alias, 10 steps, abort, recall when `SESH_MEMORY=1`) and `workerd.capnp` (bindings per worker, data-model.md "Runtime env file").
- [x] T004 `runtime/build.mjs` with the shims and the bundle guard (research R5, R6), tested against a fake metafile; the `runtime-bundle` stage and `runtime` target in `deploy/sesh.Dockerfile` (research R9); `scripts/dev-images.sh` builds `runtime`.

## Phase 3: User Story 1 - chatting works as before (P1)

- [x] T005 [US1] `crates/sesh-cli/src/runtime.rs` replaces the previous module, tests first: the env file (data-model.md), the Compose service (data-model.md "Runtime Compose service"), the names; `crates/sesh-core/src/layout.rs` names the service `runtime-<agent>`; `up/compose.rs` and `up/mod.rs` write them; `agent.rs` and `main.rs` accept `--runtime agents-sdk` only (contracts/cli.md).
- [x] T006 [US1] The stack tests run on the new runtime: `agent_stack`, `browser_stack`, `memory_stack`, and every other stack test that names the runtime, with unchanged expectations apart from the runtime's name.

## Phase 4: User Story 2 - the runtime can do only what sesh gives it (P1)

- [x] T007 [US2] `doctor/agents.rs` `agent-runtimes` per contracts/cli.md: health, the service as written, no credential under `/data` (checked inside the container, no value printed); tests with `FakeCompose`.
- [x] T008 [US2] Stack steps in `agent_stack`: no credential under the runtime's `/data` after chats and a restart; the model is offered only the gateway's tools (existing step, now against the new runtime).

## Phase 5: User Story 3 - the admin sets up and checks an agent (P2)

- [x] T009 [US3] The upgrade (research R10): `sesh up` rewrites any other recorded runtime value to `agents-sdk`, says so, and removes the old runtime's data volume by pattern after the pre-upgrade backup; unit tests with `FakeCompose`; a stack step in `agent_stack`.
- [x] T010 [US3] `secrets.rs` readers for `AGENT_*_ROUTER_KEY` and `AGENT_*_API_KEY` (data-model.md "Secrets rows").

## Phase 6: User Story 4 - the previous runtime is gone (P3)

- [x] T011 [US4] The name guard in `make check` (research R11), tested on a file that contains the name.
- [x] T012 [US4] Remove the previous runtime's plugin and toolset list; reword every remaining mention in code, tests, `deploy/`, the architecture document and diagram (`diagram.jsx`, then `scripts/render-architecture.py`), `AGENTS.md`, the README, the constitution, the research notes, the past ADRs (ADR 0012 superseded by 0027) and specs, and this feature's own documents.

## Phase 7: Polish

- [ ] T013 `make check`; `make images`; `make stack-test` for each stack test that runs a runtime, one at a time.

## Dependencies

T001, T002 → T003 → T004 → T005 → (T006, T007, T009, T010) → T008 → T011 → T012 → T013.
