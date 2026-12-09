# Feature Specification: Features and a core

**Feature Branch**: `claude/zealous-pascal-qk9t80`

**Created**: 2026-12-04

**Status**: Implemented, in one pull request (ADR 0043, decisions 1 to
33). Where this document and the ADR or `contracts/core.md` differ, the
ADR and the contract are what was built; see "As built" at the end.

**Input**: the architecture review of 2026-12-04, agreed in
conversation with the repository's owner: the gateway is two parts, a
core and features; a feature is one folder with one declaration; three
surfaces; a closed list of hooks; one kernel that runs every action;
the run as the one unit of agent work, with goals in place of long
tasks; a core that owns exactly the things a feature declares into.
ADR 0043.

**Numbering**: this is `specs/037`; its ADR is 0043. It follows
`specs/036` (ADR 0042), which removed Google first. In this document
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
   feature's store. `connectors::file_bytes` names each source of a
   referenced file.
4. **Agent work has three names.** A chat turn (`relay::turns`, in
   memory only), a scheduled run or check (a row of the `tasks` table)
   and a long task's piece (`Gateway.runs`, in memory) are the same
   thing: one request to the agent. Only background work leaves a
   record (`task_steps`); a chat turn leaves none.
5. **Lists name the features again.** `sesh_core::CONNECTOR_NAMES`,
   `connectors::CONFIRMS`, `APPROVAL_DISPLAY`,
   `approvals::render::WORDS`, `relay::lines::LINES`,
   `pages::framed_page`, `CardKind` and its fixtures, and
   `index/kinds.rs` each list features by hand.
6. **The CLI has a module for each feature's commands**:
   `crates/sesh-cli/src/memory.rs`, `feed.rs`, `files.rs`,
   `schedule.rs`, `task.rs` and `search.rs`.
7. **Two connectors are named for a grouping.** `search` (`web`,
   `wiki`, `article`) and `geo` (`forecast`, `geocode`, `nearby`) reach
   four services (SearXNG, Kiwix, Open-Meteo, Nominatim) through one
   module, `gw/connectors/mod.rs`.
8. **"Feature" means two things**: a numbered spec in `AGENTS.md` and
   the constitution, a part of the product everywhere else.

## User Scenarios & Testing

The users of this spec are the people and agents who change sesh, and
through them the household: nothing a person, an agent or the operator
sees changes except names. The `task` tools become `goal` (User Story
7), `search` and `geo` become four features (User Story 6), and a
command is named for its feature (User Story 9).

### User Story 1 - One vocabulary (Priority: P1)

Someone reading or changing sesh finds each term defined once, with an
example from the code, and the documents use it that way.

**Independent test**: [vocabulary.md](vocabulary.md) defines every term
ADR 0043 uses; each example names code that exists.

### User Story 2 - The layers can't get worse (Priority: P1)

A change that makes the core name a feature, or one feature reach
another except through its declared interface, fails `make check`, from
the first day, before any code has moved.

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
Deleting the folder and its registry line in the gateway, plus its
same-named fake and eval task, leaves a workspace that builds and
passes every test that isn't memory's.

**Independent test**: a check builds the gateway with memory's registry
line removed; nothing else names memory.

**Acceptance scenarios**:

1. **Given** memory as a feature, **when** an agent calls
   `memory.remember`, `memory.recall` or any other memory tool,
   **then** the result and the audit rows are as today.
2. **Given** memory's folder, **when** the layer test lists what it
   names, **then** it names only the core's handles.

### User Story 4 - Every action runs through the kernel (Priority: P2)

Forgetting a memory is one handler. The agent's tool, the card's button
and the operator's command all reach it through the kernel, which
writes the audit row before the change whoever asked.

**Independent test**: with an audit log that refuses writes, the action
changes nothing from any of the three surfaces.

**Acceptance scenarios**:

1. **Given** an agent, **when** it calls a change that asks, **then**
   the person is asked as today.
2. **Given** the person, **when** they act on a card (forget a
   memory), **then** no gate applies, and the audit row is written
   first.
3. **Given** an ask, **when** the person answers it with a card's
   button, **then** the button answers that ask and nothing else.
4. **Given** the operator's command, **when** it carries no admin
   token, **then** it is refused and the refusal is audited.
5. **Given** any actor, **when** the action runs, **then** the owner is
   the one the kernel derived, never an argument.

### User Story 5 - Hooks replace private routes (Priority: P2)

The core runs each hook for every feature that declares it and names no
feature while doing so.

**Independent test**: a test feature that declares every hook sees each
one run. With User Story 7 done too, the layer test's list holds no
entry for `calls.rs`, `relay.rs`, `relay/turns.rs` or `main.rs`.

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
4. **Given** a hook that fails, **when** the run or call goes on,
   **then** the failure is logged without content and nothing else is
   lost.

### User Story 6 - Four features in place of search and geo (Priority: P3)

An agent's tools for the web, Wikipedia, the weather and places each
carry their feature's name.

**Independent test**: the registry serves the four names and neither
`search` nor `geo`; each has its own seam in the component map and its
own adversarial eval task.

### User Story 7 - Runs are the core's, and goals replace long tasks (Priority: P3)

A chat turn, a scheduled run, a check of a watched page and a long
task's piece are each a run. The core starts every run, keeps its
record and gives it one end state. The scheduler is the part of the
core that starts the runs no message starts. `schedule` and `goal` are
ordinary features: a goal is an errand that takes several runs.

**Independent test**: the call path names no feature; a run's record is
written, and a change a goal already made is not made again, with the
`goal` feature's registry line removed from the build.

**Acceptance scenarios**:

1. **Given** a schedule that is due or a goal with work left, **when**
   the scheduler starts its run, **then** no other background run is
   in progress and none starts during a chat's run, as today.
2. **Given** a run, **when** the agent makes a call, **then** the core
   adds the call and its outcome to the run's record, and nothing of it
   to the audit log beyond the call's own row.
3. **Given** an agent, **when** it lists its tools, **then** it finds
   `goal` and no `task`.

### User Story 8 - A feature declares into the core (Priority: P2)

A feature's cards, what it makes searchable, the files it can provide,
its hooks and its deferred work are lines of its declaration. The core
draws, indexes, resolves and runs them, and no table lists the features
a second time.

**Independent test**: a test feature that declares a card, a searchable
kind and a file it can provide gets each from the core with no other
file changed; every table of FR-009 is derived.

**Acceptance scenarios**:

1. **Given** a file reference, **when** a tool uses it, **then** the
   core checks its owner, agent and expiry and asks the feature that
   issued it for the bytes; the core names no source.
2. **Given** a feature that declares a searchable kind, **when**
   `library.search` runs, **then** it finds that kind's items; the
   `library` feature names no other feature.
3. **Given** every feature's declaration, **when** the words test
   runs, **then** it prints every feature's words on cards and
   approvals in one place, each a fixed text.

### User Story 9 - One client for every command (Priority: P3)

The operator types `sesh <feature> <action>`. One generic client asks
the gateway what that feature's commands are and runs the one named.
The CLI holds no code for any one feature.

**Independent test**: a test feature that declares a command can be run
from `sesh` with no change to the CLI's code; the CLI's sources name no
feature.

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
  surface, tools, cards, commands, action, hook, kernel, actor, run,
  run record, what starts a run (a chat, a schedule, a goal),
  scheduler, chat relay, index, file reference, port, seam, result,
  effect (informing and asking), session and notice, each with one
  example from the code.
- **FR-002**: `AGENTS.md` and the constitution's workflow MUST say
  "spec NNN" where they mean a numbered change. This is a wording
  change to make; nothing in this spec's first phase makes it.

**The two parts**

- **FR-003**: Every source file of the gateway MUST belong to the core
  or to exactly one feature.
- **FR-004**: The core MUST NOT name a feature, except in the one
  registry.
- **FR-005**: A feature MUST reach another only through that feature's
  declared interface.
- **FR-006**: A feature MUST be one folder with one declaration, named
  for what it does. Its tools MUST carry its name.
- **FR-007**: Nothing MAY mark a feature as privileged or of a kind:
  what a feature is follows from what it declares (its tables, the
  outside services it reaches, its credentials).
- **FR-008**: Removing a feature MUST be deleting its folder and its
  registry line in the gateway, plus its same-named fake and eval
  task. Nothing else MAY name it, and what is left MUST build.
- **FR-009**: No list MAY name the features twice. Every table that
  lists features today (`CONNECTOR_NAMES`, `CONFIRMS`,
  `APPROVAL_DISPLAY`, the approval `WORDS`, the relay's `LINES`, the
  framed prefixes, the card kinds and fixtures, the index's kinds, the
  `Gateway` struct's fields, the jobs started in `main.rs`) MUST be
  derived from the declarations. What each table guarded MUST be kept
  by types (a word on a card or an approval can only be fixed text),
  and a test MUST print every feature's words in one place for review.

**Surfaces and actions**

- **FR-010**: A feature shows up through tools, cards and commands, and
  nothing else. Any feature MAY have any of them.
- **FR-011**: A person's full page MUST be the same card in a larger
  shell.
- **FR-012**: A command MUST be `sesh <feature> <action>`, served by
  one generic client that asks the gateway what a feature's commands
  are. The CLI MUST hold no code for any one feature.
- **FR-013**: A command MUST reach the gateway only through the admin
  port; the admin route is not a surface of its own.
- **FR-014**: Each read or change MUST be declared once, as an action
  with one handler, whatever surfaces reach it.

**The kernel**

- **FR-015**: The kernel MUST run every action from every surface: it
  authorises the actor, derives the owner, gates, audits before a
  change, executes and records.
- **FR-016**: An agent's change MUST be gated as today (its policy row,
  standing rules, the person's approval). A gate MUST apply only to an
  agent's change.
- **FR-017**: A card's button MUST be either the person's answer to an
  ask or the person acting. When the person acts, no gate applies and
  the action MUST be audited before it acts; if the row can't be
  written, nothing is done. No button MAY be an approval of something
  else.
- **FR-018**: An operator's action MUST require the admin token.
- **FR-019**: The database, the audit log, the secret store, outbound
  requests, the approval channel and the model channel MUST be the
  kernel's. A feature gets only narrowed handles to them.
- **FR-020**: No feature MAY write an audit row itself.

**Hooks**

- **FR-021**: The hooks MUST be a closed list the kernel owns: before a
  turn, before a call, after a call, session start, after a turn,
  housekeeping.
- **FR-022**: Before a turn MUST return bounded text, which the gateway
  marks untrusted under its own header.
- **FR-023**: Before a call MUST return only "carry on" or "already
  done", never changed arguments.
- **FR-024**: After a call, session start and after a turn MUST return
  effects only.
- **FR-025**: Today's private routes MUST go: the runtime's memory call
  before a turn, `relay::memory_embed` and `Gateway.remembered`, the
  relay's own `files_block` and `files_event`, and the browser's own
  channel to the relay.

**Runs**

- **FR-026**: A run MUST be the one unit of agent work: one request to
  the agent from start to finish, with who it is for, what started it,
  a record of what it called and one end state. Today's chat turn,
  scheduled run, check and long task's piece MUST each be a run.
- **FR-027**: Exactly three things MAY start a run: a chat (the person
  sends a message), a schedule (the clock says so) and a goal (an
  errand that takes several runs, which holds what remains and starts
  the next run until it is done).
- **FR-028**: The core MUST own runs: starting them, one background run
  at a time and never during a chat's run, their record, their end
  states, waiting on a person, and posting a result.
- **FR-029**: A run's record MUST be the core's: each call with its
  outcome, kept for the owner's activity and never for the audit log.
  A step is an entry in it. The check that a goal already made a
  change MUST read that record, in the core; the call path MUST name
  no feature for either.
- **FR-030**: The scheduler MUST be the part of the core that starts
  the runs no message starts, a peer of the chat relay.
- **FR-031**: `schedule` and `goal` MUST be ordinary features: their
  tools, cards and commands, and the tables of schedules and goals.
- **FR-032**: The `task` feature and its tools MUST become `goal`.
  Today's words (task, piece, step, check; the `tasks` table, which
  holds runs, and `long_tasks`, which holds goals) stay in the code
  until this spec's tasks move them.

**The core and seams**

- **FR-033**: The core MUST own exactly the things a feature declares
  into: the kernel and runs (with the scheduler and the chat relay),
  the card model, the index, file references, hooks and deferred work;
  and the gateway's ports and the shared seams. A thing only one
  feature uses MUST stay in that feature.
- **FR-034**: The card model, with grants and delivery, MUST be the
  core's. A feature declares its cards.
- **FR-035**: The index MUST be the core's. A feature declares what it
  makes searchable. `library` MUST be a small feature: the tools and
  commands that search the index.
- **FR-036**: File references MUST be the core's: the ids, their owner
  and agent, their expiry, and asking the feature that issued one for
  its bytes. A feature declares the files it can provide. The core
  MUST name no source.
- **FR-037**: A feature declares its hooks and its deferred work; the
  core MUST call and supervise them. How deferred work is declared is
  open question 2.
- **FR-038**: Each adopted component MUST still be reached through one
  module (constitution VIII). A feature's own seam MUST live in its
  folder; a seam the core or several features use (Postgres, Infisical,
  ntfy, the model router, Open WebUI, the executor) MUST live in the
  core.

**What a call produces**

- **FR-039**: A call MUST produce a result for the agent (data, and the
  gateway's own fixed words about what sesh did on the side) and
  effects for the person.
- **FR-040**: The agent MUST NOT author, see or address an effect.
- **FR-041**: An informing effect (a card, a note, a file, a
  notification) MUST NOT block. An asking effect (approve, provide a
  login, choose) MUST make the work wait until the person answers or
  the ask expires.
- **FR-042**: A session MUST be declared by its feature, outlive a call
  and carry its own surface. The browser is the first.
- **FR-043**: A notice MUST be in the gateway's words and reach the
  agent in its next result: an ask's outcome, or the person acting in a
  session. It MUST say that the person took over the browser, never
  what they did.
- **FR-044**: A change the person makes on a card MUST NOT be a notice.

**Specific features**

- **FR-045**: `search` and `geo` MUST become four features, each with
  its own seam and tools named after it: web search, Wikipedia (Kiwix),
  weather and places. Proposed names, open: `web`, `wiki`, `weather`,
  `places`.
- **FR-046**: Every rule `AGENTS.md` sets for a new connector (effects,
  policy rows, injected-instruction fakes, an adversarial eval task)
  MUST hold for each of the four, and for `goal` as it holds for
  `task` today.
- **FR-047**: Mail and calendar, when they return, MUST be features of
  this shape (ADR 0042).

**Landing**

- **FR-048**: A layer test in `crates/sesh-cli/tests/principles.rs`
  MUST list today's violations of FR-003 to FR-005 and fail when the
  list grows or holds an entry that no longer applies.
- **FR-049**: No behaviour an agent, a person or the operator sees MAY
  change, except names: the tools of FR-032 and FR-045, and a command
  named for its feature (FR-012).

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
5. **Landing.** Proposed: the layer test of FR-048; one feature moved
   per pull request, memory first as the proof of the shape; a split
   into crates only after the modules are acyclic.
6. **The four names** of FR-045.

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
- **SC-005**: No table lists the features by hand (FR-009), and the
  CLI's sources name no feature (FR-012).
- **SC-006**: Every stack test passes at each step, unchanged except
  for the names of FR-049.

## As built

What was built differs from the text above in these ways; each is a
decision in ADR 0043:

- **One pull request, built toward the destination** (d21), not a
  layer test that lets a list of violations shrink: the old gateway was
  deleted feature by feature, and the layer test
  (`the_core_names_no_feature_and_a_feature_names_no_other`) holds the
  end state.
- **Built as if fresh** (d30): no migration, alias or compatibility; the
  gateway's schema is one fresh definition from the declarations
  (`sesh-gateway schema`, applied by `sesh up`, d25).
- **The owner is enforced by Postgres** (d24): every feature table has
  forced row-level security; one transaction per action (d17).
- **Feeds are `news`** (d27) and everything of a feature carries its
  name (d26): `sesh news`, `sesh library`, the fakes in
  `crates/sesh-stub-llm/src/fakes/<feature>.rs`, the `inject-<feature>`
  eval tasks.
- **Runs started by an answer** (d19), **informing effects never refuse**
  (d20), an ask's notification is not held for quiet hours (d31).
- **Nothing of Google** (d29); **minimum versions** checked by `sesh
  doctor` and `sesh up` (d28).
- **The tests follow the architecture** (d23): kernel, conformance,
  feature, stack and eval tiers; the stack tier is six groups
  (`household_stack`, `strict_stack`, `lifecycle_stack`,
  `inference_stack`, `eval_stack`, `browser_chrome_stack`), and a test
  stack's gateway has a chat route for the eval (d32). A pull request
  rotates one secret per way of applying a value; main rotates them all
  (d33). `eval_stack` runs the eval through a router of its own with no
  household (d34).
- The ledger (`ledger.md`, `ledger/`) names each guarantee's check in
  `ledger/checks.md`; open questions and follow-ups are in
  `ledger/open.md`.

