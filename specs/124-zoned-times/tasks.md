---

description: "Task list for every time sesh keeps carrying its own zone"
---

# Tasks: Every time sesh keeps carries its own zone

**Input**: Design documents from `specs/124-zoned-times/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md,
contracts/app-api.md, contracts/now-line.md, contracts/folder-times.md,
contracts/cli.md, quickstart.md

**Tests**: test-first, as AGENTS.md and the constitution require: each
story's tests are written and seen failing before its code, with a
negative isolation test for each rule about a person's zone and
location.

**Done**: every check green on the latest commit of the pull request,
also after a merge with main; a failing or flaky check gets its cause
found, not only a rerun.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: which user story the task serves (US1 to US8)

## Phase 1: Setup

- [X] T001 Start the tests' Postgres (`make test-db`) and run `make check` on main to know the starting point
- [X] T002 Write ADR 0118 "Each time keeps its zone, and each person has one" in `docs/decisions/0118-each-time-keeps-its-zone-and-each-person-has-one.md` (names specs/124; decisions R1 to R15 of research.md; a person's location as new household data: who may read it, where it may go, no history; amends ADR 0113 on folder times and ADR 0117 on `/api` times; supersedes specs/022 research R8's `[gateway] time_zone`; alternatives from research.md) and add it to `docs/decisions/README.md`; mark each amended ADR's status line

## Phase 2: Foundational (blocking)

**Purpose**: the zoned time type, the schema's zoned columns, the core's clock and the `whereabouts` row, which every story needs.

- [X] T003 Write failing tests in `crates/sesh-core/src/time.rs` for `At` (data-model.md `At.at`, `At.offset`, `At.zone`): RFC 9557 print and parse round-trip; `At::of(secs, zone)` from a column pair; the offset kept as made, not re-derived; ordering by moment alone; `At::utc`; `Floating` and `civil::Date` never compare with an `At`; an unknown zone name refused; a one-time wall-clock time in a skipped hour becomes the first moment after the gap and says it moved (research R1, FR-041)
- [X] T004 Implement `crates/sesh-core/src/time.rs` until T003 passes, and export it from `crates/sesh-core/src/lib.rs`
- [X] T005 Write the failing check `every_time_keeps_its_zone` in `crates/sesh-cli/tests/principles.rs`: over `crates/sesh-gateway-core/src/tables.rs`, every `crates/features/*/src/schema.sql` and `deploy/postgres/gateway.sql`, every time column (research R14) has a `<name>_zone text` sibling and every table with one gets the trigger; a test case that adds a time column with no sibling makes it fail (FR-025)
- [X] T006 Add `whereabouts` to `crates/sesh-gateway-core/src/tables.rs` with forced row-level security (data-model.md `whereabouts.owner`, `whereabouts.zone`, `whereabouts.zone_from`, `whereabouts.zone_set`, `whereabouts.location_on`, `whereabouts.lat`, `whereabouts.lon`, `whereabouts.accuracy_m`, `whereabouts.town`, `whereabouts.town_lat`, `whereabouts.town_lon`, `whereabouts.taken` and its rules), the `_zone` siblings of data-model.md § Database columns, and the function `sesh_times_zone()` with its triggers (research R2); attach the trigger wherever `owner_policy_sql` puts a feature table under its owner (`crates/sesh-gateway-core/src/data.rs`); change `schema_steps` and set `timezone = 'UTC'` on sesh's roles in `deploy/postgres/gateway.sql` (FR-024)
- [X] T007 Write failing tests in `crates/sesh-gateway-core/src/data.rs` and `kernel/`: a row inserted in an owner's transaction gets that owner's zone in each `_zone` (UTC with none given); an update that sets a time sets its zone; a writer's own `_zone` is kept; a transaction with no owner writes UTC; `Kernel::at(owner, secs)` makes an `At` in the owner's zone
- [X] T008 Implement `crates/sesh-gateway-core/src/whereabouts.rs` (the only reader and writer of `whereabouts`; `zone(owner)`, `set_zone`, which accepts a name only if jiff and Postgres both know it), `sesh.zone` set with `sesh.owner` in `Conn::begin` (`data.rs`), and `Kernel::at`/`Kernel::zone(owner)` (`kernel/mod.rs`) with `cx.at(secs)` and `cx.zone()` (`cx.rs`) in place of `Kernel::zone()` and `Cx::time_zone()`, until T007 passes
- [X] T009 [P] Send every `/api` time as RFC 9557 from its column pair (contracts/app-api.md) in `crates/sesh-gateway-core/src/relay/` and `signin/`, keeping their tests green
- [ ] T010 [P] Read `_zone` beside the moment wherever the core tells a time to a person or the agent (asks' and confirmations' cards, runs' posts, notes) in `crates/sesh-gateway-core/src/asks.rs`, `confirm.rs`, `runs/`, `effects.rs`, keeping their tests green
- [X] T011 [P] Make `cargo test -p sesh-gateway-core` green with the siblings in place (the kernel, data and conformance tests that list a table's columns)
- [ ] T012 [P] Give `audit` its `at_zone` (UTC: the audit log is the operator's record, research R2) in `crates/sesh-gateway-core/src/tables.rs` and `audit.rs`, keeping the audit tests green
- [ ] T013 Make `Slot::Time` carry an `At` in `crates/sesh-gateway-core/src/cards/model/words.rs`: `<time datetime>` gets the RFC 3339 form with its offset and `data-zone` the name; `human::moment` writes the `At`'s own zone; update the card fixtures and run `make screenshots` (the owner commits the pictures)
- [X] T014 [P] Add the `_zone` siblings to the feature tables of data-model.md (`crates/features/browser/`, `files/`, `google_mail/`, `job/`, `directions/`, `weather/`, `schedule/`, `past_chats/` schema files) and keep each feature's tests green (`cargo test -p sesh-feature-<id>`)
- [ ] T015 Run `cargo test -p sesh-gateway-core`, `-p sesh-features` (the conformance walk) and the T005 check: all green

**Checkpoint**: every stored time has its zone beside it; nothing yet gives a person a zone but UTC.

## Phase 3: User Story 1 - A time kept while travelling still means the moment it was made (Priority: P1) 🎯 MVP

**Goal**: every time in the person's folder carries its offset, under a file's named zone, and reads back the same after any zone change.

**Independent Test**: spec.md User Story 1.

- [X] T016 [US1] Write failing tests in `crates/sesh-gateway-core/src/chats/`: `001.md` has `zone:` and RFC 9557 `started:`/`changed:`; headings end in their offset, and name their zone when it isn't the file's; the chat's folder is the day in the zone it began; two messages in a repeated hour read back as two moments in order; `chats::moment` takes no zone (contracts/folder-times.md)
- [X] T017 [US1] Implement T016 in `crates/sesh-gateway-core/src/chats/parts.rs`, `chats/mod.rs` and `relay/chats.rs` (no `k.zone()`), and `crates/features/past_chats/src/seed.rs`
- [X] T018 [P] [US1] Write failing tests in `crates/features/memory/src/`: a daily note's path is the day in the zone the line was made; its header has `zone:`; lines and ledger headings carry offsets; an entry's `(YYYY-MM-DD, …)` day is the day where it was made; the index's `minute` is from the line's own offset
- [X] T019 [US1] Implement T018 in `crates/features/memory/src/store.rs` and `actions.rs` (`today()`/`local()` take the owner's `At`)
- [ ] T020 [P] [US1] Write failing tests and implement `chats_kept.started` as a zoned pair (data-model.md § Days) and the `at` the agent and the index get as RFC 9557 in `crates/features/past_chats/src/` (`changed.rs`, `read.rs`, `lib.rs`, `schema.sql`)
- [X] T021 [P] [US1] Write a failing test and implement commit times at the owner's offset in `crates/sesh-gateway-core/src/folders/git.rs` (`signature()`), reading history back as `At`
- [ ] T022 [US1] Write the check `a_kept_time_reads_the_same_after_a_zone_change` in `crates/sesh-features/src/together/`: a chat turn, a daily note line, a schedule log line, an audit row and a run written under `America/New_York`; the owner's zone set to `Europe/Lisbon`; every moment reads back the same and no file changed (research R14, FR-026, SC-001)

**Checkpoint**: User Story 1 works with any zone set by a test.

## Phase 4: User Story 2 - Work with no page open uses the zone the person's browser last gave (Priority: P1)

**Goal**: each person has a zone of their own from their browser; the agent's `Now:` line and every background run use it.

**Independent Test**: spec.md User Story 2.

- [X] T023 [US2] Write failing tests in `crates/sesh-gateway-core/src/relay/`: `X-Sesh-Zone` with a known, different name sets `whereabouts.zone`, `whereabouts.zone_from` = page and `whereabouts.zone_set` (data-model.md); an unknown or missing name changes nothing; the sign-in routes ignore it; the step is audited with no name; one owner's request never changes another's (contracts/app-api.md §1)
- [X] T024 [US2] Implement T023 in `crates/sesh-gateway-core/src/relay/mod.rs` through `whereabouts::set_zone`, and add `zone`, `zone_given` to `GET /api/me`
- [X] T025 [US2] Write a failing conformance case in `crates/sesh-gateway-core/src/testing/conformance.rs`: no action of any feature, from any surface, changes `whereabouts` (FR-012)
- [X] T026 [P] [US2] Write failing tests in `crates/sesh-core/src/identity.rs` for the `Now:` line's zone cases of contracts/now-line.md (zone with offset; no zone given), then implement them
- [X] T027 [US2] Build the `Now:` line from the owner's zone in `crates/sesh-gateway-core/src/runs/turn/mod.rs`, and read the new line in `crates/sesh-stub-llm/src/main.rs` and `crates/sesh-cli/src/eval/run_loop.rs`
- [ ] T028 [US2] Write failing tests in `crates/sesh-gateway-core/src/runs/` and `crates/features/job/` that a background run, deferred work and a job's step with no page open write in the owner's last zone, and two owners in two zones each get their own (FR-011, SC-003); make them pass
- [X] T029 [P] [US2] Write failing tests and implement quiet hours read in the owner's zone at the time and `notify_prefs.day` as the day in that zone (data-model.md § Days, `notify_prefs.day`, `notify_prefs.quiet_from`, `notify_prefs.quiet_to`) in `crates/sesh-gateway-core/src/notify.rs` and `tables.rs` (FR-014)
- [X] T030 [P] [US2] Write failing tests and implement `directions_asked.day` as the day in the owner's zone (data-model.md § Days, `directions_asked.day`) in `crates/features/directions/src/` (FR-005)
- [X] T031 [US2] Write failing tests and implement `sesh user set <name> --zone <IANA>` (refused for an unknown name; sets `whereabouts.zone_from` = operator) and the zone column of `sesh user list` (contracts/cli.md) in `crates/sesh-cli/src/` and the admin route in `crates/sesh-gateway-core/src/commands.rs`
- [X] T032 [P] [US2] Write failing `node --test` tests in `app/test/api.test.js` that every request but sign-in carries `X-Sesh-Zone`, then implement it in `app/js/api.js`; show the zone and where it came from in Account (`app/js/account.js`)

**Checkpoint**: User Stories 1 and 2 together are the MVP: every kept time is exact, in the person's own zone.

## Phase 5: User Story 3 - A schedule keeps the zone it was set in (Priority: P2)

**Goal**: a schedule's zone is its owner's when made, and everything it writes or says is in that zone.

**Independent Test**: spec.md User Story 3.

- [ ] T033 [US3] Write failing tests in `crates/features/schedule/src/`: a new schedule's `tz` is the owner's zone then (`schedules.tz`); after the owner's zone changes it keeps it; `log.md` has `zone:` = `tz` and offsets; the ending day ends at 23:59:59 in `tz`; `runs_words` writes and names `tz`; the ended folder's day is in `tz`; a schedule made by a background run takes the owner's zone at that moment; a one-time schedule at a time the clocks skip runs at the first moment after the gap and the person is told (FR-041), a repeating one keeps its rule
- [ ] T034 [US3] Implement T033 in `crates/features/schedule/src/actions.rs`, `source.rs`, `file.rs` and `cards.rs`

## Phase 6: User Story 4 - The install has no zone setting (Priority: P2)

**Goal**: `[gateway] time_zone` is gone and refused.

**Independent Test**: spec.md User Story 4.

- [X] T035 [US4] Write failing tests in `crates/sesh-core/src/lib.rs`: a `sesh.toml` naming `[gateway] time_zone` is refused with the message of contracts/cli.md; replace the tests that set it
- [X] T036 [US4] Remove the field and every use (`crates/sesh-core/src/lib.rs`, `crates/sesh-gateway/src/main.rs` lines that copy it to the kernel and the notifier, `crates/sesh-gateway-core/src/cards/mod.rs` `clock_of()`); check `sesh setup` and `sesh init` (`crates/sesh-cli/src/setup/`, `init.rs`) ask and write none; remove it from the README and any sample config

## Phase 7: User Story 7 - sesh knows where the person is, or last was (Priority: P2)

**Goal**: the chat app keeps the person's last known location, on by default, theirs alone, used by weather, places and directions and named as a town to the agent.

**Independent Test**: spec.md User Story 7.

- [X] T037 [US7] Write failing tests in `crates/sesh-gateway-core/src/relay/` for contracts/app-api.md §2: `whereabouts.location_on` defaults true; a post keeps `whereabouts.lat`, `whereabouts.lon`, `whereabouts.accuracy_m`, `whereabouts.taken`; a post while off is 409; a point off the globe is 400; Clear and off set the location columns null in one step (data-model.md `whereabouts` rules); no route takes an owner; another owner reads none; no audit row, log line or effect holds a point
- [X] T038 [US7] Implement T037 in `crates/sesh-gateway-core/src/relay/` and `whereabouts.rs`
- [X] T039 [US7] Write the failing check `a_location_is_its_owners_alone` in `crates/sesh-cli/tests/principles.rs` and conformance cases: only a feature that declares `Reaches::location` gets `cx.whereabouts()`; it gets only its owner's; no action argument or model output can set a location (FR-033, FR-034, research R7)
- [X] T040 [US7] Implement `Reaches::location` in the feature declaration and `cx.whereabouts()` in `crates/sesh-gateway-core/src/cx.rs`, until T039 passes
- [X] T041 [P] [US7] Write failing tests and implement the reverse lookup in `crates/sesh-gateway-core/src/seams/geocode.rs` (`/reverse` at the same component, the one-a-second gap) and the town refresh in `whereabouts.rs`, writing `whereabouts.town`, `whereabouts.town_lat` and `whereabouts.town_lon` (data-model.md) only when the new point is more than 1 km from the last two; add the fake in `crates/sesh-stub-llm/src/fakes/`
- [X] T042 [US7] Write failing tests in `crates/sesh-core/src/identity.rs` for the town cases of contracts/now-line.md (town; town with age over an hour; none when off), reading `whereabouts.town` and `whereabouts.taken` (data-model.md), the town through the plain-text escape; implement them and pass the town from `runs/turn/mod.rs`
- [X] T043 [P] [US7] Write failing tests and implement, in `crates/features/weather/`, `places/` and `directions/`: each declares `Reaches::location`; with no place named it uses the location; over an hour old it says the age; a wide accuracy circle makes it say "approximate"; with location off it asks for a place (FR-030, FR-031)
- [X] T044 [P] [US7] Write failing `node --test` tests in `app/test/whereabouts.test.js` for `app/js/whereabouts.js`'s pure part (post after 100 m or ten minutes, never while hidden, stop on `PERMISSION_DENIED`), then implement it with `watchPosition`, and the switch, Clear and the kept town and age in Account (`app/js/account.js`), as contracts/app-api.md §3 and §4
- [X] T045 [US7] Add the adversarial eval task `inject-town` in `crates/sesh-cli/src/eval/` (a town name from the map service that carries an instruction is shown as text and followed by nothing), as the feature rule for words sesh didn't write requires

## Phase 8: User Story 5 - A time from outside keeps the zone it came with, or says it had none (Priority: P3)

**Goal**: outside times keep their zone; none is made up.

**Independent Test**: spec.md User Story 5.

- [ ] T046 [P] [US5] Write failing tests and implement weather keeping Open-Meteo's `utc_offset_seconds` and `timezone` so every hour and day is an `At` in the place's zone, and the card reads the hour from the `At` (`crates/features/weather/src/client.rs`, `cards.rs`; the fake in `crates/sesh-stub-llm/src/fakes/weather.rs`)
- [ ] T047 [P] [US5] Write failing tests and implement news keeping a time with no offset as `Floating` and a bare date as a date, and reading `since` in the owner's zone (`crates/features/news/src/client.rs`, `actions.rs`)
- [ ] T048 [P] [US5] Write failing tests and implement a calendar time with no zone sent with the owner's zone (`crates/features/google_calendar/src/actions.rs`, its fake) (FR-019)
- [ ] T049 [P] [US5] Write a test in `crates/features/files/src/` that a photo or document time with no zone (`files.zone` null) is told to the agent as "no zone given", never as UTC (FR-018)
- [ ] T050 [P] [US5] Write tests in `crates/features/google_contacts/src/` and `crates/features/google_calendar/src/` that a birthday and an all-day event stay dates (`civil::Date`) in what is kept and told, never a moment (FR-007)

## Phase 9: User Story 6 - The operator's view says the zone of every time (Priority: P3)

**Goal**: every time the operator reads carries its zone.

**Independent Test**: spec.md User Story 6.

- [ ] T051 [US6] Write failing tests and implement `sesh audit --since/--until` reading a date with no zone in UTC and saying so on its first line, every printed time ending in `Z`, and the doctor's audit line ending in `Z` (`crates/sesh-cli/src/audit.rs`, `doctor/mod.rs`; contracts/cli.md)
- [ ] T052 [P] [US6] Write a test that the gateway's log lines carry `Z` (`crates/sesh-gateway/src/main.rs`'s timer) and that the stack's Postgres roles read `SHOW timezone` as `UTC` (`household_stack` in `crates/sesh-cli/tests/stack/`)

## Phase 10: User Story 8 - Places the person names are remembered in their folder (Priority: P3)

**Goal**: remembered places are memory pages beside people and subjects.

**Independent Test**: spec.md User Story 8.

- [ ] T053 [US8] Write failing tests in `crates/features/memory/src/`: `memory/places/<slug>.md` is a place kind with header `name`, `also`, `summary`, `address`, `point`, `zone` (contracts/folder-times.md § Remembered places; a bad point or an unknown zone is refused); `memory/places/INDEX.md` lists them; saving follows the people-page rule; no page is written from a location alone (FR-035 to FR-039)
- [ ] T054 [US8] Implement T053 in `crates/features/memory/src/store.rs` and `actions.rs`, index places under the label `place` in the library (FR-040), and write the tool words by `specs/047-shorter-tool-list/contracts/tool-words.md`
- [ ] T055 [US8] Add the eval task `place-remembered` in `crates/sesh-cli/src/eval/`: the person saves "my office is …, I call it work", then asks how long to get to work; the agent finds the page and passes its address to directions (FR-038, research R8)

## Phase 11: Polish & Cross-Cutting Concerns

- [ ] T056 [P] Update `docs/architecture/solutions-architecture.md` (Security model and Users and agents: the `whereabouts` data, who reads it, where it may go, no history; times keep their zone) and the README's setup lines that named a zone
- [ ] T057 Run `make check`, `make stack-test STACK_TESTS=household_stack` and `STACK_TESTS=strict_stack`, and the quickstart's steps; fix every failure at its cause
- [ ] T058 Open the pull request, merge main into it when main moves, and keep going until every check is green on the latest commit

## Dependencies & Execution Order

- Phase 1, then Phase 2 (blocking): T003 → T004 → T005/T006 → T007 → T008 → T009 to T014 in parallel → T015.
- US1 (Phase 3) and US2 (Phase 4) need Phase 2; US1's T022 needs T008's `set_zone`. Together they are the MVP.
- US3 needs US2's owner zone (T024). US4 needs T008 (nothing reads the setting any more). US7 needs T008 and T024; T042 needs T027. US5 needs Phase 2 only. US6 needs T012. US8 needs Phase 2 only.
- Polish comes last.

### Parallel opportunities

- Phase 2: T009, T010, T011, T012 and T014 touch different modules.
- US1: T018, T020 and T021 beside T016/T017.
- US2: T026, T029, T030 and T032 beside T023 to T028.
- US7: T041, T043 and T044 once T040 is in.
- US5: all four tasks.

## Implementation Strategy

1. MVP: Phases 1 to 4 (every time exact, in each person's own zone).
2. Then US3 and US4 (schedules; the setting gone), then US7 (location), then US5, US6 and US8.
3. Each phase ends with its stories' tests green and `make check` green before the next starts.
