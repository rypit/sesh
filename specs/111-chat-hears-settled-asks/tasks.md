---

description: "Task list for spec 111"
---

# Tasks: A chat hears what came of its agent's earlier asks

**Input**: Design documents from `specs/111-chat-hears-settled-asks/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/chat-request.md, quickstart.md

**Tests**: test-first, as the constitution and FR-008 ask: the tests of
the chat are written before any other change and run on main as it is,
where the ones that need the fix fail.

**Organization**: the three stories share one small change, so the
tests and the block's one definition are foundational, and each story's
phase is what makes its test pass and what it must show.

## Format: `[ID] [P?] [Story] Description`

## Phase 1: Setup

- [x] T001 Start the tests' Postgres (`make test-db`) and run the relay's tests as they are (`cargo test --locked -p sesh-gateway --lib relay::tests`), to have main's result before any change

## Phase 2: Foundational (the failing tests first, then the block's one definition)

- [x] T002 The three tests of the chat in `crates/sesh-gateway/src/core/relay/tests.rs`, through the chat listener with the existing `relay`, `send` and `fake_runtime`, before any other change (plan D3; FR-008): `a_chat_tells_its_agent_what_came_of_an_ask_once_before_what_the_chat_app_sent` (two asks of the probe's, the first declined by its owner and the second approved and done; another account's chat refused first and taking nothing; the owner's next request holds the system message of `contracts/chat-request.md`, exact text with both lines oldest first, after the gateway's other blocks and before the chat app's first message; a second request holds none), `a_chat_tells_its_agent_of_an_unknown_change_and_a_session_given_back`, and `a_chat_with_nothing_to_tell_sends_what_it_sent_before` (the request equals the one `forwarded_body` makes from the identity, the time and the context). Run on main as it is: the first two fail for want of the block, the third passes
- [ ] T003 The block's tests, seen failing: `the_notices_block_is_a_heading_and_a_line_each_or_nothing` in `crates/sesh-gateway/src/core/effects.rs` (data-model.md "The notices' block": no block for an empty list; the heading, then `- ` and each notice's text in order), and in `crates/sesh-gateway/src/core/seams/runtime.rs` a test that a background run's request holds that exact text for two notices and no such message for none (`a_background_runs_request_carries_its_notices_under_the_gateways_heading`; the second half passes on main and pins today's bytes)
- [ ] T004 The block in `crates/sesh-gateway/src/core/effects.rs` (the heading as a constant, and the function from a list of notices to the block or none; plan D1, research R1), and `run_messages` in `crates/sesh-gateway/src/core/seams/runtime.rs` uses it in place of its own lines, until T003 passes (FR-003, FR-009: a background run's request byte for byte as before)

## Phase 3: User Story 1 - in a chat, the agent hears what came of what it asked for (P1)

**Goal**: a chat's request carries the notices' block.

**Independent Test**: `cargo test --locked -p sesh-gateway --lib relay::tests::a_chat_tells_its_agent_what_came_of_an_ask` passes; it failed in T002.

- [ ] T005 [US1] `chat` in `crates/sesh-gateway/src/core/relay/mod.rs` adds the block of `started.notices` to the gateway's blocks, after the identity, the time and the context (plan D2; FR-001, FR-002, FR-004, FR-007); the story's test passes, and gains the line that the chat's block is letter for letter the one `run_messages` makes for the same notices (FR-003, SC-002)

## Phase 4: User Story 2 - the rest of what sesh has to tell an agent reaches a chat too (P1)

**Goal**: a restart's unknown change and a session given back reach a chat.

**Independent Test**: `cargo test --locked -p sesh-gateway --lib relay::tests::a_chat_tells_its_agent_of_an_unknown_change` passes; it failed in T002.

- [ ] T006 [US2] The story's test in `crates/sesh-gateway/src/core/relay/tests.rs` passes with T005 and no other code, each line once and in `Kernel::notices`' order; if one is missing, the fix is in the relay's use of `started.notices`, never in when or how notices are taken (FR-009)

## Phase 5: User Story 3 - a chat with nothing to be told is exactly as it is today (P2)

**Goal**: no notice, no change.

**Independent Test**: `cargo test --locked -p sesh-gateway --lib relay::tests` passes whole, `a_chat_with_nothing_to_tell_sends_what_it_sent_before` among them, as it did in T002.

- [ ] T007 [US3] The story's test and every other test of `crates/sesh-gateway/src/core/relay/tests.rs` pass with no test that existed before changed (FR-005, SC-003, SC-005)

## Phase 6: Polish

- [ ] T008 The words (FR-010, plan D4): "What reaches the runtime" in the opening comment of `crates/sesh-gateway/src/core/relay/mod.rs` names the notices after the context; the comments on `Started::notices` in `crates/sesh-gateway/src/core/runs/mod.rs` and on `run_messages` in `crates/sesh-gateway/src/core/seams/runtime.rs` point at the one definition
- [ ] T009 `quickstart.md`'s commands run as written, then `make check`; its result goes in the pull request (SC-005)

## Dependencies

- T001 before everything. T002 before T003 to T005 (FR-008: the failing test first).
- T003 before T004. T004 before T005 (the relay calls the block).
- T005 before T006 and T007. T008 after T005. T009 last.
- User Story 1 is the fix; User Stories 2 and 3 add no code and are shown by their tests.

## Parallel execution

None worth it: nine small tasks, and the tests share one database, one
`cargo test` process at a time.

## Implementation strategy

User Story 1 is the whole change (T002 to T005). Stories 2 and 3 are
what it must also show and must not disturb.
