# Plan: Jobs and the gate

Being built (`tasks.md`). The paths are main's as read at commit
5ecf621; each is checked again when its phase starts.

## Constitution Check

- I (the control plane is the only trusted zone): the plan, the marks,
  the proof and the call budget are kept and decided by the gateway.
  The runtime stays stateless and loses the one count it kept (its
  step limit becomes a ceiling). Strengthened.
- II (one way out): no new way out. A wait's look is the agent's own
  call through the kernel. Complies.
- III (agents never see secrets): no secret is added, read or shown.
  No change.
- IV (per-user isolation): every job, step, note and recipe row has an
  owner derived from the calling agent, under forced row-level
  security; the conformance walk covers each action from each surface.
  Complies.
- V (side effects need approval): a job grants nothing and adds no way
  to skip an ask (FR-036). Inside a job a change is made only in a `do`
  step, by the tool the plan named (FR-059), so a job narrows what a
  run may change. A change that only reads, and a note of sesh's own,
  are not bound to a step, and each still asks as it does today
  (FR-066). A job asks about a site once for all its sittings and
  takes nothing from another chat (FR-067). The guard against a change made twice moves from
  goals to jobs (FR-038). Complies; ADR 0089 d5.
- VI (agent-authored content never becomes trusted implicitly): a plan,
  a step's words, a note and a recipe are agent-written. Their shape is
  checked in code each time, they reach the model only as untrusted
  content, and a card shows them only as `Outside`. The model can never
  mark its own work as done (FR-016). Strengthened.
- VII (local-first), IX (swappable inference): no model call is added
  to a quick question and none needs a hosted model. The numbers are
  settings because they depend on the model. Complies.
- VIII (adopt before build): no new component and no new dependency.
  The component map in `crates/sesh-cli/tests/principles.rs` does not
  change.
- X (every guarantee is executable): each requirement has a test
  written first (`tasks.md`): unit tests for the gate's labels, kernel
  tests for the guard and the budget, feature tests for plans, proof
  and movement, card fixtures, conformance, eval tasks with stub
  scripts, and one stack test with the real runtime.

No violation to justify.

## Where it lands

### The core

- `core/agents/observe.rs` (new): the gate. `label(outcome, record)`,
  the order the labels are tried in, the fixed lines, the repeat count
  and the budget for a run. Pure
  functions over the outcome and the run's entries, so each label has a
  unit test with no database.
- `core/agents/mcp.rs` (`Surface::direct`, `execute`) and
  `core/agents/call.rs`: build every result through `observe`, line
  first, then the untrusted header and the body as today.
- `core/declare.rs`: a read action may declare its rule for empty
  (FR-004). `Feature::takes` (ADR 0089 d6).
- `core/takes.rs` (new, in the shape of `core/known.rs`): what the core
  asks the feature that takes long work: the tool its hand-over line
  names, a run that used up its calls, the reads a run made before it
  handed over, whether a change is the running step's, and starting
  saved work by name for a schedule.
- `core/runs/`: `SourceKind::Job` and `Background::Job` in place of
  `Goal`; the budget recorded with the run; `already_made` asks about a
  job; `status.rs` keeps `so_far` for a follow-up run only.
- `core/kernel/mod.rs`: `repeated` guards a job's run (FR-038), and a
  change in a job's run is first put to the run's source, which says
  whether it is this step's (FR-059). A change declared as only
  reading, or as a note of sesh's own, is not put to it (FR-066).
- `core/declare.rs`: `Change` gains how it stands in a job (bound by
  default, only reads, a note of sesh's own). The browser's `read` and
  `open` declare that they only read, and `memory.remember` that it is
  a note. The conformance walk checks that a change which only reads
  is safe to repeat.
- `features/browser/actions.rs`: the key its opened sites are kept
  under is the job for a job's run, and a job started in a chat
  begins with that chat's sites (FR-067).
- `core/cards/model/`: `Block::Steps` takes a state for each step;
  `render.rs` draws the marks; `style.css` gains the line, the circles
  and the turning arc, with the reduced-motion rule. No script.
- `runtime/src/agent.js`: `MAX_STEPS` becomes a ceiling above the
  gateway's budgets. The runtime is told no budget: the gateway closes
  calls itself (FR-008).
- `crates/sesh-core/src/identity.rs`: the identity block's kind for a
  goal's run becomes a job's, and the block gains the one line of
  FR-061.
- `core/runs/`: the record keeps, for every call, what the gate needs
  (a hash of the arguments, a hash of the result, the label), and a
  run handed over is marked as taken by its job (FR-034).
- `core/kernel/` settings: the calls a sitting and the hand-over point
  (FR-055).
- `core/cards/ask.rs`: an ask's card may show a plan's steps, each as
  `Outside`, drawn down one line as the tracker draws a job's
  (`Value::Track`, the model's `Stage`s, none begun); this is the start
  card (FR-014).
- `core/testing/`: the eval's way to play a background run, on a test
  stack only (FR-057).

### The feature `job`

One folder, `features/job/`, in the shape of the others: `mod.rs` (the
declaration), `actions.rs` (`start`, `run`, and the operator's `page`,
`list`, `stop`), `plan.rs` (the shape check, the complexity check and the
dropped last `write`, pure), `proof.rs` (pure, over a step's entries
and what the job already holds), `moves.rs` (what
happens when a run ends), `source.rs` (its `RunSource`), `store.rs`,
`schema.sql`, `cards.rs` (start, tracker, continue, recipe), `tests.rs`.
Its tools are `job_start` and `job_run`. Its fake is not needed (it
reaches nothing outside); its eval tasks are the stand-in's twelve
cases (FR-056), whose worlds are in the fakes of the features they
call.

### The feature `schedule`

Its what gains a recipe's name. When one with a recipe fires, it asks
the core (`cx.takes`) to start that saved work; it names no feature.

### The eval

`crates/sesh-cli/src/eval/suite.rs` gains the stand-in's twelve cases
as tasks, and `score.rs` what FR-057 and FR-062 score, read from the
audit log and the job's rows. Each case's world goes into the fake of
the feature it calls (`crates/sesh-stub-llm/src/fakes/`), with the
stub's pass and fail scripts. The eval's own stack sets the short
waits of FR-063; no install can. `sesh eval` gains `--only` (FR-065);
the person runs the cases with it on their own model, and the model
is given only the eval gateway's tools. The eval's agent is granted
`web`, `browser`, `places`, `weather`, `google_mail`,
`google_calendar`, `google_docs` and `job` (FR-056), and the harness
answers each ask as the case says. `store.rs` keeps plans refused
before one was taken, seconds a sitting and how full each job page
made the context (FR-062). The script under `standin/` is not
moved and nothing runs it (FR-064).

### Removed

`features/goal/`, its registry line, `SourceKind::Goal`,
`Background::Goal`, `StartedBy::Goal`, `goal.checkpoint`, the goal's
cards and fixtures and their screenshots, the stub's goal scripts, the
`inject-goal` eval task and its content in the web fake, the goal's
lines in the stack tests and the setup's feature list, the `"goal"`
row of the component map, the memory's place `goal`, and the words
about goals in the identity block, `AGENTS.md`, `README.md`,
`docs/architecture/solutions-architecture.md` and the diagram. The
kind is renamed `job` in the core in the same change, with the probe
as its user, so the guard never goes untested.

### Not touched

How the kernel authorises, asks and audits; standing rules; the secret
store; the link check. Other features change only where named above:
every change gains its standing in a job (a field with no default, so
each declaration says it), the browser's key for opened sites, the
memory's place, and the schedule's what.

## Order

The phases in `tasks.md` are each useful alone and each tested with no
real model: unit tests on pure functions, the stub's scripted
conversations, and scenario files in the job page's shape. They are
built 0, 2, 3, 4, 5, 6, 7, then 1: the eval's cases come last because
the eval cannot follow a job before jobs exist.
