# Implementation Plan: An MCP request says its method and its tool in headers

**Branch**: `claude/funny-hypatia-okpbit` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md) | **Contract**: [contracts/mcp-request.md](contracts/mcp-request.md)

## Summary

One change to the core's MCP caller, test-first:

1. Every fake MCP server refuses a request whose `Mcp-Method` and
   `Mcp-Name` do not match its body, as Google's do: one helper for
   the gateway's tests (`core/testing/fakes.rs`), one gate on the stub
   (`fakes/mod.rs`). The tests then fail.
2. `cx.mcp` sends `Mcp-Method: tools/call` and `Mcp-Name: <tool>`;
   `cx.mcp_tools` sends `Mcp-Method: tools/list`, and reads a JSON-RPC
   error as a refusal.

No feature changes: each already names its tools as fixed text.

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned)

**Primary Dependencies**: none new

**Storage**: none

**Testing**: `make check`; `household_work_stack` and `eval_stack` locally; the stack groups in CI

**Target Platform**: the Compose stack

**Project Type**: the gateway

**Constraints**: a header's value is `&'static str` (`outside::Req::headers`), so nothing an agent or a server wrote can be one; the core names no feature

**Scale/Scope**: `core/mcp_out.rs`; the fakes in `core/testing/`, three features' tests and `sesh-stub-llm`

## Constitution Check

*Passes; no amendment.* II and VII: the gateway still reaches Google
only through its MCP servers, by each feature's `client.rs`. VI: the
new headers carry fixed text only. No ADR (spec, Assumptions).

## Project Structure

```text
specs/044-mcp-request-headers/
├── spec.md, plan.md, tasks.md
├── contracts/mcp-request.md
└── checklists/requirements.md

crates/sesh-gateway/src/core/
├── mcp_out.rs                  # the two headers; a refused list
├── grants/tests.rs             # the headers are sent; a mismatch is refused
└── testing/{fakes.rs,linked.rs}  # Asked::mcp_mismatch; the test feature's server uses it
crates/sesh-gateway/src/features/{google_calendar,google_docs,google_mail}/tests.rs
crates/sesh-stub-llm/src/{main.rs,fakes/mod.rs}   # Req carries the two headers; the gate
```
