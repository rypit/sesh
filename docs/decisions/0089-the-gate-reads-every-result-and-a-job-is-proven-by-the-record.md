# 0089. The gate reads every result, and a job is proven by the record

- **Status**: Proposed
- **Date**: 2026-12-18 (d2, d4, d5 and d8 changed the same day, after
  round one of the stand-in test, d4 again after round two, and d5
  when the eval's cases were written against sesh's tools;
  `research.md` of the spec)
- **Feature**: specs/093-jobs-and-the-gate
- **Supersedes / Amends**: ADR 0043 (the run kinds; what a feature may
  declare; where a tool result is built), ADR 0053 and 0072 (a goal's
  runs; a job's take their place), ADR 0060, 0069 and 0087 where they
  say "goal" (a job's run takes its place; 0069 d3's "a chat's run
  keeps no summary" now holds only for an agent that cannot hand work
  over, d11 below). The number 0088 was
  used by a draft that was closed and is skipped.
- **Amended by**: ADR 0098 (decisions 4, 5: listed changes), ADR 0099 (decision 2: a script's call in a job's run takes no place in the sitting), ADR 0101 (decision 5: a `do` step whose tool doesn't confirm is proven by a look after it), ADR 0108 (decisions 1, 2 and 5: the core has no kind of run named for a job; what a job's runs are is declared by its feature, and its questions about its runs are `cx.runs()`), ADR 0109 (decision 12: a test stack's chat is handed to the harness as a turn too)

## Context

sesh has no reliable way to finish long work. A run is one sitting,
limited inside the untrusted runtime. A goal is a string of sittings
that ends when the agent stops saying it isn't finished, with a short
agent-written note as its only memory between them. Nothing reads a
tool result before the model does.

sesh runs on a small local model. The research in
`specs/093-jobs-and-the-gate/research.md` finds that such models handle
short chains and fail long ones, loop, fill gaps with plausible things
and report success that did not happen, and that a prompt telling them
to plan and then execute makes them worse. The person asked for a loop
of think, call and read with a strong gate on what is read; for quick
and complex work to be told apart by complexity, not by trigger words
or size; for one set of words; for a schedule to be only a time; and
for work that succeeded to be reusable.

This touches principle V (what a job may do without asking), principle
VI (a plan and a recipe are agent-written), a component boundary (the
runtime's step limit; what the core asks of a feature) and the threat
model (a plan written after reading outside text).

## Decision

1. **The gate is the core's, and nothing skips it.** Every result an
   agent receives is built through one module, `core/agents/observe.rs`,
   which gives it one label in code (failed, empty, cut, repeat, asked
   or none) and puts the gateway's fixed line for that label before the
   untrusted header. No model decides a label and no outside word
   enters a line. A read action may declare what empty looks like for
   it; there is a default. The kernel's own word "gate", for the check
   on a change, is unchanged.
2. **The gateway owns the count of calls in a run.** It closes calls at
   the budget and at the second repeat, by answering without making
   them (the second repeat is the third time one call brings back one
   result). Once closed, only a hand-over or a reply works; a line that
   asks the model to stop is advice, and one model ignored it. The runtime keeps only a fixed ceiling; nothing it counts is
   relied on.
3. **Long work is a job, and `job` is a feature.** It takes the place of
   `goal`, which is removed whole with no migration (ADR 0043 d30). The
   core's run kinds are chat, schedule and job. Only what cannot be a
   feature is in the core: the gate, the budget, the run kind, and the
   guard of d5.
4. **Progress is the gateway's.** A step is marked proven only from the
   gateway's record of that step's runs, by a rule for its kind. A read
   counts only when it brought back something the job did not already
   hold. What a run did before its plan was taken is the first step's
   record, and the card says how much of that step's proof was made
   before the job. No
   action and no reply lets an agent mark, finish or skip a step; only
   the person skips. Final Review is the gateway's check followed by a
   run with no tools.
5. **A job grants nothing.** A change in a job's run is authorised,
   gated, asked and audited as the same change in a chat's run, under
   the person's standing rules as they are. A plan, a recipe and a
   press of Start are never a yes to a change. Inside a job a change is
   made only in a `do` step, by the tool the plan named for it, so a
   job narrows what a run may change and never widens it. A change
   declares how it stands in a job: bound to its step unless it says
   that it only reads (the browser reading a page, which asks before a
   new site) or is a note of sesh's own. The sites a job has opened are
   kept under the job, so the person is asked once a site for all its
   sittings, and a job started in a chat begins with that chat's. The guard against a
   change made twice across runs, which main has for a goal, is the
   job's.
6. **The core names no feature when it hands work over.** A feature
   that takes long work declares it (`Feature::takes`, in the pattern of
   ADR 0084's `knows`). Through that declaration only, the core's
   hand-over line names the feature's tool, a run that used up its
   calls is offered to it, and a schedule starts saved work by name
   and asks whether the work its last run handed over is unfinished
   (`Works`, called only by the core, as the core, for the same owner).
   The core asks only a feature the agent is granted; with none, the
   line names no tool and a schedule with a recipe pauses. The
   declaration names the tool that starts new work (`start`) and any
   that starts saved work (`also`); `Works` answers three things and
   no more: whether work is unfinished, whether the owner has saved
   work by a name (`known`, asked before a schedule with that name is
   proposed), and to begin it (`begin`, for a schedule's time).
7. **A plan and a recipe are agent-written content.** Their shape is
   checked in code each time they are used. They reach a model only on
   the job page, as untrusted content under the core's header, and a
   card shows them only as `Outside`. A recipe is saved only on the
   person's press, from a job whose every step was proven.
8. **Quick and complex are told apart in code, with no model call.**
   Once from the plan's shape when the model offers one (a job has a
   wait, or three or more steps that read or change), and once from
   the gateway's count when it doesn't. No message is classified before
   its run.
9. **A wait is the gateway's.** It repeats one read the plan names, on
   a timer no faster than a schedule may run, through the kernel as the
   agent's own call, with no model run. What a look brings back goes on
   the job page marked as outside data. A source says so by handing the
   scheduler a `Due` with a `look` (a tool and its arguments): the
   scheduler makes the run, the one call through the gate and the
   kernel, and ends the run, with no runtime call.
10. **No new concept for outside text.** A result's content is marked
    as untrusted data, as today. Because a job carries no approval
    (d5), nothing new needs protecting from it.
11. **A job asks before it starts.** Handing over a plan is a change
    that asks every time, with no standing rule, and its ask is the
    start card with the plan on it. That holds in a chat, in a
    schedule's run and after Continue. The one start that does not ask
    is a recipe run by a schedule the person approved with the
    recipe's name on its card. The kernel holds an approved call's
    outcome for a retry of the same call; for a call that hands work
    over it holds it for no time, so the same plan or the same recipe
    handed over again is a new ask and never answered from an earlier
    yes. So that a job can start from what its
    run already found, a chat's run of an agent that can hand work over
    keeps the first part of each result with its record, as a
    background run does; before this a chat's run kept none (ADR 0069
    d3). It is the person's own data, under their owner, removed with
    the run.
12. **The eval follows a job through a test stack's gateway only.** A
    job's sittings are background runs the gateway starts, so the
    eval's harness cannot start them as it starts a chat. A test
    stack's gateway (ADR 0043 d32) hands its harness the run it would
    send the agent's runtime and takes back the reply, and tells its
    time later when asked, so a wait step's looks come without the
    wait. A household's gateway has none of the three routes. Nothing
    else about a job differs under the eval: the same scheduler, the
    same gate, the same asks. The harness that follows a job
    (`eval/long.rs`) is the CLI's one module that names the `job`
    feature outside the suite's tasks: it reads the job's rows by the
    operator's commands and presses its cards as the person would, and
    ends what earlier tasks left to run before it moves the clock. The
    principles test lists it.

## Consequences

- Every chat gets the gate, jobs or not: a failed call, an empty read
  and a repeated call are each said plainly before the model answers.
- A job is slower than a model working freely: one step a sitting, and
  each sitting starts from the job page alone.
- Proof is as strong as its kind. A `do`, an `ask` and a `wait` are
  strongly proven. A `find` shows that something was read, and a
  `write` only that a note exists; the card says which.
- A plan handed over in the middle of a run is written after the model
  has read outside results, so a page can shape a plan. What bounds it:
  d5, the person's rules on every change, and the plan shown on a card
  before it starts (d11).
- Nothing checks the reply of a quick run. The gate tells the model
  what happened; whether it says so is to be measured. A promise of
  later work with no job behind it is the same weakness.
- The goal feature, its tables, cards, tools and words are gone, and
  the ADRs that name a goal's run are read as a job's.
- The runtime's instructions lose their words about goals and gain one
  line: nothing happens after a reply unless a job or a schedule is
  running. They gain none about planning: the plan is a tool.

## Alternatives considered

- **Classify every message with a model call before its run.** Adds a
  call and a wait to every quick question, and asks a small model for a
  judgement before it has seen anything. The count in d8 catches what
  the model does not offer.
- **Let the agent report its own progress** (a tool that marks a step
  done and names its evidence). Spends calls from a small budget, loses
  the work when the report is forgotten, and trusts the party the
  research says reports success that did not happen.
- **Approve a job's changes once, on its start card.** Lets a change
  run later without asking, on the strength of a plan a model wrote,
  and then needs a rule to protect that approval from outside text.
- **Jobs in the core.** Would let the core name its own hand-over tool
  and skip d6. It also grows the core by a schema, cards and tools that
  the feature contract already carries.
- **Plan, then execute, inside one sitting.** The research found it
  made every tested model worse.
- **As many steps a sitting as fit.** Faster. It brings back the long
  chain inside a sitting, and makes proof for one step depend on calls
  made for another. Left until there are timings from a real model.
- **A plan with no start card.** Faster by a tap. A bad plan then
  costs the sittings it ran before the person looked, and nobody sees
  a plan written after outside results were read. The person chose
  the card.
