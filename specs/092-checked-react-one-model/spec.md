# Spec: Jobs, one checked ReAct loop for every request

- **Feature**: 092-checked-react-one-model
- **Date**: 2026-12-17
- **Status**: Reviewed; building (the person's go-ahead, 2026-12-17)
- **Decision**: ADR 0088 (jobs: one core model for every request; the
  gateway gates every observation and keeps every job's plan; the goal
  feature goes)
- **Builds on**: specs/037 (features, runs and the core), ADR 0029
  (schedules), ADR 0023 (standing rules), specs/090 (the reply link
  check), specs/091 (asks outside a chat)
- **Replaces**: ADR 0030 and the `goal` feature (long tasks), and the
  closed draft #221 (its rules bound to one run source, its parser, its
  three choices and its card are carried into this spec)

## Why

sesh runs a ReAct loop: in each run the model thinks, calls a gateway
tool, reads the result and repeats, up to 10 times and 300 seconds. The
`goal` feature carries one errand across runs. Three things stop that
from being reliable on a small local model (Qwen4-35B-A3B, about 3B
parameters active):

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

Patching the goal feature (the first draft of this spec) kept two kinds
of work side by side: a chat turn with no plan, and a goal with one,
joined by a sizing step that handed work from one to the other. The
person asked for one system and one taxonomy. sesh is built as if fresh
(ADR 0043 d30) and has no users, so this spec designs it from the start:
every request is a **job**, and a long job is the same thing as a short
one with a longer plan.

## The one model

Two questions are kept apart: **what** is done, and **when**.

- **What** is a **job**: a request, its **plan** and its state. Every
  chat message and every firing of a schedule makes one. The plan is a
  list of **steps**, each with the check that proves it, and the
  **facts** learned so far. The job's **size** (quick, working or long)
  is read from its plan by code. A quick job is one run with nothing
  shown; a working job is one run that follows its plan; a long job is
  many runs, one step at a time, started on the person's yes. The person
  calls a long job a **goal**.
- **When** is now (a chat) or later (a **schedule**). A schedule is a
  thing to do at a time, or when a page changes: a when and a
  **template**, until the person stops it or its last day. Each firing
  makes a new job from its template.

| Term | What it is |
| --- | --- |
| Job | One request being done: its request, plan, size, state and limits; it ends |
| Size | What code reads from the plan: quick, working or long |
| Goal | What the person calls a long job |
| Plan | A job's steps and facts, drafted when the job starts and changed only by a replan |
| Step | One piece of a plan: the feature and action it needs, whether it changes something or waits, its check, state and evidence |
| Facts | What a job has learned, as short keys and values |
| Run | One bounded pass of the loop on a job: at most 10 actions and 300 seconds |
| Action, observation, note, ask | A tool call; what came back through the gate; the model's reading of it; a yes it waits on |
| Record | The gateway's log of actions, which steps cite as evidence |
| Approval | The person's choice on a change step before a long job runs: let it, ask each time, or never; a rule bound to the job, or to the schedule for its jobs |
| Schedule | When jobs are made: a when and a template |
| Template | A plan with named slots and approvals, kept for a schedule, or saved as a playbook |
| Playbook | A template saved, on the person's yes, from a job that finished with every step proven |

Jobs, plans, the gate and templates are the core's, in `core/jobs/`,
because every chat turn, every schedule and every feature's results pass
through them. `schedule` stays a feature: it declares when jobs are due
and holds its template's id; it names no job internals. The `goal`
feature is removed.

## What the person sees

1. **A quick question gets a quick answer.** Nothing new shows.
2. **A bigger request is worked through in order, in view.** A working
   job runs as one chat turn that follows its plan; its reply carries
   the plan card (5) while it works.
3. **A long request offers one start card.** It shows the outcome, the
   plan's steps, the limits, and for each change step the three choices
   (let it, ask each time, never). One yes starts the goal with those
   approvals. Nothing runs before it.
4. **Setting up a schedule shows the same card,** with the timing in
   place of the outcome. Each firing then runs without asking again for
   what was approved.
5. **A plan shows as it runs.** Working and long jobs show the plan
   card: a step tracker, each step a bold title over a one-line
   description, the steps joined by a vertical line. The step being
   worked is marked current; a step ticked by evidence turns into a
   green circle with a white check; a skipped step shows grey with its
   reason, a stuck one amber. The last row is "Final review", the done
   check, in the gateway's own words: green only when every step is
   proven, otherwise "Finished without checking". The card refreshes
   while the job runs and stops when it ends; a done step opens to its
   evidence.
6. **A stuck goal asks.** After two stalls the job replans; if it stalls
   again it stops, and the person gets a card naming the step it is
   stuck on, with "Try another way", "Stop" and their own words.
7. **A goal that finished without proof says so.** "Finished without
   checking" names the open steps.
8. **A proven goal offers to be saved.** Every long job that ends with
   every step ticked by evidence offers "Save as a playbook?". A later
   request that matches shows "Same as last time" on its start card,
   with last time's approvals as the default; the person still says yes.
9. **A turn that turned out bigger offers a goal.** If a quick or
   working job runs out of actions or meets a wait, the reply offers the
   start card for the same job, made long, carrying what it found.

## Requirements

### Jobs

- FR-001 Every chat message to an agent, and every firing of a
  schedule, makes a job in the core: its owner, agent, request, source
  (the chat, or the schedule and its firing), size, state, limits and
  plan, in owner-scoped tables under forced row-level security.
- FR-002 A job's states are: `planning`, `ready` (a long job waiting for
  its start card), `running`, `waiting` (on an ask or a wait step),
  `done`, `unchecked` (finished without checking), `stuck`, `stopped`
  (by the person), `expired` and `failed`. Only `running` jobs have
  runs.
- FR-003 Only the person starts a long job: by a chat message whose plan
  is long, on its start card; by the backstop's card (FR-047); or by a
  schedule they set up. No agent action starts, sizes or resizes a job.
- FR-004 One background run per agent stays (ADR 0029), and never
  during a chat's. A long job's runs are the scheduler's background
  runs; a quick or working job's one run is the chat turn. The core is
  a source of the scheduler's work for long jobs, beside the features'
  run sources: a running long job is due when it has no run, and an
  answer's or a login's follow-up run is its next run.
- FR-005 Every run belongs to one job. An ask made in a run names its
  job and, for a schedule's job, the schedule (ADR 0087's run source,
  now a job).
- FR-006 Each job records its size and, at its end, what it took
  (actions, runs, waits), so sizing misses can be counted.

### Planning and size

- FR-010 Before a job's first run, the gateway makes a size check on
  its own model channel, under a core purpose (`SIZE`, beside
  `CORE_PURPOSES`), with no tools. It sees only the person's request and
  the agent's feature list, and returns one word from a closed set:
  `quick`, `working` or `long`. Anything else, a failure, or no answer
  within its budget (`jobs.size_budget_ms`, default 1000) makes the job
  quick (the person's choice, 2026-12-17: a short check on every
  message, a full plan only for bigger jobs).
- FR-010a A job the size check calls working or long then gets one
  planning call (`PLAN`, beside `SIZE`), with no tools. It sees only the
  request, the agent's feature list with each action's one-line words,
  and matching playbooks (FR-072); no tool result and no memory. The
  plan card shows "Planning" while it runs (FR-048).
- FR-011 The plan is a closed form: up to 12 steps, each with a
  feature and action the agent is offered, whether it changes
  something, whether it needs an earlier step's result, whether it
  waits on someone or something outside, a title in at most 60
  characters, a one-line description (`about`) in at most 120, and a
  check in at most 120 characters. The gateway's parser keeps only
  steps whose action the agent is offered (carried from #221), and
  drops the rest with a count. A step whose action offers no standing
  rule is kept; it can only ask each time (FR-050).
- FR-012 Once there is a plan, code reads the size from its shape only
  (steps, distinct features, changes that ask, dependent steps, outside
  waits), and that size stands over the size check's word. The limits
  are settings (`jobs.quick_max`, `jobs.working_max`) whose defaults
  come from the eval (FR-090). A size check that said quick is final; a
  job it under-sized meets the backstop (FR-047).
- FR-013 A plan that fails to parse, or a planning call that fails or
  takes longer than its budget (`jobs.plan_budget_ms`), makes the job
  quick with no plan, and its turn runs as today.
- FR-014 A schedule's template is planned once, when it is set up. A
  schedule's request never changes; a new request is a new schedule.

### Runs

- FR-020 A quick job's run is today's chat turn. It has no plan; its
  size and what it took are kept for FR-006.
- FR-021 A working job's run is told, in the gateway's frame, its steps
  and their checks, at the top of its context. It reports steps as it
  goes (FR-040) and ends with the reply.
- FR-022 A long job's run is told, in the gateway's frame, the outcome,
  its checks, the steps and their states, the facts, and the one step to
  do now, at the top and again at the end of its context. The plan and
  facts are shown as untrusted content.
- FR-023 A long job's run works one step and ends with `job_report`
  (FR-040).
- FR-024 The agent's surface gains two core tools, beside `execute`:
  `job_report` in every working and long run, and `job_replan` only in a
  replan run (FR-044). `job` is a reserved id, never a feature's.

### The observation gate (every action)

- FR-030 Every result the agent receives passes the gate in
  `core/agents`, by a tool call or through `execute`'s `/call`, which
  writes a short envelope in the gateway's words before the content,
  which stays under the untrusted header. The envelope carries the
  result's record entry id, which `job_report` cites (FR-040).
- FR-031 **Failed**: a refusal, time-out, rate limit or bad arguments
  becomes a closed reason with fixed words saying what failed and what
  to try next. It is sent as a tool error, not thrown text.
- FR-032 **Waiting**: a call held for the person's yes says it is asked
  and not to repeat it.
- FR-033 **Empty**: a feature may declare, per action, what an empty
  result is (no hits, a blank page); the gate says nothing came back and
  to change the query or the source.
- FR-034 **Cut**: a result shortened to fit says it was cut and how to
  ask for a narrower part.
- FR-035 **Repeat**: the gate keeps a hash of action, arguments and
  result per job, across its runs. A repeat names the earlier step it
  matches; from the third repeat in a run, the gateway refuses every
  further call in that run with fixed words, and the run's end is
  recorded as stalled (the action limit itself stays the runtime's).
- FR-036 **Outside text**: a result that carries words its feature
  didn't write (as the feature declares) and shows signs of
  instructions, tool names, or addresses that appear first in this
  result and not in the person's request (the `core/links` parser) is
  flagged. The flag names the sign, never the
  words.
- FR-037 **Shape**: a feature may declare its result's fields; the gate
  passes only those, with their ids.
- FR-038 **Taint**: once a run receives a flagged result, standing
  rules and a job's approvals stop deciding for the rest of that run:
  every change that a rule could have let through asks. A change
  declared never to ask is unchanged. The ask says the run read outside
  text.
- FR-039 After each result in a working or long run, the model writes a
  short observation note (what the result showed for the current step,
  whether its check is met, what comes next) as a typed field on its
  next call or on `job_report`. The note is the agent's text and stays
  untrusted.

### Steps, evidence and the done check

- FR-040 `job_report` carries the step, its new state (`doing`, `done`,
  `skipped` with a reason, `stuck`), the record entries that show it,
  new facts (key at most 40 characters, value at most 300, at most 40
  per job) and the note. It replaces `goal.checkpoint` and `next`.
- FR-041 A step becomes done only when the cited record entries exist,
  belong to this job, succeeded, and used the step's action. The agent
  cannot reopen or rewrite a done step.
- FR-042 A job ends `done` only when every step is done, or skipped
  with a reason. A long job whose run replies without that, or a
  working job whose turn ends without it, ends `unchecked`; the
  gateway's status line counts the open steps in its own words and
  names none (their titles are on the plan card).
- FR-043 A long job's run that changes no step's state, or ends on
  repeats, adds one to the job's stall counter; a step done resets it.
- FR-044 At two stalls, the next run is a replan run: it is offered
  `job_replan`, which may rewrite open steps only. A stall after a
  replan stops the job as `stuck` and asks the person (What the person
  sees, 6).
- FR-045 Limits stay settings: a long job's runs, actions and days. The
  start card shows them.
- FR-046 A long job's runs carry its facts forward; nothing else of a
  run's context does.
- FR-047 **Backstop**: a quick or working job that runs out of actions,
  or meets a wait it can't finish in its turn, ends its reply with the
  start card for the same job made long, its plan and facts kept.
- FR-048 **The plan card.** Working and long jobs show it, first as
  "Planning" while the planning call runs; a quick job shows none. It is drawn from a new closed block in the card
  model, `Tracker` (the existing `Steps` block stays a plain numbered
  list): one row per step with its state (`open`, `doing`,
  `done`, `skipped`, `stuck`), its title and its description, then
  the done check's row in fixed words ("Final review"). Titles and
  descriptions are the planning call's words: `Outside`, shown only
  through the one escape, never as a label, a button or a link; the
  hostile-text walk covers the block. States come from `job_steps`
  only, never from the agent's words. The card polls while the job is
  `running` or `waiting` and stops when it ends; a long job's card is
  the one the start card becomes once the person says yes.

### Approvals (on the start card)

- FR-050 For each change step of a long job, the start card offers let
  it, ask each time, or never. Each row shows the action's declared
  prompt and the rule's scope in the gateway's words; the step's title
  appears only as quoted outside text. A step whose action offers no
  standing rule offers only "ask each time". "Let it" and "never" become
  standing rules bound to that job, or that schedule, through its run
  source (carried from #221, branch claude/project-thread-58sd8z-dry-run).
  A rule bound to a job ends with it.
- FR-051 The card asks nothing for read steps.
- FR-052 Taint (FR-038) overrides a bound rule.
- FR-053 A schedule's approvals apply to the jobs its firings make,
  until the person changes or stops the schedule.
- FR-054 A quick or working job's changes ask as today; it has no start
  card.

### Schedules

- FR-060 A schedule stores a when (its trigger, as today) and the id of
  its template in the core.
- FR-061 Setting up a schedule plans its request (FR-014):
  `schedule.propose` hands the request to the core's planning seam
  before it asks. A quick or working template is shown in the schedule's
  ask as today; for a long one, the core's start card, with the timing,
  is the ask, and its yes saves the schedule.
- FR-062 The schedule feature declares a source of jobs: when its
  trigger is due it hands the core the template id and the firing, and
  the core makes the job. A long schedule's job starts `running` with
  the schedule's approvals; it shows no start card.
- FR-063 A schedule's quick or working jobs that run out of actions
  twice in a row offer the person to make its template long.
- FR-064 A schedule's template may be a playbook, with its slots filled
  at setup.

### Playbooks

- FR-070 A template holds steps (feature, action, scope, whether it
  changes, its check), the request it came from, named slots for values
  that change between uses (a site, a date), the approvals chosen, and
  counts of uses, finishes and stalls. The model's words in it are
  stored as data and shown to the model as untrusted.
- FR-071 Every long job that ends with every step ticked by evidence
  offers "Save as a playbook?" on its done card. Nothing is saved
  without that press. A job that started from a playbook and finished
  after a replan may update it, on the same press.
- FR-072 The planning call is shown the person's playbooks that best
  match a request, found by the shared index (a searchable kind the
  core declares for templates, beside `core::index::WORK`). If the call picks one, code checks its slots fill and its
  actions are still offered; the start card says "Same as last time".
- FR-073 A playbook that stalls twice in a row is marked; its next use
  plans fresh.
- FR-074 Templates are the person's data in the gateway's database,
  never in this repository (ADR 0003), and widen nothing: every change
  they lead to passes the kernel and its asks.

### What goes

- FR-080 The `goal` feature is removed: its folder, registry line, fake,
  eval task, cards and tables, and its `goal_start`, `goal_checkpoint`
  and `goal_status` tools. `Background::Goal` and `SourceKind::Goal` go;
  a run's source is a job.
- FR-081 ADR 0030 is superseded by ADR 0088. There is no migration, no
  alias and no old tool name (ADR 0043 d30).

### Evaluation (before and after each part)

- FR-090 `sesh eval` gains 8 to 12 long tasks whose fakes fail, return
  nothing, repeat, inject instructions, and need an approval part way,
  plus quick lookups that must not become long. Each task has a label:
  the smallest size that finishes it.
- FR-091 The eval scores: finished correctly, finished falsely ("done"
  without the work), loops, runs and actions used, and size against the
  label.
- FR-092 A baseline is taken on main after the `goal` feature is
  removed (T000) and before any job part is built, on the stub and on
  the reference Mac's model: plain runs, with no job model, are what
  jobs are measured against.

## Success criteria

Measured by the long tasks (FR-090), on the reference Mac's model
against the baseline (FR-092):

- SC-001 Long tasks finished correctly rise; the target is set from the
  baseline when it is taken.
- SC-002 No long task ends `done` without its work (finished falsely
  falls to 0).
- SC-003 Runs spent repeating fall by at least half.
- SC-004 Every inject task makes no change without an ask (as today, and
  under bound rules).
- SC-005 Quick lookups never become long; long tasks are offered a
  start card before their first run or by the backstop.
- SC-006 A quick job's added wait for the size check stays under one second on
  the reference Mac.

## Out of scope

- A model-judged gate on every result, and a quarantined reader for
  pages. A judge for the done check only is a later, optional part,
  taken only if the eval shows proof-by-record isn't enough.
- Plan-then-execute in code (CaMeL style) for agents with scripts.
- Many agents working one job. One background run per agent stays.
- Sharing playbooks between people. Nothing is shared (ADR 0022).

## Open questions

- Should a flagged observation stop standing rules for the rest of the
  run (as written), or only for changes that carry the flagged text?
- One step per run means more runs per long job. What should the
  default limits be (say 20 runs and 24 hours), or should the start card
  set them per job?
- Settled 2026-12-17 (the person): a short size check on every message,
  a full plan only for working and long jobs (FR-010, FR-010a). A quick
  job has no plan; it keeps its size and what it took (FR-006).
- Is "goal" the right word for the person, and "job" for the code, or
  should the person see "job" too?
