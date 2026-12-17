# Tasks: Checked ReAct and one model

Each numbered part is one PR, its tests written first and seen failing.
No part starts until the person has reviewed this spec. Phase 0 comes
first; each later part must move its success criterion on the eval's
goal tasks, or it is dropped.

## Phase 0: measure (no change to how goals run)

- [ ] T001 Eval goal tasks (FR-090, FR-091): 8 to 12 goal tasks in
  `eval/suite.rs`, fakes that fail, return nothing, repeat, inject and
  need an approval part way; 3 or more quick lookups that must not
  become goals; each labelled with its smallest finishing tier; scores
  for finished correctly, finished falsely, loops, runs, actions and
  tier.
- [ ] T002 Baseline (FR-092): run on main, on the stub and on the
  reference Mac's model; sort failures into the spec's three causes;
  record the numbers in research.md and set SC-001's target. Needs the
  reference Mac.
- [ ] T003 Update this spec and ADR 0088 from the baseline; reorder
  phases 1 and 2 if the numbers say so.

## Phase 1: the observation gate

- [ ] T010 Envelope for failed, waiting and empty (FR-010 to FR-013):
  tests first that each closed reason reaches the agent as a tool error
  in fixed words; features declare "empty"; the conformance walk draws
  every envelope with hostile content after it.
- [ ] T011 Repeats and early stop (FR-015): tests first that a repeat
  names its earlier step and the third ends the run stalled; the
  `observations` table.
- [ ] T012 Cut and shape (FR-014, FR-017).
- [ ] T013 Outside text and taint (FR-016, FR-018): tests first that an
  inject task's change asks under a standing rule after a flagged
  result, and that the flag never repeats the words.

## Phase 2: the ledger

- [ ] T020 A schedule starts work (FR-050 to FR-053): the goal feature
  declares it starts goals; a schedule names no feature; tests that a
  goal-sized occurrence starts a goal from the approved plan.
- [ ] T021 Plan and facts, recited (FR-030, FR-032): tables and typed
  actions; another owner's plan and facts refused (negative test).
- [ ] T022 Structured checkpoint and evidence ticks (FR-033, FR-034):
  tests that a tick citing another goal's, a failed, or another
  action's entry is refused.
- [ ] T023 Done check and status line (FR-036): "finished without
  checking" names open steps.
- [ ] T024 Stalls, replan and the stuck card (FR-035, FR-037).

## Phase 3: extend

- [ ] T030 The observation note as a typed field (FR-019), with
  structured output where the inference server offers it.
- [ ] T031 Plan at intake, approvals on the start card (FR-031,
  FR-040 to FR-043): carry #221's `run_source` rules, parser, choices
  and card from its kept branch; tests that a bound rule ends with its
  goal and that taint overrides it.
- [ ] T032 Optional done judge, only if T002 or later evals show
  proof-by-record misses claims code can't test.
- [ ] T033 Size and route (FR-001 to FR-006): the sizing call, the score
  and tiers, the backstop; tier defaults from T001's labels; SC-005,
  SC-006.
- [ ] T034 Playbooks (FR-060 to FR-065): table, searchable kind, done
  card's offer, "Same as last time", marking; another owner's playbook
  refused (negative test).

## With the parts that need them

- [ ] T090 `specs/037-features-and-core/vocabulary.md`: the one model's
  terms (with T020).
- [ ] T091 `contracts/core.md`, `docs/architecture/solutions-architecture.md`
  and the diagram (with T010, T031 and T034).
- [ ] T092 `make screenshots` for each new card.
