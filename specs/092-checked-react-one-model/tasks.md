# Tasks: Jobs

Each numbered part is one PR, its tests written first and seen failing.
No part starts until the person has reviewed this spec. Phase 0 comes
first; each later part must move its success criterion on the eval's
long tasks, or it is dropped.

## Phase 0: clear the ground, then measure

- [x] T000 Remove the `goal` feature (ADR 0088 d9), its fake, eval task,
  stack seeding and screenshots, `Goal` from runs, the identity block
  and memory's places, and the dead code only it read (`repeat_safe`,
  the kernel's cross-run "already made" check, `cx.waiting`,
  `cx.record_status`). ADR 0030 is marked superseded. Done first, so
  nothing after it is built beside the old model.
- [ ] T001 Eval long tasks (FR-090, FR-091): 8 to 12 long tasks in
  `eval/suite.rs`, fakes that fail, return nothing, repeat, inject and
  need an approval part way; 3 or more quick lookups that must not
  become long; each labelled with its smallest finishing size; scores
  for finished correctly, finished falsely, loops, runs, actions and
  size.
- [ ] T002 Baseline (FR-092): run on main after T000, before any job
  part, on the stub and on the reference Mac's model; sort failures into the
  spec's three causes; record the numbers in research.md and set
  SC-001's target. Needs the reference Mac.
- [ ] T003 Update this spec and ADR 0088 from the baseline; reorder
  phases 1 and 2 if the numbers say so.

## Phase 1: the observation gate

- [ ] T010 Envelope for failed, waiting and empty (FR-030 to FR-033):
  tests first that each closed reason reaches the agent as a tool error
  in fixed words; features declare "empty"; the conformance walk draws
  every envelope with hostile content after it.
- [ ] T011 Repeats and early stop (FR-035), per run until jobs exist:
  tests first that a repeat names its earlier step and the third ends
  the run stalled; the `observations` table.
- [ ] T012 Cut and shape (FR-034, FR-037).
- [ ] T013 Outside text and taint (FR-036, FR-038): tests first that an
  inject task's change asks under a standing rule after a flagged
  result, and that the flag never repeats the words.

## Phase 2: jobs

- [ ] T020 Every chat turn is a quick job (FR-001, FR-002, FR-004 to
  FR-006, FR-020): `core/jobs/`, the `jobs` table, a run's source is a
  job; another owner's job refused (negative test); nothing the person
  sees changes.
- [ ] T021 Planning and size (FR-010 to FR-013): the planning call, the
  parser carried from #221, the size read in code; quick on any failure
  or past the budget; size defaults from T001's labels; SC-005, SC-006.
  Working jobs follow their recited plan and report steps (FR-021,
  FR-040, FR-041).
- [ ] T022 The start card and approvals (FR-003, FR-050 to FR-052,
  FR-054): carry #221's bound rules, choices and card from its kept
  branch; tests that a bound rule ends with its job, that taint
  overrides it, and that no agent tool starts or resizes a job.
- [ ] T023 Long jobs (FR-022 to FR-024, FR-040 to FR-042, FR-045,
  FR-046, FR-080, FR-081): one step per run, recited; `job_report`;
  evidence ticks; the done check and "finished without checking"; tests
  that a tick citing another job's, a failed, or another action's entry
  is refused.
- [ ] T024 Stalls, replan and the stuck card (FR-043, FR-044).
- [ ] T025 The backstop (FR-047): a quick or working job that runs out
  offers the start card with its plan and facts.
- [ ] T026 The plan card (FR-048): the `Tracker` block in the card
  model (`render.rs`, `style.css`, fixtures, the hostile-text walk);
  the card on working and long jobs, polling until the job ends; tests
  that a step's state comes only from `job_steps` and that a quick job
  shows no card.

## Phase 3: extend

- [ ] T030 Schedules make jobs (FR-014, FR-053, FR-060 to FR-063): the
  schedule feature declares a source of jobs and holds a template id; a
  long schedule's jobs start with its approvals and no start card.
- [ ] T031 The observation note as a typed field (FR-039), with
  structured output where the inference server offers it.
- [ ] T032 Playbooks (FR-064, FR-070 to FR-074): templates of kind
  playbook, searchable kind, done card's offer, "Same as last time",
  marking; another owner's playbook refused (negative test).
- [ ] T033 Optional done judge, only if T002 or later evals show
  proof-by-record misses claims code can't test.

## With the parts that need them

- [ ] T090 `specs/037-features-and-core/vocabulary.md`: job, size, step,
  template and playbook; goal as the person's word (with T020 and
  T023).
- [ ] T091 `contracts/core.md`, `AGENTS.md`'s feature list,
  `docs/architecture/solutions-architecture.md` and the diagram (with
  T010, T020, T023 and T032).
- [ ] T092 `make screenshots` for each new card.
