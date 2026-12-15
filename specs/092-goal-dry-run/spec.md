# Spec: Collect a goal's likely approvals before it runs (draft)

- **Feature**: 092-goal-dry-run
- **Date**: 2026-12-15
- **Status**: Draft, waiting on the person's decisions below
- **Asked by**: RJ, on #193: "when a plan or goal is created, we should
  try to use a dry run mode to collect likely required approvals. Read
  operations for websites should be safe to do this. Write operations
  might not be, but we should still be able to tell or research what's
  probably needed, then prompt the user when that is understood."
- **Builds on**: specs/037 (runs, asks, standing rules), specs/071 (a
  goal or schedule starts on the person's yes), specs/091 (an ask made
  outside a chat says which goal or schedule made it)

## Why

A goal's or schedule's runs work with nobody watching. Each time one
needs a yes (a new site, a send, a change), it stops and waits, and the
person answers away from any chat, one ask at a time, often hours after
they set the goal up. Most of those asks are predictable when the goal is
made. If sesh found them then, the person could decide them together,
while the goal is fresh in their mind, and the runs could go on without
stopping.

## What the person would see

1. They approve a goal or schedule, as today.
2. Before its first real run, sesh works out what it will probably need.
3. One card lists it: the sites it would open, and the changes it would
   ask about (sends, edits, uploads), each with what it would be.
4. For each, they choose, per the options below, and the goal starts.
5. Anything the runs need later that wasn't on the list still asks, as
   specs/091 shows it.

## Decisions needed

### D1. How sesh finds the likely approvals

- **A. A plan, no calls.** The agent is asked, once, for the steps it
  would take and the sites and actions each needs, from the request and
  its tool list. The gateway checks each against the action's declared
  scope and keeps only what parses.
  - Cheap, one model turn, and nothing leaves the machine.
  - Least accurate: the agent guesses sites it hasn't seen; a page it
    would read could point elsewhere.
  - What it lists is agent-written: outside text, a proposal only.
- **B. A rehearsal run.** A first run of the goal in a rehearsal mode:
  reads that need no ask today go ahead (web search, memory, the
  library, a site already allowed in this run or by a rule); every
  change, and every read that would ask (a new site), is not done but
  recorded with its arguments, and the agent is told "recorded for
  approval" and carries on.
  - Most accurate for what it reaches.
  - Stops short at the first new site: it can't read what's behind it,
    so later steps are guesses again.
  - Costs a full run, and reads that need no ask still reach outside
    (search queries, allowed sites).
- **C. Both.** A plan first (A), then a rehearsal (B) in which the sites
  the plan named may be read, but only after the person allows that
  list on a first card.
  - Most complete; two cards and two model passes.

**About "reads are safe".** In sesh, opening or reading a site the agent
hasn't opened in this chat or run already asks, because the address
itself goes to that site and can carry data out (threat model F2). So a
rehearsal can't read new sites freely without undoing that. Options B
and C read only what needs no ask today, or what the person allowed on
the plan's card.

**Lean:** A first, as the smallest step that collects most of what's
predictable without reaching outside, with B as a later step if A's
lists turn out too thin.

### D2. What a yes on the list gives

- **A. A rule for this goal only.** A new kind of standing rule, bound
  to one goal or schedule: it covers that action within that scope only
  in that goal's runs, and ends when the goal ends (or after 90 days,
  whichever is first).
  - Fits the need exactly; nothing else gets the permission.
  - New in the kernel's rules (`policy.rs`): a rule's `run_source`.
- **B. An ordinary standing rule.** The same as "Always allow" on an ask
  today: every call of that action within the scope, by that agent, for
  90 days, in any chat or run.
  - No new kind of rule; much wider than the goal.
- **C. No permission, only a preview.** The list is a heads-up; every
  ask still comes, but the person already knows to expect it.
  - Changes nothing about approvals; saves no interruptions.

**Lean:** A.

### D3. Changes that never take a rule

Some actions ask every time and take no standing rule at all
(`google_sheets` and `google_slides` changes, `google_contacts` changes,
`schedule.propose`, uploads). Their likely asks would be listed as
"will ask you each time" with no choice. A Gmail send could be covered
only for its exact recipients, as its standing rules are today.

### D4. Goals only, or schedules too

- Goals run toward one end and their needs are clearest when they start.
- A schedule repeats the same request, so its first run's needs are
  likely its every run's needs: the list could be offered once, on its
  first run.

**Lean:** both, the same way.

## Requirements (once decided; written for D1 A, D2 A, D4 both)

- FR-001 After the person's yes to `goal.start` or `schedule.propose`,
  the core asks the goal's agent for its plan, once, as a run of its
  own with no tools (one model turn, within `run_secs`).
- FR-002 The plan is a list of likely calls: an action (`<feature>.<action>`)
  and the arguments its scope reads (a site, a recipient). The gateway
  keeps only actions the agent is granted, that ask, and whose scope
  parses from those arguments; at most 10.
- FR-003 One card lists them: for each, what it is (the action's
  question, the scope's values as outside text) and the choices this
  goal may, ask each time (the default), or never; an action that takes
  no rule shows "asks each time" alone.
- FR-004 A "this goal may" is a standing rule bound to the goal or
  schedule: it matches only in runs whose source is that one, and ends
  when it ends or after 90 days.
- FR-005 The goal's first run starts when the person answers the card,
  or after its ask expires (everything then asks as today).
- FR-006 Nothing in the plan is an instruction or a permission until the
  person chooses it on the card; the plan is never shown to another
  agent.

## Out of scope

- Doing any change in a rehearsal.
- A plan for a chat's work.
