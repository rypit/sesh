---

description: "Task list for the features group"
---

# Tasks: The features group

**Input**: Design documents from `specs/113-features-group/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: asked for. sesh is built test-first (AGENTS.md step 2): each new guarantee's test is written and seen failing before its code; each behaviour that must not change is held by tests that exist, whose expected values stay.

**Organization**: by user story, in the spec's order. Each story leaves `cargo test -p sesh-gateway` green.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: US1 to US4
- Paths are from the repository root; `gw/` stands for `crates/sesh-gateway/src/`

## Phase 1: Setup

**Purpose**: what the rest is measured against

- [X] T001 Baseline on main's code: `make test-db`, `cargo test -p sesh-gateway -p sesh-core`, `cargo test -p sesh-cli --test principles --test specs`; save `sesh-gateway features` and `sesh-gateway schema` to `target/113/*.main.json` (quickstart.md), the commands the operator is listed and a fully granted agent's tools with their words (by a throwaway test kept out of the repository, printing `Kernel::commands()` and the agent surface's offered tools), and the line count of `gw/features/*/mod.rs` (FR-023)

---

## Phase 2: Foundational

**Purpose**: the decision record every story builds under

- [X] T002 Write ADR 0108 in `docs/decisions/0108-a-run-belongs-to-the-feature-that-started-it.md` (plan D1 to D7): what changes of ADR 0043 d7 (a run's kinds) and d10 (the declaration) and of ADR 0045 (a grant's services); alternatives from research.md R2 to R6; add its line to `docs/decisions/README.md`

**Checkpoint**: the ADR names this spec; `cargo test -p sesh-cli --test specs` passes once tasks.md and plan.md name it (they do).

---

## Phase 3: User Story 1 - The core knows a run by the feature that started it (Priority: P1) 🎯 MVP

**Goal**: no kind of run named for a job or a schedule in the core; what differed is declared by the feature (`Runs`, `Sittings`, `Script`); jobs and schedules unchanged for the person and the agent.

**Independent Test**: jobs' and schedules' tests pass with their expected values; a test feature that declares sittings is treated as a job is; the principles check passes with no exception for either word.

### Tests for User Story 1 (first, seen failing)

- [X] T003 [US1] `crates/sesh-cli/tests/principles.rs`: drop `"job"` and the `core/runs/` files of `"schedule"` from `CHAT_APP_WORDS`; `layer_breaks` also flags a feature's id as an SQL literal (`'<id>'`); add a planted case of each. Run it: it fails on main's `core/runs/`, `core/takes.rs`, `core/tables.rs` (FR-008)
- [X] T004 [US1] `gw/core/testing/probe.rs`: a second test feature whose `Runs` declares `Sittings { script, steps, lists }` and whose source reads the `probe_due` rows that said `job`; `probe` declares `latest_only`. `gw/core/testing/*.rs` worlds grant and register it. Tests in `gw/core/runs/tests.rs`, `gw/core/kernel/tests.rs`, `gw/core/agents/tests.rs`, `gw/core/cards/tests.rs` that named a kind name the feature; their expected values stay, but an audit row's `"id"` and reason, which now carry the test feature's id (research R7). They do not build until T006 to T012
- [X] T005 [P] [US1] New tests in `gw/core/runs/tests.rs` and `gw/core/kernel/tests.rs`: `a_run_holds_the_feature_that_started_it_and_no_other_kind` (data-model.md `runs`), `a_feature_that_declares_each_run_alone_gets_no_follow_up_after_a_later_run` (US1 scenario 2), `a_sittings_script_takes_its_features_own_budget` (settings read through the declaration; bounds), `a_run_whose_feature_is_gone_stands_alone` (plan D2), `an_asks_card_names_what_asked_in_its_features_words` (US1 scenario 4)

### Implementation for User Story 1

- [X] T006 [US1] `gw/core/runs/source.rs`, `gw/core/declare.rs`: `Runs`, `Sittings`, `Script` (data-model.md `Runs.sittings`, `Runs.latest_only`: `steps`, `lists` and `script` exist only inside `sittings`); `Feature::runs` is `Option<&'static Runs>`; `Background` goes; `Due`, `Ended`, `RunSource::resume`, `RunSource::named` lose `kind`; `InJob` becomes `InStep`, `Change::in_job` `in_step` (plan D2, D3)
- [X] T007 [US1] `gw/core/tables.rs`, `gw/core/runs/mod.rs`: `runs` without `source_kind`, `started_by` of `chat`, `source`, `answer`, the two checks and the index (data-model.md `runs.started_by`, `runs.feature`); `SourceKind` and `StartedBy::{Schedule, Job}` go; `entries_of`, `already_made`, `later_run`, `follow`, `recover_runs` read by feature and id; `Kernel::runs_of`, `Kernel::sittings_of` (plan D1)
- [X] T008 [US1] `gw/core/runs/scheduler.rs`, `gw/core/runs/handle.rs`: start, queue, go, finish, audit and cut-off from the declaration (`sittings`, `latest_only`, `turn`); `cancel_runs(id)`; `record_status` goes (unused; specs/112 drops it too)
- [X] T009 [US1] `crates/sesh-core/src/identity.rs`: `Kind::Chat` and `Kind::Away(&str)`; its tests; callers in `crates/sesh-stub-llm/src/main.rs`, `crates/sesh-cli/src/eval/run_loop.rs`; in `crates/sesh-cli/tests/principles.rs`, `the_identity_block_comes_only_from_its_inputs_and_its_callers` keeps its lists and its planted cases, with the block's callers passing the line (plan D2, D8)
- [X] T010 [US1] `gw/core/cx.rs`: `RunOf { started_by, under, work }` (data-model.md `RunOf`); `gw/core/takes.rs` reads `work()`
- [X] T011 [US1] `gw/core/agents/{mod,mcp,observe}.rs`, `crates/sesh-core/src/lib.rs`, `gw/main.rs`: a script's budget from the run's `Sittings::script` and the feature's settings; `reserve` told whether the script spends its own budget; `sitting` from the declaration; `GatewaySettings::{job_deadline_secs, job_max_calls}` and `agents::Settings::{job_deadline, job_max_calls, budget}` go, with their tests moved to the feature's settings (FR-005)
- [X] T012 [US1] `gw/core/kernel/{mod,lists}.rs`, `gw/core/cards/{ask,mod}.rs`: `allowed` where `steps`, `repeated` where sittings, `lists`/`close_list` where `lists`; the ask card's label from `Runs::called`; the gallery's ask made in a sitting takes its label from the feature it draws
- [X] T013 [US1] `gw/features/job/{mod,source,looks,actions}.rs`: declares `Runs` with sittings and the two settings (data-model.md Settings `script_secs`: default 180, 1 to 240; `script_calls`: default 500, 1 to 2000); no `Background`; `gw/features/schedule/{mod,source,actions}.rs`: declares `Runs` with `latest_only`; `nothing` asks `started_by`
- [X] T014 [P] [US1] `gw/features/memory/{actions,store}.rs`: a fact's place and "unattended" from `RunOf::started_by`; every feature's `in_job:` becomes `in_step:` (all `gw/features/*/mod.rs`, `gw/core/testing/*.rs`)
- [X] T015 [US1] Run: `cargo test -p sesh-gateway -p sesh-core`, `cargo test -p sesh-cli --test principles`; `rg "SourceKind|Background::|InJob"` over `crates/` finds nothing; T003's check passes; `git diff main` shows no change to the gate's lines, `ALREADY_MADE`, a list's words or `LATER_LINE`, and the two lines that moved (`Runs::called`, `Runs::turn`) read word for word as before (FR-006, FR-009)

**Checkpoint**: story 1 holds alone: the hand-over methods still have their old names, reading the new run model.

---

## Phase 4: User Story 2 - A few general questions about a feature's own runs (Priority: P2)

**Goal**: `cx.runs()` with seven questions replaces thirteen methods.

**Independent Test**: job's and schedule's tests pass unchanged on the new handle; a feature with neither runs nor a hand-over is refused; a question never returns another feature's runs.

### Tests for User Story 2 (first, seen failing)

- [X] T016 [US2] `gw/core/runs/tests.rs` (or `gw/core/takes.rs` tests): `a_feature_without_runs_or_a_hand_over_is_refused_every_question`, `only_a_feature_that_takes_work_takes_a_run_or_reads_the_run_it_took`, `a_features_record_holds_only_the_runs_it_started`, `here_says_whose_run_it_is_whether_it_is_spent_and_whether_it_ran_out` (contracts/runs.md `cx.runs()`); the browser's test of what a job's sitting keeps from its chat (`began_under`) passes unchanged (FR-013); the tests that used the old names call the new ones with the same expected values

### Implementation for User Story 2

- [X] T017 [US2] `gw/core/takes.rs`: `Cx::runs`, `RunsOf::{calls, here, record, take, tool, unfinished, known, begin}`, `Here`, `Record`, `ToolOf::takes`; the thirteen methods go; `began_under` stays (plan D4)
- [X] T018 [US2] `gw/features/job/{source,looks,actions,page,proof}.rs`: on `cx.runs()`
- [X] T019 [P] [US2] `gw/features/schedule/{source,actions}.rs`: on `cx.runs()`
- [X] T020 [US2] Run: `cargo test -p sesh-gateway`; quickstart.md's search for the old names finds nothing; the questions on `RunsOf` number seven (SC-003)

**Checkpoint**: stories 1 and 2 hold.

---

## Phase 5: User Story 3 - Google's tools and services declared once (Priority: P2)

**Goal**: `Outside { tools, services }`; `cx.mcp` refuses an undeclared tool; the connect card reads declared services; one status action of the core's.

**Independent Test**: an undeclared tool is refused with nothing sent; each connect card lists today's services; `status` answers for all six from one piece of code.

### Tests for User Story 3 (first, seen failing where new)

- [X] T021 [US3] `gw/features/mod.rs` tests: `each_google_feature_asks_for_the_services_it_did`, pinning the six lists, in order, as on main (passes before and after; FR-015); and `sheets_and_slides_may_ask_drive_only_who_owns_a_file` (each declares the one Drive tool; fails until T026; FR-016, US3 scenario 2)
- [X] T022 [P] [US3] `gw/core/grants/tests.rs` (the linked test feature of `gw/core/testing/linked.rs`): `a_tool_the_feature_did_not_declare_is_refused_and_nothing_is_sent` (the fake server sees no request; the token is not read), `the_cores_status_says_client_connected_and_which_declared_tools_are_missing`, `status_of_a_feature_with_no_tools_says_client_and_connected_alone` (contracts/outside-tools.md)
- [X] T023 [P] [US3] `gw/core/testing/conformance.rs`: the walk fails a feature with a grant whose `status` is not `grants::STATUS`, and an `Outside` with tools on a feature with no grant; a planted case of each (FR-018)

### Implementation for User Story 3

- [X] T024 [US3] `gw/core/declare.rs`: `Outside::{tools, services}` (data-model.md `Outside.tools`, `Outside.services`), `Feature::services()`; `Grant::services` goes; `gw/core/cards/connect.rs` reads `Feature::services()`; every `Outside` in `gw/features/*` and `gw/core/` gains the two fields
- [X] T025 [US3] `gw/core/mcp_out.rs`: the declared-tool rule before the token is read; `mcp_tools` the core's own; `gw/core/grants.rs`: `STATUS` and its handler (plan D5, D6)
- [X] T026 [US3] `gw/core/seams/google_drive.rs`: `DRIVE` with its services, `OWNERS`; `gw/features/google_{docs,sheets,slides}/{client,mod}.rs`: declare their Drive tools; `SERVICES` constants go
- [X] T027 [P] [US3] `gw/features/google_{calendar,mail,contacts}/{client,mod,actions}.rs` and the three of T026: tools and services on each `Outside`; `actions::status` and `client::missing` go; each lists `grants::STATUS`; their tests of `status` keep their expected values (docs: `servers` becomes `server`)
- [X] T028 [US3] Run: `cargo test -p sesh-gateway`, `cargo test -p sesh-cli --test principles` (the component map, no row changed; FR-019)

**Checkpoint**: stories 1 to 3 hold.

---

## Phase 6: User Story 4 - A declaration made of parts (Priority: P3)

**Goal**: `Feature { id, about, offers, reaches, keeps, background, hooks, .. }` over `Feature::NONE`; the core's common `Surfaces` and `Change::asked`.

**Independent Test**: the build; the conformance walk with nothing loosened; the printed features and schema equal main's; the declarations at least 150 lines shorter.

### Tests for User Story 4 (first, seen failing)

- [ ] T029 [US4] `gw/core/declare.rs` tests: the `NOTES` example written from parts; `a_declaration_names_only_the_parts_it_uses` (a feature of `id`, `about` and `offers` equals `Feature::NONE` elsewhere; data-model.md `Feature.id`, `Feature.about`); `gw/core/testing/conformance.rs`: the walk fails an empty id and empty words for agents, with a planted case (FR-024). They do not build until T030

### Implementation for User Story 4

- [ ] T030 [US4] `gw/core/declare.rs`: `Offers`, `Reaches`, `Keeps`, `Background`, each `Clone + Copy` with `NONE`; `Feature` `Clone + Copy` with `NONE`, `about: &'static Words` (data-model.md `Feature.id` a valid feature id, `Feature.about` not empty, both checked by the walk); `Surfaces::{TOOL, TOOL_AND_COMMAND, COMMAND, CARD}`; `Change::asked`, `Change::listed` (contracts/declaration.md)
- [ ] T031 [US4] The 20 declarations in `gw/features/*/mod.rs` and the 6 in `gw/core/testing/*.rs`, `gw/core/declare.rs` and `gw/features/mod.rs` tests, rewritten into parts by a script (kept out of the repository), empty fields dropped; each feature's own copy of a common `Surfaces` and of the `asked!` macro replaced by the core's
- [ ] T032 [US4] Every reader of a declaration's field, in `gw/core/**`, `gw/features/**` and `gw/main.rs`, reads the part
- [ ] T033 [US4] Run: `cargo test -p sesh-gateway`; `sesh-gateway features` and `sesh-gateway schema` equal T001's files; the commands and the agent's tools equal T001's but for the status command's words and, for docs, its key; the line count against T001's (FR-023, SC-005, SC-007)

**Checkpoint**: all four stories hold.

---

## Phase 7: Polish & Cross-Cutting

- [ ] T034 [P] `AGENTS.md`: the map (runs, `core/takes.rs`, a feature's declaration and where its shape is), the Google rule (a feature declares its tools; the core refuses another); `.claude/skills/create-feature/SKILL.md`: the parts, `grants::STATUS`, `Runs`; `docs/architecture/solutions-architecture.md` where it lists a run's kinds or the declaration's fields (FR-025)
- [ ] T035 [P] Stack tests and the CLI: `crates/sesh-cli/` and `crates/sesh-stub-llm/` wherever they set or read `job_max_calls`/`job_deadline_secs` or a run's kind (`rg` over `crates/`, `deploy/`, `runtime/`)
- [ ] T036 `make check`; fix what it finds
- [ ] T037 Open the pull request against main with "Choices for the owner" (the five clarifications) and what the folder store branch redoes (research R8); wait for CI's stack groups; fix in one push if any fails

---

## Dependencies & Execution Order

### Phase Dependencies

- Setup (T001) first: its saved files are compared in T033.
- Foundational (T002) before the stories: the ADR is the record they build under.
- US1 before US2: `cx.runs()` reads the new run model.
- US3 depends on neither US1 nor US2 (other files but `declare.rs`); it is built third to keep one writer on `declare.rs`.
- US4 last: it moves every field the other three add.
- Polish after all four.

### Within Each User Story

- Tests first; seen failing (an assertion, or no build for a type that does not exist yet).
- The core's types, then the core's readers, then the features.

### Parallel Opportunities

- T005 beside T004 (other test functions); T014 beside T013 (other features).
- T019 beside T018; T022 and T023 beside T021; T027's six features among themselves.
- T034 and T035.

---

## Parallel Example: User Story 3

```bash
# Tests, each in its own file:
Task: "T021 pin the six service lists in gw/features/mod.rs"
Task: "T022 undeclared tool refused; the core's status, in gw/core/grants/tests.rs"
Task: "T023 the walk's two new checks, in gw/core/testing/conformance.rs"
```

---

## Implementation Strategy

### MVP First (User Story 1 only)

T001, T002, then T003 to T015. Stop and run the job and schedule
tests: the core no longer names either, and nothing else has moved.

### Incremental Delivery

US1, then US2, then US3, then US4, a commit at each checkpoint with
the tests' result. One pull request at the end (the owner asked for
one).

---

## Notes

- A test whose expected value changes is named in its task; any other
  changed expectation is a regression to fix, not to accept.
- Commit after each story.
- The folder store branch, specs/111 and specs/112 are not touched.
