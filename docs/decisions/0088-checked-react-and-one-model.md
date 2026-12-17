# 0088. Checked ReAct, and one model for requests, goals and schedules

- **Status**: Proposed
- **Date**: 2026-12-17
- **Feature**: specs/092-checked-react-one-model
- **Supersedes / Amends**: amends ADR 0030 (goals: a goal's state across
  runs becomes a plan the gateway keeps; `next` goes) and ADR 0023
  (standing rules: a rule may be bound to one goal or schedule, and a
  tainted run sets rules aside). Replaces the closed draft #221.

## Context

sesh runs a ReAct loop, up to 10 actions a run. Nothing checks a tool
result before the model's next thought; a goal's state across runs is
500 characters of the agent's words; a goal ends whenever a run ends
without a checkpoint; and the agent alone decides whether a request is
a goal. On a small local model this loses goals to loops, unhelpful
results, drift and early "done" (spec, Why; research R1 to R3).

sesh also has three ways work happens (a chat, a schedule, a goal) and
the closed #221's plan of likely approvals, with no single vocabulary.
The person asked for one system and one taxonomy, with schedules kept
distinct from goals: a schedule is a thing to do at a time, and what it
does may be simple or a longer, defined task.

## Decision

1. **The loop stays ReAct; the gateway gates every observation.** Each
   result reaches the agent behind an envelope the gateway writes:
   failed (closed reason, what to try), waiting, empty, cut, repeat,
   outside text, and only declared fields. No model call. A third
   repeat ends the run as stalled.
2. **Taint sets rules aside.** Once a run receives a result flagged as
   outside text, no standing rule or approval decides for the rest of
   that run; every change asks.
3. **A goal is a plan the gateway keeps.** Steps with checks and
   states, facts, and a stall counter, in owner tables. One step per
   run, recited at the top and end of the run's context. A step is done
   only by citing record entries the gateway checks. Two stalls make a
   replan; a third asks the person. A goal ends done only with every
   step proven; otherwise "finished without checking".
4. **What is done is separate from when.** Every request is sized once
   into quick, working or goal, from a draft plan that code scores; the
   model never states a size. A schedule holds a when and a sized
   request, owns no plan, and each occurrence runs once or starts a goal
   from the plan the person approved at setup. `goal` and `schedule`
   stay separate features; plans, sizing, the gate and playbooks are the
   core's. A schedule starts a goal through a core seam the goal feature
   answers; neither names the other.
5. **Approve once, on the start card.** A goal's start card, or a new
   schedule's, shows the plan and, for each change step, let it, ask
   each time, or never. "Let it" and "never" become standing rules
   bound to that goal or schedule (carried from #221).
6. **Playbooks are saved proven plans.** Every goal finished with every
   step proven offers "Save as a playbook?"; nothing is saved without
   the press. A playbook is structure (actions, scopes, checks, slots,
   approvals, counts), the person's data, shown to the sizing call as
   untrusted; it widens nothing. One that stalls twice is marked and
   plans fresh.
7. **Measure first.** Eval goal tasks and a baseline on main come
   before any other part; each part must move its criterion or is
   dropped.

## Consequences

- Each chat request costs one short model call before it works; a
  failed or slow call falls back to today's behaviour.
- Goals take more runs (one step each), so their limits count steps.
- More of a goal's state is in the gateway's tables, and all of it is
  owner-scoped and untrusted where the agent wrote it.
- Standing rules decide less often: in a tainted run, never.
- The agent no longer decides whether to start a goal; `goal.start`'s
  words change, and the sizing call's plan becomes the goal's first.

## Alternatives considered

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
  is distinct from a goal.
- **Route by trigger words.** Rejected by the person: size goes by
  complexity.
