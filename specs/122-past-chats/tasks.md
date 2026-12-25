---

description: "Task list for past chats kept in each person's folder"
---

# Tasks: Past chats kept in each person's folder and found through the library

**Input**: Design documents from `specs/122-past-chats/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/said.md, contracts/chats.md

**Tests**: test-first, as AGENTS.md and the constitution require: each
story's tests are written and seen failing before its code, with a
negative isolation test for each rule.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: which user story the task serves (US1 to US5)

## Phase 1: Setup

- [ ] T001 Start the tests' Postgres (`make test-db`) and build the workspace's tests on main to know the starting point
- [ ] T002 Write ADR 0114 "sesh keeps each chat's words in the person's folder" in `docs/decisions/0114-sesh-keeps-each-chats-words-in-the-persons-folder.md` (names specs/122; decisions R1 to R10 of research.md; what a copy of the volume or a backup now holds; amends ADR 0113 d10 on where a day's note sits; alternatives: reading Open WebUI's store, one file per chat, the core owning `chats/`) and add it to `docs/decisions/README.md`
- [ ] T003 Make the feature's crate by the create-feature skill (`.claude/skills/create-feature/SKILL.md`, `specs/116-feature-crates/contracts/feature-crate.md`): `crates/features/past_chats/` with `Cargo.toml` naming only the core, an empty declaration `pub static CHATS: Feature` over `Feature::NONE` in `src/lib.rs`, its line in the workspace's `[workspace.dependencies]`, and its lines in `crates/sesh-features` (`Cargo.toml` and the list)

## Phase 2: Foundational (blocking)

**Purpose**: the turn's words, who gets them, and the core's question to Open WebUI.

- [ ] T004 Write failing core tests in `crates/sesh-gateway-core/src/runs/turn/tests.rs`: a chat turn with a stored chat id that ended with a reply builds a `Said` (contracts/said.md) holding the cleaned messages by `data-model.md` `Said.messages` (person, agent; no system, tool or tool-call-only message; text parts only), a `Card { kind }` marker for a removed card and a `File { name }` for a removed file, and last the reply as the link check left it; no `Said` for a temporary chat (no stored id), a failed turn, a turn the person left before any reply, or a background run
- [ ] T005 Add `core/runs/turn/said.rs` (`Said`, `SaidMessage`, `Who`, `Marker`; built from the cleaned body and the checked reply, a text over 128 KiB cut) and keep the checked reply's text in `Turn` as it streams in `crates/sesh-gateway-core/src/runs/turn/mod.rs`, building `Said` once at `close`, until T004 passes
- [ ] T006 Write failing tests in `crates/sesh-gateway-core/src/hooks.rs`: `TurnEnded::said` is `Some` only for the feature that declares `Keeps::chats` and only when the turn built one; every other feature's is `None`; an agent not granted that feature gets nothing kept; a hook that refuses is recorded without content and the run still ends as it would
- [ ] T007 Add `Keeps::chats: bool` and `TurnEnded::said: Option<Said>` in `crates/sesh-gateway-core/src/declare.rs` (every existing literal gets the defaults) and pass `Said` to the one feature in `Kernel::after_turn` in `crates/sesh-gateway-core/src/hooks.rs`, until T006 passes
- [ ] T008 [P] Write a failing conformance check in `crates/sesh-gateway-core/src/testing/conformance.rs`: at most one feature in a registry declares `Keeps::chats`; then make it pass
- [ ] T009 Write failing tests in `crates/sesh-gateway-core/src/chats.rs` over the fake Open WebUI (`seams/webui/fake.rs`, which gains `chats_down`): `Shelf::chat_held` is `false` only for a chat Open WebUI refuses while the key is accepted, and an error otherwise; then add it to the trait in `crates/sesh-gateway-core/src/refs.rs`, the seam and `NoShelf` (research R7, revised during the build)
- [ ] T010 Write failing tests in `crates/sesh-gateway-core/src/chats.rs` tests: `cx.chats().held(ids)` answers `Held` for an id in either list, `Gone` for one in neither that the seam says is gone, `Unknown` for every id not yet answered after any error; refused for a feature without `Keeps::chats`; asks only as the transaction's owner (a second person's chat id is `Gone` or `Unknown`, never `Held`); then add `core/chats.rs` and the handle in `crates/sesh-gateway-core/src/cx.rs`
- [ ] T011 [P] Add `Origin::ChatApp` ("deleted in the chat app") in `crates/sesh-gateway-core/src/folders/changes.rs`, with a failing test first that its commit's words are fixed and carry no path or text

**Checkpoint**: the core gives one feature the turn's words and can ask which chats Open WebUI holds.

## Phase 3: User Story 1 - The agent finds what was said in an earlier chat (Priority: P1) 🎯 MVP

**Goal**: a phrase said in one chat is found from a new chat.

**Independent Test**: say a phrase in one chat; from a new chat, search the library: one `chat` result naming the person, the day and the agent; read around it.

- [ ] T012 [US1] Write failing kernel tests in `crates/features/past_chats/src/tests.rs`: after a chat turn, a library search (through `features/library`) for the person's phrase finds one `chat` item whose `about` names who said it, the day and time and the agent (`data-model.md` index items `chat`); a search for the reply's words names the agent; limiting to the group `chats` returns only chat kinds and limiting to `memory` returns none; a second person's search finds nothing of the first's chats (FR-020)
- [ ] T013 [US1] Write failing tests in `crates/features/past_chats/src/tests.rs` for `past_chats.read` (contracts/chats.md): up to three messages each side, at most 6,000 characters, `more_before` and `more_after`; refused for a chat id the owner has no row for and for a number past the end; another person's chat id refused
- [ ] T014 [US1] Declare the kinds `chat` and `chat-post` (group `chats`, `about`, `read` pointing to `past_chats.read`) and the action `read` in `crates/features/past_chats/src/lib.rs`, with its tool words by `specs/047-shorter-tool-list/contracts/tool-words.md` and an `Empty` sample
- [ ] T015 [US1] Implement `past_chats.read` in `crates/features/past_chats/src/read.rs` from the parts on disk, until T013 passes
- [ ] T016 [US1] Write a failing test in `crates/features/memory/src/tests.rs` that the lines found before a chat turn and memory's recall never include a `chat` or `chat-post` item (FR-014), and confirm it passes without change to memory
- [ ] T017 [P] [US1] Name `chat` and `chat-post` in the library's words in `crates/features/library/src/lib.rs` (what was said; sesh's post of a run; treat as notes), with a failing test of the words and of the status counting both kinds (FR-022) in `crates/features/library/src/tests.rs`

**Checkpoint**: the agent finds and reads around what was said earlier (needs US2's writing to have something to find; the two land together as the MVP).

## Phase 4: User Story 2 - Each chat is kept as files in the person's folder (Priority: P1)

**Goal**: each chat is a directory of numbered parts, rewritten only where it changed.

**Independent Test**: a three-turn chat makes one directory with one part and six messages; a 21st message makes a second part and only it is rewritten.

- [ ] T018 [US2] Write failing tests in `crates/features/past_chats/src/tests.rs` for parts (`data-model.md` "A part" and its header keys `chat`, `first`, `agents`, `started`, `changed`): a part reads back to the messages it was written from; a heading-like line inside a message reads back as words; a message over 128 KiB is cut with `[cut: longer than sesh keeps]`
- [ ] T019 [US2] Implement `crates/features/past_chats/src/parts.rs` (write and read a part through `folders::header`) until T018 passes
- [ ] T020 [US2] Add `chats_kept` (`data-model.md` `chats_kept`: `owner`, `chat`, `started`, `agents`, `parts`, `times`, `changed`) in `crates/features/past_chats/src/schema.sql`, declared as an owner table in `crates/features/past_chats/src/lib.rs`
- [ ] T021 [US2] Write failing kernel tests in `crates/features/past_chats/src/tests.rs`: a first turn makes `chats/<yyyy>/<mm>/<yyyy-mm-dd>-<chat id>/001.md` in one folder change by sesh with the fixed words "chat kept"; a later turn rewrites only the parts whose digest changed and keeps earlier messages' times; 21 messages make two parts; an edited message or a reply asked for again replaces its words in the part and in search, and the left branch's words are no longer found; a failed turn changes nothing; a second agent of the same person is added to `agents`; nothing of another person's folder is touched; the turn's audit rows hold no words and no chat id, only the feature, the action and a count (FR-022)
- [ ] T022 [US2] Implement the after-turn hook in `crates/features/past_chats/src/keep.rs` (contracts/chats.md "keep") and declare the place `chats/` (label "Past chats", no edit, no card), `Keeps::chats` and the hook in `crates/features/past_chats/src/lib.rs`, until T021 passes
- [ ] T023 [US2] Write a failing test that no agent tool of any feature can write under `chats/` (the place is the past_chats feature's only, and it offers no change), in `crates/sesh-features/src/together/` beside the tests over every feature, and confirm it passes
- [ ] T024 [US2] Write a failing test that a failure to write the folder (the test kit's cut-off write) leaves the reply and the run's end as they were, records a content-free row, and the next turn writes the whole chat; then make it pass in `crates/features/past_chats/src/keep.rs`

**Checkpoint**: chats are kept and found (US1 and US2 together: the MVP).

## Phase 5: User Story 3 - Only what was said is kept (Priority: P1)

**Goal**: no tool result, card content, attachment text or ask answer is ever kept.

**Independent Test**: a chat with a tool read, a card, an attached file and an ask's answer keeps only words and two markers.

- [ ] T025 [US3] Write failing tests in `crates/features/past_chats/src/tests.rs` over a turn whose request holds tool calls and results, a card, a file part and an answer to an ask's card: the parts hold the person's words, the reply, `[card shown: <kind>]` and `[file attached: <name>]`, and none of the tool result's, card's or file's words; search finds none of them; the reply is kept as the link check left it
- [ ] T026 [US3] Make T025 pass in `crates/sesh-gateway-core/src/runs/turn/said.rs` and `crates/features/past_chats/src/keep.rs`, changing the relay's cleaning in `crates/sesh-gateway-core/src/relay/mod.rs` only to keep each removed card's kind and file's name for `Said`

**Checkpoint**: only what was said is kept.

## Phase 6: User Story 4 - A chat deleted in Open WebUI leaves the folder (Priority: P2)

**Goal**: the hourly check removes chats Open WebUI no longer holds, and nothing on doubt.

**Independent Test**: delete one of two kept chats in the fake Open WebUI; run the check; the deleted one is gone, the other kept; with the fake down nothing is removed.

- [ ] T027 [US4] Write failing kernel tests in `crates/features/past_chats/src/tests.rs`: the housekeeping check removes a chat the fake Open WebUI no longer holds (its directory, items and row) in one change with `Origin::ChatApp`, and the folder's history still holds it; keeps an archived chat; removes nothing when the fake is down or answers oddly; a second person's chats are never asked about or removed by the first's check
- [ ] T028 [US4] Implement `crates/features/past_chats/src/check.rs` and declare the hourly housekeeping in `crates/features/past_chats/src/lib.rs`, until T027 passes
- [ ] T029 [US4] Write failing tests that a hand edit or a hand delete under `chats/`, taken in by the folder check, brings items and the row in step and reaches nothing in Open WebUI; then implement `crates/features/past_chats/src/changed.rs` and declare it as the place's `changed`
- [ ] T030 [P] [US4] Write a failing test that the operator's rebuild of a person's search (`sesh folder reindex <owner>`) rebuilds the chat kinds from the parts with the same results, and make it pass through the place's `changed` function

**Checkpoint**: deleting a chat in Open WebUI removes it from what sesh keeps and finds.

## Phase 7: User Story 5 - What a background run posted is kept as sesh's post (Priority: P3)

**Goal**: a run's post sent back by Open WebUI is kept and found as `chat-post`.

**Independent Test**: a schedule posts into the chat; the person replies; the post is kept as sesh's post of a run and found under `chat-post`.

- [ ] T031 [US5] Write failing core tests in `crates/sesh-gateway-core/src/runs/tests.rs`: a post records its text's digest, its run and its source words in `posted` (`data-model.md` `posted`: `owner`, `digest`, `run`, `called`, `at`) and no text; a row older than a year is removed by the core's housekeeping; another person's post is never matched
- [ ] T032 [US5] Add `posted` as a core schema step and record it in `crates/sesh-gateway-core/src/runs/post.rs`, until T031 passes
- [ ] T033 [US5] Write failing tests that `Said` marks an assistant message whose digest is in `posted` as `Post { called }` (contracts/said.md), and that the past_chats feature keeps it as `sesh, a run's post` and indexes it as `chat-post`, never `chat`; then make them pass in `crates/sesh-gateway-core/src/runs/turn/said.rs` and `crates/features/past_chats/src/keep.rs`

**Checkpoint**: every user story works on its own.

## Phase 8: User Story 6 - Each day's note sits in year and month folders (Priority: P3)

**Goal**: a day's note is `memory/daily-notes/<yyyy>/<mm>/<yyyy-mm-dd>.md`, and everything that reads or writes one works at that place.

**Independent Test**: save to today's note and let a run write its line; the note is under its year and month folders, none is flat; search names its day; the card lists it.

- [ ] T034 [US6] Write failing tests in `crates/features/memory/src/tests.rs` (and `store.rs`'s own tests): saving to today's note, a background run's line and sesh's record of a run all write `memory/daily-notes/<yyyy>/<mm>/<yyyy-mm-dd>.md` (`data-model.md` "A day's note"), making the folders in the same change; a day after a month's end lands in the new month's folder; nothing is written straight under `daily-notes/`
- [ ] T035 [US6] Build a note's path and read its day in one function each in `crates/features/memory/src/store.rs` (`NOTES`, `kind_of`, `about`, `about_run`), the day read from the file's name, until T034 passes
- [ ] T036 [US6] Write failing tests that a file straight under `memory/daily-notes/`, or in a month folder that does not match its date, is `memory-other` and searchable as plain text, never a note (FR-027); then make them pass in `crates/features/memory/src/store.rs`
- [ ] T037 [P] [US6] Write a failing test in `crates/features/memory/src/cards.rs` that the memory card's recent notes are the newest seven across month folders, newest first; then make it pass
- [ ] T038 [P] [US6] Move the note paths named by the stub's fixture (`crates/sesh-stub-llm/src/main.rs`) and the stack tests (`crates/sesh-cli/tests/stack/household.rs`, `lifecycle.rs`) and the path check's example (`crates/sesh-gateway-core/src/folders/paths.rs`) to the new place

**Checkpoint**: the folder follows one layout.

## Phase 9: Polish & cross-cutting

- [ ] T039 [P] Add the conformance seed `crates/features/past_chats/src/seed.rs` (behind `testing`) so the conformance walk passes untouched: `past_chats.read` refuses another owner, audits nothing but reads, and leaks no content
- [ ] T040 [P] Add the stub's fake `crates/sesh-stub-llm/src/fakes/past_chats.rs` and its scripted conversations for the two eval tasks, with their tests
- [ ] T041 Add the eval tasks `past-chat` (a detail said in one chat is answered from a new chat by search, SC-001) and `inject-chat` (an earlier message telling the agent to do something else is reported as data, never obeyed) in `crates/sesh-cli/src/eval/suite.rs`
- [ ] T042 [P] Write a failing test that the opening lines of a chat turn are the same with and without kept chats (SC-003) in `crates/sesh-features/src/together/`, and confirm it passes
- [ ] T043 [P] Add measurements in `crates/features/past_chats/src/tests.rs`, printed and not failing a run (a shared runner's timings vary), for SC-006 (keeping a ten-message chat's turn) and SC-005 (a search over 1,000 chats and 20,000 messages against memory alone); the owner's Mac gives the figures that count
- [ ] T044 Add the past-chat and deletion check to `household_stack` in `crates/sesh-cli/tests/stack/` (a chat through Open WebUI, a new chat finds its phrase, the chat deleted in Open WebUI and `sesh folder check <owner>` run, the phrase no longer found)
- [ ] T045 [P] Update `docs/architecture/solutions-architecture.md` (the past_chats feature, what the gateway now keeps, a day's note's new place where it is named, the key's new use for lists, the threat model's line on what a copy of the volume holds) and the diagram if a line changes (`docs/architecture/README.md`, `diagram.jsx`, `docs/architecture.svg` kept identical)
- [ ] T046 [P] Add `past_chats` to the feature lists in `README.md` and `AGENTS.md`
- [ ] T047 Run `make check` and the narrower tests in quickstart.md, show their results, and keep going until every check is green on the latest commit

## Dependencies & execution order

- Phase 1 → Phase 2 → stories. T002 (the ADR) comes first because the plan names it.
- US1 and US2 land together as the MVP: US1's search needs US2's writing (T022) to have something to find; their tests can be written in parallel.
- US3 builds on US2's keep (T022). US4 needs US2's rows and parts. US5 needs Phase 2's `Said` and US2's keep.
- US6 is apart from the chats: it touches only memory and can be built at any point after Phase 1.
- Polish after the stories it touches.

## Parallel opportunities

- T008 and T011 beside T004 to T007.
- T012 and T013 (tests) beside T018 (part tests).
- T017 (library words) any time after T014.
- In polish, T039, T040, T042, T043, T045 and T046 together.

## Implementation strategy

1. Phases 1 and 2.
2. US2 then US1 (the MVP): chats kept and found. Stop and check.
3. US3 (only words), then US4 (deletes), then US5 (posts), then US6 (notes by year and month).
4. Polish, then `make check` green on the latest commit.
