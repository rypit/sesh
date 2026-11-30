# Implementation Plan: Approvals that wait, and MCP elicitation

**Branch**: `claude/inspiring-mccarthy-0cn860` | **Date**: 2026-11-30 | **Spec**: [spec.md](spec.md)

## Summary

- **The reply waits, not the script** (research R1): after a script that
  made gated calls finishes, the gateway's `execute` handler waits up to
  `approval_wait_secs` (default 60) for each request to be decided and
  carried out, woken by a `Notify` on every decision and re-reading the
  store every 2 seconds, and stops when the client goes away.
- **One answer** (R2): decided requests come back in the same reply under
  `approvals`, each with its outcome and, for done, its result; undecided
  ones keep today's "approval_pending".
- **Notices** (R3): every `execute` reply first collects the agent's own
  undelivered outcomes (done, denied, expired) with a compare-and-set, so
  each is delivered once, to its agent only.
- **URL elicitation** (R4, R5): during a wait, a client that declared URL
  mode is sent the request's status page, which can't decide; its answer
  is ignored; "elicitation complete" follows the decision. Never form mode.
- **The runtime** allows for the wait (R6); **the eval** gains
  `approve-no-repeat` (R7).

## Technical Context

**Language/Version**: Rust 1.97 (gateway, CLI; `#![forbid(unsafe_code)]`); JavaScript in the agent runtime.

**Primary Dependencies**: rmcp's `elicitation` feature (adds the `url` crate). Nothing else new.

**Storage**: no schema change: `delivered_at` also marks denied and expired requests' notices.

**Testing**: gateway unit tests with the in-memory store and an rmcp client in the test; the runtime's `node --test`; `gateway_stack` and `eval_stack` (R8).

**Target Platform**: the home server's stack.

**Project Type**: gateway and runtime changes, an eval task.

**Performance Goals**: a decision is seen by a waiting reply within 100 ms in the same process, 2 s otherwise.

**Constraints**:
- **Nothing the runtime says decides anything** (constitution I, V).
- **The script's deadline is unchanged.**
- **Content-free:** the status page and notices' text carry no arguments (ADR 0016); a done notice carries the call's result, as an identical call's reply does today.

**Scale/Scope**: about 300 lines in the gateway (mcp.rs, approvals, pages), 20 in the runtime, one eval task, one ADR.

## Constitution Check

| Principle | Check |
|---|---|
| I. The control plane is the only trusted zone | Unchanged. Elicitation answers are ignored; the status page grants nothing. |
| II. One way out | Unchanged. |
| III. Agents never see secrets | Unchanged: the elicitation URL holds no secret, and approval links never go to a runtime. |
| IV. Per-user isolation | Notices go only to the agent that asked; the status page shows the call and agent only. |
| V. Side effects need approval | Unchanged: the card and ntfy remain the only ways to decide. |
| VI. Agent content never becomes instructions | Unchanged. |
| VII. Local-first | Unchanged. |
| VIII. Adopt before build | Uses rmcp's elicitation; no new component. |
| IX. Swappable inference | Unchanged. |
| X. Every guarantee is executable | Unit tests for each rule, negative ones included; stack and eval steps (R8). |

**Gate**: passes. ADR 0028 amends ADR 0007 (the reply waits) and ADR
0018 (a notice is a delivery). Post-design re-check: passes.

## Project Structure

```text
specs/021-approvals-that-wait/   spec, plan, research, data-model, contracts/, quickstart, tasks

crates/sesh-gateway/src/
├── mcp.rs                 the wait, the reply's approvals and notices, elicitation
├── approvals/mod.rs       undelivered(), deliver_notice(), the decided Notify
├── approvals/wait.rs      new: waiting for a set of requests
├── pages/status.rs        new: the status page
├── lib.rs                 Gateway.decided (Notify)
crates/sesh-gateway/Cargo.toml   rmcp "elicitation"
crates/sesh-core/src/lib.rs      GatewaySettings.approval_wait_secs (0-240)
runtime/src/agent.js             tools with the longer timeout
crates/sesh-cli/src/eval/        approve-no-repeat; the approver during a call
crates/sesh-stub-llm/src/main.rs approve-no-repeat's script
crates/sesh-cli/tests/stack/     gateway_stack, eval_stack steps
docs/decisions/0028-approvals-that-wait.md
docs/architecture/solutions-architecture.md
```

**Structure Decision**: existing modules; the wait gets its own file in
`approvals/` because the handler and its tests share it. Nothing new talks
to anything new: the diagram is unchanged.

## Complexity Tracking

None.
