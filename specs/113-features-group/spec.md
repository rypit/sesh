# Feature Specification: The features group: a run belongs to the feature that started it, Google's tools are declared once, and a declaration is made of parts

**Feature Branch**: `claude/features-group-ca6i2l`

**Created**: 2026-12-23

**Status**: Draft

**Input**: The owner, 2026-12-23, after the architecture review of main
(findings 3, 7 and 10): "Start the features group". The same day, of
its order: "Folder store group can wait, this is higher priority". Of
the declaration every feature makes: "I like it, and would like to use
composition if that is germain/idiomatic". Of the five answers the
review put to him: "Weather has cards, otherwise totally agree". The
five, as the review wrote them down: (1) job out of the core: a run's
kind is the feature that started it, what differs today is declared by
that feature, and jobs and schedules work exactly as now for the person
and the agent; (2) the thirteen hand-over methods become a few general
queries about the runs a feature started, given only to a feature that
declares runs; (3) each Google feature declares its tools and the
Google services it needs once, the core refuses an undeclared tool and
answers "is this connected" itself; (4) a feature's declaration is
composed of parts, each with its own empty value, so a feature names
only the parts it uses, with the common sets provided by the core;
(5) one spec, one pull request, built now against main.

## Clarifications

### Session 2026-12-23

The owner settled the five answers above in the review thread before
this spec was written. The questions below came up while reading the
code against them. Each was answered in his absence, from his words
and the repository, with the choice that changes least; each is listed
again under "Choices for the owner" in the pull request, and he can
overturn any.

- Q: Do the gateway's fixed words that mention a job (a taken run's
  line "The job has started", "already made in this job", a list's
  words, the identity block's line about later) move out of the core
  too? → A: No. He asked that jobs "work exactly as now for the person
  and the agent" and that the core branch on nothing by name. These
  words branch on nothing; they are said only where a feature declared
  the thing they speak of. Only words that differ by kind today ("Your
  job" or "Your schedule" on an ask's card, the identity block's line
  for the run) become the feature's own (FR-002, FR-009).
- Q: Where does the operator set a job's script budget once the core
  has no job? → A: Among the job feature's own settings, with the
  bounds and defaults it has today. His answer 1 says the time and
  call limits are declared by the feature; sesh is built as if fresh,
  so the old keys get no alias (FR-005).
- Q: Does "the core answers 'is this connected' itself" replace
  `sesh <feature> status <owner>` with a new command? → A: No. The
  command keeps its name for each feature; the core provides the one
  action behind it. Its answer has one shape, so the docs feature's
  key `servers` becomes `server` as the other four have it (FR-017).
- Q: Is a run's kind kept as a value of its own beside the feature
  that started it? → A: No. The feature's id on the run is the kind; a
  chat's run has none. Two values that must agree would be the old
  enum under another name (FR-001).
- Q: Is every feature with runs asked before each call whether its
  step may make it, or only one that says so? → A: Only one that
  declares it. A schedule's run then costs what it costs today, and
  the declaration shows which runs are held to steps (FR-004).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The core knows a run by the feature that started it, never as a job or a schedule (Priority: P1)

Someone who changes sesh reads the core. Today the core's model of a
run has three kinds built in (a chat's, a schedule's, a job's) and
branches on them in more than a dozen places: how long a script may
run, whether a run may hand its work over, whether a call is held to
its step, whether a change is listed, what a result's status covers,
what an ask's card calls the thing that asked. After this change the
core has no such kinds. A run is a chat's, or it was started by a
feature, and the core knows which. Everything that differed is said by
the feature that starts the runs, in its declaration, and the core
does what is declared. Deleting the job feature's folder would leave
nothing of a job in the core.

The person and the agent notice nothing. A job is still planned,
approved, run one step a sitting, tracked on its card and ended with
Final Review. A schedule still runs at its time, posts or stays quiet,
and starts a recipe when it names one. Every line the agent reads and
every word a card shows is the same.

**Why this priority**: it is the largest of the three findings and the
one the others lean on: the hand-over queries (story 2) are written
against the new run model, and the next feature that starts runs would
otherwise add a fourth kind to every branch.

**Independent Test**: with only this story built, every test of jobs
and schedules passes with its expectations unchanged; a test feature
that declares the same things as the job feature is treated in every
branch as a job is; and a check over the core's source finds neither
feature's name in it.

**Acceptance Scenarios**:

1. **Given** a feature that declares its runs are sittings of one piece
   of work, **When** the scheduler starts one of its runs, **Then** the
   core gives it everything a job's run has today: a script's own
   budget, no hand-over line, each call put to the feature's source
   first, a change made by an earlier sitting not made again, one
   status over every sitting, and what features keep "under" the work
   shared by all its sittings.
2. **Given** a feature that declares each of its runs stands alone,
   **When** one of its runs ends waiting and the person answers after a
   later run of the same thing has started, **Then** no follow-up run
   starts, as for a schedule today.
3. **Given** a job the person started before this change's code ran
   (in a test: a job set up through the feature's own actions),
   **When** it runs to Final Review, **Then** each sitting's request,
   the gate's lines, the record, the tracker card and the posted result
   are what they are today.
4. **Given** a run started by a feature, **When** one of its calls
   asks the person, **Then** the ask's card says which thing asked in
   the words that feature declares ("Your job", "Your schedule") with
   the name the feature gives it.
5. **Given** the core's source, **When** the check that the core names
   no feature runs, **Then** it passes with no exception for "job" or
   "schedule" among a run's kinds, and fails when either is planted.
6. **Given** the operator's settings file, **When** it sets a job's
   script budget, **Then** it does so among the job feature's own
   settings, within the same bounds as today (calls 1 to 2000, default
   500; seconds 1 to 240, default 180).

---

### User Story 2 - A feature asks about its own runs through a few general questions (Priority: P2)

A feature that starts runs, or takes work over from one, needs to
know things only the core holds: what a run of its own called and what
came back, what it changed, whether the run a call is in has used up
its calls, whether work a run handed over is still unfinished. Today
there are thirteen methods for this, nine that only the job feature
may call and four that only the schedule feature does, each named for
a job or for "work". After this change there is one small set of
questions about "the runs this feature started", offered only to a
feature that declares runs or takes work over, and answered for that
feature's own runs and its owner's rows only.

**Why this priority**: it is what makes story 1 hold for the next
feature: a second feature that starts runs gets the same questions,
with nothing to add to the core.

**Independent Test**: the job and the schedule features are rewritten
against the new questions and their tests pass with their expectations
unchanged; a feature that declares neither runs nor a hand-over is
refused each question; one feature's question never returns another
feature's runs.

**Acceptance Scenarios**:

1. **Given** a feature that declares runs, **When** it asks for the
   record of its runs for one of its ids, **Then** it gets every call
   and every change of the runs it started for that id, oldest first,
   and, if it also takes work over, of the run that work was taken
   from; never a run another feature started.
2. **Given** a feature that declares neither runs nor a hand-over,
   **When** it asks any of these questions, **Then** it is refused.
3. **Given** a feature with runs that hands work over to whichever
   feature takes it, **When** it asks whether that work is unfinished,
   whether saved work of a name exists, or to begin it, **Then** it is
   answered as today, without naming the feature that holds the work.
4. **Given** an agent's call, **When** the feature it reaches asks
   about the run the call is in, **Then** one answer says whose run it
   is, whether it has passed the hand-over point, and whether it used
   up its calls with nothing handed over.
5. **Given** the count of these questions, **When** it is compared
   with today's thirteen, **Then** there are at most eight, and none is
   named for a job or a schedule.

---

### User Story 3 - Google's tools and services are declared once, and the core answers "is this connected" (Priority: P2)

Each Google feature reaches one or two of Google's hosted servers and
calls a handful of their tools. Today the list of tools lives in each
feature's own module, checked nowhere; the Google services a person
must turn on are a second list, copied by hand into three features for
Drive; and each of the six features carries its own copy of a "status"
command and of the code that compares its tools with what the server
lists. After this change a feature says, where it declares the server
it reaches, which tools it calls there and which Google services that
needs. The core refuses a call to any tool that is not declared,
works out the services for the connect card from the same
declaration, and answers the operator's "is this connected, and does
the server have every tool" itself, the same way for every feature
that has a grant.

The rule that Google is reached only through its hosted servers, each
by one feature's own module or one core seam, and its People API only
by the contacts feature, is unchanged.

**Why this priority**: it removes six copies of one command and makes
the core enforce what was only a comment ("no other tool is ever
called").

**Independent Test**: a feature whose handler names a tool its
declaration lacks is refused before anything leaves the gateway; the
connect card of each Google feature lists the same services as today;
`sesh <feature> status <owner>` answers for all six features from one
piece of code.

**Acceptance Scenarios**:

1. **Given** a feature that declares a server with three tools,
   **When** its code calls a fourth, **Then** the core refuses the
   call, nothing is sent, and the refusal is the feature's fault, not
   the agent's or the person's.
2. **Given** the spreadsheet and the slides features, which ask Drive
   only who owns a file, **When** either calls any other Drive tool,
   **Then** it is refused: each declares the one Drive tool it uses.
3. **Given** a person's connect card for any Google feature, **When**
   it lists what to turn on, **Then** the list is exactly today's, now
   read from the servers the feature declares.
4. **Given** the operator, **When** they run the status command of
   any feature with a grant, **Then** they are told whether the
   person's client is stored, whether they connected, and, for a
   feature that declares tools, whether the server could be asked and
   which declared tools it lacks.
5. **Given** a test's server that lists fewer tools than declared,
   **When** status is asked, **Then** the missing ones are named, for
   every such feature, by the same code.

---

### User Story 4 - A feature's declaration is made of parts, and names only the parts it uses (Priority: P3)

Someone adds a feature, or reads one. Today a declaration has
twenty-two fields, and every feature writes all of them, most of them
empty: a feature with two tools and no tables still spells out that it
has no schema, no files, no deferred work, no runs, no settings and no
session. Five Google features each carry the same macro for "a change
that always asks", and most features define the same three or four
constants for where an action is offered. After this change a
declaration is its name, what it tells agents, and four parts: what it
offers, what it reaches, what it keeps and what it does in the
background. Each part has an empty value, so a feature writes only the
parts it has and, inside a part, only the fields it sets. The core
provides the common places an action is offered and the common change
that always asks.

**Why this priority**: it is the smallest in risk and touches every
feature, so it goes last and rides on the other three, which change
what the parts hold.

**Independent Test**: every feature's declaration compiles from parts;
the conformance walk and the checks over the declarations pass with no
check removed or loosened; what the gateway prints of its features
(the list the CLI reads) is the same as before; and a count of the
declarations' lines is lower.

**Acceptance Scenarios**:

1. **Given** a feature that keeps nothing and does nothing in the
   background, **When** its declaration is read, **Then** it names
   what it offers and what it reaches and nothing else.
2. **Given** the weather feature, which has cards, **When** its
   declaration is read, **Then** its cards are among what it offers.
3. **Given** the gateway's printed list of features, schema and
   commands, **When** it is compared before and after, **Then** it is
   the same, except where story 3 says the status command's answer has
   one shape.
4. **Given** the five features that copied the macro for a change that
   always asks, **When** they are read, **Then** each uses the core's
   one definition, and the changes they declare have the same rules as
   before.
5. **Given** a declaration that names a field its part does not have,
   or leaves out its name, **When** the gateway is built or its checks
   run, **Then** it fails.

---

### Edge Cases

- A run row written before this change: sesh is built as if fresh
  (ADR 0043 d30), so no row is carried over and no old kind is read.
- A feature that starts runs is removed from an install while one of
  its runs is queued: as today, the run does not start and ends as its
  agent or feature being gone.
- A feature declares that its runs list changes but not that they are
  sittings of one piece of work: the declaration cannot say so (a list
  belongs to a piece of work), so it does not build.
- Two features both declare that they take long work over: as today,
  the core's lines name one tool; the first registered is the one
  named, and the conformance walk says so if a second appears.
- A server lists a tool under another name after Google changes it:
  the declared tool is refused by Google, not by the core; status
  names it as missing.
- An agent's call reaches a handler that names an undeclared tool: the
  agent reads the gateway's fixed words that the feature is not
  available right now, as for any fault of the gateway's own; the
  tool's name is in the gateway's log, not in the answer.
- A feature declares a server but no tools for it (a service that is
  not a tool server, such as the People API): calls to it are not tool
  calls and are not checked against a tool list; status says nothing
  of tools for it.
- The operator's settings still hold the old keys for a job's script
  budget: the settings file is refused at start with the unknown key
  named, as any unknown key is.
- The docs feature's status command answered `servers` where the other
  four answered `server`: with one answer for all, it is `server`.

## Requirements *(mandatory)*

### Functional Requirements

**A run belongs to the feature that started it**

- **FR-001**: The core's model of a run MUST hold no kind for a job or
  a schedule. A run is a chat's, or it was started by a feature and
  holds that feature's id; an answer's follow-up run holds what the
  run it follows held.
- **FR-002**: A feature that starts runs MUST declare, beside its
  source of runs: the words an ask's card uses for one of its things;
  the line the gateway's identity block gives one of its runs; whether
  every run for one of its ids is a sitting of the same piece of work;
  and whether an answer's follow-up run is dropped once a later run
  for the same id has started.
- **FR-003**: Where a feature declares that its runs are sittings of
  one piece of work, the core MUST: answer a change an earlier sitting
  made as already made; compute a run's status over every sitting;
  give its follow-up run no record of the run before; let what
  features keep "under" a run be shared by all sittings of that work;
  and offer none of its runs the hand-over.
- **FR-004**: A feature whose runs are sittings MUST be able to
  declare, each on its own: a script's own budget of time and calls in
  one of its runs, whose calls then take no place among the sitting's;
  that its source is asked before each call whether the step may make
  it; and that a change that lists is listed and put to the person as
  one ask when the run ends.
- **FR-005**: The script budget of FR-004 MUST be the feature's own
  settings, set by the operator within declared bounds; the operator's
  general settings MUST hold no key named for a job.
- **FR-006**: Every behaviour a person or an agent can observe of a
  job or a schedule MUST be unchanged: plans, steps, sittings, the
  gate's lines, asks and their cards, the tracker card, Final Review,
  what is posted, what is audited (including the words "job" and
  "schedule" in a run's audit row, which are those features' ids), and
  every refusal.
- **FR-007**: A change's declared standing in a run that is held to
  its step MUST keep its four values and their meaning, under a name
  that is not a job's.
- **FR-008**: The check that the core names no feature MUST lose its
  exception for "job" and "schedule" as kinds of run, and MUST also
  catch either as a literal in a query. It MUST fail on a planted
  case.
- **FR-009**: The core's fixed words that speak of a job to an agent or
  a person where no kind is branched on (a taken run's line, a list's
  words, the identity block's line about later) MUST stay as they are.

**Questions about a feature's own runs**

- **FR-010**: The thirteen hand-over methods MUST be replaced by at
  most eight questions, none named for a job or a schedule, covering:
  the run a call or a hook is in (whose it is, whether it passed the
  hand-over point, whether it ran out with nothing handed over, how
  many calls a sitting may make); the record of the runs the feature
  started for one of its ids (calls and changes); taking the current
  run over; a tool of an agent's own as a plan may name it, and
  whether it takes given arguments; and, of work its runs handed over
  to whichever feature takes it, whether it is unfinished, whether
  saved work of a name exists, and beginning it.
- **FR-011**: Each question MUST be refused to a feature that declares
  neither runs nor that it takes work over, and the ones about taking
  work MUST be refused to a feature that does not declare it takes
  work.
- **FR-012**: Each question MUST read only the asking feature's own
  runs and its owner's rows; the run work was taken from is included
  only for a feature that takes work.
- **FR-013**: What a feature keeps under the chat a piece of work
  began in MUST stay available to any feature in a run of that work,
  as today.

**Google's tools and services, declared once**

- **FR-014**: Where a feature declares an outside service that is a
  tool server, it MUST declare the tools it calls there. The core MUST
  refuse a tool call to a declared server for a tool that is not
  declared, before anything is sent.
- **FR-015**: Where a feature declares an outside service, it MUST be
  able to declare what must be turned on for it at the authority. The
  connect card MUST list, for a feature, what its declared services
  need, in place of a list the feature's grant carries.
- **FR-016**: The Drive seam MUST give each feature that uses it a
  declaration with only the Drive tools that feature calls: the docs
  feature its five, the spreadsheet and slides features the one that
  names a file's owner.
- **FR-017**: The core MUST provide one status command for a feature
  with a grant, answering: whether the person's client is stored,
  whether they connected, and, where the feature declares tools,
  whether each server could be asked and which declared tools are
  missing. Each such feature MUST offer it under its own name as
  today, and none MUST carry its own.
- **FR-018**: The conformance walk MUST fail a feature that declares a
  grant and does not offer the core's status command.
- **FR-019**: Which module reaches which of Google's servers, and the
  People API, MUST be unchanged; the component map of the principles
  check MUST pass with no row changed.

**A declaration made of parts**

- **FR-020**: A feature's declaration MUST be its id, what it tells
  agents, and four parts (what it offers; what it reaches; what it
  keeps; what it does in the background), with its hooks, and whether
  it is a test stack's only. Each part and the declaration itself MUST
  have an empty value a feature builds on, so that a feature names
  only what it sets.
- **FR-021**: "What it offers" MUST hold its actions, its cards, its
  settings and the rules for when one of its reads holds nothing;
  "what it reaches" its outside services, credentials, model purposes
  and session; "what it keeps" its tables, what it puts in the index
  and which kinds its search reads, the files it provides, whether it
  reaches the person's stored files, and the contacts it answers for;
  "what it does in the background" its deferred work, its runs and
  what it takes over.
- **FR-022**: The core MUST provide the common places an action is
  offered (a tool; a tool and a command; a command only; a card's
  button only) and the change that always asks with no standing rule,
  and no feature MUST define its own copy of either.
- **FR-023**: Everything the gateway derives from the declarations
  (the tools an agent is offered and their words, the commands, the
  schema and rights, the cards, the printed list of features, the
  adversarial-task rule) MUST be the same before and after, except
  FR-017's one shape and the job feature's two settings of FR-005.
- **FR-024**: The conformance walk and every check over the
  declarations MUST pass with no assertion removed or loosened; a
  declaration with an empty id or no words for agents MUST fail.
- **FR-025**: The guide for adding a feature (`AGENTS.md`, the
  `create-feature` skill) MUST describe the declaration as it now is.

**Across all four**

- **FR-026**: The change MUST be one pull request against main, with
  `make check` passing and every stack group passing in CI.
- **FR-027**: If a decision of ADR 0043 on what a run is (d7) or on
  the declaration (d10) changes, an ADR MUST record it, written in a
  task of this spec.

### Key Entities

- **Run**: one request to an agent, start to end. Holds whose it is,
  the chat it is in or posts to, and, when a feature started it, that
  feature's id and the feature's own id for what the run is about.
- **Runs declaration**: what a feature that starts runs says of them:
  its source, the words for one of its things, the identity line, and
  whether they are sittings of one piece of work (with a script
  budget, steps, lists) or stand alone.
- **Hand-over declaration**: what a feature that takes long work over
  says: the action that hands work over, its other such actions, and
  what it answers about the work it holds.
- **Outside service declaration**: a service a feature reaches: where,
  its limits, and now the tools called there and what must be turned
  on for it.
- **Feature declaration**: id, words for agents, the four parts,
  hooks.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Every existing test of jobs, schedules, the gate, the
  kernel and the Google features passes with its expected values
  unchanged; where a test's set-up names a removed type, only the
  set-up changes.
- **SC-002**: A search of the core's source, comments aside, finds no
  kind of run named for a job or a schedule, and the principles check
  holds that with no exception.
- **SC-003**: The questions a feature asks about runs number at most
  eight, down from thirteen.
- **SC-004**: The status command exists once in the source, down from
  six copies; the list of tools a feature may call at a Google server
  exists once per feature and is enforced.
- **SC-005**: No feature's declaration names an empty part; the
  declarations together are at least 150 lines shorter than on main.
- **SC-006**: A person's job run end to end on a test stack, and a
  schedule that starts a recipe, behave as on main (the existing stack
  groups pass in CI).
- **SC-007**: The printed list of features, the schema and the
  commands the CLI reads differ from main's only as FR-017 says.

## Assumptions

- sesh has no active users and is built as if fresh (ADR 0043 d30):
  the core's table of runs changes in place, with no migration, and
  the operator's settings keys for a job's script budget move with no
  alias.
- "Job out of the core" is about the core's types, branches and
  queries. Words the gateway says that mention a job as a thing the
  person knows, where the core branches on nothing, stay (FR-009);
  moving every such word into a declaration would change no
  behaviour and is not asked for.
- The core's lists (specs/100) keep their table and its column names;
  only how the core decides a run lists changes.
- The status command stays `sesh <feature> status <owner>`: the
  operator's command, the stack tests and the earlier specs name it
  so. The docs feature's answer changes its key `servers` to `server`
  so that all six answer alike; nothing reads the old key.
- The contracts under `specs/037-features-and-core/` are history and
  are not reworked by hand (ADR 0106); this spec's own contracts hold
  the declaration's and the run model's shapes, and `AGENTS.md` points
  to them.
- The folder store branch is not touched. It redoes, when it is
  rebased onto this: its job and schedule code that uses the old
  hand-over methods and run kinds, and the field it adds to every
  declaration, which joins "what it keeps".
- The kernel group (specs/112) and the notices fix (specs/111) are
  built at the same time in other branches; this spec changes none of
  what they change by design (ask states, stored calls, the audit
  steps, the chat's notices) and merges with main as they land.
- The turn module and the runs group (several background runs for one
  agent) are later specs; one background run at a time for each agent
  stays as it is.
