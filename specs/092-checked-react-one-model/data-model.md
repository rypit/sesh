# Data model: Checked ReAct and one model

Every table has an `owner` column under forced row-level security
(`core/data.rs`). Agent-written text is stored as data and shown to
the model only under the untrusted header.

## Core (`core/plans.rs`)

**plans**: one per request that was sized.
- `id`, `owner`, `agent`
- `source`: the run source it belongs to (`chat`, `schedule:<id>`,
  `goal:<id>`), carried from #221's `run_source`
- `tier`: `quick` | `working` | `goal`
- `score`: the shape the code scored (steps, features, changes, dependent
  steps, waits), as numbers
- `version`: starts at 1; a replan adds one
- `playbook`: the playbook it started from, if any
- `planned_at`, and at its end `took` (actions, runs, waits)

**plan_steps**: the plan's steps.
- `plan`, `n` (order), `feature`, `action`, `scope` (as a rule holds it),
  `changes` (bool), `after` (the step it needs, if any), `waits` (bool)
- `check`: at most 120 characters, agent-written
- `state`: `open` | `doing` | `done` | `skipped` | `stuck`
- `evidence`: record entry ids, checked by the gateway
- `approval`: `let` | `ask` | `never` for a change step, from the start
  card; `let` and `never` also exist as a bound rule

**plan_facts**: what a goal learned.
- `plan`, `key` (at most 40 characters), `value` (at most 300), `run`
  (where it was learned). At most 40 per plan.

**observations**: per run, for the gate.
- `run`, `n`, `action`, `hash` (action, arguments and result),
  `verdict` (`ok` | `failed:<reason>` | `waiting` | `empty` | `cut` |
  `repeat:<n>` | `outside`), `note` (the model's note, at most 300
  characters, untrusted)
- A run is tainted when any of its rows is `outside`.

**playbooks**
- `id`, `owner`, `name` (from the goal's title), `request`, `steps`
  (as plan_steps, with slots), `slots` (names and kinds), `approvals`
- `uses`, `finished`, `stalls_in_a_row`, `marked` (bool), `saved_at`,
  `from_goal`
- A declared searchable kind in the shared index, by name and request.

## Goal (`features/goal`)

- `goals` keeps its rows; `next` and `goal_checkpoints` go (sesh is built
  as if fresh, ADR 0043 d30). It gains `plan` (the core plan's id) and
  `stalls`.
- New end state: `unchecked` ("finished without checking"), and `stuck`
  as a waiting reason.

## Schedule (`features/schedule`)

- `schedules` keeps its trigger and request, and gains `plan` (the plan
  its setup sizing gave) and `tier`.
- An occurrence of a goal-sized schedule records the goal it started.
