---

description: "Task list for the runs group"
---

# Tasks: The runs group: one place decides which runs an agent is in, and its jobs run side by side

**Input**: Design documents from `specs/117-runs-group/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: asked for by the spec (FR-013, FR-025 to FR-027) and by the
constitution's workflow: each test task comes before the code it tests
and is seen failing first.

**Organization**: by user story. The stories are faces of one change
to how runs start, so they share a foundation (the wake-up at commit,
the setting, the places), and they are ordered by what builds on what:
a chat comes first (US2, P1), then the one pass (US5, P3, because a
pass that claims a run before it spawns it is what lets several runs
of an agent be recovered one by one), then several runs at once (US1,
P1), the gate (US3, P2) and the waits (US4, P2).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: the user story the task belongs to
- Paths are from the repository's root; `core/` is
  `crates/sesh-gateway/src/core/`, `features/` is
  `crates/sesh-gateway/src/features/`

## Phase 1: Setup

**Purpose**: a green start, and the decision written down

- [x] T001 Start the tests' Postgres (`make test-db`) and run `cargo test --locked -p sesh-gateway --lib core::runs`, `--lib core::relay`, `--lib core::agents`, `--lib core::channel`, `--lib core::sessions`, `--lib core::commands`, `--lib features::schedule`, `--lib features::job`, `cargo test --locked -p sesh-core` and `cargo test --locked -p sesh-cli --test principles --test specs` on the branch as it is; note the counts, and the number of `.tick()` calls (SC-005), in the pull request's notes
- [x] T002 Write ADR 0111 in `docs/decisions/0111-an-agents-place-in-a-run-is-decided-in-one-place.md` (Status Proposed; Feature `specs/117-runs-group`; amends ADR 0100 d1 and d2, and ADR 0089 where it says the gate is built at three places): the places, giving way as a state, the wake-up at commit, several background runs with the limit and one run for each piece of work, a call that names no run, the session's holder, one gate call, one pass, and the choices left for the owner (plan.md D1 to D14; research.md); add its row to `docs/decisions/README.md`, and mark ADR 0100 "amended by 0111" in its row there and in its own status line

---

## Phase 2: Foundational (blocking)

**Purpose**: the wake-up a transaction carries, the setting, and the
places themselves, each test first. No caller moves yet.

- [x] T003 Tests first, in `core/data.rs`'s tests (data-model.md, "The transaction's wake-ups"): a `Notify` given to `Rows::wake` is fired when the transaction commits and not before; none is fired when the transaction is rolled back or dropped; two registered are both fired. They fail: no `Rows::wake`
- [x] T004 Implement `Rows::wake` and the firing in `Tx::commit` in `core/data.rs` (T003 passes)
- [x] T005 [P] Tests first, then the setting, in `crates/sesh-core/src/lib.rs` (contracts/settings.md; data-model.md, Settings, `runs_at_once`): `ScheduleSettings::runs_at_once` defaults to 3, parses from `[gateway.schedules]`, and `GatewaySettings::validate` refuses 0 and 9 with "gateway.schedules.runs_at_once must be 1-8"; then `Settings::runs_at_once` in `core/kernel/mod.rs` (default 3) and its line in `crates/sesh-gateway/src/main.rs`'s `kernel_settings`
- [x] T006 Tests first, in `core/runs/slot.rs` (`#[cfg(test)] mod tests`, the tests' Postgres, the probe feature), per contracts/slot.md: `chat` with no wait starts on an idle agent, and beside another chat's run as before (the test stack's and the test kit's own chats), and is refused `409` with `runs::BUSY` while a background run is in progress, and then nothing was asked to give way; `chat` with a wait starts when the run in its way ends, woken (the look interval far longer than the test's limit), behind another chat without a limit and behind a background run that never ends only until its wait, then `409`; while a chat waits `gives_way` resolves, also for a run that asks after the chat began to wait, and stops resolving once the chat started or was dropped; a background start (`start`, `start_queued`) is given a place on an idle agent, and is refused while a chat waits, while a chat is in progress, at the limit (3, and 1), and for a `(feature, source)` already in progress, and counts neither another agent's runs nor a `queued` one; with more background runs in progress than the limit (the limit lowered) none is given and none is stopped; `free` says how many places are left; another owner's agent with the same runs is untouched; `chats_quiet` resolves at once with no chat and otherwise when the last chat's run ends, woken; a run ended with no wake-up (its row changed behind the places' back) is found at the next look, with the look interval set short (the missed wake-up of spec.md's edge cases); a removed agent and a removed owner are refused `403` in today's words. They fail: no `Places`
- [x] T007 Implement `core/runs/slot.rs` (`Places`, `Work`, `LOOK_AGAIN`), held by the kernel (`kernel.places`); `core/runs/ending.rs`'s `end`, `cancel_of` and `cut_off` register the wake-ups through `Places::ended` on their rows (their callers hand them the kernel's places beside its reads); `Kernel::start_chat` becomes `Places::chat` with no wait and `Kernel::chat` the one with a wait; `lock_agent`, `busy` and `busy_background` stay for the scheduler until T010 (T006 passes; `core::runs` stays green)

**Checkpoint**: the places exist and are tested alone; a chat's start
goes through them; nothing else does yet.

---

## Phase 3: User Story 2 - A chat comes first, from one place that decides (Priority: P1) 🎯 MVP

**Goal**: the chat listener, the test stack's chat and the scheduler
all ask the places; a chat is woken, and no map in memory says who is
running.

**Independent Test**: with background runs of an agent held open by the
fake runtime, start a chat with a wait: each ends made way, the chat's
run starts, a pass meanwhile starts nothing for that agent, and a
second chat starts only after the first one's run has ended.

### Tests for User Story 2

- [ ] T008 [US2] Structure check first, in `crates/sesh-cli/tests/principles.rs`: `an_agents_place_in_a_run_is_decided_in_one_place` (plan.md D13): `lock_agent(`, `busy(` and `busy_background(`, a run's row written `running` (a `NewRun` with `state: "running"`) and the move of a queued run to running (`SET state = 'running'`) only in `core/runs/slot.rs`, tests aside; no `turn_lock`, `way_for` or `make_way` anywhere in the gateway; it fails on each planted case and only outside `slot.rs`. It fails on the code as it is
- [ ] T009 [US2] Tests first, in `core/runs/tests.rs`: the five tests that call `Kernel::make_way` drive a waiting chat instead (`Kernel::chat` with a wait) and keep what they assert (made way, nothing posted, a job's list still its one ask, the after-steps once, another agent's run untouched); new: a pass starts nothing for an agent whose chat is waiting or in progress and starts other agents' work (US2 scenario 3); a run claimed just before the chat began to wait gives way without its runtime being asked (FR-005); a job's sitting that made way is due again and was no try (scenario 6, in `features/job/tests.rs` where the existing made-way test is). In `core/relay/tests.rs`: two chats of one agent sent together are both answered, the second's run starting after the first's ended (scenario 4); a chat of an agent whose background run is in progress starts when that run has made way (scenario 1). They fail: no `Kernel::chat` in the relay, `make_way` still the way

### Implementation for User Story 2

- [ ] T010 [US2] `core/runs/scheduler.rs` and `core/runs/mod.rs`: `go` races its turn against `Places::gives_way`; `start_due` and `start_queued` claim through `Places::start` and `Places::start_queued` (the row inserted or moved by `slot.rs`); `due_now` reads `Places::free` in place of `busy`; `Kernel.way`, `way_for` and `make_way` are removed from `core/kernel/mod.rs` and `core/runs/mod.rs`; `lock_agent`, `busy` and `busy_background` become private to `slot.rs`. The tests that assert "one background run an agent" by name set `runs_at_once = 1` and stay as the proof of FR-008
- [ ] T011 [US2] `core/relay/mod.rs`: `Relay.locks` and `turn_lock` are removed, and the loop around `start_chat` becomes one `Kernel::chat(&id, chat, wait_busy)`; the reply's task no longer carries a lock (the chat's run in progress keeps the next chat out until `Turn::end`)
- [ ] T012 [US2] `core/commands.rs`: the test stack's chat route starts its chat through `Kernel::start_chat` (the places, no wait) and a test there shows it is refused `409` while a background run of the agent is in progress, with that run left alone (contracts/slot.md, `wait: None`) (T008 and T009 pass)

**Checkpoint**: a chat comes first through one module; `core::runs`,
`core::relay`, `core::commands`, `features::job` and
`features::schedule` are green.

---

## Phase 4: User Story 5 - The scheduler the tests drive is the one that runs (Priority: P3)

**Goal**: one pass; a run's row is claimed before the run is spawned;
a broken run is recovered alone.

**Independent Test**: no test calls a pass the gateway does not run; a
run that panics with two others of its agent in progress ends failed
as interrupted and the two go on.

### Tests for User Story 5

- [ ] T013 [US5] Structure check first, in `crates/sesh-cli/tests/principles.rs`: `the_scheduler_has_one_pass` (plan.md D13): one function in `core/runs/scheduler.rs` calls `due_now(`, and `fn tick`, `going`, `give_back` and `is_going` are nowhere in it; fails on its planted cases. It fails on the code as it is
- [ ] T014 [US5] Tests first, in `core/runs/tests.rs`, per contracts/scheduler.md: `pass` returns at once with runs in progress and `Passed::settled` waits for them and counts what was posted; a run whose runtime script panics, with two other runs of the same agent in progress, ends failed with why interrupted, its source is told once, and the two others end finished (US5 scenario 2, FR-026); a run in progress and a queued one at `Scheduler::recover` (the start-up step) end as today and a later pass runs neither again, and after it a chat of that agent starts at once and a pass gives the agent its places again, from the stored rows alone (scenario 3, US2 scenario 7, FR-027, SC-007). They fail: no `Passed`, and the recovery ends every run of the agent

### Implementation for User Story 5

- [ ] T015 [US5] `core/runs/scheduler.rs`: `pass` claims each due run's row (`claim`: `start_due`'s and `start_queued`'s transactions, returning the run or what ended at once), then spawns `run` for it and a watcher that, when the run's task panicked, ends that run alone through `ending::cut_off` (which takes one run where it took an agent, in `core/runs/ending.rs` and `Kernel::recover_runs`) and tells its source, and sends the run's id on `settled_runs`; `pass` returns `Passed`, and `Passed::settled` gives `Tick`; `tick`, `Going`, `going`, `take`, `give_back`, `is_going`, `settled` and `settled_after` are removed; `core/deferred.rs`'s loop drops the pass's result
- [ ] T016 [US5] Every caller of `tick` drives the one pass, `pass().await.settled().await`, keeping what it asserts: `core/runs/tests.rs` (56), `features/schedule/tests.rs` (39), `features/job/tests.rs` (32), `core/sessions.rs` (1), `features/files/tests.rs` (1), `core/commands.rs`'s test (1); where a test raced `tick` against a second task (`tokio::join!`), it makes the pass, does what it did meanwhile, then waits for `settled`
- [ ] T017 [US5] `core/commands.rs`: `test_run` makes the gateway's pass and answers with the agent's oldest waiting run or, once `settled`, none; `test_run_end` subscribes to `settled_runs` before it gives the reply and answers when its run's id comes (contracts/scheduler.md); their tests in `core/commands.rs` keep what they assert (T013 and T014 pass)

**Checkpoint**: one pass, driven by every test; SC-005 can be counted.

---

## Phase 5: User Story 1 - An agent's jobs run side by side (Priority: P1)

**Goal**: up to `runs_at_once` background runs an agent, one for each
piece of work; calls, the browser, the runtime and the eval each right
with several runs going.

**Independent Test**: four different pieces of work due for one agent:
after one pass three are in progress together; after one ends, the
next pass starts the fourth; with the limit at 1 they take turns.

### Tests for User Story 1

- [ ] T018 [US1] Tests first, in `core/runs/tests.rs`: three pieces of work due for one agent are all in progress after one pass, and a fourth starts at the pass after one of them ended (US1 scenarios 1 and 2, SC-001); with `runs_at_once = 1` two due take turns (scenario 4); a piece of work whose run is in progress is not started again though its source says it is due, and an answer's queued follow-up for it waits too (scenario 3, FR-009); with more due than places, queued follow-ups are started before sources' work and the rest wait (FR-010); two agents' work starts whatever the other does (scenario 6); of three runs in progress the one that passes its time limit ends as limit alone and the other two finish (FR-013: stopping one stops no other). In `features/job/tests.rs`: a job whose sitting is held open gets no second run from a pass. They fail where the pass still picks one run an agent
- [ ] T019 [P] [US1] Tests first, in `core/agents/tests.rs`: with two runs of an agent in progress, a call that names each is counted and recorded in the run it names, also when both are made at the same moment (FR-012, FR-013's gateway half); a call that names no run is then refused with `SEVERAL_RUNS`, nothing run and no `run_calls` row in either; with one run in progress it is that run's; with none, `NO_RUN`; a call naming an ended run is refused as today. They fail: such a call runs in the newest run
- [ ] T020 [P] [US1] Tests first, in `core/sessions.rs`'s tests: a session a run used is its own on its next call; another run's call of the same agent waits and goes on when the first run has ended, woken; with the first still in progress it is refused with `IN_USE` after `session_wait`, nothing done; a chat's call after the background runs ended finds it free; while the person is in control every run waits on them first, as today; another agent's session is untouched (FR-015). They fail: no holder
- [ ] T021 [P] [US1] Tests first, in `runtime/test/turns.test.js` (node, the runtime's own modules, research R7): tool sets for several turns over one fake MCP client, their calls interleaved, each carry their own turn's run in `_meta` and spend their own turn's room; `only` keeps each turn to its named tools; `once` gives concurrent callers one in-flight call, calls again after it settled and after it failed. They fail: no `once`
- [ ] T022 [P] [US1] Test first, in `crates/sesh-cli/src/eval/mod.rs`'s tests: the eval's gateway file sets `[gateway.schedules] runs_at_once = 1` (FR-016). It fails: unset

### Implementation for User Story 1

- [ ] T023 [US1] `core/runs/scheduler.rs`: `due_now` picks, for each agent, as many as `Places::free` says and never two for one piece of work within a pass (T018 passes)
- [ ] T024 [US1] `core/runs/mod.rs` and `core/agents/mcp.rs`: `Kernel::runs_in_progress` replaces `run_in_progress`; `run_for` takes the named run, the only one, or refuses with `SEVERAL_RUNS`; `list_tools` lists for a chat when one is in progress or none is (plan.md D7) (T019 passes)
- [ ] T025 [US1] `core/sessions.rs`: `Live` keeps the run that last used each session; `SessionHandle` carries the call's run from its `Cx`; `session_wait` takes, waits on the agent's wake-up within `Settings::session_wait`, or refuses with `IN_USE` (plan.md D10) (T020 passes)
- [ ] T026 [US1] `runtime/src/tools.js`: `once`; `runtime/src/agent.js`: `tools()` connects, and reconnects, through it (plan.md D8) (T021 passes; `scripts/npm-check.py` passes)
- [ ] T027 [US1] `crates/sesh-cli/src/eval/mod.rs`: `eval_gateway` sets `schedules.runs_at_once = 1` (T022 passes)
- [ ] T028 [US1] A stack step in `crates/sesh-cli/tests/stack/household.rs` (`household_work_stack`): two schedules of sam's agent, each made due with `sesh schedule run`, are started by the same pass in the real runtime (read from `runs`: their `started_at` within a second of each other and the first not ended before the second started, which one run at a time cannot give: the next pass is 20 s later), each run's record holds its own call and no other's, and both results are posted (FR-013, SC-008); it uses the stub's existing scheduled requests; the group's row in `crates/sesh-cli/tests/stack/main.rs` says so. It runs in CI

**Checkpoint**: several runs at once, right at each place that assumed
one.

---

## Phase 6: User Story 3 - Every tool result is read the same way (Priority: P2)

**Goal**: one gate call for a direct call, a script, a script's call
and a look.

**Independent Test**: the same call with the same result by each way
gets the same label, the same record and the same lines.

### Tests for User Story 3

- [ ] T029 [US3] Structure check first, in `crates/sesh-cli/tests/principles.rs`: `every_tool_result_passes_one_gate_call` (plan.md D13): `reserve(`, `settle(`, `gate_before(` and `gate_after(` only in `core/agents/observe.rs`; fails on its planted cases. It fails on the code as it is
- [ ] T030 [US3] Tests first, per contracts/gate.md, in `core/agents/tests.rs` (and `core/runs/tests.rs` for the look): the same read that finds nothing, made directly, by a script's call and as a run's look, is labelled empty with the same `run_calls` row and the same line (US3 scenario 1, SC-004); a direct result longer than its room is labelled cut and a script's own call's is not (scenario 2); an outcome that tells the same thing twice reaches the agent once by a script's call as by a direct one (scenario 3); a refused call of the tool that takes long work carries its own words and no failed label each way (scenario 4); with calls closed each way answers the closed line and makes nothing (scenario 5); a budgeted script's calls take no place (scenario 6); a look's result is noted as read in its run. They fail where the copies differ

### Implementation for User Story 3

- [ ] T031 [US3] `core/agents/observe.rs`: `Kernel::gated`, `Made`, `Gated`; `gate_before`, `gate_after` and `shut_line` private to the module; its existing tests untouched (FR-019)
- [ ] T032 [US3] `core/agents/mcp.rs` (`direct`, `execute`; `failed` removed), `core/agents/call.rs` and `core/runs/scheduler.rs` (`look`) each make their call inside `gated` and write their answer from `Gated` (T029 and T030 pass; `core::agents` and `core::runs` green)

**Checkpoint**: one gate.

---

## Phase 7: User Story 4 - The gateway waits by being woken (Priority: P2)

**Goal**: no wait looks again more than once every two seconds.

**Independent Test**: background model work goes on at once when the
last chat ends; a card delivered during a reply reaches the chat
without a timer.

### Tests for User Story 4

- [ ] T033 [US4] Structure check first, in `crates/sesh-cli/tests/principles.rs`: `a_wait_is_woken_and_looks_again_slowly`: `core/relay/mod.rs`, `core/channel.rs`, `core/agents/mcp.rs` and `core/runs/slot.rs` hold no `from_millis(` sleep, their timers are `LOOK_AGAIN`, and `LOOK_AGAIN` is at least two seconds (FR-023, SC-003); fails on its planted cases. It fails on the code as it is
- [ ] T034 [US4] Tests first: in `core/channel.rs`'s tests, a background purpose's call made while a chat's run is in progress goes on when that run ends, well inside `LOOK_AGAIN` (US4 scenario 1); in `core/relay/tests.rs`, a card delivered while a streamed reply is idle reaches the chat well inside `LOOK_AGAIN`, and one delivered with no wake-up at all reaches it at the next look (scenarios 2 and 3)

### Implementation for User Story 4

- [ ] T035 [US4] `core/channel.rs`: `chats_quiet` is `Places::chats_quiet`; `core/relay/mod.rs`'s stream and `core/agents/mcp.rs`'s `watching` arm `Kernel.delivered` before they read, arm it again each time it fires, and look again every `LOOK_AGAIN` (plan.md D4, D5) (T033 and T034 pass)

**Checkpoint**: every story is in.

---

## Phase 8: Polish & cross-cutting

- [ ] T036 [P] `AGENTS.md`: a hard rule for the agent's place (`core/runs/slot.rs`, the wake-up at commit, the limit, one run for each piece of work) and for the gate's one call, each naming its check in `principles.rs`; the core's map says several background runs an agent and where the places are; `docs/architecture/solutions-architecture.md`'s line on runs says the same (`python3 scripts/render-architecture.py --check` still passes: no component or arrow changes)
- [ ] T037 `make check` (fmt, clippy, every test tier that needs no stack, cargo-deny, the npm check, the diagram check, Compose validation); fix what it finds
- [ ] T038 Walk `specs/117-runs-group/quickstart.md` and note each result in the pull request's notes, with T001's counts beside the counts now
- [ ] T039 Push; open the pull request as a draft with "Choices for the owner" (the five of spec.md's Clarifications, the two waits left as they are and the calls-at-once bound from research R5 and R6, each with its alternatives); every check green on the latest commit, the stack groups among them; a failure of `household_stack`'s photo of a printed page is PR 275's and is said so, any other is found and fixed

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: none.
- **Foundational (Phase 2)**: after Setup; blocks every story.
- **US2 (Phase 3)**: after Foundational.
- **US5 (Phase 4)**: after US2 (the claim it moves into the pass is
  US2's).
- **US1 (Phase 5)**: after US5 (a run recovered alone, and tests that
  need a pass that waits for nothing).
- **US3 (Phase 6)**: after US5 (the look is in the scheduler); no
  dependency on US1.
- **US4 (Phase 7)**: after Foundational; its relay part after US2.
- **Polish (Phase 8)**: after all.

### Within Each User Story

- The structure check and the tests are written and seen failing before
  the code.
- T010 before T011 and T012 (the kernel's `way` goes in T010).
- T015 before T016 and T017.
- T031 before T032.

### Parallel Opportunities

- T005 beside T003 and T004 (another crate).
- T019, T020, T021 and T022 beside each other and T018 (different
  files); their implementations T024 to T027 likewise.
- T036 beside T037's fixes.

---

## Parallel Example: User Story 1

```bash
# The tests of User Story 1 that touch different files:
Task: "calls that name their run, in core/agents/tests.rs"          # T019
Task: "a session's holder, in core/sessions.rs"                      # T020
Task: "turns at once, in runtime/test/turns.test.js"                 # T021
Task: "the eval's gateway at 1, in crates/sesh-cli/src/eval/mod.rs"  # T022
```

---

## Implementation Strategy

### MVP First

1. Phases 1 and 2: the decision, the wake-up, the setting, the places.
2. Phase 3 (US2): a chat comes first through the places. Stop and run
   `core::runs`, `core::relay`, `features::job`, `features::schedule`.

### Incremental Delivery

3. Phase 4 (US5): one pass. Every test of the scheduler now drives it.
4. Phase 5 (US1): several runs at once.
5. Phase 6 (US3), Phase 7 (US4): the gate, the waits.
6. Phase 8: the guide, `make check`, the pull request, CI.

One pull request carries all of it; each phase ends green.

---

## Notes

- A test that moves keeps what it asserts; a test that asserted "one
  background run an agent" keeps asserting it at `runs_at_once = 1`.
- The job and schedule features' own code is not edited.
- Commit after each task or logical group.
