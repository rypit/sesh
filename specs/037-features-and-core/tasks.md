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
- **[Story]**: the user story (US1–US7) a task serves

---

## Phase 1: The vocabulary, the layout and the layer test — plan part A 🎯 first

**Purpose**: the words, the two folders and the guard. No code moves and
nothing a person, an agent or the operator sees changes.

- [ ] T001 [US1] ADR 0043 in `docs/decisions/0043-features-and-a-core.md` (status Proposed; amends ADRs 0019 and 0041). It becomes Accepted only when the household has read it; no task after Phase 1 starts before that.
- [ ] T002 [P] [US1] `specs/037-features-and-core/vocabulary.md`: every term of spec FR-001, each with one example from today's code. Check each example against the code on the day it merges.
- [ ] T003 [US2] Test first in `crates/sesh-cli/tests/principles.rs`: `PARTS` (plan.md "The layer test"), assigning every file under `gw/` to the core or one feature by plan.md's table, and `every_gateway_file_is_core_or_one_feature`. It fails until every file is assigned; files plan.md lists as not placed are assigned to the core for now, each with a comment saying so.
- [ ] T004 [US2] Test first in the same file: `the_core_names_no_feature_and_no_feature_names_another`, with `KNOWN` empty, and `a_new_violation_fails` on a made-up source. See it fail on today's code, naming each violation.
- [ ] T005 [US2] Fill `KNOWN` from T004's output, one entry a `(file, feature named)`, grouped under a comment for the private route it belongs to (the call path and tasks; the relay and memory, files, the browser, tasks; `main.rs`'s jobs; the `Gateway` struct's fields; `connectors/mod.rs` and its file sources). Add `the_known_violations_only_shrink` with its constant set to `KNOWN.len()`.
- [ ] T006 [US2] The layout: `gw/core/mod.rs` and `gw/features/mod.rs`, each holding only a module comment that states its rule (spec FR-004, FR-005) and points at vocabulary.md; both declared in `gw/lib.rs` and assigned in `PARTS`. Nothing else moves.
- [ ] T007 [P] [US2] `make check` runs the layer test (it is part of the `sesh-cli` tests already; confirm, and add nothing if so).
- [ ] T008 [P] [US1] `AGENTS.md`: a short paragraph naming the two parts, the layer test and vocabulary.md, and the rule that `KNOWN` only shrinks. The "feature NNN" to "spec NNN" wording change (spec FR-002) is **not** made here.

**Checkpoint**: `make check` passes; the list of what is wrong is in
the repository and can't grow.

---

## Phase 2: The kernel's entry point — plan part B (sketch)

**Goal**: one function runs an action for an actor (agent, person,
operator): authorise, derive the owner, gate, audit before a change,
execute, record. The agent's call path (`gw/calls.rs`) is its first
caller, with no change in behaviour.

- [ ] T009 [US4] Decide open question 1 (the data layer) and record it in ADR 0043 or a new ADR.
- [ ] T010 [US4] Tests first: for each actor, a change with an audit log that refuses writes changes nothing; an operator's action without the admin token is refused and audited; the owner is never an argument.
- [ ] T011 [US4] The action's declaration and the kernel's entry point; `calls::handle_from` and `calls::run_approved` on it. Every existing `calls.rs` test passes unchanged.
- [ ] T012 [US4] The narrowed handles (spec FR-017), first for what memory needs.

## Phase 3: Memory moves — plan part C (sketch) 🎯 the proof of the shape

**Goal**: memory is `gw/features/memory/` with one declaration; each of
its actions has one handler behind its tool, its card and its command.

- [ ] T013 [US3] Decide open question 2 (deferred work), which memory's backfill and the index's worker need.
- [ ] T014 [US3] Test first: the gateway builds with memory's registry line removed (spec FR-008); the layer test's entries for memory are gone.
- [ ] T015 [US3] [US4] Memory's declaration, tools and actions; its card and page handlers and its admin routes become the same actions through the kernel. `memory_stack` passes unchanged.
- [ ] T016 [US3] Settle what plan.md lists as not placed where memory meets it: the index, and the lists that name memory.

## Phase 4: Hooks — plan part D (sketch)

**Goal**: the closed list of hooks, each replacing its private routes
(spec FR-019 to FR-023).

- [ ] T017 [US5] Decide open questions 3 and 4 (an unanswered ask; an informing effect with nobody present).
- [ ] T018 [US5] Tests first: a test feature that declares every hook sees each run; each hook's contract is enforced (bounded untrusted text; "carry on" or "already done" only; effects only).
- [ ] T019 [US5] Before a turn: memory's profile and recall, and the files block, come from hooks; `runtime/src/recall.js` stops calling memory, and the runtime's budget (spec 030) still tells the memory block apart.
- [ ] T020 [US5] Before and after a call: `calls.rs` names no feature.
- [ ] T021 [US5] Session start and after a turn: the relay names no feature; `Gateway.remembered` and `browser.in_use` go; effects and notices are the kernel's types.
- [ ] T022 [US5] Housekeeping: `main.rs` starts jobs from the registry, under one supervisor that reports to `sesh doctor`.

## Phase 5: The scheduler is the core's — plan part E (sketch)

- [ ] T023 [US7] Tests first: a step of a run is recorded with the `task` feature's registry line removed.
- [ ] T024 [US7] The scheduler in the core, recording steps itself; `schedule` and `task` as features that hand it work. `schedule_stack` and `task_stack` pass unchanged.

## Phase 6: The other features move — plan part F (sketch)

One pull request each, each with the check of spec FR-008 and its stack
test: files, docs, feeds, the browser (the first session), the test
connectors.

- [ ] T025 [US3] files. T026 docs. T027 feeds. T028 browser. T029 the test connectors.
- [ ] T030 [US3] The `Gateway` struct holds no feature's field; `KNOWN` is empty (spec SC-002).

## Phase 7: Four features in place of search and geo — plan part G (sketch)

- [ ] T031 [US6] Decide the four names (proposed: `web`, `wiki`, `weather`, `places`).
- [ ] T032 [US6] Tests first: the registry and `sesh_core::CONNECTOR_NAMES` serve the four names and neither `search` nor `geo`; the component map has one entry a service.
- [ ] T033 [US6] The four features, each with its seam, its effects and its adversarial eval task (`AGENTS.md`'s rules for a new connector); the stub's scripts, the eval suite (`SUITE_VERSION` bumped) and what an existing `agents.toml` listing `search` or `geo` gets.

## Phase 8: Words and documents (sketch)

- [ ] T034 [US1] "feature NNN" becomes "spec NNN" in `AGENTS.md` and the constitution's workflow (a PATCH amendment), and in the spec templates.
- [ ] T035 `docs/architecture/solutions-architecture.md` describes the two parts; ADR 0043's status and any later ADRs for the open questions.

## Follow-ups (not this spec)

- The CI and test-tier changes.
- The architecture diagram's redraw.
- Renaming the other crates.

## Dependencies

Phase 1 stands alone and blocks everything. Phase 2 blocks 3; 3 blocks
4 and 6; 4 blocks 5. Phase 7 needs only Phase 2 and can go any time
after it. Phase 8 is last.
