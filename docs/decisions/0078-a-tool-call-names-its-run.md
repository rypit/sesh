# 0078. A tool call names its run

- **Status**: Proposed
- **Date**: 2026-12-15
- **Feature**: specs/081-core-leftovers
- **Supersedes / Amends**: ADR 0044 (a call runs in the run it names, not
  the agent's run in progress); builds on ADR 0027 and ADR 0043 d5

## Context

A tool call, and `execute`, ran in the run its agent had in progress
when the call came (`Kernel::run_in_progress`). The core keeps an agent
to one run at a time, but a background run that times out ends at the
gateway while its turn may still be running in the runtime: the
scheduler drops the request, and the runtime's MCP connection, shared by
all its turns, stays open. Its late calls landed in whatever run came
next, a chat's included, were judged by that run's kind (a change for a
chat only, allowed) and counted in its record. Part of #162, found
beside F25 and F28.

## Decision

1. The gateway names the run when it asks a runtime for a turn: the
   header `x-sesh-run` with the run's id, on a background run's request
   (`seams::runtime`) and on a chat's forwarded request (the relay adds
   it; a header of that name from Open WebUI never passes, as before).
2. The runtime sends the id back, unchanged, in the `_meta` of each of
   the turn's tool calls (`sesh/run`). It only carries it: the model
   never sees or sets it.
3. A call that names a run runs in it only while it is the calling
   agent's and running (`Kernel::running_run`); otherwise it is refused,
   "that run has ended; nothing was run", and nothing runs. A value that
   isn't an id names no run and is refused the same way. `execute`'s
   capability is bound to the run named, and `/call` stays bound to it:
   the kernel refuses an act in an ended run (`run_of`), as before.
4. A call that names no run runs in the agent's run in progress, as
   before: the eval's harness and the stack tests call the agent port
   directly. The runtime always names one.

## Consequences

- The run's id is no secret: it only picks among the calling agent's own
  runs, and only a running one, which is what the run in progress gave.
  The agent's token still decides the agent and its owner.
- `tools/list` still follows the run in progress: the SDK lists tools
  without `_meta`. A tool listed for a chat that a late call names a
  background run for is refused by the kernel, which judges each call by
  its own run's kind.
- A runtime that drops the header or the `_meta` falls back to the run
  in progress, and the late-call gap with it; the runtime's unit tests
  check that each call carries it.
