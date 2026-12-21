# 0099. A job's script spends its own budget; an outcome the gateway can't know is unknown; deferred work has a lease; Open WebUI's bump waits for a person

- **Status**: Proposed
- **Date**: 2026-12-21
- **Feature**: specs/102-review-fixes
- **Supersedes / Amends**: amends ADR 0089 (decision 2 and specs/093
  FR-003: a script's call in a job's run takes no place in the sitting),
  ADR 0098 (decision 6, whose "still don't count" was not so in the
  code), ADR 0020 (the outcome of a change whose commit failed after it
  ran) and ADR 0074 (Open WebUI's bump is not merged by the bot)
- **Amended by**: ADR 0101 (decisions 1 to 3: an unknown outcome is kept on an operation record, and holds an agent's same call)

## Context

Two architectural reviews of main at b382f46 (2026-12-19) found four
places where the code does less than its spec or ADR says, or tells the
person more than it knows. The owner chose to fix them first, in one
pull request (specs/102).

1. ADR 0098 d6 gives a script in a job's run 500 calls and says its
   calls "still don't count against the sitting". They did count: the
   gate's `reserve` gave each `/call` a place, so a job's script
   stopped at the sitting's tenth call.
2. A change's handler runs inside the action's transaction. When the
   commit fails after the handler returned, the kernel said "the
   database failed; nothing was changed". For a handler that reached an
   outside service that may be false, and the run kept no record of the
   call, so the guard against making it twice could not see it.
3. A deferred item marked running was made due again only at the
   gateway's start. A handler that panicked, or a write after it that
   failed, kept the item running, and its kind's place, until a restart.
4. Dependabot grouped Open WebUI's pre-1.0 bumps with the other services
   as minor, and the merge bot merges what CI passed (ADR 0074), while
   `webui/switches.txt` was read from one version of Open WebUI.

## Decision

1. **A job's script spends its own budget.** In a job's run, a call a
   script makes takes no place in the sitting. It is still recorded,
   labelled, gated, authorised, asked and audited as any call, and the
   script's own limits (`job_max_calls`, `job_deadline_secs`) bound it.
   A closed sitting still refuses it. In a chat's or a schedule's run a
   script's calls count as before.
2. **An outcome the gateway can't know is unknown.** When a change's
   handler returned and the commit failed, a feature that declares an
   outside service, a credential or a session is told "The database
   failed after this change ran. Whether it was made outside is
   unknown; check before trying again." The audit row says the outcome
   is unknown, the run keeps the call as `unknown`, and an approved
   call settles as `unknown`. A feature that reaches nothing outside
   keeps "nothing was changed": its transaction rolled back.
3. **Deferred work has a lease.** An item is claimed with the time of
   the claim. Its handler may run `deferred_lease_secs` (1800) at most;
   past it the handler is stopped and rolled back as a failed try, and
   an item still marked running is due again at the next pass. The
   start's recovery stays.
4. **Open WebUI's bump waits for a person.** Dependabot opens it apart
   from the services' group, and a test fails while the version
   `webui/switches.txt` was read from differs from the pinned image. The
   bump cannot pass CI, so the bot never merges it, until a person has
   read Open WebUI's switches again.

## Alternatives

- **Scripts' calls never count, in any run.** Simpler, and ADR 0098's
  wording reads that way. Not chosen: specs/093 FR-003 counts them on
  purpose in a chat, where the sitting is what stops a model that loops,
  and a chat's script keeps only 50 calls.
- **Count the `execute` call itself as one place in a job's sitting.**
  Bounds how many scripts a sitting starts. Not chosen now: the run's
  deadline already bounds it; it can follow if a model is seen looping
  on scripts.
- **Know whether the handler reached outside** by marking `cx.outside`,
  `cx.mcp`, `cx.rest` and the session when used. More exact, but more
  handles to change; the declaration is enough to say "unknown" and is
  never wrong in the safe direction.
- **Stop the guard from making an unknown change again** (treat
  `unknown` as made, and reconcile). Wanted, but it is the larger work
  of an operation record with reconciliation, left to its own spec.
- **Ignore Open WebUI in Dependabot.** Then nobody hears of a new
  version; its own pull request, failing until read, keeps the notice.

## Consequences

- A job's script can make the calls specs/100 gave it; a model that
  loops in a job's script is stopped by the script's own call and time
  limits and the run's deadline, not by the sitting.
- A failed commit after an outside change now reaches the person as
  unknown, and the run's record holds it; making it twice is still
  possible until the operation-record spec.
- A deferred handler longer than 30 minutes is stopped; none is known.
- Every Open WebUI upgrade needs a person to re-read its switches before
  it merges, as `webui/switches.txt` already asked.
