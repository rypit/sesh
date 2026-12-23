---

description: "Task list for one turn module"
---

# Tasks: One turn module for a chat, a background run and the eval

**Input**: Design documents from `specs/114-one-turn-module/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: asked for by the spec (FR-016, FR-017) and by the
constitution's workflow: each test task comes before the code it
tests and is seen failing first.

**Organization**: by user story. The stories are faces of one change,
so they share a foundation (the seam, the request, the turn itself);
the three P1 stories are ordered by what builds on what: the chat and
the background run through the turn (US2), one link check (US3), then
the eval (US1).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: the user story the task belongs to
- Paths are from the repository's root; `core/` is
  `crates/sesh-gateway/src/core/`, `eval/` is
  `crates/sesh-cli/src/eval/`

## Phase 1: Setup

**Purpose**: a green start, and the decision written down

- [x] T001 Start the tests' Postgres (`make test-db`) and run `cargo test -p sesh-gateway --lib relay`, `--lib runs`, `--lib seams::runtime`, `--lib commands`, `--lib links` and `cargo test -p sesh-cli --test principles --test specs` on the branch as it is; note the counts in the pull request's notes, and the lines of `core/relay/mod.rs` and `core/runs/scheduler.rs` before their tests (SC-007)
- [x] T002 Write ADR 0109 in `docs/decisions/0109-one-turn.md` (Status Proposed; Feature `specs/114-one-turn-module`; amends ADR 0043 d6 and d7, ADR 0086, ADR 0089 d12): the turn module, the one seam method, one link check, the after-steps and the reply's audit for every turn, one ending, the test stack's chat as a turn, and the choices left for the owner; add its line to `docs/decisions/README.md`

---

## Phase 2: Foundational (blocking)

**Purpose**: the seam's one method, the one request, and the turn
itself, each test first. No caller moves yet: the old paths stay until
their story.

- [x] T003 Move the event splitter (`Events`, `boundary`, `EVENT_MAX`, `STREAM_MAX`) from `core/relay/mod.rs` to `core/seams/runtime/events.rs` and `core/relay/reply.rs` to `core/seams/runtime/reply.rs`, with `core/seams/runtime.rs` becoming `core/seams/runtime/mod.rs`; move their tests with them (`events_are_split_whole_whatever_the_chunking`, `an_event_or_a_stream_too_long_is_over_and_nothing_more_is_taken`, `events_are_split_in_linear_time` from `core/relay/tests.rs`; `reply.rs`'s own); `Events` takes its total bound as an argument; the relay imports them from the seam until T019; update the component map's client module path in `crates/sesh-cli/tests/principles.rs`
- [x] T004 Tests first, in `core/seams/runtime/mod.rs`, against a runtime faked at HTTP, per contracts/runtime-seam.md: `Runtime::turn` for a background request (the runtime's own key, `x-sesh-run`, `x-sesh-tools`, the body of contracts/request.md) and for a chat's (the passed headers, the cleaned body's bytes); a streamed reply as `Chunk`, `Dropped`, `Comment`, `Done` events; a whole reply as one chunk with the finish and `streamed` false; a refusal as `Failed::Refused` with the reduced message; no key and no connection as `Failed::Unreachable`; an endless event and a reply over its total as `Cut::TooLong`. They fail: no `turn`
- [x] T005 Implement `Runtime::turn`, `Heard`, `Event`, `Cut`, `Failed` in `core/seams/runtime/mod.rs` (T004 passes); `Runtime::run` and `Runtimes::chat` stay for now
- [x] T006 Tests first, in `core/runs/turn/request.rs`, per contracts/request.md: a background request's body is message for message what `run_messages` writes today (identity, time, context, words, notices, the request with the record after it; `Carry on.` for none); a chat's is byte for byte what `forwarded_body` writes from the same blocks; with nothing to tell there is no notices message; the notices' block is `effects::notices_block`'s text. They fail: no `RunRequest::body`
- [x] T007 Move `RunRequest` to `core/runs/turn/request.rs` with its `chat` field and `body()` (data-model.md, `RunRequest`), re-exported from `core/runs/scheduler.rs` where tests import it; `run_messages` calls `body()` until T016 (T006 passes)
- [x] T008 `core/testing/fakes.rs`: `FakeRuntime` answers `Runtime::turn` from its scripts (`then`, `reply` unchanged for their users; new `hears` for a script of events); `Reply { text }` and `RuntimeFailed` become the test kit's script types, re-exported under `cfg(test)` from `core/runs/scheduler.rs` so the features' tests compile untouched
- [ ] T009 Tests first, in `core/runs/turn/tests.rs`, with the fake runtime and the probe feature, per contracts/turn.md: `begin` takes the notices once and makes the opening lines (a chat's with the person's message to the before-turn hook; a background run's with its words and tools); `Gone` for a removed agent takes nothing; `next` yields the pieces in order with `Turned` after the held text and before `Done`; a reply that ends without its marker yields the held text and `Turned` and no `Done`; nothing after the marker is read; `text` keeps the answer only and makes no page for an address in the model's thinking; dropped kinds and a cut are audited once with the run, the run's feature or `chat`, and action `reply`; the after-steps run once when the reply ends, when the ask is refused, when the runtime is unreachable and when the caller closes early; a chat's `end` is failed, waiting or finished from its record; a chat's `Turn` dropped ends its run failed. They fail: no `Turns`
- [ ] T010 Implement `core/runs/turn/mod.rs` (`Turns`, `Asked`, `Turn`, `Piece`) and `core/runs/turn/linked.rs` (the relay's `Linked` on chunk objects, with a piece that carries its finish checked as the end, research R4), ending a chat through today's `Kernel::end_chat` until T028 (T009 passes)

**Checkpoint**: the turn exists and is tested alone; nothing uses it.

---

## Phase 3: User Story 2 - A chat and a background run cannot drift apart again (Priority: P1) 🎯 MVP

**Goal**: both go through the turn; what each agent is told first is
made in one place.

**Independent Test**: the turn's test of the same waiting news for a
chat's and a background run's turn; the relay's and the scheduler's
tests pass with what the runtime gets unchanged.

### Tests for User Story 2

- [ ] T011 [US2] In `core/runs/turn/tests.rs`: for the same agent and waiting news (a declined ask, a change a restart left unknown, a session given back), a chat's and a background run's request open with the same gateway lines in the same order, each told once, to whichever came first, and nothing of another owner's agent (spec US2 scenarios 1 to 3; specs/111's three relay tests' assertions, moved here from `core/relay/tests.rs`)
- [ ] T012 [US2] In `core/runs/tests.rs`: a background run whose runtime is unreachable still has its after-steps run once and ends failed with `Why::Runtime`; one past its limit and one that made way have them run once (asserted through the probe's after-turn hook); these pass today and must after
- [ ] T013 [US2] In `core/relay/tests.rs`: a chat whose runtime refuses, and one whose runtime is unreachable, has its after-steps run (the probe's hook saw the run) before it ends failed. Fails today for a chat

### Implementation for User Story 2

- [ ] T014 [US2] `core/runs/mod.rs`: `Kernel::start_chat` no longer takes the notices; `Started` loses `notices`; its users (`core/commands.rs`, `core/testing/`) follow
- [ ] T015 [US2] `core/relay/mod.rs`: `chat` cleans the chat app's request (`cleaned`: tool fields, attachments, answers), begins a chat's turn, asks, and passes pieces on from a task that owns the `Turn` (research R7): `Said` as a `data:` event, `Quiet` as it is, `Turned` then the cards' refresh, `Done` then the files event, the ending last; a refusal answers the runtime's status and reduced message, no connection 502; a whole reply is built from the pieces; `EndGuard`, `audit_dropped`, the blocks and the relay's own reading of the runtime's reply go; `Relay` holds a `Turns` (T013 passes)
- [ ] T016 [US2] `core/runs/scheduler.rs`: `go` begins a background run's turn, reads `text` under the limit and the make-way signal, closes, decides the end from the record and finishes; it no longer builds the identity, time, context or notices, asks the seam, or runs the hooks; `Scheduler::new` keeps its arguments and makes its `Turns`; `core/seams/runtime/mod.rs` loses `Runtime::run`, `Runtimes::chat` and `run_messages` (`core/commands.rs`'s `test_run` hands `body()`'s messages in its place); `core/runs/handed.rs` implements `Runtime::turn` for an attached agent's background runs (T012 still passes)
- [ ] T017 [US2] `src/main.rs`, `core/ports.rs`: one runtime (`Handed` over `Runtimes` on a test stack) for the relay's and the scheduler's `Turns`
- [ ] T018 [US2] Run `cargo test -p sesh-gateway --lib relay`, `--lib runs`, `--lib seams::runtime`, `--lib features::job`, `--lib features::schedule`, `--lib features::files`: every test that passed in T001 passes with what it expects of the runtime's request and the person's reply unchanged; a test changed only names the new way (list each in the pull request)

**Checkpoint**: a chat and a background run are one turn. MVP.

---

## Phase 4: User Story 3 - A reply's links are checked one way (Priority: P1)

**Goal**: every reply is checked by the turn's streaming check.

**Independent Test**: one reply three ways reads alike.

### Tests for User Story 3

- [ ] T019 [US3] In `core/runs/turn/tests.rs`: a reply naming an address the run read (with a tracker), one the person wrote and one neither, taken streamed in pieces split mid address, whole as one chunk, and by `text`: the three texts are the same and are what `links::check` gives; the same for a whole reply longer than `HOLD_MAX` ending in a read address (research R4); more than eight choices say nothing past the eighth (the relay's `a_reply_is_checked_for_a_few_choices_and_any_more_say_nothing`, moved)
- [ ] T020 [US3] In `core/runs/tests.rs`: a background run's posted result has an unread address replaced by its page and a read one kept (exists today as the scheduler's link test; must pass unchanged)

### Implementation for User Story 3

- [ ] T021 [US3] Delete `core/relay/links.rs` and `Kernel::checked_reply` (`core/links/pages.rs`); the relay's and the scheduler's last uses went in T015 and T016; `links::note_person` is the turn's (T019, T020 pass; the relay's `a_link_opens_only_if_sesh_saw_its_address_and_any_other_leads_to_its_page` passes unchanged, streamed and whole)

**Checkpoint**: one check.

---

## Phase 5: User Story 1 - The eval goes the way a real chat goes (Priority: P1)

**Goal**: the test stack's chat is a turn; the harness uses what it is
handed.

**Independent Test**: on a test stack's admin routes, with news
waiting, the handed messages hold the notices where a real chat has
them; the reply comes back checked.

### Tests for User Story 1

- [ ] T022 [US1] In `core/commands.rs`'s tests, per contracts/test-chat.md: `/admin/test/chat` answers `{run, messages, tools}` with the gateway's lines in order and the message last, audited as the operator's with the run; its system messages are letter for letter those a chat's turn for the same agent, message and news is sent through the relay's way in (`Turns::begin` with `Asked::Chat`; SC-003); with a declined ask waiting the notices' message is there, and not on the next chat; `/admin/test/chat/end` with a reply naming an unread address answers `end`, `shown` and the reply with that address replaced; the after-steps ran; an empty reply ends finished; a wrong run is 410; a household's gateway has neither route; the chat's run is the agent's one in progress between the two calls. They fail: the old shapes
- [ ] T023 [P] [US1] In `eval/mod.rs`'s and `eval/run_loop.rs`'s tests: a handed chat is read into the system prompt's opening, the time, the context, further system messages and the person's message; the prompt a chat's model gets says the eval's fixed time in place of the handed line and holds the handed notices; `end_chat` sends the reply. They fail: `start_chat` reads `context` only

### Implementation for User Story 1

- [ ] T024 [US1] `core/runs/handed.rs`: `expect(run)`, `take_run(run)`; a chat's turn it expects waits for the harness as a background run of an attached agent does; anything else passes on
- [ ] T025 [US1] `core/commands.rs`: `test_chat` and `test_chat_end` as contracts/test-chat.md, with the chats in progress kept on `Hand` (which gains a `Turns`); the module's opening comment says what the routes now answer (T022 passes)
- [ ] T026 [US1] `eval/run_loop.rs`, `eval/mod.rs`, `eval/long.rs`, `eval/bench.rs`: `start_chat` returns the handed turn (the reader moved from `long.rs`); the task's chat, the long task's chat, the bench's chat and the setup chats use it; `identity_prompt` goes; `end_chat` takes the reply; `bench`'s `pre_chars` reads the handed context (T023 passes); `crates/sesh-cli/src/up/compose.rs`'s words on the test routes follow

**Checkpoint**: the eval walks the turn.

---

## Phase 6: User Story 4 - Every ending forgets what the run read (Priority: P2)

**Goal**: one place ends a run and forgets its reads.

**Independent Test**: one test an ending.

### Tests for User Story 4

- [ ] T027 [US4] In `core/runs/ending.rs`'s tests (or `core/runs/tests.rs` where a scheduler is needed): for each ending (finished, waiting, failed, limit, made way, `Kernel::cancel_run`, `Cx::cancel_runs` through the probe, cut off by `recover_runs`) a run notes an address as read, ends that way, and the address no longer counts as read for it. The cancelled, the source's cancelled and the cut-off ones fail today

### Implementation for User Story 4

- [ ] T028 [US4] `core/runs/ending.rs`: `end`, `cut_off`, `cancel_of` (contracts/turn.md, the ending), each forgetting the reads of the runs it moved; `core/runs/mod.rs`'s `end`, `end_chat`, `cancel_run`, `recover_runs`, the scheduler's `finish` and both `reads.forget` calls, `core/runs/handle.rs`'s `cancel_runs` and the turn's `end` and guard go through it (T027 passes)

**Checkpoint**: every ending forgets.

---

## Phase 7: User Story 5 - The person sees what they see today (Priority: P2)

**Goal**: proof that nothing a person or a runtime gets has changed.

**Independent Test**: the behaviour tests around the turn, unchanged in
what they expect.

- [ ] T029 [US5] In `core/relay/tests.rs`: `a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far`, `a_failed_runtime_ends_the_run_and_only_its_message_passes`, `a_chat_waits_for_the_agents_background_run`, `a_chat_asks_its_agents_background_run_to_make_way`, `an_answer_sent_in_the_owners_chat_decides_its_ask_and_never_reaches_the_agent`, `only_the_owner_may_chat_and_a_refused_chat_reaches_nothing` and the whole-reply half of the link test pass with their expectations of the reply's bytes, order (text, the after-steps' cards, the end marker, the files) and the run's end untouched; add: a person who leaves mid reply leaves no run in progress (spec US5 scenario 4)
- [ ] T030 [US5] In `core/runs/tests.rs`, `features/job/tests.rs`, `features/schedule/tests.rs`, `features/files/tests.rs`: every test passes with no change to what it expects (the features' test files are not edited)

**Checkpoint**: nothing a person would notice.

---

## Phase 8: User Story 6 - A turn is tested as a turn (Priority: P3)

**Goal**: tests where the code is, and a check that it stays in one
place.

**Independent Test**: the structure check fails on a planted second
place.

### Tests for User Story 6

- [ ] T031 [US6] In `crates/sesh-cli/tests/principles.rs`: `a_turn_is_put_together_in_one_place`, over the gateway's and the CLI's sources with a planted violation for each rule of plan D11 (the identity block's callers, the before- and after-turn hooks, the notices, a runtime's `turn`, a run's row ended, reads forgotten, the reduction, the link check named outside the turn). It fails until the last of T015 to T028 is in

### Implementation for User Story 6

- [ ] T032 [US6] `core/relay/tests.rs`: remove the tests that only covered the relay's own turn, each covered where the code now is: `the_request_loses_tools_files_and_cards_and_gets_the_gateways_blocks_first` keeps its cleaning half (`cleaned`) and loses the blocks half to T006; `a_reply_with_an_event_that_never_ends_is_cut_and_its_run_failed` to T004 (the cut) and T009 (audited, failed); `a_reply_is_checked_for_a_few_choices_and_any_more_say_nothing` to T019; `a_chat_tells_its_agent_what_came_of_an_ask_once_before_what_the_chat_app_sent`, `a_chat_tells_its_agent_of_an_unknown_change_and_a_session_given_back`, `a_chat_with_nothing_to_tell_sends_what_it_sent_before` to T011 and T006; `core/seams/runtime/mod.rs`'s `a_background_run_asks_with_the_runtimes_own_key_and_keeps_the_plain_reply`, `a_background_runs_request_carries_its_notices_under_the_gateways_heading` and `the_tools_header_goes_with_a_named_list` to T004 and T006
- [ ] T033 [US6] `BLOCK_CALLERS` and the client module path in `crates/sesh-cli/tests/principles.rs` follow the move (T031 and the existing checks pass)

**Checkpoint**: all stories done.

---

## Phase 9: Polish & Cross-Cutting

- [ ] T034 [P] `AGENTS.md`: the core's paragraph (the turn, the ending, what the relay and the scheduler keep) and the hard rule on a reply's links; the module comments of `core/relay/mod.rs`, `core/runs/scheduler.rs`, `core/runs/mod.rs`, `core/runs/handed.rs`, `core/seams/runtime/mod.rs` say what each now does (FR-018)
- [ ] T035 [P] `docs/architecture/solutions-architecture.md`: where it says what the relay or the scheduler does in a turn, say the turn; the diagram only if it shows these parts (`diagram.jsx` and `docs/architecture.svg` stay identical)
- [ ] T036 `make check`; fix what it finds; quote its result
- [ ] T037 Walk quickstart.md's steps 1 to 5 and note each result; count the lines of `core/relay/mod.rs` and `core/runs/scheduler.rs` before their tests against T001 (SC-007)
- [ ] T038 Open the pull request into main with "Choices for the owner" (the spec's Clarifications) and what behaviour differs; wait for CI (`ci-ok`: every stack group, `eval_stack` and `eval_failing_stack` among them); fix in one push what a group finds

---

## Dependencies & Execution Order

### Phase Dependencies

- Setup, then Foundational: T003 before T004 and T005; T006 before
  T007; T008 after T005 and T007; T009 before T010; T010 after T005,
  T007, T008.
- US2 needs the foundation. T014 before T015 and T016; T017 after
  both.
- US3 needs US2 (T021 deletes what T015 and T016 stopped using).
- US1 needs US2 (the test stack's chat begins a turn and `Handed`
  answers `turn`).
- US4 needs US2 and the turn's `end`; it can follow US3 or US1.
- US5 is proof, after US2 to US4.
- US6: T031 can be written early and goes green last; T032 after the
  tests it names exist.
- Polish last.

### Parallel Opportunities

One session works the list in order. T023 (the CLI's tests) is beside
T022 (the gateway's); T034 and T035 are different documents.

## Parallel Example: User Story 1

```bash
# The gateway's route tests and the harness's tests are different crates:
Task: "T022 test stack chat routes in crates/sesh-gateway/src/core/commands.rs"
Task: "T023 handed chat in crates/sesh-cli/src/eval/"
```

## Implementation Strategy

### MVP First

Foundation, then User Story 2: a chat and a background run through
the turn, with every existing behaviour test passing. That alone
removes two of the three hand-built ways.

### Incremental Delivery

US3 removes the second link check; US1 moves the eval; US4 closes the
endings; US5 and US6 prove and pin it. Each ends with its tests
passing and a commit; one pull request holds them all (the owner asked
for similar changes together).

## Notes

- Every test task is seen failing before its code, except those that
  say they pass today and must after (T012, T020, T029, T030).
- The features' test files are read, not edited: the fake runtime
  keeps `then`, `reply`, `seen` and the request's fields.
- Commit after each phase.
