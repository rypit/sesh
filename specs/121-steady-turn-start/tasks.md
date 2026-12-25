---

description: "Task list for a chat turn that starts the same way each time"
---

# Tasks: A chat turn that starts the same way each time, so the model's server can reuse what it already read

**Input**: Design documents from `specs/121-steady-turn-start/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/turn.md

**Tests**: test-first, as AGENTS.md and the constitution require: each
story's tests are written and seen failing before its code.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: which user story the task serves (US1 to US4)

## Phase 1: Setup

- [x] T001 Start the tests' Postgres (`make test-db`), run `cd runtime && npm ci && npm test` and `cargo test -p sesh-feature-memory` on the branch as it is, to know the starting point

## Phase 2: Foundational (blocking)

**Purpose**: the notices' heading in one place, which US4 and the stub's reading need.

- [x] T002 Write a failing check in `crates/sesh-cli/tests/principles.rs` beside the context heading's: `runtime/src/context.js` holds `NOTICES_HEADER` equal to `sesh_core::NOTICES_HEADER`, and the stub's notices heading starts it
- [x] T003 Add `pub const NOTICES_HEADER: &str = "Notices from the gateway:";` to `crates/sesh-core/src/lib.rs` beside `CONTEXT_HEADER`, and make `crates/sesh-gateway-core/src/effects.rs` `notices_block` use it in place of its own `NOTICES` (data-model.md Notices)
- [x] T004 Export `NOTICES_HEADER` from `runtime/src/context.js` with a comment naming `sesh_core::NOTICES_HEADER`, so T002 passes

**Checkpoint**: the notices are found by one heading in the gateway, the runtime and the stub.

## Phase 3: User Story 1 - A long chat answers as quickly on its hundredth message as on its thirtieth (Priority: P1) 🎯 MVP

**Goal**: a long chat's history is cut at a point that holds still for many turns.

**Independent Test**: a conversation past its share and the same with one more exchange send the same first kept message, except on the turn where the cut moves; over a simulated chat, at least 9 turns in 10 keep the request before the last exchange.

### Tests for User Story 1

- [x] T005 [P] [US1] Write failing tests in `runtime/test/budget.test.js` for `steadyCut` (contracts/turn.md "The cut"; data-model.md Cut point): a chat that fits is sent whole; past its room the kept part fits the room and the most messages; one more exchange keeps the same first message until the kept part would no longer fit; then the cut moves once and the kept part is at most half the share plus the newest exchange; a cut history starts at a `user` message; the latest is always kept, alone when it is larger than the room; the same arguments give the same result
- [x] T006 [P] [US1] Write a failing test in `runtime/test/budget.test.js` (SC-001, SC-005): a simulated chat grown to 200 messages of varied sizes, planned turn by turn with a fixed limit, instructions and tools; on at least 9 turns in 10, the planned messages of turn n+1 start with those of turn n except its latest message; the kept history never exceeds its share
- [x] T007 [P] [US1] Write a failing test in `runtime/test/chat.test.js`: with no limit known, a chat past 40 messages or 24,000 characters is cut by `steadyCut` (step 20 messages, 12,000 characters), the same first message on the next turn unless it no longer fits

### Implementation for User Story 1

- [x] T008 [US1] Add `steadyCut(messages, { room, step, max, size })` to `runtime/src/budget.js` (contracts/turn.md "The cut"; data-model.md Step, Room, Cut point), keeping `newest` only if another caller still needs it, else removing it
- [x] T009 [US1] Make `plan` in `runtime/src/budget.js` reckon `share = ⌊left/2⌋` and `step = ⌊share/2⌋` from the instructions, the tools and the reply's reserve alone, and cut with `steadyCut` (data-model.md Share, Step); T005 and T006 pass for the cut
- [x] T010 [US1] Make `budget` in `runtime/src/chat.js` cut with `steadyCut` by characters and count (contracts/turn.md "The no-limit path"); T007 passes

**Checkpoint**: a long chat's first kept message holds still; the context and notices still sit where they did.

## Phase 4: User Story 2 - The agent no longer gets search results it didn't ask for in front of each message (Priority: P1)

**Goal**: memory's before-a-turn text is the long-term file and the lists only.

**Independent Test**: a chat turn's context holds no "Found for this message" part; `memory.recall` finds the same lines as before.

### Tests for User Story 2

- [x] T011 [P] [US2] Change the tests in `crates/features/memory/src/tests.rs` that expect "Found for this message" so they fail until it is gone: a chat turn whose message matches memory lines gets the long-term file and the lists and none of the lines; `memory.recall` with the same words still finds them; a background run's text is as before
- [x] T012 [P] [US2] Write a failing test in `crates/features/memory/src/tests.rs` (FR-011): memory's feature words say that nothing is recalled before a turn and that the agent uses `memory.recall` when a message may touch on what it knows of the person

### Implementation for User Story 2

- [x] T013 [US2] Remove the found lines from `before_turn` in `crates/features/memory/src/actions.rs`, with what only they used (the `trivial` check and `RECALLED` if nothing else needs them), and update its doc comment (data-model.md Context)
- [x] T014 [US2] Add to memory's `about` in `crates/features/memory/src/lib.rs` one sentence by `specs/047-shorter-tool-list/contracts/tool-words.md`: nothing is recalled for the agent before a turn; it recalls when a message may touch on what it knows of the person
- [x] T015 [US2] Update `specs/119-folder-first/contracts/memory.md`'s "Before a turn" only where tests or docs read it as current, else leave it as history; update the stub's scripted turns in `crates/sesh-stub-llm/src/` that read found lines from the context, if any (`rg "Found for this message"`)

**Checkpoint**: the context changes only when memory or the chat's files do.

## Phase 5: User Story 3 - What stays of the context is read once and kept (Priority: P2)

**Goal**: the context opens the first kept message, under its untrusted heading, never in the system text.

**Independent Test**: two turns with no change to memory send the context in the same place with the same words; everything before the latest message is the same.

### Tests for User Story 3

- [x] T016 [P] [US3] Write failing tests in `runtime/test/chat.test.js` (contracts/turn.md "The request"; FR-008): the context opens the first kept message and not the latest; a history that starts with an assistant message gets the context as a user message of its own before it; a one-message chat reads time, context, the person's words; the context is never in the instructions
- [x] T017 [P] [US3] Write a failing test in `runtime/test/budget.test.js` (contracts/turn.md "The plan"): `plan` takes the context apart from the latest message, fits it to a quarter of the window or less, counts it in the room and in the tool results' room, and places it at the start of the kept history; a longer context moves no cut point (research R3)

### Implementation for User Story 3

- [x] T018 [US3] Split `withNotes` in `runtime/src/chat.js` into placing the context at the start of the kept history and the opening at the latest message; make `parts` and `toPrompt` take `{ context, opening }` (contracts/turn.md "The request")
- [x] T019 [US3] Make `plan` in `runtime/src/budget.js` take `context` and `opening` and place them after the cut (contracts/turn.md "The plan"); T016 and T017 pass
- [x] T020 [US3] Make `context()` in `runtime/src/agent.js` return `{ rest, context, opening }` and `onRequest` pass them to `plan` and `toPrompt`

**Checkpoint**: what stays the same is read once; only the time and the newest messages are new.

## Phase 6: User Story 4 - News for the agent doesn't make the server read everything again (Priority: P2)

**Goal**: the notices leave the system text and open the latest message after the time.

**Independent Test**: a turn with notices and the turn after send the same instructions as a turn without; the notices are in the latest message, once.

### Tests for User Story 4

- [x] T021 [P] [US4] Write failing tests in `runtime/test/context.test.js` (SC-002; FR-006, FR-007): `splitContext` takes the first system message starting with `NOTICES_HEADER` out and drops any other; the instructions of a turn with notices equal a turn's without; the latest message reads time, notices, the person's words; a background run's request (one user message, the stored request) gets the same instructions and the same opening (FR-010)
- [x] T022 [P] [US4] Write a failing test in `crates/sesh-stub-llm/src/main.rs` tests: a latest message that opens with the time line and a notices block still yields the person's `[task:…]` tag, and a tag inside a notice is never read

### Implementation for User Story 4

- [x] T023 [US4] Take the notices out in `splitContext` in `runtime/src/context.js` and add them to the opening in `runtime/src/agent.js`; T021 passes (data-model.md Latest message's opening)
- [x] T024 [US4] Make `tag` in `crates/sesh-stub-llm/src/main.rs` skip a notices paragraph after the time line; T022 passes
- [x] T030 [US4] Make the eval harness place the notices as the runtime does, in `crates/sesh-cli/src/eval/run_loop.rs`: `Handed::more` leaves the notices out of the system text and `chat_prompt` opens the person's turn with the time, the notices, the context, then the words (contracts/turn.md "The request", one-message chat), with its test `a_handed_chat_is_read_into_the_prompt_a_chats_model_gets` changed first
- [x] T025 [US4] Write ADR 0116 in `docs/decisions/0116-what-changes-each-turn-comes-after-what-stays.md` (Feature: specs/121-steady-turn-start; amends ADR 0109 decision 2 and specs/071's place of the context; research R4, R5, R8), and add it to `docs/decisions/README.md`

**Checkpoint**: nothing that changes from turn to turn is in the system text.

## Phase 7: Polish & Cross-Cutting Concerns

- [x] T026 [P] Update the runtime paragraph of `docs/architecture/solutions-architecture.md` (memory's long-term file and lists, no recall before a turn; the context at the start of the kept history; the time and notices with the latest message; the stepped cut), and the comments at the head of `runtime/src/context.js`, `chat.js`, `budget.js` and `crates/sesh-gateway-core/src/runs/turn/request.rs` that say where each block goes
- [x] T027 [P] Check `README.md` and `AGENTS.md` for words that say memory searches before each turn, and correct them
- [ ] T028 Run `cd runtime && npm test`, `cargo test -p sesh-feature-memory -p sesh-gateway-core -p sesh-core -p sesh-stub-llm`, `cargo test -p sesh-features`, `cargo test -p sesh-cli --test principles --test specs`, then `make check`, and show the results (quickstart.md)
- [ ] T029 Keep every CI check green on the pull request's latest commit, also after a merge with main; find the cause of any failing or flaky check

## Dependencies & Execution Order

- Phase 1, then Phase 2 (T002 → T003 → T004).
- US1 (Phase 3) and US2 (Phase 4) are independent of each other and of Phase 2.
- US3 (Phase 5) builds on US1's `plan` (T009) and changes the same files.
- US4 (Phase 6) needs Phase 2 and US3's `context()` (T020).
- Polish after every story.

## Parallel Opportunities

- T005, T006, T007 (runtime tests) beside T011, T012 (memory tests).
- T016, T017 beside T021, T022 once Phase 2 is done.
- T026, T027 together.

## Implementation Strategy

1. Phase 1 and 2.
2. US1 (the cut): the largest share of the speed; a checkpoint where a long chat already holds still.
3. US2 (found lines gone): the owner's choice of Dec 25; independent.
4. US3 and US4 (places): the context and the notices move; ADR 0116.
5. Polish, every check, the pull request on the owner's word.
