# Feature Specification: Features out of the gateway: the core, each feature and the list of features are crates of their own

**Feature Branch**: `claude/project-thread-hzkpwd`

**Created**: 2026-12-23

**Status**: Draft

**Input**: The owner, 2026-12-23: "I don't like features actually living
inside of gateway. Why not have a top level sesh-features directory".
Later that day, in the architecture review, "Settle the move"; he asked
"Is a monolithic crate an anti pattern?" (not as a rule, but at about
43,000 lines of features with their tests, a change to one feature
builds them all again; many small crates is the usual shape of a large
workspace), and the one question that was still open was changed to
one crate for each feature, to which he said "Yes". What he settled:
the core becomes a library crate of its own; each feature becomes its
own crate under `crates/features/<name>`, depending on the core crate
only; a registry crate lists them all; `crates/sesh-gateway` keeps only
the program. The compiler then refuses a feature that names another,
and removing a feature is deleting its crate's folder, its lines in the
workspace and the registry, its fake and its eval task. Tests in the
core that use real features move to the registry crate or the gateway's
tests. The core's test kit is offered only behind a switch that feature
crates turn on for their tests, so nothing in a real build reaches it.
Every path that names the features' old place follows the move. It is
its own spec and pull request, with an ADR that amends ADR 0043's first
decision (the gateway's two parts become crates). He asked for it to be
started as a task on 2026-12-23: "Can we start both as tasks?" (this
move and the runs group, which is built beside it).

## Clarifications

### Session 2026-12-23

Asked and answered in the owner's absence, from what he settled in the
review, the code on main and `AGENTS.md`. None changes what he settled;
each is a choice his answers leave open, listed again under "Choices
for the owner" in the pull request with its alternatives, and he can
overturn any.

- Q: What are the new crates called? → A: The core is
  `sesh-gateway-core` in `crates/sesh-gateway-core`: it is the
  gateway's core, and `sesh-core` is already the name of the types the
  CLI and the gateway share, which keeps it. The list of features is
  `sesh-features` in `crates/sesh-features`, after his "a top level
  sesh-features directory". A feature's crate is `sesh-feature-<id>`
  (the id's underscores written as hyphens) in `crates/features/<id>`,
  the folder being the feature's id as it is today.
- Q: May a feature's tests use another feature's crate, where a test
  needs the two together (three do today)? → A: Yes, as a test-only
  dependency, and only to put the other's declaration in the test's
  registry, which is what `AGENTS.md` already allows a feature to name
  ("except through what that one declares"). The feature's build still
  may not, and a feature's tests never depend on the list of features
  or the gateway's program.
- Q: Where do the tests and tools that need every feature go: the
  crate that lists the features, or the gateway's program? → A: The
  crate that lists the features: the moved tests, and the program that
  writes the card gallery's pages. The gateway's program keeps only
  what starts and serves a gateway; `sesh-gateway features` and
  `sesh-gateway schema` stay its commands.
- Q: Does the CLI read the features through the gateway's crate, as
  today, or from the crate that lists them? → A: From the crate that
  lists them, and the core's types from the core crate. Nothing
  re-exports the old paths.
- Q: Do the short names the documents and checks use for a file
  (`core/asks.rs`, `features/browser/sites.rs`) change? → A: No. They
  stay the names of a file of the core and of a feature, and
  `AGENTS.md`'s map says once where each now is (the core crate's
  source, a feature crate's source). A full path, one that starts at
  the repository's root, is changed to the new one wherever it is not
  history. The component map and the other principle checks keep the
  short names, so their rows do not change, and find each file in its
  new place.
- Q: The walk over every registered feature seeds each feature's data
  with a seed the feature provides, which exists only when that
  feature's own tests are built; how does the crate that lists the
  features get it? (asked after the plan's trial found it) → A: Each
  feature offers its seed behind a switch of its own, off by default,
  which also turns the core's test kit on; only the tests of the crate
  that lists the features turn it on. A gateway built to run has no
  seed in it, and the walk fails, as today, on a feature that needs a
  seed and has none.

## User Scenarios & Testing *(mandatory)*

The people this is for are the owner, who reads and steers sesh's code,
and whoever builds a feature (a coding session, mostly). A household
using sesh sees nothing of it, and that is a requirement of its own.

### User Story 1 - A feature that names another does not build (Priority: P1)

Today "a feature names no other feature" is a rule in `AGENTS.md`,
held by a test that reads the source. Every feature is compiled
together with the core and every other feature, so nothing but that
test stops one from calling into another, or into a part of the core
that was never meant for features. After this change each feature is
built by itself against the core alone. A feature whose code names
another feature, the list of features or the gateway's program is not
a failed check an hour later: it does not build.

**Why this priority**: it is what the owner asked for and why. The
rule that keeps a feature removable, and the core free of features,
becomes something the build holds, not something a reader has to
trust.

**Independent Test**: in any feature, write a line of ordinary code
that uses something of another feature's; the build of that feature
fails, naming the line. Take it out; it builds.

**Acceptance Scenarios**:

1. **Given** the workspace as built, **When** a feature's code (not
   its tests) names another feature, **Then** that feature does not
   build.
2. **Given** the workspace as built, **When** a feature's code names
   the list of features or the gateway's program, **Then** that feature
   does not build.
3. **Given** the core, **When** its code or its tests name any feature
   or the list of features, **Then** the core does not build.
4. **Given** a feature that uses something of the core's, **When** the
   core does not offer that thing to other crates, **Then** the feature
   does not build: what a feature may use is what the core says is
   public, and nothing else.
5. **Given** each feature's list of what it is built from, **When** the
   project's checks run, **Then** a feature whose build depends on
   anything of sesh's but the core (and the types the CLI and the
   gateway share) fails the check, with the feature named.

---

### User Story 2 - Nothing changes for an install (Priority: P1)

The gateway a household runs after this change is the gateway it ran
before. The same program with the same name, commands and settings
serves the same features in the same order, with the same tools,
commands, cards, tables and words. No table changes and nothing is
migrated. The images have the same names and hold the same programs.
The operator's commands, `sesh up`, the doctor and the eval behave as
they did.

**Why this priority**: this is a move, and a move that changes what
runs is a bug. It is also what lets the runs group, built beside this,
be merged before or after it: the files it works in are only moved.

**Independent Test**: record what the gateway derives from its
features on main (the list of features, every tool and its arguments,
every command, every card's fixtures, every table's steps and rights)
and again after the change: nothing differs. Draw every card's picture:
none differs.

**Acceptance Scenarios**:

1. **Given** main before the change and the branch after it, **When**
   each prints the features it serves and the schema it applies,
   **Then** the two are the same, byte for byte.
2. **Given** the card gallery, **When** every card is drawn after the
   change, **Then** no picture differs from the committed one.
3. **Given** every automated check main has today, **When** they run
   after the change, **Then** each still exists, runs and passes; none
   was dropped, weakened or skipped to make the move fit.
4. **Given** the stack tests, **When** each group runs after the
   change, **Then** it passes as before, with the images built from
   the new layout.
5. **Given** a file of the core where runs, the chat relay, the
   scheduler or the agents' surface live, **When** it is compared with
   main, **Then** it differs only in where it is and in how it names
   the things that moved: no behaviour in it changed.

---

### User Story 3 - The core names no feature, in its tests too (Priority: P2)

Today the core's code names no feature, but its tests do: the walk
that checks every registered feature conforms, the card gallery over
every feature, the check of every feature's tables, and a handful of
others reach for the real list of features, and one set of tests uses
a real feature's declaration. Those tests are about the features taken
together, so they belong with the list of features. After this change
they live there, still run, and the core's own tests use only the
core's test features.

The core's test kit (the test database, the fake services, the test
world, the test features, the conformance walk) is what every feature's
tests are written with. It stays the core's, and is offered to other
crates only for their tests: a switch that is off unless a crate's
tests turn it on. A gateway built to run has no test kit in it.

**Why this priority**: it is what makes story 1 true of the core, and
it keeps test-only code out of the program a household runs.

**Independent Test**: build the core alone, tests included, with no
feature present; it builds and its tests pass. Build the gateway as an
image builds it; the test kit is not part of it.

**Acceptance Scenarios**:

1. **Given** the core alone, **When** its tests are built and run,
   **Then** they pass without any feature's code.
2. **Given** each test that named a real feature from inside the core
   on main, **When** the change is done, **Then** that test runs with
   the list of features and checks what it checked before.
3. **Given** the gateway built the way its image builds it, **When**
   what it was built from is listed, **Then** the core's test kit is
   not in it.
4. **Given** any crate of sesh's, **When** the project's checks run,
   **Then** one that turns the test kit on for anything but its tests
   fails the check.
5. **Given** a feature's own tests, **When** they run, **Then** they
   use the core's test kit as they do today and pass.

---

### User Story 4 - Adding or removing a feature is its folder and a few lines (Priority: P2)

A feature is one folder under `crates/features/`, named for the
feature. Adding one is making that folder (the `create-feature` skill
says how, in the new layout), adding it to the workspace and to the
list of features, and writing its fake and its eval task. Removing one
is deleting the folder and those lines, its fake and its eval task.
`AGENTS.md`, the skill, the README and the architecture document say
where things are now, and every check, script and build file that
named the old place names the new one.

**Why this priority**: the documents and checks are how a session
finds its way; one that still points at the old place sends the next
change to a folder that is not there.

**Independent Test**: search the repository, apart from past specs and
past decisions (which are history), for the features' and the core's
old place: nothing that a build, a check, a script or a reader follows
still names it. Follow the `create-feature` skill's steps for where a
new feature goes: each place it names exists.

**Acceptance Scenarios**:

1. **Given** the repository after the change, **When** it is searched
   for the old place of the core or the features, **Then** it is named
   only in past specs, past decisions and research notes, as history.
2. **Given** the check that each outside component is reached by one
   module, **When** it runs, **Then** it reads every crate the gateway
   is now made of and still names that one module for each component.
3. **Given** any check that read the gateway's source on main, **When**
   it runs after the change, **Then** it reads all of what it read
   before, wherever that now lives: no file fell out of a check's view
   by moving.
4. **Given** the `create-feature` skill and `AGENTS.md`, **When** a
   session follows them to add or remove a feature, **Then** every
   folder, file and list they name is where they say it is.

---

### User Story 5 - A change to one feature builds that feature again, not all of them (Priority: P3)

Today any change to any feature, or to its tests, builds the whole
gateway again: the core and all twenty features. After the move a
change to one feature builds that feature, the list of features and
the programs that hold them; the core and the other features are left
as they were. A feature's tests can be run by themselves.

**Why this priority**: it is the answer the owner was given to "is a
monolithic crate an anti pattern": it is what one crate for each
feature buys day to day. It follows from the layout, so it is checked
once, not engineered.

**Independent Test**: build everything; change one line in one
feature; build again and read what was built: that feature and what
is made from it, and neither the core nor any other feature.

**Acceptance Scenarios**:

1. **Given** a finished build, **When** one feature's code changes and
   the build runs again, **Then** the core and the other features are
   not built again.
2. **Given** one feature, **When** its tests are asked for by its
   name, **Then** only its tests run.

---

### Edge Cases

- A feature's test that needs a second feature beside it. Three do
  today: the library's tests put memory's declaration in their
  registry, the files' tests the library's, and the schedule's tests
  the job's. The feature's code still may not name the other; its
  tests may use the other's declaration, as they do today.
- The two features only a test stack has (the one that always asks,
  and the one that uses the install's test credential) move like any
  other and stay out of a household's list.
- Files built into the program (the cards' icon font, the map
  library, the font the made documents use, each feature's tables,
  the browser's page script, the link-cleaning rules) move with the
  crate that uses them, and the notices and scripts that name where
  they are follow.
- The browser's test against a real Chromium lives in the gateway's
  tests today and is run by a stack group; it goes with the browser
  feature and the stack group still runs it.
- The images are built from a list of the workspace's crates; a crate
  missing from that list builds locally and fails in the image.
- The program that draws the card gallery, and the test that each
  picture fits a phone, need every feature; they go with the list of
  features.
- A check that read source "up to its tests" or "under the features'
  folder" by a fixed path would pass after the move by reading
  nothing. Each such check must be shown to still read what it read.
- Other work is open against the old layout (the runs group, the
  folder store, voice, the on-and-off failure's fix): after this is
  merged each has to be brought up to main. The move is made so that
  git follows each file to its new place.
- A feature's seed for the walk over every feature is test code
  inside the feature. Built as an ordinary library for the list's
  tests it would be missing, and the walk would check less without
  failing. The seed has to be there for those tests and nowhere else.
- Something the core kept private to the gateway's crate but a
  feature uses: it is now either offered to features on purpose or the
  feature stops using it. Nothing is made public only because the
  move needed it without being looked at.

## Requirements *(mandatory)*

### Functional Requirements

**The layout**

- **FR-001**: The core MUST be a library crate of its own,
  `sesh-gateway-core` in `crates/sesh-gateway-core`, holding what the
  gateway's `core` holds today. In every build, its tests
  included, it MUST depend on no feature, not on the list of features
  and not on the gateway's program.
- **FR-002**: Each feature the gateway has today, the two test-only
  ones included, MUST be its own crate, `sesh-feature-<id>`, in a
  folder under `crates/features/` named by the feature's id, holding
  what the feature's folder holds today: its code, its tables, its
  fixtures and its tests.
- **FR-003**: A feature's build MUST depend, of sesh's own crates, on
  the core alone (and the shared types the core itself is built on):
  never on another feature, the list of features or the gateway's
  program. Its tests MAY also depend on another feature's crate, only
  to put that feature's declaration in a test's registry where a test
  needs the two together; they never depend on the list of features or
  the gateway's program.
- **FR-004**: One crate, `sesh-features` in `crates/sesh-features`,
  MUST list the features: the list every gateway
  serves, the list only a test stack serves, and which a gateway
  serves, in today's order and with today's meaning. It stays the one
  list; no other table lists the features.
- **FR-005**: `crates/sesh-gateway` MUST keep only the program: the
  binary, its forwarder and its proxy, and the wiring that builds the
  kernel from its settings and seams and serves the ports. Its
  commands that print the features and the schema stay its commands.
- **FR-006**: Nothing MUST stand in for the old layout: no crate
  re-exports another to keep an old path alive (sesh is built as if
  fresh). The CLI reads the features from the crate that lists them
  and the core's types from the core crate.
- **FR-007**: Each new crate MUST forbid unsafe code and take the
  workspace's lints, edition, licence and toolchain, as every crate of
  the trusted plane does.

**What the build now refuses**

- **FR-008**: A feature whose code names another feature, the list of
  features or the gateway's program MUST fail to build.
- **FR-009**: The core MUST fail to build if its code or tests name a
  feature or the list of features.
- **FR-010**: A check MUST read each feature crate's dependencies and
  fail, naming the crate, when a feature's build depends on any crate
  of sesh's but the core and the shared types, or when its tests
  depend on the list of features or the gateway's program.
- **FR-011**: What the core offers to features MUST be decided, not
  incidental: anything that was private to the gateway's crate and is
  now public is public because a feature, the list of features or the
  program uses it.

**Tests**

- **FR-012**: Every test in the core that uses a real feature or the
  list of features MUST move to the crate that lists the features,
  and check what it checked before: the walk
  that every registered feature conforms, the card gallery's checks
  over every feature, the check of every feature's tables, the checks
  of the features' commands, declarations and tools taken together,
  the check that every schema part can be recorded, and the list
  card's tests that use a real feature's declaration. The program that
  writes the card gallery's pages moves there too.
- **FR-013**: The core's test kit MUST be offered to other crates only
  behind a switch that is off by default. Only a crate's tests may
  turn it on. A check MUST fail when any crate turns it on for its
  ordinary build.
- **FR-014**: The gateway built as its image builds it MUST NOT
  contain the core's test kit or any feature's seed. A feature's seed
  for the walk over every feature MUST be behind a switch of the
  feature's own, off by default, that only tests turn on, and the walk
  in the crate that lists the features MUST seed every feature that
  was seeded on main.
- **FR-015**: Each feature's tests MUST stay with the feature and
  pass, using the test kit as today. The core's own tests MUST pass
  with no feature present.
- **FR-016**: No test on main MUST be dropped, skipped or weakened by
  the move. The pull request MUST state the number of tests before and
  after, by crate, and account for any difference.

**Nothing changes for an install**

- **FR-017**: What the gateway derives from its features (the features
  it lists, each tool and its arguments, each command, each card and
  its fixtures, each table's steps and rights, each setting, each
  outside service) MUST be the same before and after, byte for byte
  where it is printed.
- **FR-018**: No table, setting, environment variable, command, port,
  image name or file an operator writes MUST change. No migration is
  written.
- **FR-019**: No card's picture MUST change.
- **FR-020**: The change MUST be a move: a file that only changes
  place keeps its history, and in the files where runs, the chat
  relay, the scheduler and the agents' surface live, nothing MUST
  change but the place and the names of what moved.
- **FR-021**: Files built into the program MUST live with the crate
  that builds them in, and the images MUST be built with every crate
  the gateway is now made of.
- **FR-022**: The browser's test against a real Chromium MUST live
  with the browser feature and still be run by its stack group.

**Paths, documents and the decision**

- **FR-023**: Every build file, script, workflow, check, skill and
  current document that names the core's or the features' old place
  MUST name the new one: the principle checks and the spec checks, the
  scripts, the Makefile, the CI workflows, the image's build file, the
  scan's instructions, the `create-feature` skill, `AGENTS.md`, the
  README, the notices and the architecture document. Past specs, past
  decisions and research notes are history and are not rewritten. The
  short names for a file of the core or of a feature (`core/…`,
  `features/<id>/…`) stay, in the documents and in the checks' rows,
  and `AGENTS.md`'s map says once where each now is.
- **FR-024**: The map of outside components MUST still name exactly
  one module for each, and every check that read the gateway's source
  MUST read all of it in its new places. For each such check there
  MUST be evidence it still fails on what it failed on before (a
  planted case, or the check's own existing one).
- **FR-025**: `AGENTS.md` and the `create-feature` skill MUST say how
  a feature is added and removed in the new layout: its crate's
  folder, its lines in the workspace and the list of features, its
  fake and its eval task.
- **FR-026**: The change MUST carry a decision record that amends ADR
  0043's first decision: the gateway's two parts, the core and the
  features, become crates, with a crate for the list. It is written
  in the task the plan gives it.

### Key Entities

- **The core crate**: the library that owns what features declare
  into (the kernel, runs, the turn, cards, the index, asks, the audit
  log, the seams and the rest). Names no feature. Offers its test kit
  behind a switch.
- **A feature crate**: one feature's folder as a crate. Built against
  the core alone. Holds its one declaration.
- **The list of features**: the crate that names every feature crate
  once, in order, and the test-only ones apart. The tests about the
  features taken together live here.
- **The gateway's program**: what is left in `crates/sesh-gateway`:
  it builds the kernel, hands it the list and serves the ports.
- **The test kit**: the core's helpers for tests (the test database,
  fakes, the world, the test features, the conformance walk), switched
  on only for tests.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A line of code in one feature that uses another feature
  fails the build every time; tried once on a real feature and
  recorded in the pull request.
- **SC-002**: What the gateway prints of its features and its schema
  differs in 0 bytes between main and the branch.
- **SC-003**: 0 of the committed card pictures differ.
- **SC-004**: Every test that ran on main runs after the move: 0
  dropped, 0 newly skipped; the counts by crate are in the pull
  request and add up.
- **SC-005**: After a one-line change to one feature, a second build
  builds at most that feature, the list of features and the programs
  made from them, and neither the core nor any of the other features.
- **SC-006**: The gateway built as its image builds it contains 0
  parts of the test kit and 0 seeds; the walk over every feature seeds
  as many features as on main.
- **SC-007**: Outside past specs, past decisions and research notes,
  0 references to the core's or the features' old place remain in
  anything a build, a check, a script or a reader follows.
- **SC-008**: Every check the project runs on a pull request, the
  stack groups and the card pictures included, passes on the last
  commit.

## Assumptions

- The crates' names, a feature's test that needs a second feature,
  where the tests over every feature and the CLI read the features
  from, and the documents' short names are settled under
  Clarifications, each for the owner to overturn.
- A feature's crate has the usual shape of a crate.
- The operator's own files (the settings, the Compose files, the
  images' names) do not change, so nothing is said to an operator.
- Past specs and past decisions keep the paths they were written
  with. ADR 0043 gets the usual "amended by" line and nothing else.
- The runs group is built beside this and touches the core's runs,
  relay, scheduler and agents' surface. Whichever of the two is merged
  second is brought up to main and checked again before the owner is
  asked; this change stays a move in those files so that is small.
- The move that follows this one, the core's cards into built-in
  features, and the folder store's one rebase, are their own tasks and
  not part of this.
