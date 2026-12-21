# 0020. A call that changes something is audited before it acts, and again after

- **Status**: Accepted
- **Date**: 2026-11-29
- **Feature**: specs/013-review-fixes
- **Supersedes / Amends**: specs/002's audit rule (one row, written after the call) for calls that change something; ADR 0018's approved run (now with the same two rows)

## Context

The gateway wrote one audit row per call, after the call had run (issue #17, the review's #2). Two things went wrong:
- **If the audit log was unavailable, the action had already happened.** The agent was then told "audit log unavailable; call not completed", and a retry could repeat it.
- **A crash between the action and the write left no record at all.**
- **Amended by**: ADR 0043 (decisions 4, 5: each action declares its effect once, and the kernel writes the attempt and outcome rows for a change from every surface, cards and commands as well as an agent's call); ADR 0099 (decision 2: a change whose commit failed after it ran is audited with an unknown outcome); ADR 0101 (decision 1: a change that reaches outside also gets an operation record the gateway can read, committed before it runs)

Feature 012 covered approved actions with a decision row before the run. Ungated changes had no such cover: drafts, uploads, memory writes, and the browser's navigation and clicks.

## Decision

1. **Each connector declares every method as `Read` or `Change`** (`Connector::effects()`). The registry's tests fail on an undeclared method.
2. **Before a change acts, the gateway writes an attempt row:** outcome `attempted`, and a `call_id` the gateway generates. If that write fails, nothing acts, and the agent is told so.
3. **After it acts, the gateway writes the outcome row,** with the same `call_id` and today's outcome and notes.
   - If that write fails, the agent is told the action was done (or failed) and couldn't be recorded, and not to repeat it.
   - The connector's result is not handed back, so the rule "nothing leaves unrecorded" still holds.
4. **Reads, refusals before acting, and 012's delivered outcomes** keep one row.
5. **An approved run** writes its decision row, then the attempt row, then the outcome row.
6. **`sesh doctor` warns** about an attempt older than ten minutes with no outcome row.

## Alternatives

- **Write only after, as before.** That's the gap.
- **One row, updated with its outcome.** The audit table is insert-only by design (ADR 0007), and the gateway can't read it back.
- **`INSERT … RETURNING id` to link the rows.** That needs SELECT on the table, which the gateway deliberately lacks. An id made in the gateway needs no read.
- **Two rows for reads too.** Reads change nothing, so the existing rule already covers them: no result without its row.

## Consequences

- **Every change has a row before it happens,** and an unavailable audit log stops changes rather than hiding them.
- **Two inserts per change.** Changes are a small share of calls.
- **A restart between the rows leaves an attempt with no outcome.** The doctor reports it, and it reads as unknown.
- **New connectors must declare their methods' effects.** The registry's tests enforce it (ADR 0019).
