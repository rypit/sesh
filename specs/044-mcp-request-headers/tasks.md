---
description: "Task list for spec 044: an MCP request says its method and its tool in headers"
---

# Tasks: An MCP request says its method and its tool in headers

**Input**: `specs/044-mcp-request-headers/` (spec, plan, contracts/mcp-request.md)

**Tests**: test-first (the constitution). `gw/` is `crates/sesh-gateway/src/`, `stub/` is `crates/sesh-stub-llm/src/`.

## Phase 1: User Story 2 - The fakes hold sesh to it (P2, first: it is the failing test)

- [x] T001 [US2] `gw/core/testing/fakes.rs`: `Asked::mcp_mismatch`, Google's 400 `-32020` for a request whose `Mcp-Method` or `Mcp-Name` does not match its body, with its own test; `gw/core/testing/linked.rs` and the fake servers of `gw/features/{google_calendar,google_docs,google_mail}/tests.rs` answer with it first (FR-005). The tests of all four now fail.
- [x] T002 [US2] `stub/fakes/mod.rs`, `stub/main.rs`: `Req` carries `mcp_method` and `mcp_name`; one gate before every fake MCP server refuses a mismatch, with its test (FR-005).

## Phase 2: User Story 1 - A person's agent reaches Google (P1)

**Independent Test**: `cargo test -p sesh-gateway core::grants`, then the three features' tests.

- [x] T003 [US1] `gw/core/grants/tests.rs`: the call's and the list's headers are asserted; `gw/core/mcp_out.rs`'s tests: a failing test of the headers of a call and of a list, and that a server's header refusal is the core's fixed words for both (FR-001, FR-002, FR-004).
- [x] T004 [US1] `gw/core/mcp_out.rs`: `Mcp-Method` on both, `Mcp-Name` on a call (FR-001 to FR-003); `mcp_tools` reads an error as a refusal (FR-004).

## Phase 3: The documents and the checks

- [x] T005 [P] `specs/039-google-calendar/contracts/google-calendar-tools.md` points at `contracts/mcp-request.md`; `docs/decisions/0045-google-returns-through-its-mcp-servers.md` d2 and `specs/037-features-and-core/contracts/core.md` say the headers where they say the version (FR-006).
- [ ] T006 `make check`; `household_work_stack` and `eval_stack` locally; SC-002 replayed against Google's servers with no token; the stack groups in CI.
