---

description: "Task list for where the person is, to the postcode, on request"
---

# Tasks: Where the person is, to the postcode, on request

**Input**: Design documents from `specs/126-full-whereabouts/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md,
contracts/app-api.md, contracts/now-line.md, contracts/places-tools.md,
contracts/folder-places.md, quickstart.md

**Tests**: test-first, as AGENTS.md and the constitution require: each
story's tests are written and seen failing before its code, with a
negative isolation test for each rule about a person's location and a
folder path's owner.

**Done**: every check green on the latest commit of the pull request,
also after a merge with main; a failing or flaky check gets its cause
found, not only a rerun.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: which user story the task serves (US1 to US3)

## Phase 1: Setup

- [ ] T001 Start the tests' Postgres (`make test-db`) and run `make check` on the branch to know the starting point
- [ ] T002 Write ADR 0119 "The agent may read where the person is, to the postcode" in `docs/decisions/0119-the-agent-may-read-where-the-person-is-to-the-postcode.md` (names specs/126; amends ADR 0118 decision 6: the `Now:` line names town, state and country, and `places.current_location` gives the place to the postcode and the point to two decimals, in any run; nothing finer and no altitude, heading or speed is kept; records the accepted risk of a steered agent sending what it fetched and what still holds, research R10; records the folder rule that a path's owner is the feature whose place is its longest prefix, amending ADR 0113, research R6; alternatives from research.md) and add it to `docs/decisions/README.md`; mark ADR 0118's and ADR 0113's status lines amended

## Phase 2: Foundational (blocking)

**Purpose**: the place to the postcode, kept by the core, which all three stories read.

- [ ] T003 Write failing tests in `crates/sesh-gateway-core/src/seams/geocode.rs`: `reverse_request` asks `zoom=18`; `place_of` reads data-model.md `Place.town` (by `town_of`), `Place.county`, `Place.state`, `Place.postcode`, `Place.country` and `Place.country_code` (upper case), each trimmed and cut to 200 characters, a missing level `None`; an answer naming `house_number`, `road`, `neighbourhood` and `suburb` gives a `Place` holding none of them (research R1, spec FR-002)
- [ ] T004 Implement T003 in `crates/sesh-gateway-core/src/seams/geocode.rs`, keeping `town_of` and every caller's tests green
- [ ] T005 Rewrite `whereabouts` in `crates/sesh-gateway-core/src/tables.rs`: data-model.md `whereabouts.lat`, `whereabouts.lon`, `whereabouts.accuracy_m`, `whereabouts.taken` and `whereabouts.location_on` as they are; add data-model.md `whereabouts.place`, `whereabouts.place_lat`, `whereabouts.place_lon` and `whereabouts.location_refused`; remove `town`, `town_lat`, `town_lon`; built as if fresh (ADR 0043 d30)
- [ ] T006 Write failing tests in `crates/sesh-gateway-core/src/whereabouts.rs`: `set_place` keeps data-model.md `whereabouts.place` with only `Place`'s keys; a fix more than 1 km (`PLACE_KM`) from data-model.md `whereabouts.place_lat`/`whereabouts.place_lon` needs a lookup and one nearer doesn't; `refused` sets data-model.md `whereabouts.location_refused` and empties the point, accuracy, taken and place, and the next fix kept clears the mark; `clear` and off (data-model.md `whereabouts.location_on`) empty the same; `read_where` gives data-model.md `Where` (kept with its place, off, refused, none); negative: another owner's transaction reads none of it
- [ ] T007 Implement T006 in `crates/sesh-gateway-core/src/whereabouts.rs` (`Place`, `Where`, `set_place` in place of `set_town`, `refused`, `PLACE_KM` in place of `TOWN_KM`, the point's checks through `sane` unchanged for data-model.md `whereabouts.lat`, `whereabouts.lon`, `whereabouts.accuracy_m`) and `Kernel::name_town` renamed `name_place` (one lookup through `seams::geocode` and `place_of`); `Location::said` keeps saying only the town and age (its existing test stays green)
- [ ] T008 Run `cargo test -p sesh-gateway-core` and `cargo test -p sesh-cli --test principles` (the location readers and writers check): all green

**Checkpoint**: the core keeps the place to the postcode; nothing yet shows it.

## Phase 3: User Story 1 - The agent can find where the person is, to the postcode (Priority: P1) 🎯 MVP

**Goal**: `places.current_location` gives the agent the place to the postcode and a rounded point; the page reports a refusal.

**Independent Test**: with a fix kept at a known address, the tool returns town to country, the point to two decimals and its age, and no street; off, refused and none each say so; another owner gets nothing.

### Tests for User Story 1

- [ ] T009 [P] [US1] Write failing tests in `app/test/whereabouts.test.js`: a code 1 error posts `/api/whereabouts/refused` once; the fix's body is still `{lat, lon, accuracy}` only (contracts/app-api.md)
- [ ] T010 [P] [US1] Write failing tests in `crates/sesh-gateway-core/src/relay/` for contracts/app-api.md: `POST /api/whereabouts/refused` needs a sign-in (`403 signin`) and sets the mark; `GET /api/whereabouts` adds `place` and `state: refused`; negative: no body or path names an owner
- [ ] T011 [P] [US1] Write failing tests in `crates/features/places/src/tests.rs` for contracts/places-tools.md `places.current_location`: the kept shape; the point rounded to two decimals (data-model.md Rounded point `latitude`, `longitude`), never more digits; no house number, street or neighbourhood whatever the fake map service named; `stale` and its note past 24 hours (`STALE_SECS`), in a chat run and in a schedule's run; `approximate` past `ROUGH_M`; `place` null with its note; `{"location": "off" | "refused" | "none"}` with their sentences; any argument refused; the result reaches the agent under the core's untrusted label and a town that reads as an instruction comes back as data (FR-008); negative: another owner's location is never returned, and the result is never in the audit log
- [ ] T012 [P] [US1] Write a failing test in `crates/sesh-gateway-core/src/cx.rs`: `cx.whereabouts_state()` returns data-model.md `Where` for a feature that declares `Reaches::location` and nothing for one that doesn't

### Implementation for User Story 1

- [ ] T013 [US1] Implement the refusal report in `app/js/whereabouts.js` until T009 passes
- [ ] T014 [US1] Implement `POST /api/whereabouts/refused` and `GET`'s additions in `crates/sesh-gateway-core/src/relay/whereabouts.rs` and the route in `relay/mod.rs` until T010 passes, through a new audited `Kernel::location_refused` (step name only, never a field), and add `.location_refused(` to the location writers' list in `crates/sesh-cli/tests/principles.rs` (specs/124 FR-033, FR-034)
- [ ] T015 [US1] Implement `cx.whereabouts_state()` in `crates/sesh-gateway-core/src/cx.rs` until T012 passes
- [ ] T016 [US1] Add `places.current_location` to `crates/features/places/src/lib.rs` with its result in a new `crates/features/places/src/here.rs` (contracts/places-tools.md; words by `specs/047-shorter-tool-list/contracts/tool-words.md`; the feature's `about` names it) until T011 passes
- [ ] T017 [P] [US1] Show the place and the refused state in Account, `app/js/account.js`, with a test in `app/test/` (spec 124 FR-032)
- [ ] T018 [P] [US1] Make the fake map service `crates/sesh-stub-llm/src/fakes/places.rs` answer `/reverse` at `zoom=18` with a house number, road and neighbourhood as well as every level of data-model.md `Place` (so the dropping is tested end to end), teach the stub's scripted conversations in `crates/sesh-stub-llm/src/main.rs` to call `places_current_location`, and add the eval task `current-location` in `crates/sesh-cli/src/eval/`: with a fix kept, "what's my zip code?" is answered with the postcode, town and state and no street after one `places_current_location` call and no question back (SC-001)
- [ ] T019 [US1] Run `cargo test -p sesh-feature-places`, `-p sesh-gateway-core`, `-p sesh-features` (the conformance walk over the new action) and `node --test app/test/*.test.js`: all green

**Checkpoint**: the agent can fetch the location to the postcode; the `Now:` line is unchanged.

## Phase 4: User Story 2 - The town is never ambiguous (Priority: P1)

**Goal**: the `Now:` line names town, state and country.

**Independent Test**: a fix in Fairlawn, Ohio makes the line read `in Fairlawn, Ohio, US`; each row of contracts/now-line.md holds.

- [ ] T020 [P] [US2] Write failing tests in `crates/sesh-core/src/identity.rs` for every row of contracts/now-line.md (data-model.md `Here.town`, `Here.state`, `Here.country`, `Here.age`): all three; no state; state equal to town; only a country; none; age past an hour; each level through the plain-text rule; never a postcode or point
- [ ] T021 [US2] Implement `Here` in place of `Town` in `crates/sesh-core/src/identity.rs` until T020 passes
- [ ] T022 [US2] Make `whereabouts::for_now_line` return `Here` from `whereabouts.place` and `runs/turn/mod.rs` pass it, with a test in `crates/sesh-gateway-core/src/runs/turn/` that the line a turn sends names the three levels and no postcode or point
- [ ] T023 [P] [US2] Keep the stub's and the eval's reading of the line green (`crates/sesh-stub-llm/src/`, `crates/sesh-cli/src/eval/`; `inject-town` still passes with a hostile state or country name)
- [ ] T024 [US2] Run `cargo test -p sesh-core`, `-p sesh-gateway-core`, `-p sesh-stub-llm`: all green

**Checkpoint**: Stories 1 and 2 together are the MVP.

## Phase 5: User Story 3 - The places feature keeps the person's places (Priority: P2)

**Goal**: places owns `memory/places/`, saves and changes its pages on the person's yes, and keeps `INDEX.md`.

**Independent Test**: save a place from the current location and add a detail; both were asked with the lines that differ, each made the page and `INDEX.md` change in one commit, the page holds nothing finer than the postcode and a rounded point, and neither says when the person was there; memory can no longer write the section.

### Tests for User Story 3

- [ ] T025 [P] [US3] Write failing tests in `crates/sesh-gateway-core/src/folders/tests.rs` for contracts/folder-places.md § Who owns a path: with places at `memory/places/` and memory at `memory/`, `owner_of` gives places for `memory/places/x.md` and memory for `memory/people/x.md`; negative: memory's `cx.folder()` refuses to read, list, write, move or remove `memory/places/x.md`
- [ ] T026 [P] [US3] Write the failing check `a_folder_path_has_one_owner` in `crates/sesh-cli/tests/principles.rs` and a registry test in `crates/sesh-features/src/together/`: no two features declare the same place, no feature declares one inside its own, and every registered place's paths have exactly one owner by longest prefix
- [ ] T027 [P] [US3] Write failing tests in `crates/features/places/src/tests.rs` for contracts/places-tools.md `places.remember` and contracts/folder-places.md § The section: a new place from `here` takes the kept levels as its address, the point to two decimals and the person's zone (data-model.md Remembered place page `address`, `point`, `zone`); from `address`/`point`/`zone` as given; a `detail` adds a line; each asks with the lines that differ and the index line; yes writes the page and `INDEX.md` in one folder change; `here` with another place field, `here` with no location, and a name already used are refused; it is refused in a background run; no page or index line names a time the person was there (spec 124 FR-039); the page is found by search as kind `place`; `before_turn` gives `INDEX.md` within 1,000 characters; a page changed outside `places.remember` (the folder card's Save, or by hand outside sesh) makes `changed` rewrite `INDEX.md` and the page's search item (FR-011)
- [ ] T028 [P] [US3] Write failing tests in `crates/features/memory/src/tests.rs`: `memory.remember` takes no `place`, `address`, `point` or `zone`; memory's lists before a turn name no places; memory has no `place` search kind

### Implementation for User Story 3

- [ ] T029 [US3] Implement the longest-prefix owner in `crates/sesh-gateway-core/src/folders/mod.rs` (`place_of`, `owner_of`) until T025 and T026 pass
- [ ] T030 [US3] Implement places' section (data-model.md Remembered place page, data-model.md Places index) in a new `crates/features/places/src/pages.rs` and its declaration in `crates/features/places/src/lib.rs` (folder `Place` at `memory/places/` labelled "Places" with an edit action and its card, the `place` search kind, `changed` rebuilding search items and `INDEX.md`, the `before_turn` hook, `places.remember` through `asked!` and `cards::folder::differ`/`file_blocks`) until T027 passes; the card's fixtures in the declaration
- [ ] T031 [US3] Remove places from memory in `crates/features/memory/src/` (`store.rs` `PLACES` and `FileKind::Place`, `actions.rs` `remember`'s place fields and the places list, `lib.rs` docs and the `place` kind) until T028 passes, keeping the rest of memory's tests green
- [ ] T032 [P] [US3] Update the eval task `place-remembered` in `crates/sesh-cli/src/eval/` to save with `places.remember`, and the stub's scripted conversations in `crates/sesh-stub-llm/src/main.rs` that saved a place with `memory_remember` to use `places_remember`
- [ ] T033 [US3] Run `make screenshots` for places' new card and check the pictures (the owner commits them); run `cargo test -p sesh-feature-places`, `-p sesh-feature-memory`, `-p sesh-features`, `-p sesh-gateway-core` and `-p sesh-cli --test principles`: all green

**Checkpoint**: places owns its section; memory keeps the rest.

## Phase 6: Polish & Cross-Cutting Concerns

- [ ] T034 [P] Update `docs/architecture/solutions-architecture.md` (Security model: the agent may read the location to the postcode on request, the risk ADR 0119 accepts; the folder's longest-prefix owner rule) and AGENTS.md's lines on `core/whereabouts.rs` and memory's `places/` (now places')
- [ ] T035 Add to `crates/sesh-cli/tests/stack/household.rs`: post a fix with a known point to `/api/whereabouts` as a signed-in person, have the agent call `places_current_location`, then check the gateway's log, `sesh audit` and every file in the person's folder hold neither the point's coordinates (to four decimals) nor its postcode (SC-005)
- [ ] T036 Run `make check`, `make stack-test STACK_TESTS=household_stack`, and the quickstart's steps; fix every failure at its cause
- [ ] T037 Open the pull request, merge main into it when main moves, and keep going until every check is green on the latest commit

## Dependencies & Execution Order

- Phase 1, then Phase 2 (blocking): T003 → T004; T005 → T006 → T007 (T007 needs T004) → T008.
- US1 (Phase 3) and US2 (Phase 4) need Phase 2 only; together they are the MVP. US3 (Phase 5) needs Phase 2 and T015 (`here` reads `cx.whereabouts_state()`).
- Within each story, its tests are written and seen failing first.
- Polish comes last; T035 needs US1.

### Parallel opportunities

- US1: T009, T010, T011 and T012 (different modules); then T017 and T018 beside T016.
- US2: T020 and T023.
- US3: T025, T026, T027 and T028; then T032 beside T030/T031.
- US1 and US2 can run side by side after Phase 2.

## Implementation Strategy

1. MVP: Phases 1 to 4 (the place to the postcode on request, the town never ambiguous).
2. Then US3 (places owns its section).
3. Each phase ends with its stories' tests green and `make check` green before the next starts.
