---

description: "Task list for each browser session having its own card, and ending"
---

# Tasks: Each browser session has its own card, and ends

**Input**: Design documents from `specs/126-browser-sessions/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md,
contracts/session-card.md, contracts/screen-seam.md, quickstart.md

**Tests**: test-first, as AGENTS.md and the constitution require: each
story's tests are written and seen failing before its code, with a
negative isolation test for each rule about whose a session is.

**Done**: every check green on the latest commit of the pull request,
also after a merge with main; a failing or flaky check gets its cause
found, not only a rerun.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: which user story the task serves (US1 to US3)

`core/` is `crates/sesh-gateway-core/src/`; `browser/` is
`crates/features/browser/src/`.

## Phase 1: Setup

- [ ] T001 Start the tests' Postgres (`make test-db`) and run `cargo test -p sesh-gateway-core sessions::` and `cargo test -p sesh-feature-browser` on the branch's base to know the starting point
- [ ] T002 Write ADR 0119 "A browser session is a record with an end" in `docs/decisions/0119-a-browser-session-is-a-record-with-an-end.md` (names specs/126; decisions R2 to R9 and R12 of research.md; the kept picture, site and address as new household data in the gateway's store: who may read them, that an agent never does, when they go; amends ADR 0014 d3 and ADR 0077 d2 (the live grant names its session), ADR 0043 d12 (the screen seam's three calls), ADR 0050 d6 (the small card may show an ended session's site as a checked host name); says ADR 0050 d3 and ADR 0111 d8 stand until spec 127; alternatives from research.md) and add it to `docs/decisions/README.md`; mark each amended ADR's status line

## Phase 2: Foundational (blocking)

**Purpose**: the session's record and its id in every place a live view names something, which every story needs.

- [ ] T003 Add `sessions` to `core/tables.rs` (data-model.md `sessions.id`, `sessions.owner`, `sessions.agent`, `sessions.feature`, `sessions.run`, `sessions.chat`, `sessions.state`, `sessions.why`, `sessions.persons`, `sessions.started_at`, `sessions.ended_at`, `sessions.site`, `sessions.address`, `sessions.picture`, their checks, indexes and `_zone` siblings): the DDL in step 1, `owner_tables`, its `Rights`, the module's list, and the table list of `core/declare.rs`'s test; add its row to `STATES` in `crates/sesh-cli/tests/principles.rs` (`state`: `live`, `ended`; `why`: `finished`, `stopped`, `unwatched`, `restarted`, `lost`; module `core/sessions/life.rs`)
- [ ] T004 Write failing tests in `core/sessions/tests.rs` for the record (research R2, R3): a run's first `drive` starts one `live` row for its owner, agent, feature, run and chat; a second call of the same run starts none; `opened()` names that row's id and the run's delivery key is that id, not the agent's; another run's first call (the first run ended) starts a second row; another owner's transaction reads neither row
- [ ] T005 Create `core/sessions/life.rs` (the one reader and writer of `sessions`: `start`, `get`, `live_of_run`, and the compare-and-set `end`) and rework `Live` in `core/sessions.rs` (`current`, `last`, `turn` and the `ended` broadcast of data-model.md § In memory, in place of `used`): `SessionHandle::wait` finds or starts the calling run's session under the page's turn, `SessionHandle::opened` returns `Effect::OpenSession(SessionRef(<session id>))`, until T004 passes; `session_free_for_test` and `an_agents_session_is_one_runs_at_a_time` follow the new shape
- [ ] T006 Write failing tests in `core/sessions/tests.rs` and `core/cards/tests.rs` for the grant (research R7): a session delivery is addressed with `about = "<feature>/<session id>"`; two runs' cards open two different sessions; a grant whose session row is another owner's, names no row, or whose agent is no longer its owner's, draws 404 "This live view has ended." and its socket says so and closes; the larger window's control grant carries the same `about`
- [ ] T007 Thread the delivery's key through `Kernel::card_address` (`core/cards/mod.rs`) into `live_link`, and make `live_of`, `live_open`, `live_card` and `live_socket` (`core/sessions.rs`) read the session by the grant's `about` under the grant's owner, until T006 passes; update `the_live_view_is_a_card_with_its_stream_opened_by_its_own_grant`
- [ ] T008 Add `Last` and the three calls with defaults to `Screen` in `core/sessions.rs` (contracts/screen-seam.md), give the fake screen of `core/sessions/tests.rs` a `last` (a fixed JPEG and place), a `close` and an `again` it records, and re-export `Last` in `core/declare.rs` beside `Screen`
- [ ] T009 Run `cargo test -p sesh-gateway-core` and `cargo test -p sesh-feature-browser`: green, with the browser's tests reading the session's id where they read the agent's (`browser/tests.rs`)

**Checkpoint**: each run's card names its own session; nothing ends yet.

## Phase 3: User Story 1 - Each card shows its own session, and an ended one shows where it ended (Priority: P1) 🎯 MVP

**Goal**: a session ends with its run; its card shows the kept picture, the site and when.

**Independent Test**: two turns on two sites in one chat; open the chat again: each card shows its own last picture and site, neither is live.

### Tests for User Story 1

- [ ] T010 [P] [US1] Write failing tests in `core/sessions/tests.rs` for the end (research R4 to R6): after a run ends, however it ended (finished, failed, cancelled), the tender's look (a period of at most 2 seconds, SC-002) ends its session as `finished` with the screen's `last` picture kept in the blob store, the place's host as `site`, the place as `address` (data-model.md `sessions.site`, `sessions.address`, `sessions.picture`), and a `live.end` audit row with no address or site in it; an ending is made once though two callers race; a picture over 1 MiB or not a JPEG is not kept; a place that isn't `http(s)` or whose host isn't a valid host name keeps no site and no address; a second run's `wait` ends the first run's session before it returns; `Kernel::recover` ends a `live` row as `restarted` with no picture; a stored call of an ended run starts no session; a run's end while the person is in control hands back first (the screen's `handed_back`) and the larger window's socket gets `ended`; nothing the agent is given at or after an end (a result, a notice) holds the site, the address or the picture (FR-004, FR-019)
- [ ] T011 [P] [US1] Write failing tests in `core/sessions/tests.rs` for the ended card and its socket (contracts/session-card.md): the card of an ended session draws the heading, the picture's frame, the line "Ended {time} on {site}" (and "Ended {time}" with no site, "Ended when sesh restarted", "Ended: the browser stopped"), no "Open", no "Stop", no address anywhere in its HTML; a socket opened on an ended session gets `name`, the kept picture as one binary message, `{"type":"ended"}` and a close; a socket open while its session ends gets the same without asking; a socket whose screen has no page ends the session as `lost`; `open` on an ended session is refused 404; SC-001 and SC-003 with three runs on three places: each card's picture and site are its own after each end and on a later draw; the agent's display name and a hostile place draw safely
- [ ] T012 [P] [US1] Write failing tests in `core/sessions/tests.rs` for whose it is and how long it is kept (FR-005, FR-011): another owner's grant, socket and `act` on a session are refused (SC-008); a chat's delete removes its sessions' rows and pictures and no other chat's; `prune_runs` removes a pruned run's session and picture; the 201st kept picture of an owner drops the oldest picture and keeps its row; a missing blob draws the card with no picture
- [ ] T013 [P] [US1] Write failing tests in `browser/tests.rs` for the browser's `last` (contracts/screen-seam.md): it takes a fresh screenshot from the fake Chromium with no viewer watching and gives the page's address; with no page open it gives none
- [ ] T014 [P] [US1] Write failing tests for the stream in `core/sessions/tests.rs` (beside `the_windows_draw_the_pointer_from_numbers_and_show_the_address_as_a_value`): `STREAM_JS` handles `ended` by asking for the card again and keeps its picture across a redraw, writes no "Live view ended" over an ended card, opens the larger window from the picture only while the card has an "Open" button, and still has one `ws.send(` and no `textContent`; the larger window's page says "This session has ended" on `ended`

### Implementation for User Story 1

- [ ] T015 [US1] Implement `Kernel::session_end` in `core/sessions.rs` with `life::end` (research R4): the page's turn, the compare-and-set, the hand-back, `screen.last`, the picture's bounds and its save through `Blobs::under("sessions")`, the row, the broadcast, the `live.end` note; call it from `SessionHandle::wait` when the page's live session is not the calling run's, and from the socket when `watch` gives none
- [ ] T016 [US1] Add the tender to `start_core_jobs` in `core/deferred.rs` (every 2 seconds; `Kernel::sessions_tend` in `core/sessions.rs` reads only `Live.current`) and end `live` rows as `restarted` in `Kernel::recover` (`core/kernel/mod.rs`, across owners), until T010 passes
- [ ] T017 [US1] Draw the card by the session's state in `core/sessions.rs` (`live_card`: the live card as today, the ended card of contracts/session-card.md with `Block::State`, `Slot::Time` and `Slot::Host`) and serve an ended session's socket (the kept picture, `ended`, close; the broadcast for sockets already open), until T011 passes
- [ ] T018 [US1] Change `core/cards/live_view.js` and `core/cards/live_control.html` as research R7 says, until T014 passes
- [ ] T019 [US1] Remove a chat's sessions and pictures in `core/chats/mod.rs` (`delete`) and a pruned run's in `Kernel::prune_runs` (`core/runs/mod.rs`) through `life::of_chat` and `life::of_runs`, and drop pictures past `PICTURES_MAX` when one is saved, until T012 passes
- [ ] T020 [US1] Implement `last` for the browser in `browser/lib.rs` with `Page::shot` in `browser/cdp.rs` (`Page.captureScreenshot`, JPEG, quality 60), and the fake Chromium's answer in `browser/tests.rs`, until T013 passes
- [ ] T021 [US1] Give the live view's fixtures the ended card's states (`over`, `over-stopped`, `over-bare`, each with a card of its own) in `core/sessions.rs` and the gallery's list and words in `crates/sesh-features/src/together/cards.rs` (`the_live_view_is_drawn_still_in_each_state_a_person_sees`)
- [ ] T022 [US1] Run `cargo test -p sesh-gateway-core sessions::`, `cargo test -p sesh-feature-browser` and `cargo test -p sesh-features`: green

**Checkpoint**: the fault the owner reported is gone; a card ends by itself.

## Phase 4: User Story 2 - The person can stop a session from its card (Priority: P2)

**Goal**: "Stop" ends a live session, closes its page and holds the agent off the browser for the rest of that run.

**Independent Test**: press "Stop" while a run uses the session: the card is ended by the person, the run's next call is refused, the screen was closed.

### Tests for User Story 2

- [ ] T023 [P] [US2] Write failing tests in `core/sessions/tests.rs` (contracts/session-card.md § Buttons): the live card has "Stop" beside "Open"; `stop` ends the session as `stopped` after `last` and then `close` on the screen, and the answer is the ended card with "You stopped it {time} on {site}"; with the audit log down nothing is stopped; the `live.stop` row is the person's and holds no address; a second `stop` changes nothing; `stop` from a control grant by `act` is refused, and `{"type":"stop"}` on the larger window's socket stops it; a stop while the person is in control hands back first (the screen's `handed_back` before `close`); the same run's next `drive` is refused 409 with "Your owner stopped this browser session; they can start it again from its card." and adds no delivery; a later run's `drive` starts a new session
- [ ] T024 [P] [US2] Write failing tests in `browser/tests.rs` for the browser's `close`: the page loads the blank page, what it could send is closed, and the browser still has its one page

### Implementation for User Story 2

- [ ] T025 [US2] Add "Stop" to the live card and `Kernel::live_stop` in `core/sessions.rs`, the `stop` verb in `act_on_card` (`core/cards/mod.rs`), the socket's `stop` message and the button in `core/cards/live_control.html`; refuse a run whose session was stopped in `SessionHandle::wait` through `life::stopped_in`, until T023 passes
- [ ] T026 [US2] Implement `close` for the browser in `browser/lib.rs` with `Page::blank` in `browser/cdp.rs`, until T024 passes

**Checkpoint**: a session can be stopped.

## Phase 5: User Story 3 - The person can start an ended session again (Priority: P2)

**Goal**: "Start again" makes an ended card live as the person's own session, on the page as it was left or on the kept address.

**Independent Test**: end a session on a known place; press "Start again": the card is live there; leave it unwatched: it ends.

### Tests for User Story 3

- [ ] T027 [P] [US3] Write failing tests in `core/sessions/tests.rs` (research R9): an ended card with an address has "Start again", one without has none, and `again` on it is refused 400; `again` with the page as the session left it calls no `again` on the screen and makes the row `live` with `persons` (data-model.md `sessions.persons`); after another run used the page, or after a stop, `again` calls the screen's `again` with the kept address; the answer replaces the card with a new grant for the same session, whose card is live with the line "Live: nobody is driving" and whose larger window can take over; a refusal from the screen is the card's message and the row stays `ended`; while a run's session is live and its run running, or the person is in control, `again` is refused 409 "Your agent's browser is in use right now." and the live session is untouched; the person's other session there is ended first; two `again` presses at once start one; the `live.again` rows (attempt and outcome) are the person's and hold no address; another owner's `again` is refused
- [ ] T028 [P] [US3] Write failing tests in `core/sessions/tests.rs` for how it ends (FR-015): unwatched for `session_unwatched` it ends as `unwatched` at the tender's next look, and not while a window is open; a run's `drive` on that page ends it and starts the run's own session with a new delivery; "Stop" ends it as `stopped`; while it is live the egress port's reached hosts are counted and not named (`Live::driven`); after the person started a stopped session again, the stopped run's `drive` is no longer refused
- [ ] T029 [P] [US3] Write failing tests in `browser/tests.rs` for the browser's `again`: an address `sites::typed` refuses is refused in the browser's words and nothing is navigated; a good one is navigated to though the page's guard holds another chat's sites; no sends are opened and no person's site is noted; a takeover's input after it still notes the site as the person's (FR-016)
- [ ] T030 [P] [US3] Write a failing test in `crates/sesh-core/src/lib.rs` for `[gateway.browser] unwatched_secs` (default 600, 60 to 86400 accepted, others refused by name)

### Implementation for User Story 3

- [ ] T031 [US3] Add "Start again" to the ended card and `Kernel::live_again` in `core/sessions.rs` with `life::again`, the `again` verb in `act_on_card` (`core/cards/mod.rs`, answering `Acted::Open`), the person's session in `Live.current`, the `idle` state in the socket's status and `core/cards/live_view.js`, until T027 passes
- [ ] T032 [US3] Count a session's windows in `live_socket`, end the person's unwatched session in `Kernel::sessions_tend`, and make `Live::driven` true for the person's session, until T028 passes
- [ ] T033 [US3] Implement `again` for the browser in `browser/lib.rs` with `Page::again` in `browser/cdp.rs`, until T029 passes
- [ ] T034 [US3] Add `unwatched_secs` to `BrowserSettings` and its bounds in `crates/sesh-core/src/lib.rs`, `Settings::session_unwatched` in `core/kernel/mod.rs` and its mapping in `crates/sesh-gateway/src/main.rs`, until T030 passes

**Checkpoint**: all three stories hold on the fakes.

## Phase 6: Polish and proof

- [ ] T035 [P] Prove the three screen calls against real Chromium in `crates/features/browser/tests/browser_chrome.rs` (a last picture with nobody watching is a JPEG of the page; after `close` the page is blank; `again` opens the kept address through the egress port and a private address is refused), run by `make stack-test STACK_TESTS=browser_chrome_stack`
- [ ] T036 [P] Add `crates/sesh-gateway-core/src/sessions.rs` and `crates/sesh-gateway-core/src/sessions/` to the paths of the `card-screenshots` job in `.github/workflows/ci.yml`, and to the check of that list if `crates/sesh-cli/tests/principles.rs` holds one
- [ ] T037 Draw the pictures again with `make screenshots` (`docs/screenshots/cards/browser/live*`, the new `over` states) and run `cargo test -p sesh-features every_card_fits_one_phone_screen` (SC-007)
- [ ] T038 [P] Update `specs/037-features-and-core/contracts/core.md` §7a (the session's record, the grant's `about`, `Screen::last`, `close`, `again`, the ended card and socket), `specs/037-features-and-core/vocabulary.md` (Session), the checks named in `specs/037-features-and-core/ledger/checks.md` for L-CRD-043 to L-CRD-046 where a test's name changed, and `.claude/skills/create-feature/SKILL.md` where it describes a session
- [ ] T039 [P] Update `docs/architecture/solutions-architecture.md` (the core's sessions; the browser driver: a session's end, what is kept and where, stop and start again) and `AGENTS.md` (the core's map: `core/sessions.rs` and `core/sessions/life.rs`; the browser's rule: the kept picture and address, the two buttons); the diagram is unchanged (no component and no flow between components is added)
- [ ] T040 [P] Run `node --test app/test/*.test.js` (`make app-test`): the chat app's page is unchanged and its tests stay green
- [ ] T041 Run `make check` and show its result; fix what it finds
- [ ] T042 Walk quickstart.md § 1, and § 3 where Docker is at hand; say in the pull request what § 2 (by hand, on the owner's install) still needs
- [ ] T043 Open the pull request (the repository's template; before and after; ADR 0119; that an install made before this change is made again; that several sessions at once are spec 127) and iterate until every check is green on its latest commit, also after a merge with main

## Dependencies

- Phase 2 blocks every story. T003 before T004 to T009; T005 before T007; T008 before any screen call.
- US1 (Phase 3) is the MVP and blocks US2 and US3: both end a session through T015's `session_end` and draw T017's ended card.
- US2 and US3 are independent of each other but for one test of T028 (a stopped session started again), which needs T025.
- T002 (ADR 0119) is written before the code it decides; T037 needs T021, T025 and T031 (the card's final look); T043 is last.

## Parallel examples

- Phase 3: T010, T011, T012, T014 are in one file and are written together by one hand; T013 (the browser's tests) can be written beside them.
- Phase 6: T035, T036, T038, T039 and T040 touch different files.

## Implementation strategy

MVP first: Phases 1 to 3 give the owner what he reported fixed (each
card its own session, ended ones still). "Stop" (Phase 4) and "Start
again" (Phase 5) then go on one at a time, each with its tests seen
failing first. Nothing merges before T043's checks are green; merging
is the owner's.
