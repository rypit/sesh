# 0100. A chat makes its agent's background run make way; a job's run names its tools; the time leaves the system prompt

- **Status**: Proposed; amended by 0111
- **Date**: 2026-12-21
- **Feature**: specs/104-small-model-runs
- **Supersedes / Amends**: amends ADR 0029 and ADR 0089 (a background run
  no longer holds its agent's chat until it ends; the scheduler's pass
  doesn't wait on runs; a job's run is offered only its step's tools; a
  sitting cut short by its limit is not yet a try) and ADR 0031 (the
  identity block carries no time)

## Context

The architectural reviews of main at b382f46 (2026-12-19) found that
sesh's runs were shaped for a fast hosted model, not the reference one, a
Qwen mixture-of-experts on one Mac: a chat waited silently for its
agent's background run, up to five minutes; one agent's long run held up
the scheduler's pass for every agent; a job's sittings carried the whole
tool list, about 13,700 tokens, even at a Final Review that may call
none; the identity block, sent as the system prompt, changed every
minute with its time line, ahead of the tool list in the model's
template; and a slow sitting counted as a failed try. The owner chose to
fix these as phase 2 (specs/104).

## Decision

1. **A chat makes its agent's background run make way.** The relay tells
   the kernel before it waits; the scheduler drops that run's request to
   the runtime, whose turn stops with it, and ends the run `made_way`. A
   job's step is not tried by it: it counts as a sitting that waited for
   the person. Any other run's source handles it as cut short by its
   limit. Other agents' runs are not touched.
2. **The scheduler's loop starts runs without waiting on them.** One
   background run per agent and none during that agent's chat stay, kept
   by the run's own lock as before.
3. **A job's run names the tools its step may use**: none at Final
   Review; the reads (and the notes of sesh's own a job allows in any
   step), the step's change and `execute` at a `do` step; the reads,
   notes and `execute` otherwise. The runtime offers only those. The
   gateway's refusal of a call outside the step stays the control; the
   list only saves the model's time.
4. **The time and a job's notes leave the system prompt.** The identity
   block has no time; a line of the gateway's own, `Now: …`, opens the
   latest user turn, and a job's "so far" notes are in the user turn
   under the untrusted heading.
5. **A sitting cut short by its limit gets another sitting** within the
   try's sittings, before it counts as a try.

## Alternatives

- **Tell the person in the chat that a background step was stopped.**
  Not chosen: the chat starts within seconds, and the gateway writes no
  words beside the chat's.
- **Let the background run finish its current model step first.** Kinder
  to the job, but on a slow model that is the wait this ADR removes.
- **Change the tool list per run through MCP (`list_changed`).** The
  runtime keeps one MCP session for all runs; a header per request is
  simpler and needs no new protocol.
- **Keep the time in the identity block at day granularity.** The agent
  would lose the time of day; a line of its own keeps it and the cache.
- **Retry a schedule's run that made way.** Not now: it waits for its
  next time, as a run cut short by its limit does.

## Consequences

- A chat never waits more than the time it takes the runtime to drop a
  turn; a job step stopped for it runs again later.
- Two agents' background runs may now run at once; the model channel's
  rule that background purposes wait for any chat stays.
- The runtime filters tools by a header it is sent; a runtime that
  ignores it only costs context.
- The stub and the eval's harness read the time from its new place.
