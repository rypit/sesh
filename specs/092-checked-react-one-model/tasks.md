# Tasks: Jobs

Each numbered part is one commit, its tests written first and seen
failing; the person reviewed this spec and asked for the build on
2026-12-17. Phase 0 comes
first; each later part must move its success criterion on the eval's
long tasks, or it is dropped.

## Phase 0: clear the ground, then measure

- [x] T000 Remove the `goal` feature (ADR 0088 d9), its fake, eval task,
  stack seeding and screenshots, `Goal` from runs, the identity block
  and memory's places, and the dead code only it read (`repeat_safe`,
  the kernel's cross-run "already made" check, `cx.waiting`,
  `cx.record_status`). ADR 0030 is marked superseded. Done first, so
  nothing after it is built beside the old model.
- [x] T001 Eval long tasks, part 1 (FR-090): 8 to 12 long tasks in
  `eval/suite.rs` and the fakes they need, which fail, return nothing,
  repeat, inject and need an approval part way; 3 or more quick lookups
  that must not become long; each labelled with its smallest finishing
  size.
- [x] T001b Eval long tasks, part 2 (FR-091): scores for finished
  correctly, finished falsely, loops, runs, actions and size against
  the label, in `sesh eval show` and `compare`.
- [ ] T002 Baseline (FR-092): run on main after T000, before any job
  part, on the stub and on the reference Mac's model; sort failures
  into the spec's three causes; record the numbers in research.md and
  set SC-001's target. Needs the reference Mac.
- [ ] T003 Update this spec and ADR 0088 from the baseline; reorder
  phases 1 and 2 if the numbers say so.

## Phase 1: the observation gate

- [x] T010 Envelope for failed, waiting and empty (FR-030 to FR-033):
  tests first that each closed reason reaches the agent as a tool error
  in fixed words, by a tool call and through `execute`'s `/call`; the
  envelope carries the record entry id; features declare "empty"; the
  conformance walk draws every envelope with hostile content after it.
- [x] T011 Repeats and early stop (FR-035), per run until jobs exist:
  tests first that a repeat names its earlier step and that from the
  third every call is refused and the run's end is recorded stalled;
  the `observations` table keyed by run (`observations.job` comes in
  T020; `observations.note` at most 300 characters).
- [x] T012 Cut and shape (FR-034, FR-037): the existing caps say they
  cut; features may declare their result's fields.
- [x] T013 Outside text and taint (FR-036, FR-038): tests first that an
  inject task's change asks under a standing rule after a flagged
  result, that a change declared never to ask is unchanged, and that
  the flag never repeats the words.

## Phase 2: jobs

- [ ] T020 Every chat turn is a quick job (FR-001, FR-002, FR-004 to
  FR-006, FR-020): `core/jobs/`, the `jobs` table, `runs.job`,
  `observations.job`; a run's source is a job; `job` reserved beside
  `execute` and `core`; another owner's job refused (negative test);
  nothing the person sees changes.
- [ ] T021 Size check, planning and size (FR-010 to FR-013): the `SIZE`
  and `PLAN` purposes on the channel's text alias, each with its budget; the parser carried from #221 (steps at
  most 12; `job_steps.title` at most 60, `job_steps.about` at most 120,
  `job_steps.check` at most 120), the size read in code; quick on any
  failure or past the budget; size defaults from T001's labels; SC-005,
  SC-006. No change the person sees.
- [ ] T021b Working jobs (FR-021, FR-024, FR-040, FR-041, FR-042):
  the recited plan, `job_report` (`job_facts.key` at most 40,
  `job_facts.value` at most 300, at most 40 per job), evidence ticks
  and `unchecked`.
- [ ] T022 The start card and approvals (FR-003, FR-050, FR-051,
  FR-054): carry #221's bound rules, choices and card from its kept
  branch; each row in the gateway's words, the title only quoted;
  negative tests that a step whose action offers no rule offers only
  "ask each time" and that no agent tool starts or resizes a job.
- [ ] T023 Long jobs (FR-022, FR-023, FR-045, FR-046, FR-052): the
  core as a source of the scheduler's work, with answer and login
  follow-ups; one step per run, recited; tests that a bound rule ends
  with its job and that taint overrides it.
- [ ] T023b The done check for long jobs (FR-041, FR-042): tests that a
  tick citing another job's, a failed, or another action's entry is
  refused; "finished without checking" and its card.
- [ ] T024 Stalls, replan and the stuck card (FR-043, FR-044).
- [ ] T025 The backstop (FR-047): a quick or working job that runs out
  offers the start card with its plan and facts.
- [ ] T026 The plan card (FR-048): the `Tracker` block in the card
  model (`render.rs`, `style.css`, fixtures, the hostile-text walk);
  the card on working and long jobs, polling until the job ends; tests
  that a step's state comes only from `job_steps` and that a quick job
  shows no card.

## Phase 3: extend

- [ ] T030 Schedules make jobs (FR-014, FR-060, FR-062): `templates`,
  `schedules.template`; the schedule feature declares a source of jobs;
  a firing makes a job from its template.
- [ ] T030b Long schedules (FR-053, FR-061, FR-063): `schedule.propose`
  plans through the core's seam; a long template's ask is the start
  card with the timing; its jobs start with its approvals.
- [ ] T031 The observation note as a typed field (FR-039), with
  structured output where the inference server offers it.
- [ ] T032 Playbooks, part 1 (FR-064, FR-070, FR-071, FR-074):
  templates of kind playbook, the core's searchable kind, the done
  card's offer; another owner's playbook refused (negative test).
- [ ] T032b Playbooks, part 2 (FR-072, FR-073): the planning match,
  "Same as last time", marking.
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
