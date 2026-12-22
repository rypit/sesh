# 0101. sesh records each outside change before it acts, and a page's step is proven by a look

- **Status**: Proposed
- **Date**: 2026-12-21
- **Feature**: specs/105-sesh-knows-what-it-did
- **Supersedes / Amends**: amends ADR 0020 (a change that reaches
  outside also gets an operation record, which the gateway can read),
  ADR 0089 (a `do` step whose tool doesn't confirm is proven only by a
  look after it) and ADR 0099 (an unknown outcome is kept on a record
  and holds an agent's same call)

## Context

The architectural reviews of main at b382f46 found that sesh couldn't
always say what it had done. A change's handler calls the provider
inside the database transaction that records it, so a commit that fails
after the call, or a restart in the middle, leaves no durable trace that
the call was made: the audit log has an "attempted" row, but the
gateway can't read the audit log, by design. Phase 1 (ADR 0099)
reported a failed commit as unknown, but kept nothing that outlived the
call, and nothing stopped the agent making the same call again. And a
job's `do` step was proven by its tool's success, which for a page (a
click, a submit) says only that the page answered, not that the errand
succeeded. Astra proposed the principle: sesh must be able to explain
what it intends to do, establish what it actually did, and safely
recover from anything in between. The owner chose this as phase 3.

## Decision

1. **An operation record** (`core/operations.rs`, table `operations`,
   owner and forced row-level security): before a change of a feature
   that reaches outside sesh runs, whoever makes it, the core writes a
   record of it in its own committed transaction: owner, agent and run
   if any, feature, action, a digest of the call (never its content),
   started. After the handler it is settled: done once the change
   committed, failed when the handler refused or only asked to connect
   or confirm, unknown when the commit failed. If the record can't be
   written, the change doesn't run. Ended records go with the runs
   (`runs_keep_days`).
2. **Recovery**: at start-up a record still started becomes unknown,
   and the agent that made it is told once, in the core's words naming
   the feature and action, to check before trying again.
3. **The hold**: an agent's change with the same owner, feature, action
   and digest as an unknown record younger than `unknown_hold_secs`
   (default one day) is refused, audited, and nobody is asked. The
   person on a card and the operator are not held: they can look.
4. **The provider's evidence**: an outcome may carry the provider's own
   id of what it made or changed (`Outcome::made`), kept bounded on the
   record and on the run's entry. Gmail's draft and send, Calendar's
   add and change, Contacts' add and change, Docs' create and
   Paperless's upload carry it.
5. **A look proves a page's step**: a job's `do` step whose tool
   doesn't confirm (its reply doesn't show the change took effect: the
   browser's) is proven only when, after the tool's change, a read in
   the step brought something new. Otherwise the step isn't proven, and
   the next sitting is told to look first. A confirming tool's step is
   proven as before.
6. **A page's evidence**: a browser change's evidence is read by the
   gateway from the page it landed on (`features/browser/evidence.rs`):
   a number after an order, confirmation, booking or reference label;
   "went through" or "failed" in the gateway's own words from fixed
   English lists; the page's site and title; and that a downloaded
   file was kept. A `do` step's page asks the agent to say what shows
   the change was made and to download a receipt the page offers. The
   gateway notes the wording; it doesn't judge the step by it.
7. **Principle XI** in the constitution (4.1.0), with these checks.

## Consequences

- One more short transaction for each outside change; none for a local
  one.
- The core doesn't ask the provider whether an unknown change happened;
  the agent looks with the feature's own reads. A provider-specific
  reconcile can come later on the same record.
- A held call that the person wants made can be made by the person.
- The provider's id isn't shown to anyone yet.

## Alternatives considered

- Reading the audit log for "attempted" rows: it is write-only to the
  gateway on purpose (ADR 0020).
- Splitting every handler into prepare, call and record: the cleaner
  shape, but every feature's handler changes; the record gets the same
  guarantee from the core alone.
- Holding the same call forever: a stuck call nobody can clear; the
  person can always make it, and one day is long enough to look.
