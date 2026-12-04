# Feature Specification: Features and a core

**Feature Branch**: `claude/zealous-pascal-qk9t80`

**Created**: 2026-12-04

**Status**: Proposed (the household has not read it yet)

**Input**: the architecture review of 2026-12-04, agreed in
conversation with the repository's owner: the gateway is two parts, a
core and features; a feature is one folder with one declaration; three
surfaces; a closed list of hooks; one kernel that runs every action.
ADR 0043.

**Numbering**: this is `specs/037`; its ADR is 0043. It follows
`specs/036` (ADR 0042), which removes Google first. In this document
"feature" means the code unit defined in
[vocabulary.md](vocabulary.md), and "spec" means a numbered change.

## Why

The gateway grew one spec at a time, and each part reached the rest by
whatever route was nearest. Checked against the code on 2026-12-04
(`gw/` is `crates/sesh-gateway/src/`):

1. **Only an agent's call goes through one path.** `gw/calls.rs`
   resolves, gates, writes the attempt row, executes and records. A
   card's handler and an operator's admin route do each of those by
   hand: handlers in fourteen files under `gw/pages/` call a local
   `audit` helper about 36 times, and ten more modules build an audit
   `Entry` themselves. Spec 035's inventory found one card's decline
   acting before its audit row (the Google card's, since removed).
2. **The same action is written once per surface.** Forgetting a
   memory is `memory.forget`, a handler in `gw/pages/my_memories.rs`
   and another in `gw/pages/memory.rs` for `sesh memory forget`.
3. **The core names features.** `calls.rs` calls
   `task::already_made` and `task::record_step`. The relay builds the
   files block, counts memory changes on `Gateway.remembered`, adds the
   memory note, attaches handed-over files and listens on the browser's
   `in_use` channel. `relay/turns.rs` keeps the tasks started, the
   memory card asked for and the credential cards. `gw/main.rs` starts
   each background job by name. `runtime/src/recall.js` calls memory by
   name before a turn. The `Gateway` struct has a field for each
   feature's store.
4. **Two connectors are named for a grouping.** `search` (`web`,
   `wiki`, `article`) and `geo` (`forecast`, `geocode`, `nearby`) reach
   four services (SearXNG, Kiwix, Open-Meteo, Nominatim) through one
   module, `gw/connectors/mod.rs`.
5. **"Feature" means two things**: a numbered spec in `AGENTS.md` and
   the constitution, a part of the product everywhere else.

## User Scenarios & Testing

The users of this spec are the people and agents who change sesh, and
through them the household: nothing a person or an agent sees changes
except the tool names of User Story 6.

### User Story 1 - One vocabulary (Priority: P1)

Someone reading or changing sesh finds each term defined once, with an
example from the code, and the documents use it that way.

**Independent test**: [vocabulary.md](vocabulary.md) defines every term
ADR 0043 uses; each example names code that exists.

### User Story 2 - The layers can't get worse (Priority: P1)

A change that makes the core name a feature, or one feature name
another, fails `make check`, from the first day, before any code has
moved.

**Independent test**: the layer test in
`crates/sesh-cli/tests/principles.rs` assigns every gateway source file
to the core or to one feature, and holds a list of today's violations.

**Acceptance scenarios**:

1. **Given** the list of today's violations, **when** `make check`
   runs on today's code, **then** it passes.
2. **Given** a new line in a core file that names a feature's module,
   **when** `make check` runs, **then** it fails and names the file.
3. **Given** a violation that has been fixed, **when** its entry is
   still in the list, **then** the test fails: the list only shrinks.
4. **Given** a new source file assigned to no part, **when**
   `make check` runs, **then** it fails.

### User Story 3 - A feature is one folder (Priority: P2)

Memory, the first feature moved, is one folder with one declaration.
Deleting the folder and its registry line leaves a gateway that builds
and passes every test that isn't memory's.

**Independent test**: a check builds the gateway with memory's registry
line removed; no core file and no other feature names memory.

**Acceptance scenarios**:

1. **Given** memory as a feature, **when** an agent calls
   `memory.remember`, `memory.recall` or any other memory tool,
   **then** the result and the audit rows are as today.
2. **Given** memory's folder, **when** the layer test lists what it
   names, **then** it names only the core's handles.

### User Story 4 - Every action runs through the kernel (Priority: P2)

Forgetting a memory is one handler. The agent's tool, the card's button
and `sesh memory forget` all reach it through the kernel, which writes
the audit row before the change whoever asked.

**Independent test**: with an audit log that refuses writes, the action
changes nothing from any of the three surfaces.

**Acceptance scenarios**:

1. **Given** an agent, **when** it calls a change that asks, **then**
   the person is asked as today.
2. **Given** the person, **when** they tap the same change on a card,
   **then** no approval is asked, and the audit row is written first.
3. **Given** the operator's command, **when** it carries no admin
   token, **then** it is refused and the refusal is audited.
4. **Given** any actor, **when** the action runs, **then** the owner is
   the one the kernel derived, never an argument.

### User Story 5 - Hooks replace private routes (Priority: P2)

The core runs each hook for every feature that declares it and names no
feature while doing so.

**Independent test**: the layer test's list holds no entry for
`calls.rs`, `relay.rs`, `relay/turns.rs` or `main.rs`; a test feature
that declares every hook sees each one run.

**Acceptance scenarios**:

1. **Given** a before-a-turn hook, **when** it returns text, **then**
   the text is bounded and reaches the model only under the gateway's
   untrusted header.
2. **Given** a before-a-call hook, **when** it answers, **then** the
   call carries on or is answered as already done; its arguments are
   the ones the agent sent.
3. **Given** an after-a-call, session-start or after-a-turn hook,
   **when** it runs, **then** it can add effects and can't change the
   call's result.
4. **Given** a hook that fails, **when** the turn or call goes on,
   **then** the failure is logged without content and nothing else is
   lost.

### User Story 6 - Four features in place of search and geo (Priority: P3)

An agent's tools for the web, Wikipedia, the weather and places each
carry their feature's name.

**Independent test**: the registry serves the four names and neither
`search` nor `geo`; each has its own seam in the component map and its
own adversarial eval task.

### User Story 7 - The scheduler is the core's (Priority: P3)

A scheduled run and a long task's piece are started and recorded by the
scheduler. The `schedule` and `task` features hand it work and read
what it recorded.

**Independent test**: the call path names no feature; a step of a run
is recorded with the `task` feature's registry line removed.

### Edge Cases

- **A feature with no tools** (cards or commands only) is a feature.
- **A hook that returns more than its bound** is cut by the kernel, and
  says so, as tool results are today (spec 030).
- **Two features declare the same hook**: both run, in registry order.
- **An informing effect with nobody present**, and **an ask nobody
  answers**: open questions 3 and 4 below.
- **The test connectors** (`testgate`, `testcred`) are a feature that
  exists only in test stacks, as today.

## Requirements

### Functional Requirements

**The vocabulary**

- **FR-001**: [vocabulary.md](vocabulary.md) MUST define core, feature,
  surface, tools, cards, commands, action, hook, kernel, actor,
  scheduler, chat relay, port, seam, result, effect (informing and
  asking), session and notice, each with one example from the code.
- **FR-002**: `AGENTS.md` and the constitution's workflow MUST say
  "spec NNN" where they mean a numbered change. This is a wording
  change to make; nothing in this spec's first phase makes it.

**The two parts**

- **FR-003**: Every source file of the gateway MUST belong to the core
  or to exactly one feature.
- **FR-004**: The core MUST NOT name a feature, except in the one
  registry.
- **FR-005**: A feature MUST NOT name another feature.
- **FR-006**: A feature MUST be one folder with one declaration, named
  for what it does. Its tools MUST carry its name.
- **FR-007**: Nothing MAY mark a feature as privileged or of a kind:
  what a feature is follows from what it declares (its tables, the
  outside services it reaches, its credentials).
- **FR-008**: Removing a feature's folder and its registry line MUST
  leave a gateway that builds.

**Surfaces and actions**

- **FR-009**: A feature shows up through tools, cards and commands, and
  nothing else. Any feature MAY have any of them.
- **FR-010**: A person's full page MUST be the same card in a larger
  shell.
- **FR-011**: A command MUST reach the gateway only through the admin
  port; the admin route is not a surface of its own.
- **FR-012**: Each read or change MUST be declared once, as an action
  with one handler, whatever surfaces reach it.

**The kernel**

- **FR-013**: The kernel MUST run every action from every surface: it
  authorises the actor, derives the owner, gates, audits before a
  change, executes and records.
- **FR-014**: An agent's change MUST be gated as today (its policy row,
  standing rules, the person's approval).
- **FR-015**: The person's own action on a card MUST pass no approval
  gate and MUST be audited before it acts; if the row can't be written,
  nothing is done.
- **FR-016**: An operator's action MUST require the admin token.
- **FR-017**: The database, the audit log, the secret store, outbound
  requests, the approval channel and the model channel MUST be the
  kernel's. A feature gets only narrowed handles to them.
- **FR-018**: No feature MAY write an audit row itself.

**Hooks**

- **FR-019**: The hooks MUST be a closed list the kernel owns: before a
  turn, before a call, after a call, session start, after a turn,
  housekeeping.
- **FR-020**: Before a turn MUST return bounded text, which the gateway
  marks untrusted under its own header.
- **FR-021**: Before a call MUST return only "carry on" or "already
  done", never changed arguments.
- **FR-022**: After a call, session start and after a turn MUST return
  effects only.
- **FR-023**: Today's private routes MUST go: the runtime's memory call
  before a turn, `relay::memory_embed` and `Gateway.remembered`, the
  call path calling task code by name, and the browser's own channel
  to the relay.

**The scheduler, the core and seams**

- **FR-024**: The scheduler MUST be part of the core, beside the chat
  relay. The `schedule` and `task` features MUST be ordinary features
  that hand work to it.
- **FR-025**: Recording the steps of a piece of work MUST be the
  scheduler's.
- **FR-026**: Each adopted component MUST still be reached through one
  module (constitution VIII). A feature's own seam MUST live in its
  folder; a seam the core or several features use (Postgres, Infisical,
  ntfy, the model router, Open WebUI, the executor) MUST live in the
  core.

**What a call produces**

- **FR-027**: A call MUST produce a result for the agent (data, and the
  gateway's own fixed words about what sesh did on the side) and
  effects for the person.
- **FR-028**: The agent MUST NOT author, see or address an effect.
- **FR-029**: An informing effect (a card, a note, a file, a
  notification) MUST NOT block. An asking effect (approve, provide a
  login, choose) MUST make the work wait until the person answers or
  the ask expires.
- **FR-030**: A session MUST be declared by its feature, outlive a call
  and carry its own surface. The browser is the first.
- **FR-031**: A notice MUST be in the gateway's words and reach the
  agent in its next result: an ask's outcome, or the person acting in a
  session. It MUST say that the person took over the browser, never
  what they did.
- **FR-032**: A change the person makes on a card MUST NOT be a notice.

**Specific features**

- **FR-033**: `search` and `geo` MUST become four features, each with
  its own seam and tools named after it: web search, Wikipedia (Kiwix),
  weather and places. Proposed names, open: `web`, `wiki`, `weather`,
  `places`.
- **FR-034**: Every rule `AGENTS.md` sets for a new connector (effects,
  policy rows, injected-instruction fakes, an adversarial eval task)
  MUST hold for each of the four.
- **FR-035**: Mail and calendar, when they return, MUST be features of
  this shape (ADR 0042).

**Landing**

- **FR-036**: A layer test in `crates/sesh-cli/tests/principles.rs`
  MUST list today's violations of FR-003 to FR-005 and fail when the
  list grows or holds an entry that no longer applies.
- **FR-037**: No behaviour an agent, a person or the operator sees MAY
  change, except the tool names of FR-033.

### Open questions

Each default is **proposed, not decided**.

1. **Data layer.** Proposed: the kernel opens one transaction per
   action and hands the feature an owner-scoped handle; each store is
   written once against Postgres and the in-memory twins (the
   `Postgres | Memory` enums) go; no ORM, `tokio-postgres` with a pool
   and typed rows.
2. **Deferred work** (embed a passage, read a file). Proposed: a
   feature declares it; the kernel runs and supervises it. One
   supervisor for every background job, reporting to `sesh doctor`.
3. **An unanswered ask in a chat.** Proposed: the call holds briefly,
   then tells the agent the person is being asked; the ask stays open.
4. **An informing effect when nobody is present** (a show method in a
   scheduled run; today such methods refuse). Proposed: it rides on the
   message sesh posts, or is dropped, and the agent is told which.
5. **Landing.** Proposed: the layer test of FR-036; one feature moved
   per pull request, memory first as the proof of the shape; a split
   into crates only after the modules are acyclic.
6. **The four names** of FR-033.

## Out of scope

Each is a follow-up.

- The CI and test-tier changes.
- The architecture diagram's redraw.
- Renaming the other crates.
- Mail, calendar and contacts.

## Success Criteria

- **SC-001**: `make check` passes with the layer test in it, and the
  test's list is no longer than on the day it was written.
- **SC-002**: When the spec is done, the list is empty.
- **SC-003**: Every change in the gateway, from any surface, gets its
  audit row from the kernel: no module outside it builds an audit
  entry.
- **SC-004**: Each feature passes FR-008's check.
- **SC-005**: Every stack test passes at each step, unchanged except
  for the tool names of FR-033.
