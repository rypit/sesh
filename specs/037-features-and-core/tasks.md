---
description: "Task list for spec 037: features and a core"
---

# Tasks: Features and a core

**Input**: `specs/037-features-and-core/` (spec, plan, vocabulary), ADR 0043

**Prerequisites**: plan.md, spec.md, vocabulary.md; `specs/036` (Google removed) merged

**Tests**: required (constitution X). In every task, the test named
comes first and fails before the code it checks is written.

**Organization**: by plan.md's parts (A to G). Phase 1 is detailed;
Phases 2 to 7 are sketched, and each gets its own detailed tasks, to
the file level, when the phase before it is done and its open
questions are decided. Paths are from the repository root; `gw/` is
`crates/sesh-gateway/src/`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: the user story (US1–US9) a task serves

---

## Phase 1: The vocabulary, the layout and the layer test — plan part A 🎯 first

**Purpose**: the words, the two folders and the guard. No code moves and
nothing a person, an agent or the operator sees changes.

- [ ] T001 [US1] ADR 0043 in `docs/decisions/0043-features-and-a-core.md` (status Proposed; amends ADRs 0019 and 0041). It becomes Accepted only when the household has read it; no task after Phase 1 starts before that.
- [ ] T002 [P] [US1] `specs/037-features-and-core/vocabulary.md`: every term of spec FR-001, each with one example from today's code. Check each example against the code on the day it merges.
- [ ] T003 [US2] Test first in `crates/sesh-cli/tests/principles.rs`: `PARTS` (plan.md "The layer test"), assigning every file under `gw/` to the core or one feature by plan.md's table, and `every_gateway_file_is_core_or_one_feature`. It fails until every file is assigned. The index (`gw/index/`), file references (`gw/refs.rs`), the card model (`gw/pages/card/`) and the scheduler are the core's; `library` is a feature. The map uses today's names (`task`, not yet `goal`).
- [ ] T004 [US2] Test first in the same file: `the_core_names_no_feature_and_no_feature_names_another`, with `KNOWN` empty, and `a_new_violation_fails` on a made-up source. See it fail on today's code, naming each violation.
- [ ] T005 [US2] Fill `KNOWN` from T004's output, one entry a `(file, feature named)`, grouped under a comment for the private route it belongs to (the call path and tasks; the relay and memory, files, the browser, tasks; `main.rs`'s jobs; the `Gateway` struct's fields; `connectors/mod.rs` with its file sources and its tables; the index's kinds; the card kinds). Add `the_known_violations_only_shrink` with its constant set to `KNOWN.len()`.
- [ ] T006 [US2] The layout: `gw/core/mod.rs` and `gw/features/mod.rs`, each holding only a module comment that states its rule (spec FR-004, FR-005) and points at vocabulary.md; both declared in `gw/lib.rs` and assigned in `PARTS`. Nothing else moves.
- [ ] T007 [P] [US2] `make check` runs the layer test (it is part of the `sesh-cli` tests already; confirm, and add nothing if so).
- [ ] T008 [P] [US1] `AGENTS.md`: a short paragraph naming the two parts, the layer test and vocabulary.md, and the rule that `KNOWN` only shrinks. Nothing is renamed: `task` stays `task` until Phase 5. The "feature NNN" to "spec NNN" wording change (spec FR-002) is **not** made here.

**Checkpoint**: `make check` passes; the list of what is wrong is in
the repository and can't grow.

---

## Phase 2: The kernel's entry point — plan part B (sketch)

**Goal**: one function runs an action for an actor (agent, person,
operator): authorise, derive the owner, gate, audit before a change,
execute, record. The agent's call path (`gw/calls.rs`) is its first
caller, with no change in behaviour.

- [ ] T009 [US4] Decide open question 1 (the data layer) and record it in ADR 0043 or a new ADR.
- [ ] T010 [US4] Tests first: for each actor, a change with an audit log that refuses writes changes nothing; a gate applies only to an agent's change; an operator's action without the admin token is refused and audited; the owner is never an argument.
- [ ] T011 [US4] [US8] The declaration and the kernel's entry point; `calls::handle_from` and `calls::run_approved` on it. Every existing `calls.rs` test passes unchanged. The layer test allows a feature's declared interface and nothing else of it (spec FR-005).
- [ ] T012 [US4] The narrowed handles (spec FR-019), first for what memory needs.
- [ ] T013 [US8] Test first: one test prints every feature's words on cards and approvals from the declarations, and a word can only be fixed text by its type (spec FR-009).

## Phase 3: Memory moves — plan part C (sketch) 🎯 the proof of the shape

**Goal**: memory is `gw/features/memory/` with one declaration; each of
its actions has one handler behind its tool, its card and its command.
The parts of the core it declares into come with it.

- [ ] T014 [US3] Decide open question 2 (deferred work), which memory's backfill and the index's worker need.
- [ ] T015 [US3] Test first: the workspace builds with memory's folder, registry line, fake and eval task removed, and nothing else names it (spec FR-008); the layer test's entries for memory are gone.
- [ ] T016 [US8] The card model, with grants and delivery, in the core: a feature declares its cards, and the card kinds, fixtures, framed prefixes and the relay's lines come from declarations. `every_frame_in_the_chat_is_a_card` and `make screenshots-check` pass unchanged.
- [ ] T017 [US8] The index in the core: a feature declares what it makes searchable, in place of `index/kinds.rs`. `library` becomes a small feature that searches it and names no other feature. `search_stack` passes unchanged.
- [ ] T018 [US9] Tests first, then the generic client: `sesh <feature> <action>` asks the gateway what the feature's commands are; a test feature's command runs with no change to the CLI. Memory's and library's commands are its first, and their modules leave the CLI.
- [ ] T019 [US3] [US4] Memory's declaration, tools and actions; its card and page handlers and its commands become the same actions through the kernel. A card's button is the person acting (forget) or the person's answer to an ask, never an approval of something else. `memory_stack` passes unchanged.

## Phase 4: Hooks — plan part D (sketch)

**Goal**: the closed list of hooks, each replacing its private routes
(spec FR-021 to FR-025).

- [ ] T020 [US5] Decide open questions 3 and 4 (an unanswered ask; an informing effect with nobody present).
- [ ] T021 [US5] Tests first: a test feature that declares every hook sees each run; each hook's contract is enforced (bounded untrusted text; "carry on" or "already done" only; effects only).
- [ ] T022 [US5] Before a turn: memory's profile and recall, and the files block, come from hooks; `runtime/src/recall.js` stops calling memory, and the runtime's budget (spec 030) still tells the memory block apart.
- [ ] T023 [US5] After a call, session start and after a turn: the relay names neither memory, files nor the browser; `Gateway.remembered` and `browser.in_use` go; effects and notices are the kernel's types.
- [ ] T024 [US5] Housekeeping and deferred work: `main.rs` starts jobs from the declarations, under one supervisor that reports to `sesh doctor`.

## Phase 5: Runs and goals — plan part E (sketch)

**Goal**: a run is the one unit of agent work, and the core's. Today's
chat turn, scheduled run, check and long task's piece are each a run
(spec FR-026 to FR-032).

- [ ] T025 [US7] Tests first: a run's record is written, and a change a goal already made is not made again, with the `goal` feature's registry line removed; one background run at a time and none during a chat's run.
- [ ] T026 [US7] Runs in the core: starting them, their record (today's `task_steps`), their end states, waiting on a person and posting a result. `calls.rs` names no feature: `task::record_step` and `task::already_made` become the core's.
- [ ] T027 [US7] The scheduler in the core, a peer of the chat relay, starting the runs no message starts. `schedule` is an ordinary feature: its tools, cards, commands and the table of schedules. `schedule_stack` passes unchanged.
- [ ] T028 [US7] `task` becomes `goal`: the feature, its tools, its cards and commands, its fake and its eval task (`SUITE_VERSION` bumped), and what an existing `agents.toml` listing `task` gets. Any table renamed is a schema step (`sesh_core::SCHEMA_VERSION`, `up::STEPS`). The stack test passes with only the names changed.

## Phase 6: The other features move — plan part F (sketch)

One pull request each, each with the check of spec FR-008, its
commands on the generic client and its stack test.

- [ ] T029 [US8] File references in the core, before the first feature that issues one moves: the ids, their owner and agent, their expiry; a feature declares the files it can provide and is asked for the bytes. `connectors::file_bytes` names no source.
- [ ] T030 [US3] files. T031 docs. T032 feeds. T033 browser (the first session). T034 the test connectors.
- [ ] T035 [US8] [US9] No table lists the features by hand, the `Gateway` struct holds no feature's field, the CLI's sources name no feature, and `KNOWN` is empty (spec SC-002, SC-005).

## Phase 7: Four features in place of search and geo — plan part G (sketch)

- [ ] T036 [US6] Decide the four names (proposed: `web`, `wiki`, `weather`, `places`).
- [ ] T037 [US6] Tests first: the registry serves the four names and neither `search` nor `geo`; the component map has one entry a service.
- [ ] T038 [US6] The four features, each with its seam, its effects and its same-named fake and adversarial eval task (`AGENTS.md`'s rules for a new connector); the stub's scripts, the eval suite (`SUITE_VERSION` bumped) and what an existing `agents.toml` listing `search` or `geo` gets.

## Phase 8: Words and documents (sketch)

- [ ] T039 [US1] "feature NNN" becomes "spec NNN" in `AGENTS.md` and the constitution's workflow (a PATCH amendment), and in the spec templates.
- [ ] T040 `AGENTS.md` and `docs/architecture/solutions-architecture.md` describe the two parts, runs and goals; ADR 0043's status and any later ADRs for the open questions.

## Follow-ups (not this spec)

- The CI and test-tier changes.
- The architecture diagram's redraw.
- Renaming the other crates.

## Dependencies

Phase 1 stands alone and blocks everything. Phase 2 blocks 3; 3 blocks
4 and 6; 4 blocks 5. Phase 7 needs only Phase 2 and can go any time
after it. Phase 8 is last.
