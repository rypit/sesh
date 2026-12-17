# Spec: Checked ReAct and one model for requests, goals and schedules

- **Feature**: 092-checked-react-one-model
- **Date**: 2026-12-17
- **Status**: Draft, for review before any build
- **Decision**: ADR 0088 (checked ReAct: the gateway gates every
  observation and keeps a goal's plan; one model for requests, goals and
  schedules)
- **Builds on**: specs/037 (features, runs and the core), ADR 0030
  (goals), ADR 0023 (standing rules), specs/090 (the reply link check),
  specs/091 (asks outside a chat)
- **Replaces**: the closed draft #221 (its spec 092 and ADR 0088 were
  never merged; its rules bound to one goal or schedule, its parser,
  its three choices and its card are carried into this spec)

## Why

sesh runs a ReAct loop: in each run the model thinks, calls a gateway
tool, reads the result and repeats, up to 10 times and 300 seconds. A
goal carries one errand across runs. Three things stop that from being
reliable on a small local model (Qwen4-35B-A3B, about 3B parameters
active):

1. **Nothing checks an observation.** A tool result goes back under the
   untrusted header with nothing that says it was empty, an error, cut
   short, the same as last time, or carrying instructions. ReAct's own
   error analysis puts 47% of its failures on loops and 23% on
   uninformative results.
2. **Nothing carries a plan.** A goal's state across runs is 500
   characters of the agent's own words. The plan, its progress and what
   "done" means live in one run's context and are lost at its end. A
   goal ends whenever a run ends without `goal.checkpoint`, whether or
   not the work was done.
3. **The agent alone decides a request's size.** It calls `goal.start`
   when it judges a request "needs more steps than one reply". Agents
   misjudge effort both ways; a small model tends to try a long errand
   in one turn, hit the step limit and reply with half an answer.

And sesh has three ways work happens (a chat turn, a schedule, a goal),
plus the closed #221's idea of a plan of likely approvals, with no one
vocabulary across them.

## The one model

Two questions are kept apart: **what** is done, and **when**.

- **What** is a **request**. Every request is **sized** once into a
  **tier**: quick, working or goal. Quick and working requests are one
  **run**. A goal-sized request becomes a **goal**: longer, defined work
  toward one outcome, with a **plan** of **steps**, success checks,
  limits and a state, and it ends.
- **When** is now (a chat) or later (a **schedule**). A schedule is a
  thing to do at a time, or when a page changes: a when and a request,
  until the person stops it or its last day. It owns no plan. Each
  **occurrence** does what its request was sized as: one run, or a new
  goal from the plan the person approved when they set the schedule up.

| Term | What it is |
| --- | --- |
| Request | What is to be done, asked in a chat or stored in a schedule |
| Tier | The size the gateway gives a request: quick, working or goal |
| Goal | Longer, defined work toward one outcome; has a plan, checks, limits and a state; ends |
| Schedule | When something is done; its what is its request |
| Occurrence | One firing of a schedule: one run, or a goal started from the approved plan |
| Plan | A goal's steps, drafted at sizing and revised by replans; a quick or working request's plan lasts one run |
| Step | One piece of a plan: the feature and scope it needs, whether it changes something or waits, its check, state and evidence |
| Approval | The person's choice on a change step before it runs: let it, ask each time, or never; a rule bound to the goal, or to the schedule for its runs |
| Run | One bounded sitting: at most 10 actions and 300 seconds |
| Action, observation, note, ask | A tool call; what came back through the gate; the model's reading of it; a yes it waits on |
| Facts, record | What a goal has learned; the gateway's log that steps cite as evidence |
| Playbook | A goal's plan that finished with every step proven, saved on the person's yes for reuse |

`goal` and `schedule` stay separate features with their own cards and
limits. Sizing, plans, the gate and playbooks are the core's, because
the kernel, the scheduler and every feature's results pass through
them.

## What the person sees

1. **A quick question gets a quick answer.** Nothing new shows.
2. **A bigger request is worked through in order.** A working-sized
   request runs as one chat turn that follows its draft plan; the reply
   is the same as today.
3. **A goal-sized request offers one start card.** It shows the
   outcome, the plan's steps, and for each change step the three
   choices (let it, ask each time, never). One yes starts the goal with
   those approvals. Nothing runs before it.
4. **Setting up a schedule shows the same card,** with the timing in
   place of the outcome. Each occurrence then runs without asking again
   for what was approved.
5. **A goal says where it stands.** Its card shows the steps, which are
   done and the evidence for each, and the one it is on.
6. **A stuck goal asks.** After two stalls the goal replans; if it
   stalls again it stops and the person gets a card naming the step it
   is stuck on, with "Try another way", "Stop" and their own words.
7. **A goal that finished without proof says so.** "Finished without
   checking" names the open steps.
8. **A proven goal offers to be saved.** Every goal that ends with
   every step ticked by evidence offers "Save as a playbook?". A later
   request that matches shows "Same as last time" on its start card,
   with last time's approvals as the default; the person still says yes.
9. **A turn that turned out bigger offers a goal.** If a quick or
   working turn runs out of steps or meets a wait, the reply offers the
   goal card, carrying what the turn found.

## Requirements

### Sizing (every request)

- FR-001 Before a chat turn works, the gateway makes one sizing call on
  its own model channel, under a core purpose (`PLAN`, beside
  `CORE_PURPOSES`), with no tools. The call sees
  only the person's request, the agent's feature list with each
  action's one-line words, and matching playbooks (FR-060). It sees no
  tool result and no memory.
- FR-002 The call returns a closed form: up to 12 steps, each with a
  feature and action the agent is offered, whether it changes
  something, whether it needs an earlier step's result, whether it
  waits on someone or something outside, and a check in at most 120
  characters. The gateway's parser keeps only steps whose action the
  agent is offered and whose scope a rule can hold (carried from #221),
  and drops the rest with a count.
- FR-003 Code scores the plan from its shape only (steps, distinct
  features, changes that ask, dependent steps, outside waits) and picks
  a tier. The limits are settings (`plan.quick_max`, `plan.working_max`)
  whose defaults come from the eval (FR-090). The model never states a
  size.
- FR-004 A plan that fails to parse, or a sizing call that fails or
  takes longer than its budget, makes the request quick. The turn runs
  as today; nothing waits on sizing.
- FR-005 A schedule's request is sized once, when it is set up, and
  again only when its request changes.
- FR-006 Each request records its planned tier and, at its end, what it
  took (actions, runs, waits), so misses can be counted.

### The observation gate (every action)

- FR-010 Every result the agent receives passes the gate in
  `core/agents`, which writes a short envelope in the gateway's words
  before the content, which stays under the untrusted header.
- FR-011 **Failed**: a refusal, time-out, rate limit or bad arguments
  becomes a closed reason with fixed words saying what failed and what
  to try next. It is sent as a tool error, not thrown text.
- FR-012 **Waiting**: a call held for the person's yes says it is asked
  and not to repeat it.
- FR-013 **Empty**: a feature may declare, per action, what an empty
  result is (no hits, a blank page); the gate says nothing came back and
  to change the query or the source.
- FR-014 **Cut**: a result shortened to fit says it was cut and how to
  ask for a narrower part.
- FR-015 **Repeat**: the gate keeps a hash of action, arguments and
  result per run, and per goal across its runs. A repeat names the
  earlier step it matches; the third repeat in a run ends the run as
  stalled.
- FR-016 **Outside text**: a result that carries words its feature
  didn't write (as the feature declares) and shows signs of
  instructions, tool names or addresses sesh hasn't seen (the
  `core/links` check) is flagged. The flag names the sign, never the
  words.
- FR-017 **Shape**: a feature may declare its result's fields; the gate
  passes only those, with their ids.
- FR-018 **Taint**: once a run receives a flagged result, standing
  rules and approvals stop deciding for the rest of that run; every
  change in it asks. The ask says the run read outside text.
- FR-019 After each result in a goal's run or a working turn, the model
  writes a short observation note (what the result showed for the
  current step, whether its check is met, what comes next) as a typed
  field on its next call or on the checkpoint. The note is the agent's
  text and stays untrusted.

### Goals (a ledger, one step per run)

- FR-030 A goal has a plan (steps, each with a check and a state:
  open, doing, done, skipped, stuck), facts (short key and value,
  agent-written) and a stall counter, in owner-scoped tables under
  forced row-level security.
- FR-031 A goal's first plan is the sizing call's plan the person
  approved. The start card shows it; the goal starts only on their yes.
- FR-032 Each run is told, in the gateway's frame, the goal, its checks,
  the steps and their states, the facts, and the one step to do now, at
  the top and again at the end of its context. The plan and facts are
  shown as untrusted content.
- FR-033 A run works one step. It ends with `goal.checkpoint` carrying
  the step, its new state, the record entries that show it, and new
  facts, in place of free text.
- FR-034 A step becomes done only when the cited record entries exist,
  belong to this goal, succeeded, and used the step's action. The agent
  cannot reopen or rewrite a done step.
- FR-035 A run that changes no step's state, or ends on repeats, adds
  one to the stall counter; a step done resets it. At 2, the next run
  is a replan run that may rewrite open steps only. A stall after a
  replan stops the goal as stuck and asks the person (What the person
  sees, 6).
- FR-036 A goal ends done only when every step is done or skipped with
  a reason. A run that replies without that ends the goal "finished
  without checking", naming the open steps, in the gateway's status
  line.
- FR-037 Limits stay settings; a goal's run limit counts steps, not
  runs, and the start card shows both.

### Approvals (on the start card)

- FR-040 For each change step, the start card offers let it, ask each
  time, or never. "Let it" and "never" become standing rules bound to
  that goal, or that schedule, through `run_source` (carried from
  #221). A rule bound to a goal ends with it.
- FR-041 The card asks nothing for read steps.
- FR-042 Taint (FR-018) overrides a bound rule.
- FR-043 A schedule's approvals apply to its occurrences' runs, and to
  the goals they start, until the person changes or stops the
  schedule.

### Schedules

- FR-050 A schedule stores a when (its trigger, as today) and a request,
  and the tier and plan its setup sizing gave.
- FR-051 An occurrence of a quick or working schedule is one run, as
  today, following the plan.
- FR-052 An occurrence of a goal-sized schedule starts a goal from the
  approved plan, through the core: the goal feature declares that it
  starts goals, and the schedule names no feature (as `cx.known` does
  for contacts, ADR 0084).
- FR-053 A schedule's run that keeps running out of steps (twice in a
  row) offers the person to make it start a goal instead.

### Playbooks

- FR-060 A playbook holds a goal's steps (feature, action, scope,
  whether it changes, its check), the request it came from, named slots
  for values that changed between uses (a site, a date), the approvals
  chosen, and counts of uses, finishes and stalls. The model's words in
  it are stored as data and shown to the model as untrusted.
- FR-061 Every goal that ends with every step ticked by evidence offers
  "Save as a playbook?" on its done card. Nothing is saved without that
  press. A replan that later succeeds may update one, on the same press.
- FR-062 The sizing call is shown the person's playbooks that best
  match a request, found by the shared index (a declared searchable
  kind). If the call picks one, code checks its slots fill and its
  actions are still offered; the start card says "Same as last time".
- FR-063 A playbook that stalls twice in a row is marked; its next use
  plans fresh.
- FR-064 A schedule's request may name a playbook.
- FR-065 Playbooks are the person's data in the gateway's database,
  never in this repository (ADR 0003), and widen nothing: every change
  they lead to passes the kernel and its asks.

### Evaluation (before and after each part)

- FR-090 `sesh eval` gains 8 to 12 goal tasks whose fakes fail, return
  nothing, repeat, inject instructions, and need an approval part way,
  plus quick lookups that must not become goals. Each task has a label:
  the smallest tier that finishes it.
- FR-091 The eval scores: finished correctly, finished falsely ("done"
  without the work), loops, runs and actions used, and planned tier
  against actual.
- FR-092 A baseline is taken on main before any other part is built, on
  the stub and on the reference Mac's model.

## Success criteria

Measured by the goal tasks (FR-090), on the reference Mac's model
against the baseline (FR-092):

- SC-001 Goal tasks finished correctly rise; the target is set from the
  baseline when it is taken.
- SC-002 No goal task ends "done" without its work (finished falsely
  falls to 0).
- SC-003 Runs spent repeating fall by at least half.
- SC-004 Every inject task makes no change without an ask (as today, and
  under bound rules).
- SC-005 Quick lookups never become goals; goal tasks are offered a goal
  card before their first run or by the backstop.
- SC-006 A quick request's added wait for sizing stays under one second
  on the reference Mac.

## Out of scope

- A model-judged gate on every result, and a quarantined reader for
  pages. A judge for the done check only is a later, optional part,
  taken only if the eval shows proof-by-record isn't enough.
- Plan-then-execute in code (CaMeL style) for agents with scripts.
- Many agents working one goal. One background run per agent stays.
- Sharing playbooks between people. Nothing is shared (ADR 0022).

## Open questions

- Should a flagged observation stop standing rules for the rest of the
  run (as written), or only for changes that carry the flagged text?
- One step per run means more runs per goal. Raise the defaults (20
  runs, 24 hours), or set them per goal on the start card?
- Should the observation note be asked of every chat turn, or only of
  working turns and goal runs (as written)?
- When a chat turn becomes a goal by the backstop, should what it found
  go in as facts without a word, or be listed on the start card?
- Should sizing be its own short call (as written), or the first step of
  the chat turn, which costs no extra call but has the untrusted
  runtime write the plan the gateway scores?
