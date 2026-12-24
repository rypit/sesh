---

description: "Task list for removing the page watcher and the public reach"
---

# Tasks: A schedule starts on a time, and the gateway reads no page for it

**Input**: Design documents from `specs/118-schedule-reaches-nothing/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: asked for by the spec (FR-013, SC-001, SC-002) and by the
constitution's workflow: each test task comes before the code it tests
and is seen failing first. A test of something removed fails because
the thing is still there.

**Organization**: by user story. The change only removes, so the
stories are ordered by what must go first: the schedule's page trigger
(US1), then the feature's one outside service and the core's public
reach, which nothing calls once US1 is done (US2), then what the
watcher left in the stub, the fakes, the CLI, the pictures and the
documents (US3).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: the user story the task belongs to
- Paths are from the repository's root; `core/` is
  `crates/sesh-gateway-core/src/`, `features/schedule/` is
  `crates/features/schedule/src/`

## Phase 1: Setup

**Purpose**: a known start

- [x] T001 Start the tests' Postgres (`make test-db`) and record that `cargo test -p sesh-feature-schedule` passes on the branch before anything changes

---

## Phase 2: Foundational (blocking)

**Purpose**: none of the stories shares new code: nothing is added. The
phase holds only the decision's record, which every later task cites.

- [x] T002 Write ADR 0112, "The gateway reads no page for a schedule, and a feature reaches only services at one address", in `docs/decisions/0112-the-gateway-reads-no-page-for-a-schedule.md` (status Proposed, feature `specs/118-schedule-reaches-nothing`; replaces ADR 0029 decision 6, amends ADR 0043 decision 8; the only way from sesh to an arbitrary web page is the agent's browser through the egress port; alternatives: keep the watcher, read the page through the browser from the gateway, keep the public reach for a later use); mark decision 6 of `docs/decisions/0029-schedules.md` as replaced by it; add its row to `docs/decisions/README.md` and note the amendment on the rows of 0029 and 0043 (FR-012)

**Checkpoint**: the decision is written; removal can start.

---

## Phase 3: User Story 1 - A schedule starts on a time, and the gateway reads no page (Priority: P1) 🎯 MVP

**Goal**: no schedule is proposed, stored, shown or started on a page
changing, and the scheduler reads no page (FR-001, FR-002, FR-003,
FR-007, FR-008, FR-009).

**Independent Test**: `cargo test -p sesh-feature-schedule`: a call
that names a page is refused before anyone is asked; a schedule on an
interval and one at a time of day are proposed, approved and run as
before; the table has no digest column.

### Tests for User Story 1

- [x] T003 [US1] In `features/schedule/tests.rs`: make `the_declaration_is_what_it_should_be` assert that `propose` has no `watch` key and no sample named `watch`; replace the two page cases of `a_bad_proposal_is_refused_before_anyone_is_asked` with one that names any page (`watch`) and asserts the refusal an unknown argument gets, with no ask stored; add `the_schedules_table_holds_no_page_digest` (the table has no `page_digest` or `seen_digest` column). Run them and see them fail
- [x] T004 [P] [US1] In `features/schedule/trigger.rs`' tests: `the_two_kinds_read_store_and_read_back` (was three), a stored trigger that is only a page reads as none, and the words of the shapes name no page. See them fail

### Implementation for User Story 1

- [x] T005 [US1] `features/schedule/trigger.rs`: remove `Trigger::Watch`, `Asked.watch`, `watched()` and their arms in `of`, `to_json`, `stored`, `words` and `next_after`; the shapes' words name only `every_minutes`, or `at` with `days` (data-model.md Trigger)
- [x] T006 [US1] `features/schedule/actions.rs`: remove `Propose.watch` and its check, and the words about a page from the doc comments an agent is handed (`every_minutes`, the action's own)
- [x] T007 [US1] `features/schedule/source.rs` and `store.rs`: remove the pre-read of watched pages, the comparison, `Ran.page_digest` and `Ran.seen_digest`, the digest logic in `ended()`, and the two columns from the row, the column list and the `UPDATE` (data-model.md Schedule.page_digest, Schedule.seen_digest)
- [x] T008 [US1] `features/schedule/schema.sql` and the rights string in `features/schedule/lib.rs`: remove `page_digest` and `seen_digest` (FR-008)
- [x] T009 [US1] `features/schedule/lib.rs` and `cards.rs`: remove the `watch` key field and the card's "Watches" line; the sample named `watch` becomes `every` (the ask made outside a stored chat, on an interval); the fixtures' paused schedule runs on an interval and loses its digest fields; `propose`'s `about` loses "or when a public web page's text changes" (FR-007; research R6); the two tests over every feature's cards that named the sample (`crates/sesh-features/src/together/cards.rs`) name `every` and assert its ask draws an interval and no site
- [x] T010 [US1] `features/schedule/tests.rs`: remove `a_watched_page_runs_only_when_its_text_changes` and every use of `watch::tests`; run `cargo test -p sesh-feature-schedule` and see T003 and T004 pass with every other test unchanged (FR-009)

**Checkpoint**: schedules work on a time only; `watch.rs` still
compiles but nothing in the feature calls its reader.

---

## Phase 4: User Story 2 - schedule reaches nothing, and no feature reaches any public host (Priority: P1)

**Goal**: `schedule` declares no outside service; the core has no
"any public host" to declare and no request by a whole address
(FR-004, FR-005, FR-006, FR-013; contracts/outside.md).

**Independent Test**: `cargo test -p sesh-cli --test principles
a_feature_reaches_only_services_at_one_address`, `cargo test -p
sesh-features` and `cargo test -p sesh-gateway-core`.

### Tests for User Story 2

- [x] T011 [US2] In `features/schedule/tests.rs`: `the_declaration_is_what_it_should_be` asserts `reaches` names no outside service, credential, grant or session. See it fail
- [x] T012 [P] [US2] In `crates/sesh-features/src/together/` (a new test beside the others): `four_features_reach_nothing_outside_sesh`: `job`, `library`, `memory` and `schedule`, and only those of the registry, declare no outside service, credential, grant or session (SC-002). See it fail on `schedule`
- [x] T013 [P] [US2] In `crates/sesh-cli/tests/principles.rs`: `a_feature_reaches_only_services_at_one_address`: the core's and every feature's sources name no `Hosts`; `core/outside.rs` before its tests has no `pub async fn get` or `pub async fn send`; `schedule`'s sources hold no `Outside`, `cx.outside`, `cx.mcp`, `cx.rest` or `cx.session`; with planted sources that fail each of the three (FR-013; with no request by a whole address, the gateway cannot be made to ask a page an agent named, SC-001). See it fail on main's sources
- [x] T014 [P] [US2] In `core/testing/handles.rs`: rewrite `only_declared_hosts_and_never_the_home_network_for_the_public_internet` as `only_a_declared_service_is_asked_and_only_under_its_address`: a component the feature didn't declare and a path that leaves the address are refused unsent, a declared one is reached; no case asks for a whole address; the service that records its requests hears nothing from the refused calls (FR-004, SC-001)

### Implementation for User Story 2

- [x] T015 [US2] Delete `crates/features/schedule/src/watch.rs`; `features/schedule/lib.rs` loses `mod watch`, its `reaches` and the module doc's line about a watched page (FR-004)
- [x] T016 [US2] `core/declare.rs`: `Outside.hosts: Hosts` becomes `Outside.at: &'static str`; delete the `Hosts` enum; `check_addresses` and the doc comments follow (data-model.md Outside service.at; FR-005)
- [x] T017 [US2] `core/outside.rs`: delete `Http::get`, `Http::send`, `service()`, the public branch of `request()` and what only they used (`same_origin`, `NOT_PUBLIC`, if nothing else there says them); `at()` and `paced()` read `svc.at`; the module doc says a feature reaches only the services it declared. Keep `public`, `addresses`, `pinned`, `Unpinned` untouched (FR-006)
- [x] T018 [US2] The field's name everywhere it is written: `core/seams/mod.rs`, `core/seams/geocode.rs`, `core/seams/google_drive.rs`, `core/kernel/mod.rs` (a comment), `core/testing/world.rs`, `core/testing/conformance.rs`, `core/testing/linked.rs`, every feature's declared service under `crates/features/*/src/`, and `crates/sesh-features/src/lib.rs` (`list_json` lists every declared service, with no filter)
- [x] T019 [US2] The test kit: remove the kit's `get` action and its `Url` arguments from `core/testing/handles.rs`, and `probe-web`, `Fetch.public` and the whole-address branch of `fetch` from `core/testing/probe.rs`, with the lines of their tables and docs that name them
- [x] T020 [US2] Run `cargo test -p sesh-gateway-core`, `cargo test -p sesh-features` and `cargo test -p sesh-cli --test principles`; see T011 to T014 pass and the conformance walk pass untouched

**Checkpoint**: the gateway cannot be asked to fetch an address.

---

## Phase 5: User Story 3 - What the watcher left behind goes with it (Priority: P2)

**Goal**: the stub, the fakes, the CLI, the pictures and the current
documents hold nothing about a watched page (FR-007, FR-010, FR-011;
SC-004).

**Independent Test**: quickstart.md steps 5, 7 and 8.

### Tests for User Story 3

- [x] T021 [P] [US3] In `crates/sesh-stub-llm/src/main.rs`' tests: drop the assertions on `SCHEDULE_WATCH` and on the stored request about the pier, keeping "a call that fails ends the playing" proved with another stored request's first call; in `crates/sesh-stub-llm/src/fakes/browser.rs` remove `the_pier_page_says_what_it_was_last_told`

### Implementation for User Story 3

- [x] T022 [US3] `crates/sesh-stub-llm/src/main.rs`: remove `SCHEDULE_WATCH`, its `schedule-watch` name, its places in the lists of scripts and the stored request "Tell me what changed at the pier."; `crates/sesh-stub-llm/src/fakes/browser.rs`: remove the `/pier` page, its state and its doc lines (FR-010)
- [x] T023 [P] [US3] `crates/sesh-cli/src/doctor/own_addresses.rs`: `schedule` leaves the list of features that reach public addresses an agent gives, and the comment; its tests follow. `crates/sesh-cli/src/eval/mod.rs`: remove the label "Runs when this page changes"
- [x] T024 [US3] Delete `docs/screenshots/cards/schedule/ask-propose-watch-{desktop,mobile}-{dark,light}.png`; run `make screenshots` and see that only `schedule`'s pictures changed: four new `ask-propose-every-*` and the list card's (research R6)
- [x] T025 [P] [US3] Documents: `README.md` (the `schedule` row; the open item on schedules that start on an event stays), `docs/architecture/solutions-architecture.md` (the bullet on a watched page, the acceptance line, the phase's list), `AGENTS.md` (a hard rule: a feature reaches only services it declares at one address, the core fetches no address a feature hands it, and `schedule` reaches nothing outside sesh, held by `a_feature_reaches_only_services_at_one_address`), `.claude/skills/create-feature/SKILL.md` (the declaration's example) (FR-011)
- [x] T026 [US3] Run `cargo test -p sesh-stub-llm` and `cargo test -p sesh-cli` (its library and `--test principles`, `--test specs`); run the searches of quickstart.md step 8 and see nothing found (SC-004)

**Checkpoint**: no trace outside old specs, old decisions and ADR 0112.

---

## Phase 6: Polish & cross-cutting

- [x] T027 Run `make check` and show its result; fix what it finds (fmt, clippy's unused items left by the removal, cargo-deny, the diagram check)
- [x] T028 Run quickstart.md from the top
- [ ] T029 Open the draft pull request with the choices for the owner, watch it, and keep going until every check is green on its latest commit, also after a merge with main: a failing or flaky check gets its cause found

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: none.
- **Foundational (Phase 2)**: T002 before any removal, so each cites
  the decision.
- **US1 (Phase 3)**: after Phase 2.
- **US2 (Phase 4)**: after US1, because `watch.rs` is the public
  reach's only caller in a feature: the core's reach cannot go while
  the feature still compiles against it.
- **US3 (Phase 5)**: after US1 (the stub's script proposes with
  `watch`); T023 and T025 can go beside US2.
- **Polish (Phase 6)**: after everything.

### Within Each User Story

- The test tasks first, seen failing; then the removal; then the
  story's run of its tests.
- In US2, T015 before T016 and T017; T018 with T016 (the crate doesn't
  build between them).

### Parallel Opportunities

- T004 beside T003; T012, T013 and T014 beside T011.
- T021, T023 and T025 are in different crates and files from US2's.

---

## Parallel Example: User Story 2

```bash
# The three checks are in three crates:
Task: "four_features_reach_nothing_outside_sesh in crates/sesh-features/src/together/"
Task: "a_feature_reaches_only_services_at_one_address in crates/sesh-cli/tests/principles.rs"
Task: "only_a_declared_service_is_asked_and_only_under_its_address in core/testing/handles.rs"
```

---

## Implementation Strategy

### MVP First

1. Phases 1 and 2.
2. US1: a schedule starts on a time only. Stop and run the feature's
   tests.

### Incremental Delivery

1. US1: the trigger goes; the gateway reads no page.
2. US2: the reach goes, from the feature and from the core.
3. US3: the leftovers go.
4. Polish: `make check`, the pull request, CI green.

---

## Notes

- Nothing is added but tests, the check and the ADR (SC-005).
- Commit after each phase.
- A removed test is named in its task; no other test's assertions
  change.
