# Implementation Plan: Big jobs and one approval for many changes

**Branch**: `claude/project-thread-ecgzwy` | **Spec**: [spec.md](spec.md)

## Summary

A job's `do` step that names a change declared `InJob::Listed` lists
its changes instead of making them: the kernel's gate, at the point it
would make an ask, appends a row to the run's list. When the run ends,
the scheduler closes the list into one ask, which the run ends waiting
on, as on any ask. The ask's card is the core's list card. The
person's yes, with the rows left ticked, makes each row through the
kernel with no model; the list's one entry in the sitting's record is
settled, and the job's existing proof (`proof::made`) and wait
(`Cx::waiting`) see a done change of the step's tool. A script in a
job's run gets a larger call budget and deadline.

## Technical Context

Rust (the gateway, `#![forbid(unsafe_code)]`), Postgres under forced
row-level security, the card model (`core/cards/model/`). No new
component, no new outside service, no new module reaching one.

## Constitution Check

- **I/II (the gateway is the only way; agents get no built-in tools)**:
  unchanged. Listing is the kernel's; making a row is the kernel's
  `run` with the agent as actor, as `run_stored` does for an ask.
- **III (scoped to the owner)**: `list_rows` has an `owner` column
  under the owner policy; the list's ask is the owner's ask; only the
  owner answers it (F6).
- **V (asks before it acts)**: every listed change is shown on the card
  before it is made; its "before" is checked again at the moment it is
  made; nothing is made on a rule the person didn't make.
- **VI (agent-written content is data)**: rows, their arguments and
  their "before" are outside text on the card, escaped by the one
  escape; a row's arguments are checked again when it is made.
- **VIII (one module per component)**: unchanged (the before is read
  by the feature's own listing reader, `Listing::before`, through its own client).
- Needs an ADR: it changes the gateway's approval rules (one yes for
  many changes, and AGENTS.md's "on the person's yes, every time" for
  contacts). ADR 0098.

## Project Structure

```text
crates/sesh-gateway/src/core/
  declare.rs          InJob::Listed
  lists.rs            the store: rows, close, outcome, sweep (new)
  tables.rs           list_rows; asks.rows
  asks.rs             Ask::rows (a list's ask)
  kernel/mod.rs       the gate lists; close a run's list; make a list
  kernel/lists.rs     closing and making (new)
  runs/scheduler.rs   a background run's end closes its list
  runs/source.rs      Stands of Listed
  runs/mod.rs         already_made also reads made rows
  cards/ask.rs        a list's ask is drawn by cards/list.rs
  cards/list.rs       the list card (new)
  cards/model/        Block::Ticks; card.js collects ticked values
  agents/caps.rs      a capability's own call limit
  agents/mcp.rs       a job's script budget
  testing/probe.rs    probe.drop, a listed change
crates/sesh-core/src/lib.rs     job_max_calls, job_deadline_secs
crates/sesh-gateway/src/features/google_contacts/mod.rs  add, change listed
crates/sesh-gateway/src/features/job/mod.rs              job_start's words
docs/decisions/0098-*.md, AGENTS.md, specs/037 contracts, architecture doc
```

## Phases

1. Docs: spec, plan, tasks, ADR 0098.
2. Script budget (tests first in `core/agents/tests.rs`).
3. Listing in the gate (tests first, kernel and runs tier on the probe).
4. Closing a list at a run's end; the list's ask; the job waits.
5. The list card (fixtures, hostile text, screenshots).
6. Making a list on the yes; settling the entry; the guard.
7. Contacts declare `Listed`; `job_start`'s words; AGENTS.md; contracts;
   architecture doc.
8. `make check`, the draft pull request, CI.

## Trade-offs the pull request names

- The list is shown at the sitting's end, not when the step ends: a
  step of several sittings gets one list a sitting.
- Rows are made in the answer's request; a list of 500 rows takes as
  long as 500 changes take.
- A "before" is read once a row at the list's end and once again when
  it is made: two reads a row more than today's one card a change.
