# 0088. Jobs: one checked ReAct loop for every request

- **Status**: Proposed
- **Date**: 2026-12-17
- **Feature**: specs/092-checked-react-one-model
- **Supersedes / Amends**: supersedes ADR 0030 (long tasks: the `goal`
  feature goes, and only the person starts long work); amends ADR 0029
  (schedules: a schedule holds a when and a template, and its firings
  make jobs), ADR 0023 (standing rules: a rule may be bound to one job
  or schedule, and a tainted run sets rules aside) and ADR 0087 (an
  ask's run source is a job). Replaces the closed draft #221.

## Context

sesh runs a ReAct loop, up to 10 actions a run. Nothing checks a tool
result before the model's next thought; a goal's state across runs is
500 characters of the agent's words; a goal ends whenever a run ends
without a checkpoint; and the agent alone decides whether a request is
a goal. On a small local model this loses long work to loops, unhelpful
results, drift and early "done" (spec, Why; research R1 to R3).

sesh also has three ways work happens (a chat, a schedule, a goal) with
no single vocabulary. The person asked for one system and one taxonomy,
with schedules kept distinct: a schedule is a thing to do at a time, and
what it does may be simple or a longer, defined task. A first draft
patched `goal`; in review the person found the goal model was shaping
the design, and asked for it built as if new (research R8). sesh is
built as if fresh (ADR 0043 d30) and has no users.

## Decision

1. **Every request is a job.** Every chat message to an agent and every
   schedule firing makes a job in the core (`core/jobs/`): a request, a
   plan, a size, a state and limits, owner-scoped. Every run belongs to
   one job. The person calls a long job a goal; there is no other kind
   of work.
2. **A size check, then a plan for bigger jobs.** Before a job's first
   run, a short size check on the gateway's model channel, with no
   tools, answers one word: quick, working or long. Only a working or
   long job then gets a planning call, which drafts steps with checks,
   and code reads the size from the plan's shape over the check's word.
   A failed or slow call makes the job quick, as today; a job wrongly
   called quick meets the backstop. (The person's choice, 2026-12-17: a
   full plan on every message would not fit a one-second wait on a
   local model.)
3. **Only the person starts long work.** A long job waits on one start
   card that shows its plan, limits and, for each change step, let it,
   ask each time, or never. "Let it" and "never" become standing rules
   bound to that job or schedule (carried from #221). No agent tool
   starts, sizes or resizes a job. A quick or working job that runs out
   offers the same card.
4. **The gateway gates every observation.** Each result reaches the
   agent behind an envelope the gateway writes: failed (closed reason,
   what to try), waiting, empty, cut, repeat, outside text, and only
   declared fields. No model call. A third repeat ends the run as
   stalled: the run's end is recorded `stalled`, and the gateway refuses
   every further call in it, audited, so the agent can only answer with
   what it has (the runtime's own action limit is unchanged).
5. **Taint sets rules aside.** Once a run receives a result flagged as
   outside text, no standing rule or approval decides for the rest of
   that run; every change asks, and its card says the run read outside
   text. Two things stay as they were: a person's deny rule still
   refuses (it is stricter than an ask), and a change its feature
   declares never to ask (`Ask::Never`) still runs. Signs are read only
   in the words a feature declares it didn't write (`Results::outside`),
   so a result's own addresses (a search hit's URL) are no sign; an
   address is a sign only when the person's request this run didn't hold
   it, read with `core/links`' parser, and nothing is sent anywhere to
   be checked (ADR 0086).
6. **A job's plan is a ledger the gateway keeps.** Steps with checks
   and states, facts, and a stall counter. A long job runs one step per
   run, recited at the top and end of its context, and reports with the
   core tool `job_report`. A step is done only by citing record entries
   the gateway checks. Two stalls make a replan (`job_replan`, open
   steps only); a third asks the person. A job ends done only with every
   step proven; otherwise "finished without checking". Working and
   long jobs show the ledger as it runs on a plan card, a step tracker
   drawn from a new closed card block, `Tracker`, whose states come
   only from the ledger.
7. **A schedule is a when and a template.** `schedule` stays a feature;
   it declares a source of jobs and holds a template id. The template
   (the request, its plan and approvals) is planned and approved once at
   setup; each firing makes a job from it without asking again.
8. **Playbooks are templates saved from proven jobs.** Every long job
   finished with every step proven offers "Save as a playbook?"; nothing
   is saved without the press. A template is structure (actions, scopes,
   checks, slots, approvals, counts), the person's data, shown to the
   planning call as untrusted; it widens nothing. One that stalls twice
   is marked and plans fresh.
9. **The goal feature goes.** Its folder, tools, cards, tables, fake and
   eval task are removed first, before any job part, with no migration
   or alias (the person's call: nothing is built beside the old model).
10. **Measure first.** Eval long tasks and a baseline on main, after
    the goal feature is removed, come before any job part; each part must
    move its criterion or is dropped.

## Consequences

- Each chat message costs one short size check before it works; only
  working and long jobs pay for a plan. A failed or slow call falls back
  to today's behaviour.
- Long jobs take more runs (one step each), so their limits count steps
  and runs, shown on the start card.
- An agent can no longer start long work on its own; a person who wants
  it says yes on a card. This tightens principle V.
- More of a job's state is in the gateway's tables, and all of it is
  owner-scoped and untrusted where the agent wrote it.
- Standing rules decide less often: in a tainted run, never.
- The goal feature is removed before long jobs land (spec task T000),
  so for a while sesh has no long work across runs at all. With no
  users yet, that costs nothing, and sesh never has both models.

## Alternatives considered

- **Patch the goal feature** (this ADR's first draft). Smaller PRs, but
  keeps two kinds of work joined by a handover, and leaves the agent
  able to start a goal. Rejected by the person (research R8).
- **Better words only.** Cheapest; helps the small model least.
- **A model-judged gate on every result.** Catches what code can't, at a
  model call per result on a shared Mac, and adds an injection surface.
  Kept as an optional judge for the done check only.
- **Plan-then-execute in code (CaMeL).** Strongest against injection;
  brittle with small models and needs scripts. Later, for agents with
  scripts.
- **Merge #221 as it was.** Would give sesh two plans and two approval
  moments.
- **Schedules as repeating goals.** Rejected by the person: a schedule
  is distinct from what it does.
- **Route by trigger words.** Rejected by the person: size goes by
  complexity.
