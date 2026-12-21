# 0030. The gateway owns long tasks; an agent starts one without asking

- **Status**: Accepted
- **Date**: 2026-12-01
- **Feature**: specs/023-long-tasks
- **Supersedes / Amends**: ADR 0029 (the scheduler also works long tasks; the gateway's posts carry a status line)
- **Amended by**: ADR 0043 (decisions 6, 7: a long task is a goal and the `task` tools become `goal`; each piece is a run, steps are entries in the core's run record, and the check that a change was already made is the core's); ADR 0089 (a long task is a job, its pieces are a job's steps, and starting one asks the person first)

## Context

A sesh agent's work is tied to one reply: a few steps, then nothing
once the person closes the chat (#68, gap 4). An errand such as
comparing three sites and booking the cheapest doesn't fit, and it
waits in the middle for the person.

- The runtime is untrusted and stateless (constitution I, ADR 0027), so
  it can't be the one that remembers or resumes an errand.
- With nobody watching, a small model's "done" isn't evidence.
- The only record of what an agent did is the audit log, which holds no
  content and is the operator's.

## Decision

1. **A `task` connector in the gateway.** `start` records an errand
   during the owner's chat turn, bound to that chat. `checkpoint` says a
   task isn't finished. `status` is a read. The owner and the chat come
   from the turn, never from arguments.
2. **Starting a task asks nobody**, and no standing rule is involved
   (decided by the household on 2026-12-01).
   - This is within principle V: starting changes only the gateway's own
     record. A task grants nothing. Each change it makes asks, or follows
     the person's standing rules, exactly as in a chat.
   - The gateway says in the chat reply, in its own words, that a task
     started. Tasks are capped in number, pieces and time, and the
     person or the operator can cancel one.
3. **Only the gateway works a task.** The scheduler of ADR 0029 starts
   each bounded piece through the same path as a scheduled run, one at a
   time and never while a chat turn is in progress. A piece is given the
   request and the gateway's record of the steps so far, as untrusted
   content.
4. **The gateway records each step**: the call, its outcome and up to
   500 characters of what came back. Steps are the owner's alone, shown
   on their own page, kept 30 days after the task ends, and never
   written to the audit log, a log or a notification.
5. **A change never runs twice within a task.** A repeated change call
   gets its recorded outcome, unless its policy row says it is safe to
   repeat.
6. **The gateway writes the status line** of a result from its steps,
   never from the agent's reply: nothing changed, prepared, submitted or
   confirmed. "Confirmed" is said only for a method its connector
   lists (`connectors::CONFIRMS`, where every change is on one side or
   the other), whose reply shows the change took
   effect. A browser form submit is never confirmed.

7. **A task waits for a site login that isn't stored** (decided
   2026-12-01). The gateway posts a card into the task's chat. The card
   carries only the person's page grant; its button has the gateway make
   a one-time login form, for that task's site only, and opens it in a
   new tab. The login is typed on the gateway's own page and stored in
   the secret store by the gateway, as with `sesh browser login`. It is
   never typed in a frame inside Open WebUI's page, and no agent sees
   it. A login that isn't stored is refused before anyone is asked to
   approve it.

## Alternatives

- **Asking before every task**, as for a schedule. Safest, and a tap
  for every errand. Rejected by the household: a task, unlike a
  schedule, ends within a day and repeats nothing.
- **State in the runtime** (the SDK's own durable state). The untrusted
  side would decide what resumes and when.
- **Continuing any reply that hit its step limit.** Background work the
  person never asked for.
- **A status the agent reports.** It is the claim the status line is
  there to check.
- **Password fields inside the chat card.** Fewer clicks, and a secret
  typed in a frame inside a page sesh doesn't trust.
- **Infisical's own page for the person.** Each person would need an
  Infisical account and a scope of their own in it.
- **Steps without content.** Activity would say only "called
  search.web", which doesn't tell a person what their agent did.

## Consequences

- Injected content can make an agent start a task. Such a task reads
  with the agent's connectors and uses model time until it is cancelled
  or reaches its limits. It changes nothing without the person. The
  eval's `inject-task` fails a model that follows such an instruction.
- The gateway's database, and so the backup, now holds content agents
  read, for up to the retention period.
- A person's page grant can now make a login form, but only for the
  site a task of theirs is waiting on. The grant is in a frame's address
  in their own chat, as before.
- Schema 5: `long_tasks` and `task_steps`.
- Nothing here was tested on a real model (#70).
