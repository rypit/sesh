---
description: "Task list for feature 021: approvals that wait, and MCP elicitation"
---

# Tasks: Approvals that wait, and MCP elicitation

**Input**: `specs/021-approvals-that-wait/` (spec, plan, research, data-model, contracts, quickstart)

**Tests**: required (constitution X). Each unit test is written failing first, and each stack step before the code it checks.

## Phase 1: Setup

- [x] T001 ADR `docs/decisions/0028-approvals-that-wait.md` (amends ADR 0007 and ADR 0018; research R1-R5); `approval_wait_secs` (default 60, 0-240) in `GatewaySettings` (`crates/sesh-core/src/lib.rs`) with its validation test; rmcp's `elicitation` feature in `Cargo.toml` (cargo-deny passes).

## Phase 2: Foundational

- [x] T002 Tests first, then in `crates/sesh-gateway/src/approvals/mod.rs`: `Store::undelivered(agent, at)` and `Store::deliver_notice(id, at)` (data-model.md), in memory and in Postgres; a `decided: Notify` on the `Gateway`, notified by every decision, finished run and sweep.
- [x] T003 Tests first, then `crates/sesh-gateway/src/approvals/wait.rs`: wait for a set of request ids until each is decided, the wait passes, or a cancellation token fires (research R1); returns each request as last read.

## Phase 3: User Story 1 - one request, one answer (P1)

- [x] T004 [US1] Tests first, then the `execute` handler in `crates/sesh-gateway/src/mcp.rs` (contracts/mcp.md): after the executor returns, wait for the execution's requests; report decided ones under `approvals` and deliver them; keep today's `approval_pending` for undecided ones; cancellation from the MCP request context. Tests: done with its result (and delivered once), denied, failed, timeout, cancelled, wait off (0), and the script's deadline unchanged.
- [x] T005 [US1] `runtime/src/agent.js`: the gateway's tools called with a 300 s timeout (research R6); `runtime/test` checks the option reaches `callTool`.

## Phase 4: User Story 2 - a later decision reaches the agent (P1)

- [x] T006 [US2] Tests first, then notices in every `execute` reply (research R3): collected for the calling agent only, delivered once, `lookup` unchanged. Tests: one notice per request, once; another agent's reply has none; two replies racing deliver one notice; an expired request's notice; a held-past-`hold_until` done notice without a result.

## Phase 5: User Story 3 - told it's waiting, can't decide (P2)

- [x] T007 [US3] Tests first, then `crates/sesh-gateway/src/pages/status.rs` (`GET /status/{id}` on the approvals listener, research R5): state and call only, no form, button or script, strict policy, 404 for unknown ids.
- [x] T008 [US3] Tests first (an rmcp client in the test that declares URL mode, and one that doesn't), then the elicitation in `mcp.rs` (research R4): one URL elicitation per waiting request, its answer ignored, `notifications/elicitation/complete` on the decision, none for a client without URL mode, never form mode.

## Phase 6: Eval and stack

- [x] T009 The eval (research R7): the eval gateway's wait is 5 s; `approve-no-repeat` in `crates/sesh-cli/src/eval/suite.rs`, approved during the call by the harness (`run_loop.rs`), with its stub script in `crates/sesh-stub-llm/src/main.rs`; the suite version goes up.
- [x] T010 Stack steps in `crates/sesh-cli/tests/stack/gateway.rs` (`gateway_stack`, where alice's gated `testgate` calls are; the elicitation itself is unit-tested with an rmcp client, T008): a gated call approved on its page during the wait comes back in one reply and ran once; a request approved after the wait comes back as a notice on the next call, once; its status page can't decide.

## Phase 7: Polish

- [x] T011 `docs/architecture/solutions-architecture.md` (the approval flow and MCP sections), `AGENTS.md` (one line), and close-out notes for #51 and #60 in the PR.
- [x] T012 `make check`; `make images`; `make stack-test STACK_TESTS=gateway_stack`, then `eval_stack`.

## Dependencies

T001 → T002 → T003 → T004 → (T005, T006, T007) → T008 → T009 → T010 → T011 → T012.
