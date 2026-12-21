# 0098. A job's changes may be listed and approved once

- **Status**: Proposed
- **Date**: 2026-12-19
- **Feature**: specs/100-big-jobs
- **Supersedes / Amends**: amends ADR 0089 (decision 4: how a `do` step
  is proven when its changes were listed; decision 5: "asked ... as the
  same change in a chat's run", which a listed change is not, one at a
  time) and ADR 0069 (what "asks every time" means when the person sees
  every change on one card). ADR 0044's script grant stands; this ADR
  gives a script in a job's run its own budget.
- **Amended by**: ADR 0099 (decision 6: a script's calls in a job's run are made not to count; before, they did)

## Context

A job (ADR 0089) cannot make a few hundred changes. Each change that
asks makes its own ask and card; a sitting has ten calls; a script 50
calls in 30 seconds; and a `do` step is proven by its first change. The
owner hit this with a job to bring a spreadsheet's addresses into his
Google contacts: up to 240 changes. He asked for a way for a job to
"bulk request permissions, granted only for that job", found by a "dry
run", that is general ("I don't want to bloat the mcp") and that lets a
job use scripts for "complex composition filtering or bulk actions".

The research the design document cites agrees on one shape: let the
agent plan and compose freely, and keep the effects in a place the
person can see whole before anything happens (plan-then-execute and
"dry run" designs; CaMeL's separation of what the model proposes from
what the interpreter does; the approval fatigue that one card a change
causes).

## Decision

1. **A change may be listed in a job.** A change declares it
   (`InJob::Listed`). In a job's `do` step that names its tool, where it
   would ask, it is appended to the run's list instead: checked,
   audited, never run. It stands in a job as a bound change in every
   other way. A standing rule's refusal still refuses before anything
   is listed, and its allowance still makes the change. Outside a job
   nothing changes.
2. **A list is put to the person once a sitting.** When the run that
   listed rows ends, the core reads what each row's change is about
   now with the action's own listing (`Listing::before`), keeps it with the row,
   and makes one ask for the list. The run ends waiting on it, and the
   job waits as on any ask. The list's ask counts once against the
   person's limits and is answered only in their signed-in chat.
3. **The person sees every row.** The list's card is its own, apart
   from the job's card, which keeps the job's steps: it names the job,
   then what changes counted by kind, a kind fewer rows make marked to
   look at first, then every row on one line with what it holds now and
   what it becomes, in a box that scrolls. The yes counts the ticked
   rows. Every row starts ticked except one whose "before" couldn't be
   read. No standing rule is offered on a list.
4. **The gateway makes the list, with no model.** On the yes, each
   ticked row is made in order as the agent that listed it, through the
   kernel's checks and audit, one row at a time. A row whose "before"
   is not what the card showed is skipped. A row that fails doesn't
   stop the rest. The list's one entry in the sitting's record is
   settled done when at least one row was made, so ADR 0089 d4's proof
   of a `do` step holds unchanged; the job page holds the counts. A
   change made from a list is a change the job has made, for the guard
   against making it twice.
5. **"Asks every time" is met by a card that shows every change.** A
   feature whose changes ask every time with no standing rule (Google
   contacts) may declare them listed: the person still sees each
   change, whole, before it is made, and a yes on the list is for that
   list only.
6. **A script in a job may do a whole step.** In a job's run one
   execution may make `gateway.job_max_calls` calls (500, at most 2000)
   within `gateway.job_deadline_secs` (180 s, at most 240, within the
   runtime's tool timeout). Elsewhere the limits are as they were. A
   script's calls still don't count against the sitting.
7. **Slim storage.** A row is kept in one core table with the owner
   policy, deleted 30 days after its list ends. Nothing is written to a
   file.

## Alternatives

- **A bulk tool per feature** (`google_contacts_change_many`): what the
  owner ruled out; every feature would grow a second set of tools.
- **A standing rule scoped to a job**: a rule is a yes to calls the
  person hasn't seen; contacts take no rule by design.
- **A dry run that replays the job twice** (once to list, once to
  make): the second run is a model's, and may not do what was approved.
- **Listing in a chat too**: left for later (named in the spec).

## Consequences

- One card can carry hundreds of rows; the card scrolls, and the
  person may untick any.
- A row is read twice more than a single change is (its "before" at
  the list's end and again when it is made).
- The rows are made inside the answer; a long list takes as long as
  its changes take.
