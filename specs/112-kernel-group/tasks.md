---

description: "Task list for the kernel group"
---

# Tasks: The kernel group: states, stored calls, contexts and audit each in one place

**Input**: Design documents from `/specs/112-kernel-group/`

**Prerequisites**: plan.md (required), spec.md (required for user stories), research.md, data-model.md, contracts/

**Tests**: Included. sesh is built test-first (constitution, Development Workflow): each story's tests are written and seen failing before its code.

**Organization**: Tasks are grouped by user story. The stories share files of the core (`kernel/mod.rs` above all), so they are built in the order below, one at a time; each ends with the gateway's tests green.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (e.g., US1, US2, US3)
- Paths are from the repository root; `core/` is `crates/sesh-gateway/src/core/`.

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: a known-green start.

- [ ] T001 Start the tests' Postgres (`make test-db`) and run `cargo test -p sesh-gateway` and `cargo test -p sesh-cli --test principles --test specs` on the branch before any change; note the counts in the pull request.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: the decision every story builds under.

- [ ] T002 Write ADR 0107 in `docs/decisions/0107-states-stored-calls-contexts-and-audit-each-have-one-place.md` (Status Proposed; Feature `specs/112-kernel-group`; decisions D1 to D6 of plan.md, what was left as found, and that it amends ADR 0020, ADR 0043 and ADR 0045 d9), and add its row to `docs/decisions/README.md` with "amended by 0107" on those three rows.

**Checkpoint**: the ADR names its spec, and this file and plan.md name it (`crates/sesh-cli/tests/specs.rs`).

---

## Phase 3: User Story 1 - An ask stands the same wherever it is read (Priority: P1) 🎯 MVP

**Goal**: `core/asks.rs` owns an ask's states, where it stands, the mapping to the card and the notice, and every move (plan D1; contracts/states.md; data-model.md `Ask.State`, `Ask.Ending`, `Ask.Stands`, `Ask.Shown`, `Ask.Said`).

**Independent Test**: a late ask the sweep has not marked reads as expired from the gate, the card, the press, the status page, a job's wait and the answer.

### Tests for User Story 1 (written first, seen failing)

- [ ] T003 [US1] In a new `core/asks/tests.rs` (declared from `core/asks.rs`), against the test database: `stands` for every row of data-model.md's `stands(now)` table; `shown` and `said` for every `Stands`; each legal move moves once and reports it; each illegal move (from `Done`, `Denied`, `Expired`; `finish` from `Pending`) changes nothing and reports false; a row whose `state` or `outcome` the admin sets to a word outside the set (with its `CHECK` dropped for the test) fails the read.
- [ ] T004 [US1] In `core/kernel/tests.rs`: `an_ask_past_its_time_is_expired_wherever_it_is_read`: one ask past `expires_at` with no sweep; the agent's same call during a hold on it is told it expired; the gate's next same call marks it and refuses, and the one after asks anew; `Kernel::answer` returns 410; and an ask the sweep did mark answers 410 too.
- [ ] T005 [P] [US1] In `core/cards/tests.rs`, `core/agents/tests.rs` and `core/runs/tests.rs`: the same late ask on its card (expired, no buttons), its press (410), its status page ("expired"), the chat's courtesy notice (settled) and a job's wait (`Waits::Settled`).

### Implementation for User Story 1

- [ ] T006 [US1] `core/asks.rs`: `State`, `Ending`, `Stands`, `Shown`, `Said`, with the values and tables of data-model.md `Ask.State`, `Ask.Ending`, `Ask.Stands`, `Ask.Shown` and `Ask.Said`; `Ask.state: State`, `Ask.outcome: Option<Ending>`; `Ask::new`, `Ask::stands`, `Ask::collectable`; `deny` and `expire` in place of `close`; `finish` taking an `Ending`; `waiting_of_run` and `waiting_of_source`; `take_settled` returning `Stands`.
- [ ] T007 [US1] `core/kernel/mod.rs`: the gate, `hold`, the unique-violation path and `answer_path` read `stands(now)` and call the typed moves; `kernel/lists.rs` builds its ask with `Ask::new` and denies with `deny`.
- [ ] T008 [P] [US1] `core/cards/ask.rs` (`ask_card` from `shown()`, `ask_act` from `stands`), `core/agents/status.rs`, `core/agents/mcp.rs` (`ask_waits` in place of `ask_state`), `core/runs/handle.rs` (`waiting`, `cancel_runs` through `waiting_of_source` and `deny`), `core/runs/mod.rs` (the cancel through `waiting_of_run` and `deny`), `core/effects.rs` (`notices` from `said()`).
- [ ] T009 [US1] Run `cargo test -p sesh-gateway`; update only tests that asserted what plan D1 says moves (an already-expired ask answered: 410 for 409), and list each in the pull request.

**Checkpoint**: US1's tests pass; no core file but `asks.rs` holds an ask's state word.

---

## Phase 4: User Story 2 - Nothing of the core's changes without its audit row (Priority: P1)

**Goal**: `Audit::step` and `Audit::note`; every core step that changes something is refused without its row; no write's failure is discarded (plan D5; contracts/audit.md).

**Independent Test**: with `INSERT` on `audit` revoked, each changing core step changes nothing and says so; each refusal or record still does its work and `Audit::lost()` goes up.

### Tests for User Story 2 (written first, seen failing)

- [ ] T010 [US2] In `core/audit.rs` tests, against the test database: `step` writes `attempted` then the outcome, with the reason `ended` gives; with the audit log down it returns `Unavailable` and never polls the step; with the log taken down between the two rows it returns the step's result and `lost()` is 1; `note` with the log down returns and `lost()` goes up.
- [ ] T011 [US2] In `core/kernel/tests.rs` (or the site's own tests file where one exists): `with_the_audit_log_down_no_core_step_changes_anything`: notification settings unsaved, a rotate not run, a site login not saved or forgotten, a client not saved, a grant gone at its authority not forgotten (its refresh token still in the store), the retention not run, a takeover not made; and `a_lost_row_is_counted_and_the_work_carries_on`: a failed login still 401, an agent's token on the people's port still 403, a lapsed answer still 410, a model call still answered, a hand-back still handed back.
- [ ] T012 [P] [US2] In `crates/sesh-cli/tests/principles.rs`: `no_audit_write_is_discarded` over the gateway's sources, with a planted `let _ = self.audit.write(&e).await;` and a planted two-line one that must fail.

### Implementation for User Story 2

- [ ] T013 [US2] `core/audit.rs`: `Audit::step`, `Audit::note`, the lost-row log line and `Audit::lost()`.
- [ ] T014 [US2] The `step` sites: `core/commands.rs` (rotate), `core/notify.rs`, `core/grants.rs` (the authority's answer, forget with the client, a grant gone at its authority), `core/cards/connect.rs`, `core/cards/login.rs` (forget, save), `core/deferred.rs` (retention).
- [ ] T015 [US2] `core/sessions.rs`: a takeover writes its row first and is not made without it; view opened, input counts, hand-backs and refused hellos through `note`.
- [ ] T016 [P] [US2] The `note` sites: `core/ports.rs`, `core/agents/auth.rs`, `core/agents/call.rs`, `core/answers.rs`, `core/relay/mod.rs`, `core/grants.rs` (answered in another browser), `core/channel.rs`, `core/hooks.rs`, `core/cards/mod.rs` (card not drawn), `core/runs/scheduler.rs` (run ended), `core/kernel/mod.rs` and `core/kernel/lists.rs` (a stored call not run, until US3 moves them).
- [ ] T017 [US2] Run `cargo test -p sesh-gateway` and `cargo test -p sesh-cli --test principles`; update only tests that asserted the retention's or the gone grant's rows, and list each in the pull request.

**Checkpoint**: US2's tests pass; the structural check finds no discarded write.

---

## Phase 5: User Story 3 - A stored call runs the same way whatever let it run (Priority: P2)

**Goal**: `Kernel::stored` runs an approved ask, a confirmed step and an approved list row (plan D3; contracts/stored-call.md). Depends on US1 (`Ending`) and US2 (`note`).

**Independent Test**: each refusal case, for all three, ends the same way.

### Tests for User Story 3 (written first, seen failing)

- [ ] T018 [US3] In `core/kernel/tests.rs`: `a_stored_call_is_refused_the_same_way_whatever_approved_it`: for an ask, a confirmation and a list row, each of: the agent removed, its owner changed, its feature withdrawn, arguments that no longer fit, the change's check failing; each: not run, one `refused` audit row "`{note}`, not run: …" under the stored call's id, and the entry (the ask's; a new one for the confirmation; none for the row, whose list counts it failed) says refused.
- [ ] T019 [US3] In `core/confirm/tests.rs`: `a_confirmed_step_whose_check_now_fails_is_not_run` (fails today: it runs).

### Implementation for User Story 3

- [ ] T020 [US3] `core/kernel/stored.rs` (new, declared from `core/kernel/mod.rs`): `Stored`, `Settles`, `Ran`, `Kernel::stored`, in the order contracts/stored-call.md gives.
- [ ] T021 [US3] `core/kernel/mod.rs` `answer_path` calls it for an ask; `core/confirm.rs` `confirm_answer` for a confirmation; `core/kernel/lists.rs` `make_list` for each row; delete `run_stored`, `run_confirmed`, `make_row` and `settle_stored`.
- [ ] T022 [US3] Run `cargo test -p sesh-gateway`; every existing ask, confirmation and list test passes unchanged.

**Checkpoint**: one path; US3's tests pass.

---

## Phase 6: User Story 4 - Work a feature leaves for later always starts promptly (Priority: P2)

**Goal**: `Kernel::with_cx` is the only opener of a context; it always wakes the worker after a commit that added work (plan D4; contracts/context.md).

**Independent Test**: deferred work added from an action, a hook and a job source wakes the worker after its commit, and not after a rollback.

### Tests for User Story 4 (written first, seen failing)

- [ ] T023 [US4] `core/testing/probe.rs`: the probe gains what the tests need to add deferred work from a hook and from a run source (a setting or an argument that makes its existing hook and source add an item of its deferred kind). In `core/kernel/tests.rs` (or `core/runs/tests.rs` for the source): `deferred_work_added_anywhere_wakes_the_worker`: from the action, the hook and the source the worker's `Notify` has a permit after the commit (the source's fails today); from a read-only context (a check, a card's draw) it has none and the item is not there; from a context made `within` another, the wake follows the outer commit; and a context whose code is dropped part-way (a timeout around `with_cx`) keeps nothing and wakes nobody.
- [ ] T024 [P] [US4] In `crates/sesh-cli/tests/principles.rs`: `a_features_context_is_opened_in_one_place`, with a planted `Cx::new(` in another core file that must fail.

### Implementation for User Story 4

- [ ] T025 [US4] `core/cx.rs`: `Open`, `Lost`, `Kernel::with_cx`, `Within`, `Cx::within`; `Cx::new` private.
- [ ] T026 [US4] `core/kernel/mod.rs`: `handler` (with `Rec: Clone` and its three endings from `Lost`), `check`, `reads_ask`, `allowed`, `install_rotate`; `core/kernel/lists.rs` `row_now`.
- [ ] T027 [P] [US4] `core/known.rs`, `core/hooks.rs`, `core/deferred.rs` (`run_item`, `housekeep`), `core/cards/mod.rs`, `core/cards/ask.rs`, `core/runs/scheduler.rs`, `core/testing/conformance.rs` (`seed`); `core/takes.rs` and `core/refs.rs` through `Within`.
- [ ] T028 [US4] Run `cargo test -p sesh-gateway` (the conformance walk untouched) and `cargo test -p sesh-cli --test principles`.

**Checkpoint**: one opener; US4's tests pass.

---

## Phase 7: User Story 5 - Operations, list rows and confirmations get the same care (Priority: P3)

**Goal**: `lists::State`, `confirm::{Status, Repeat, Stands}`; their modules make every move (plan D2; data-model.md `ListRow.State`, `Confirmation.Status`, `Confirmation.Repeat`, `Confirmation.Stands`).

**Independent Test**: a late confirmation reads as expired on its card and to its answer; no core file but the four modules holds a state's word.

### Tests for User Story 5 (written first, seen failing)

- [ ] T029 [US5] In `core/confirm/tests.rs`: `stands` for each status and time; a late unmarked confirmation's card shows expired and its answer returns 410; `answer` moves once. In `core/kernel/tests.rs` (lists): a declined list's and an expired list's rows are closed by the list module with their state, and a row read with a word outside the set fails.
- [ ] T030 [P] [US5] In `crates/sesh-cli/tests/principles.rs`: `a_states_words_live_in_its_module`, with a planted `if ask.state == "pending"` and a planted `WHERE state = 'pending'` against `asks` that must each fail.

### Implementation for User Story 5

- [ ] T031 [US5] `core/lists.rs`: `State` (data-model.md `ListRow.State`), `ListRow.state`, typed `end` and `close_all`, `expire_with_asks`, `fail_cut_off`; `core/asks.rs` `sweep`, `recover`, `deny` and `expire` call them; `core/kernel/lists.rs` uses the enum.
- [ ] T032 [US5] `core/confirm.rs`: `Status`, `Repeat`, `Stands` (data-model.md `Confirmation.Status`, `Confirmation.Repeat`, `Confirmation.Stands`), `Confirmation::stands`, `answer`, `ended`; `confirm_answer` and `core/cards/confirm.rs` use them.
- [ ] T033 [US5] Run `cargo test -p sesh-gateway` and `cargo test -p sesh-cli --test principles`.

**Checkpoint**: every state has its module; the structural check passes.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [ ] T034 [P] Delete `Cx::record_status` from `core/runs/handle.rs` (FR-022) and anything left unused by it.
- [ ] T035 [P] `AGENTS.md` (the map's kernel paragraph: `Kernel::with_cx`, `Kernel::stored`, where a state lives; a hard rule for `Audit::step` and `Audit::note`) and `docs/architecture/solutions-architecture.md` (the same, in its text on the kernel and the audit log; the diagram unchanged).
- [ ] T036 Run `make check` and quote its result in the pull request; `cargo fmt` and `cargo clippy` clean.
- [ ] T037 Open the pull request into main with what changed, the tests updated (T009, T017) and "Choices for the owner" (the spec's Clarifications and Assumptions, and what was left as found); watch CI's checks and the stack groups to green.
- [ ] T038 Merge once the owner says yes.

---

## Dependencies & Execution Order

- Setup (T001) and the ADR (T002) first.
- US1 before US3 (`Ending`) and before US5's `asks.rs` part (T031 edits what T006 wrote).
- US2 before US3 (`note` for a stored call not run).
- US4 after US3 (it rewrites `handler`, which `stored` calls through `run`; doing it second keeps US3's diff small).
- US5 last of the stories; its structural check (T030) covers US1's module too.
- Polish after all stories.

### Parallel Opportunities

- Within a story, the tasks marked [P] touch files no other task of that story touches (T005, T008, T012, T016, T024, T027, T030, T034, T035).
- The stories themselves are not parallel: they share `core/kernel/mod.rs`.

## Implementation Strategy

- MVP: US1 alone is a whole, shippable improvement (the ask's states), and so is US2 alone (the audit rule). They are both P1 and are built first, each to green.
- Then US3 to US5 in order, each to green, then the polish and the one pull request the owner asked for.
