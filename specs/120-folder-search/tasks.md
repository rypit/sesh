---

description: "Task list for search across each person's folder"
---

# Tasks: Search across each person's folder, each result labelled for what it is

**Input**: Design documents from `specs/120-folder-search/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/search.md

**Tests**: test-first, as AGENTS.md and the constitution require: each
story's tests are written and seen failing before its code.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: which user story the task serves (US1 to US5)

## Phase 1: Setup

- [x] T001 Start the tests' Postgres (`make test-db`) and build the workspace's tests on main to know the starting point

## Phase 2: Foundational (blocking)

**Purpose**: the two optional parts of a kind every later label uses.

- [x] T002 Write failing core tests in `crates/sesh-gateway-core/src/index/tests.rs`: a search's `kind` naming a group reads every readable kind of that group and no other; a group is refused where no readable kind has it; a hit carries the `about` its kind gives from its ref, title and fields, and none where the kind gives none
- [x] T003 Add `group: Option<&'static str>` and `about: Option<fn(&str, &str, &Value) -> Value>` to `Kind` in `crates/sesh-gateway-core/src/index/mod.rs`, `about` to `Hit`, and the group reading to `Index::search`; give every existing `Kind` literal (memory, files, library, the probe and test kit) `group: None, about: None`
- [x] T004 Write a failing conformance check in `crates/sesh-gateway-core/src/testing/conformance.rs`: a group is lower-case letters and `-` and is no kind's id; then make it pass
- [x] T005 Return `about` with each result in `crates/features/library/src/lib.rs` `reply`, with a failing test first in `crates/features/library/src/tests.rs`

**Checkpoint**: kinds can be grouped and say where a hit is.

## Phase 3: User Story 1 - Every result says what it is, and a memory result names its page (Priority: P1) 🎯 MVP

**Goal**: memory lines keep one label and name their page.

**Independent Test**: four lines on four kinds of memory file; one search; four `memory` results each with its page in `about`.

### Tests for User Story 1

- [x] T006 [US1] Failing tests in `crates/features/memory/src/tests.rs`: a library-style search of the memory kind gives `about` `{"page":"long-term"}`, `{"person":…}`, `{"subject":…}` and `{"day":…}`; a line on a person's page that doesn't hold their name is found by its words and names the person; before a turn and `recall` still give memory lines only

### Implementation for User Story 1

- [x] T007 [US1] Give memory's `memory` kind an `about` from the ref's path and the title in `crates/features/memory/src/lib.rs` and `store.rs`

**Checkpoint**: memory results name their page.

## Phase 4: User Story 2 - Schedules and skills can be found (Priority: P1)

**Goal**: a schedule's brief and a skill are found by their words, kept in step with every write and hand edit.

**Independent Test**: approve "Ferry times", save "Saturday hike"; search finds each, labelled; change the brief and the old words leave.

### Tests for User Story 2

- [x] T008 [P] [US2] Failing tests in `crates/features/schedule/src/tests.rs`: an approved schedule's brief is found as `schedule-brief` with its name and `about`; a change on the person's yes finds the new words and not the old; a cancelled schedule's brief is found with `ended: true` under `schedules/ended/`; a file edited outside sesh that no longer reads is found as written once the folder check runs; a skill schedule's `Skill:` line is found; another file in a schedule's directory is found as `schedule-other`
- [x] T009 [P] [US2] Failing tests in `crates/features/job/src/tests.rs`: a saved skill is found as `skill` by its name, request and steps; a changed skill finds the new words only; a removed skill is not found; a skill file edited outside sesh is found as it stands after the check; another file under `skills/` is found as `skill-other`

### Implementation for User Story 2

- [x] T010 [US2] Add `crates/features/schedule/src/search.rs`: the kinds `schedule-brief`, `schedule-state`, `schedule-log`, `schedule-other` (group `schedule`, and `other` for the last), their `about`, and `sync(cx, dir)` / `sync_all(cx)` that read a schedule's directory and put and remove its items; declare the kinds in `crates/features/schedule/src/lib.rs`
- [x] T011 [US2] Call `search::sync` after every write of a schedule's files in `crates/features/schedule/src/actions.rs` and `source.rs` (approve, change, pause and end, move to `ended/`, state, log), and give the schedule place a `changed` that calls `sync_all`
- [x] T012 [US2] Add `crates/features/job/src/search.rs`: the kinds `skill` and `skill-other` (group `other`), their `about`, and `sync(cx, path, text)` / `sync_all(cx)`; declare them in `crates/features/job/src/lib.rs`
- [x] T013 [US2] Call the job's `search::sync` after every write and removal of a skill in `crates/features/job/src/actions.rs`, and from its place's `changed`

**Checkpoint**: schedules and skills are found and stay in step.

## Phase 5: User Story 3 - What a schedule's runs found can be found (Priority: P2)

**Goal**: a schedule's state and each log line are found, labelled.

**Independent Test**: four runs against a page the test controls; the second run's log line and the state it kept are found.

### Tests for User Story 3

- [x] T014 [US3] Failing tests in `crates/features/schedule/src/tests.rs`: after runs that end nothing, changed, cannot_check and finished, each log line is a `schedule-log` item with the schedule's name; a run that writes a new state leaves only the new state findable; a line that falls off the end of a full log leaves search; a hostile state found by search comes back as data in the library's reply; before a turn holds no state or log line

### Implementation for User Story 3

- [x] T015 [US3] Put the state and the log's lines in `search::sync` (`crates/features/schedule/src/search.rs`), called from the log's and the state's writes in `crates/features/schedule/src/source.rs` and `actions.rs`

**Checkpoint**: what runs found can be found.

## Phase 6: User Story 4 - sesh's record of a run in a day's note can be found (Priority: P2)

**Goal**: each run section is one `run` item, never a memory line.

**Independent Test**: a run that changed something writes its section; search finds it as `run` with day, time and source; memory alone does not.

### Tests for User Story 4

- [x] T016 [US4] Failing tests in `crates/features/memory/src/tests.rs`: a run section written by `run_ended` is one `run` item with `about` day, time and source; a search of memory or a recall doesn't find it; the person's edit of a section through the edit action, and a hand edit taken in by the check, are found as they stand; a removed section leaves search; a file under `memory/` of no known kind is found as `memory-other`

### Implementation for User Story 4

- [x] T017 [US4] Add `store::sections` (a note's gateway sections, each with its heading, time and lines) in `crates/features/memory/src/store.rs`
- [x] T018 [US4] Make memory's `sync` and `reindex_all` put and remove `run` items for sections and `memory-other` items for other files in `crates/features/memory/src/actions.rs`; call `sync` from `run_ended`; declare the kinds in `lib.rs`

**Checkpoint**: run sections are found under their own label.

## Phase 7: User Story 5 - Search stays in step, and leaves out what it should (Priority: P1)

**Goal**: one rebuild for every label; INDEX.md and history never found; isolation holds.

**Independent Test**: every label in one folder; remove the index; `sesh folder reindex`; the same searches give the same results.

### Tests for User Story 5

- [x] T019 [US5] Failing core test in `crates/sesh-gateway-core/src/folders/tests.rs` (or the commands' tests): `folder reindex` calls each place's `changed` with every path of the place and answers how many places
- [x] T020 [US5] Failing test in `crates/features/library/src/tests.rs` over a folder holding every label: one search per label finds it, each named with its kind and `about`; a word only in `INDEX.md` is found nowhere; an old version's words are found nowhere; `kind: "schedule"` gives the three schedule kinds only and `kind: "other"` the three others; after the person's index is removed, `folder reindex` gives the same 20 results; a second person's agent finds nothing of the first's, for every new kind; `sesh library status` counts items for each kind
- [x] T021 [US5] Move memory's reindex test to `folder reindex` in `crates/features/memory/src/tests.rs`

### Implementation for User Story 5

- [x] T022 [US5] Add `reindex` to the core's folder commands in `crates/sesh-gateway-core/src/commands.rs` and `folders/mod.rs`; remove `memory.reindex` from `crates/features/memory/src/actions.rs` and `lib.rs`

**Checkpoint**: search is rebuilt from the files alone, for every label.

## Phase 8: Polish & cross-cutting

- [x] T023 [P] Say in the library's tool words which kinds are sesh's record, which a run kept and which an agent wrote and the person approved, and list the kinds and groups in `kind`'s doc comment, within `specs/047-shorter-tool-list/contracts/tool-words.md` (`crates/features/library/src/lib.rs`)
- [x] T024 [P] Update `docs/architecture/solutions-architecture.md` (the memory store and the index), and `README.md` / `AGENTS.md` wherever they name `memory reindex` or the index's kinds
- [ ] T025 Run `make check` and show it green; run `make screenshots` if any card changed
- [ ] T026 Open a draft pull request, subscribe to its activity, and keep going until every check is green on the latest commit, also after any merge with main

## Dependencies & Execution Order

- Phase 2 blocks every story.
- US1 (Phase 3) is the smallest slice; US2 and US4 can follow in either order; US3 builds on US2's `search.rs`; US5's library test needs every label.
- Polish last.

## Parallel Opportunities

- T008 and T009 (different crates).
- T023 and T024.
