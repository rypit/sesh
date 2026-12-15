# 0088. A goal's likely approvals are asked before it runs

- **Status**: Proposed
- **Date**: 2026-12-15
- **Feature**: specs/092-goal-dry-run
- **Supersedes / Amends**: ADR 0043 (a run source gains `fresh`; a
  standing rule may be bound to one goal or schedule)

## Context

A goal or a schedule runs away from any chat, so each change it wants
is an ask the person answers later and out of context (issue #193, ADR
0087). The person asked that, when one is made, sesh work out what it
will probably need and ask about it once, up front. They chose: no
calls while planning (D1 A), a yes that covers only that one goal or
schedule (D2 A), and both goals and schedules (D4).

## Decision

1. **A run source lists what never ran.** `RunSource::fresh(now)`
   returns the goals and schedules that have never run. The scheduler
   asks for them on each tick, before what is due.
2. **The core makes a plan once, with no tools.** For each fresh one,
   the core makes one call on its own model channel (purpose
   `plan-approvals`): the stored request as untrusted content, and the
   agent's changes that a plan may name in the core's words. Nothing is
   fetched or called. The plan is stored (`plans`), even when it is
   empty, unserved or failed, so it is made only once.
3. **Only rule-taking changes are named, and only as parsed.** A plan
   names a change offered in a background run that asks and takes a
   standing rule. The gateway keeps a reply's line only where it names
   such a change with a value for every scope field that parses as a
   rule's value, never wider; at most 10. The rest is dropped unread.
4. **The person chooses on a core card.** The plan's card is posted in
   the chat by the core's note, with three choices per item (may, ask,
   never; ask is the default) and save or skip. A press gives words for
   the signed-in chat (ADR 0077), where the answer is taken once.
5. **A choice becomes a rule bound to that one.** A standing rule gains
   `run_source` (`goal:<id>` or `schedule:<id>`). `policy::decide`
   matches a bound rule only when the run's source is that one,
   follow-ups included. The rules are the person's, audited as theirs,
   and expire as any rule does.
6. **A goal waits; a schedule doesn't.** A goal's first run waits while
   its plan is open, at most an hour. A schedule runs on its time, and
   the plan covers its later runs.

## Consequences

- One model call per new goal or schedule. It runs in the scheduler's
  tick, so it can hold other background runs back up to the purpose's
  120 seconds, once each; as a background purpose it waits while a chat
  runs.
- A change that never takes a rule (D3) still asks every time and isn't
  on the card.
- The plan's items are the model's guesses: worded by the core, filled
  with values the gateway parsed, and nothing until the person chooses.
- A bound rule outlives its goal in the table but decides nothing once
  no run has that source.
- A goal whose plan expired unanswered starts an hour late.

## Alternatives considered

- **A rehearsal run (D1 B).** The agent does the reads for real and
  records each change instead of making it. Plans better, but runs the
  agent twice and makes reads the person hasn't seen; the person chose
  no calls.
- **An ordinary standing rule (D2 B).** Simpler, but a yes for one goal
  would reach every chat and run.
- **A preview with no rules.** Tells the person what's coming but saves
  no question later.
- **Planning off the tick.** A spawned task wouldn't hold runs back,
  but needs its own retry and shutdown; the tick is simpler and the
  delay is rare.
