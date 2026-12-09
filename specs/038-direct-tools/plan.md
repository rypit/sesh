# Implementation Plan: Direct tools, scripts by grant

**Branch**: `claude/038-direct-tools` | **Date**: 2026-12-05 | **Spec**: [spec.md](spec.md) | **ADR**: 0044 | **Issue**: 112

## Summary

The agent's surface gains a second way into `Kernel::act`, and it
becomes the default: one MCP tool per offered action, called directly.
`execute` and everything behind it (the executor, its network, the
capability, `/call`) stay, for an agent whose entry says `scripts =
true`. `search`, `describe` and the TypeScript rendering go. The stub
and the eval speak in tool calls, and keep their scripts for a granted
agent, so both paths are played end to end.

Order: the gateway's surface first (tests first), then the grant in the
shared types and the CLI (compose, layout, doctor), then the stub, the
eval and the stack tests, then the documents.

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned); JavaScript only in `runtime/` (untrusted)

**Primary Dependencies**: none new, none removed (`rmcp` serves the tools; `@cloudflare/codemode` stays for the executor)

**Storage**: no schema change. `agents.toml` gains `scripts`; a saved eval run gains `scripts`.

**Testing**: `make check` (unit, kernel, conformance, feature tests against `make test-db`); the stack groups in CI

**Target Platform**: the Compose stack (containers on the home server)

**Project Type**: the gateway, the operator's CLI, the stub and the runtime, in one workspace

**Performance Goals**: a direct call adds nothing to `Kernel::act`; the tool list for every feature stays under `MAX_TOOL_LIST_BYTES`

**Constraints**: the kernel, the actions and the declarations are not changed; the conformance walk asserts what it asserted

**Scale/Scope**: about 30 tool actions over 12 features; about 60 scripted steps in the stub; 12 stack groups

## Constitution Check

*Passes; one wording patch (I).*

- **I. One trusted zone**: strengthened by default. Model-written code
  and its executor exist only for a granted agent and stay untrusted.
  The wording names that ("where an agent is granted them"): PATCH.
- **II. One way out**: unchanged. Both paths end in `Kernel::act` on
  the gateway; an agent still has no other tool.
- **III. Secrets**: unchanged; no path returns one.
- **IV. Per-user isolation**: unchanged. A direct call's owner is the
  token's agent's; no argument names one. The conformance walk proves
  it on the direct path.
- **V. Approval**: unchanged. An ask holds in the kernel for either
  path.
- **VI. Agent-authored content**: unchanged; the grant is set only by
  the operator, in a file no agent writes.
- **VII. Local-first**: unchanged.
- **VIII. Adopt before build**: the executor's one module
  (`core/seams/executor.rs`) stays its one module.
- **IX. Swappable inference**: unchanged.
- **X. Executable**: new negative tests (a tool not offered, `execute`
  without the grant, `/call` for an ungranted agent, no executor port
  without a granted agent). ADR 0004's tests stay.

## Project Structure

### Documentation (this feature)

```text
specs/038-direct-tools/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/tools.md
└── tasks.md
```

### Source Code (repository root)

```text
crates/sesh-core/src/            lib.rs (Agent.scripts), identity.rs, layout.rs
crates/sesh-gateway/src/core/
├── agents/                      mod.rs (tools, names), mcp.rs (list, direct, execute), call.rs, tests.rs
├── declare.rs                   the name rule
├── input.rs                     TypeScript rendering removed
└── ports.rs, main.rs            the executor port only where one is listed
crates/sesh-cli/src/             agent.rs, up/compose.rs, up/mod.rs, doctor/, minimum_versions.rs, eval/
crates/sesh-cli/tests/stack/     the groups
crates/sesh-stub-llm/src/        main.rs (plans: a script and its direct calls)
runtime/src/                     tools.js, its tests
docs/, .specify/memory/          ADR 0044, the constitution, the architecture, AGENTS.md
```

**Structure Decision**: no new module or crate. The direct path lives
in `core/agents/mcp.rs` beside `execute`.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|-----------|------------|-------------------------------------|
| Two ways into the kernel from the agent's surface | scripts are kept until the eval says what they are worth (ADR 0044 d6) | removing them now decides without a measurement; keeping only them is today's cost |
| The stub holds a script and its direct calls for each step | both paths must be played end to end in stub mode | generating one from the other needs a JavaScript reader or writer in the stub |
