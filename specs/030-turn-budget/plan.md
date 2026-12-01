# Implementation Plan: An agent's turn fits its model

**Branch**: `claude/inspiring-mccarthy-0cn860` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

## Summary

`sesh up` writes the chat model's context limit into each runtime's
environment (`SESH_CONTEXT_TOKENS`). The runtime plans each turn against
it in one pure module, `runtime/src/budget.js`: a reserve for the reply,
the fixed parts (instructions, tools), the memory block within a
quarter, the conversation within half of what is left, and the rest for
tool results, each of which takes at most half of what then remains.

## Technical Context

**Language/Version**: JavaScript in the untrusted runtime (ADR 0002, ADR 0027); Rust for the one setting `sesh up` writes

**Primary Dependencies**: none new

**Testing**: `node --test` beside the runtime's other tests (run by `make check`'s npm check); a Rust unit test for the environment line; `agent_stack` for a turn through the real runtime

**Constraints**: the runtime holds no secret and gains none; with no limit set it behaves exactly as before

## Constitution Check

| Principle | How this holds |
| --- | --- |
| II. One way out | nothing new is reachable; the limit is a number in the runtime's environment |
| VI. Configuration from its owner | the limit comes from `sesh.toml`, through `sesh up` |
| IX. Swappable inference | the runtime knows a number, not a model |
| X. Every guarantee is executable | each FR has a unit test in `runtime/test/budget.test.js` |

No boundary, scope or approval rule changes: no ADR.

## Design

- `crates/sesh-cli/src/runtime.rs`: `env_text` gains the limit
  (`SESH_CONTEXT_TOKENS=<n>`, or no line when unknown); `up/` passes
  `Config::context_limits()["agent-main"]`.
- `runtime/workerd.capnp`: binds `SESH_CONTEXT_TOKENS` to the `agent`
  worker only.
- `runtime/src/budget.js` (pure):
  - `tokens(text)`: UTF-8 bytes / 3 + 1;
  - `plan({limit, instructions, memory, tools, messages})` gives
    `{instructions, messages, toolRoom}` or `{tooLong: true}`;
  - `fitMemory(profile, recalled, room)`;
  - `room(toolRoom)`: a counter whose `take(text)` returns the result as
    the model gets it.
- `runtime/src/chat.js`: `budget` takes its two bounds from the plan.
- `runtime/src/tools.js`: `withTimeout` cuts each result's text through
  the turn's counter.
- `runtime/src/agent.js`: builds the plan before `streamText`; answers
  the too-long sentence without a model call.
