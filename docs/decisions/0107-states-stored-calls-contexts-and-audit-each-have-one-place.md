# 0107. A state, a stored call, a feature's context and the core's audit rows each have one place

- **Status**: Proposed
- **Date**: 2026-12-23
- **Feature**: specs/112-kernel-group
- **Supersedes / Amends**: amends ADR 0020 (the core's own steps outside
  the action path write their row before they change anything, as an
  action does), ADR 0043 (a feature's context is opened in one place)
  and ADR 0045 d9 (a confirmed step passes the change's own check
  again)

## Context

The architecture review of main at 5334c8f found four rules of the core
each kept in several copies that had begun to differ:

- An ask's state is a word. "Still waiting, and not past its time" was
  worked out in six places, and two more never looked at the time, so
  an ask the housekeeping had not yet marked expired read as waiting to
  some readers and expired to others. A list row's and a
  confirmation's states were words too.
- A call that runs on the person's yes was rebuilt and checked in three
  copies (an approved ask, a confirmed step, a list's row); the
  confirmed step's copy lacked the change's own check.
- A feature's context was built in 19 places, each ending its own
  transaction; nine never woke the deferred worker. Nothing is broken
  by that today, since only one feature adds deferred work and none of
  the nine runs it.
- The core's own steps outside the kernel's action path wrote their
  audit rows by hand. 26 writes discarded a failure, and three steps
  changed something with no row required first.

The owner settled the shape in seven answers (specs/112, Input).

## Decision

1. **A state has one module.** An ask's (`core/asks.rs`), a list row's
   (`core/lists.rs`), a confirmation's (`core/confirm.rs`) and an
   operation record's (`core/operations.rs`) states are closed sets of
   that module. The words they are stored under appear nowhere else.
   The module says where a row stands at a time (an ask or a
   confirmation still marked waiting past its time is expired), maps
   that once to what a card shows and an agent is told, and makes every
   move, as a compare-and-set that reports whether it moved. No table
   changes: each column already refuses a word outside its set.
2. **One path runs a stored call** (`Kernel::stored`): as the agent
   that made it, it checks that the agent's owner is still the call's,
   that the action is still offered to it and is a change, that the
   arguments fit, and the change's own check, then runs it as any
   change, under the stored call's id. A refusal writes one row and
   settles the call's entry in its run. An approved ask, a confirmed
   step and a list's row are its only callers, and each keeps only its
   note and how it settles. A confirmed step therefore gains the
   change's own check.
3. **One method opens a feature's context** (`Kernel::with_cx`): the
   owner's transaction, the context, commit or rollback, and the wake
   of the deferred worker after a commit that added work. A context for
   another feature inside an open transaction (`Within::cx`) shares its
   record of work added. `Cx`'s constructor is private to its module.
4. **The core's own audit rows go through two calls.** `Audit::step`
   writes a changing step's attempt, runs the step only if that was
   written, and writes its outcome. `Audit::note` writes a row nothing
   waits on: a refusal, a count, a record of what already happened. A
   step that can't fail once begun (a takeover) writes its one row
   first and doesn't happen without it. No write's failure is
   discarded: a row that can't be written is logged by the gateway
   (who, feature, action, outcome; no content) and counted.
5. **What "a read carries on" covers.** Only rows of the kind
   `Audit::note` writes. A read through the action path and a card's
   drawing keep refusing when the audit log is down, as before.
6. **Checks keep each rule in its place**
   (`crates/sesh-cli/tests/principles.rs`): a state's word outside its
   module, a context built outside `core/cx.rs`, and an audit write
   bound to `_` each fail `make check`.

## Consequences

- With the audit log down, a grant found gone at its authority is not
  forgotten, the audit log is not pruned and a session is not taken
  over; each is refused and tried again later. These went ahead before.
- The audit log gains rows: an attempt before a gone grant is
  forgotten, and an attempt and an outcome each time the retention
  runs (it can't know beforehand whether a row is old enough; before,
  it wrote one row only when rows went).
- When a step's attempt was written, the change made and the outcome
  row lost, the caller is told the step's own result; the log holds an
  attempt with no outcome, and the gateway's log says a row was lost.
- An ask already marked expired answers "expired" to a late answer and
  a late press (it answered "already answered"); a call holding on an
  ask that runs out of time is told it expired at once.
- A hand-back is never refused for the audit log's sake: refusing it
  would leave the person holding a session they gave up.
- Left as found: a confirmed step or a list's row that is answered
  "connect first" counts as done, and a confirmed step whose outcome
  is unknown is stored as failed (`confirmations.outcome` has no word
  for either). A run's own states and a run entry's outcome words stay
  words until the runs group.

## Alternatives considered

- Routing the core's steps through the kernel's action path as actions
  of a core feature: one audit rule for everything, but every step
  would need a declaration, a surface and arguments it doesn't have.
  The owner chose the audit module's call.
- Refusing a read too when its row can't be written, everywhere: a
  failed login would then have to succeed or the port go down; a
  refusal that can't be recorded is still the right answer.
- Returning the lost outcome row as the step's error: the step
  happened, and saying it failed would be the worse lie.
- A type per state (so an illegal move can't be written): the rows
  come from the database and the moves are compare-and-sets there; an
  enum and one function say as much.
