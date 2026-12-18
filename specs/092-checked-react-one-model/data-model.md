# Data model: Jobs

Every table has an `owner` column under forced row-level security
(`core/data.rs`). Agent-written text is stored as data and shown to the
model only under the untrusted header. sesh is built as if fresh (ADR
0043 d30): nothing here migrates the `goal` feature's tables, which are
deleted with it.

## Core (`core/jobs/`)

**jobs**: one per chat message to an agent and per schedule firing.
- `id`, `owner`, `agent`
- `request`: the person's words, or the template's request with its
  slots filled; untrusted
- `source`: `chat` (with the chat's id) or `schedule` (with the
  schedule's id and the firing's time), the run source that bound rules
  and asks name
- `template`: the template it was made from, if any
- `size`: `quick` | `working` | `long`; `shape`: the numbers code read
  it from (steps, features, changes that ask, dependent steps, waits)
- `state`: `planning` | `ready` | `running` | `waiting` | `done` |
  `unchecked` | `stuck` | `stopped` | `expired` | `failed`
- `stalls`, `replanned` (bool), `version` (the plan's, starts at 1)
- `limits`: runs, actions and days, from settings or the start card
- `created`, `started`, `ended`, and at its end `took` (actions, runs,
  waits)

**job_steps**: the plan's steps.
- `job`, `n` (order), `feature`, `action`, `scope` (as a rule holds
  it), `changes` (bool), `after` (the step it needs, if any), `waits`
  (bool)
- `title`: at most 60 characters; `about`: at most 120; `check`: at
  most 120 characters; all three planning-call-written (untrusted)
- `state`: `open` | `doing` | `done` | `skipped` | `stuck`; `reason`
  for a skip
- `evidence`: record entry ids, checked by the gateway (FR-041)
- `approval`: `let` | `ask` | `never` for a change step of a long job;
  `let` and `never` also exist as a bound rule

**job_facts**: what a job learned.
- `job`, `key` (at most 40 characters), `value` (at most 300), `run`
  (where it was learned). At most 40 per job.

**observations**: per run, for the gate.
- `run`, `n`, `entry` (the call's record entry, which a repeat's
  envelope names), `action`, `hash`; `job` from T020 on (the gate works
  per run until jobs exist) (action, arguments and result),
  `verdict` (`ok` | `failed:<reason>` | `waiting` | `empty` | `cut` |
  `repeat:<n>` | `outside`), `note` (the model's note, at most 300
  characters, untrusted)
- A run is tainted when any of its rows is `outside`.

**templates**: a plan kept for reuse.
- `id`, `owner`, `kind`: `schedule` (made when a schedule is set up,
  ended with it) | `playbook` (saved on the person's press)
- `name`, `request`, `steps` (as job_steps, with slots), `slots` (names
  and kinds), `approvals`, `size`
- `uses`, `finished`, `stalls_in_a_row`, `marked` (bool), `saved_at`,
  `from_job`
- Playbooks are a searchable kind the core declares in the shared
  index (beside `core::index::WORK`), by name and request.

**runs** (the run record, `core/runs/`): each run gains `job`. Each
record entry (`run_entries`) keeps its `id`, which the gate's envelope
shows to the agent and `job_report` cites; the gateway checks a cited
id's run belongs to the job (FR-041). (`Goal` already left
`SourceKind` and `Background` in T000.)

## Schedule (`features/schedule`)

- `schedules` keeps its trigger, chat and state; its stored request
  (never changed: a new request is a new schedule) moves into its
  template, and it gains `template` (the core template's
  id). Each firing records the job it made.

## Removed (T000, done)

- `features/goal`: `goals`, `goal_checkpoints` and the `next` note.
