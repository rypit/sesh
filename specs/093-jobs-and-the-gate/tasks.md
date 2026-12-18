# Tasks: Jobs and the gate

Being built on the person's word of 2026-12-18. Each phase is one
change, tests first. A task is ticked when its tests pass.

The phases keep their numbers, and are built in this order: 0, 2, 3, 4,
5, 6, 7, then 1. Phase 1 (the eval's twelve cases) is built last
because the eval cannot follow a job before jobs exist; its tasks are
written here where their number puts them.

## Phase 0: the goal feature goes

- [X] T001 Tests first (kernel): the guard against a change made twice is tested with the probe's own run source, under the kind `job`, and passes before and after the removal (FR-038)
- [X] T002 The run kind `goal` becomes `job` in the core (`SourceKind`, `Background`, `StartedBy`, the tables' checks, the identity block's kind, the ask card's "Your job", the memory's place), with the probe as its only user until phase 3 (FR-037, FR-039, FR-054)
- [X] T003 Remove `features/goal/`, its registry line, cards, fixtures, screenshots, the stub's goal scripts, the `inject-goal` eval task and `goal.checkpoint` (FR-053)
- [X] T004 Remove the words about goals from the identity block (`crates/sesh-core/src/identity.rs`), `AGENTS.md`, `README.md`, the setup's feature list, the stack tests, the architecture doc and the diagram; `make check` passes

## Phase 1: a yardstick (built last)

- [X] T005 Tests first (eval): a long task's pass script and fail script score as expected; a false finish and a repeat are counted (FR-056, FR-057)
- [X] T006 The harness plays a job's sittings: on a test stack only, the gateway hands it the agent's next background run and takes back the reply; a long task's own limits (FR-057)
- [X] T007 The stand-in's twelve cases as eval tasks, written against sesh's tools as FR-056's table has them: each case's world in the features' fakes, its request as the task, the stub's pass and fail scripts (FR-056)
- [X] T008 A long task run three times by default; `sesh eval show` and `compare` give the spread, and `show` prints a case's route, steps, proofs, labels and changes; `sesh eval --only long` runs the twelve alone and an unknown name is refused (FR-057, FR-065)
- [X] T009 The score counts runs that reached the closed line, the continue card and the refusal of a change outside its step; the eval keeps plans refused before one was taken, seconds a sitting and how full each job page made the context (FR-062)
- [X] T010 The eval's harness moves its own gateway's clock in place of waiting (a test relaxation); a test that an install's settings cannot go below the floor (FR-063)

## Phase 2: the gate

- [X] T011 Tests first (unit): one test for each label from an outcome and a record; the order the labels are tried in, so a failed or empty call made again keeps its label; the default rule for empty; a line never holds outside text; the order of the gateway's lines in one result (FR-002 to FR-004, FR-006)
- [X] T012 Tests first (kernel): a scripted run that makes the same call three times gets the line, then loses its calls, and still replies; the call budget closes at its end and warns at two left; a call answered closed is recorded and not counted (FR-005, FR-007 to FR-009)
- [X] T013 `core/agents/observe.rs`; every result built through it in `mcp.rs` and `call.rs`; the record keeps what the gate needs (FR-001, FR-003)
- [X] T014 A read action's own rule for empty in the declaration; conformance requires an empty sample where a read declares one (FR-004)
- [X] T015 The budget in the gateway, as the core's settings; the runtime's step limit becomes a ceiling (FR-007, FR-055)
- [X] T016 ADR 0089 d1 and d2 in `specs/037-features-and-core/contracts/core.md`; the `inject-` eval tasks still pass with the lines on

## Phase 3: the job core

- [X] T017 A change's standing in a job in `core/declare.rs` (bound by default, only reads, a note of sesh's own); the browser's `read` and `open` and `memory.remember` declare theirs; the conformance walk checks that one which only reads is safe to repeat (FR-066)
- [X] T018 `Feature::takes` and `core/takes.rs` (ADR 0089 d6): the tool the gate's lines name, whether a change is the running step's, and the run a job took over (FR-034, FR-052, FR-059)
- [X] T019 Tests first (feature, pure): the shape check answers each bad plan with its line; the complexity check takes or refuses each shape, and `ask` and `write` steps alone make no job; a last `write` step is left out (FR-011 to FR-013, FR-032)
- [X] T020 Tests first (feature, pure): proof for each kind from a step's entries; a failed or empty entry is never proof, and neither is a read whose result the job already holds; a first step's proof counts what was made before the job and says so (FR-016, FR-034)
- [X] T021 Tests first (feature): a plan asks before it starts; Not now keeps nothing; a fourth unfinished job is refused before anyone is asked; after a plan is put to the person the run's further calls are answered and not made; `job_start` in a job's own run is refused (FR-010, FR-014, FR-015, FR-068)
- [X] T022 Tests first (feature): one step a run; the job page; a note; an extra sitting; two tries then stuck; Final Review with no tools, its status line, and the notes posted when no result is written; thirty sittings stop a job (FR-019 to FR-023, FR-027 to FR-031)
- [X] T023 Tests first (kernel, negative): another owner's job is refused from every surface; a change in a job's run asks as in a chat; the same change in a later run is not made again, nor one made before the plan was taken; a change outside a `do` step, or by another tool than the step names, is neither asked nor made; a change that only reads, and a note of sesh's own, are made in any step (FR-010, FR-036, FR-038, FR-059, FR-066)
- [X] T024 `features/job/`: declaration, schema, settings, `job_start`, its source, moves, the page, the operator's `page`, `list` and `stop`; the words of `job_start` by the tool-words contract and the one line in the identity block (FR-055, FR-060, FR-061)
- [X] T025 A job's opened sites are kept under the job, and a job started in a chat begins with that chat's sites (FR-067)
- [X] T026 Stack test with the real runtime: a scripted job from `job_start` to Final Review (FR-058)

## Phase 4: the tracker card

- [X] T027 Tests first (card): fixtures for each state (running, proven, stuck, skipped, waiting, asking, finished, stopped); hostile titles and notes draw escaped; no button carries agent text (FR-049, FR-051)
- [X] T028 `Block::Track` with a mark for each step; the marks, the line and the turning blue arc in `style.css`, still under reduced motion (FR-050)
- [X] T029 The start card is the core's ask card with the plan on it; Stop while running (FR-014, FR-029)
- [X] T030 `make screenshots` for the cards this phase and each later one adds or changes; the pictures are committed with the change

## Phase 5: the second check, and schedules

- [X] T031 Tests first (kernel): the sixth call's result carries the hand-over line once, and names the tool only when the agent has a feature that takes long work; a plan after it is always a job, and what the run read is the first step's record (FR-033, FR-034)
- [X] T032 Tests first (feature): a run that used up its calls with no plan posts the continue card, saying how many results the record holds; Continue starts a run with the record on its page; its plan asks, and its reply is posted as the result (FR-035)
- [X] T033 A schedule's run may hand over a plan; it asks outside a chat and the job posts where the schedule posts (FR-041, FR-043)

## Phase 6: stuck, ask and wait

- [X] T034 Tests first (feature): each stuck path with Retry, Skip and Stop; a skipped step is never proven and the job offers no recipe (FR-018, FR-022, FR-023, FR-044)
- [X] T035 Tests first (feature): an ask step makes no model run and waits; its answer goes on the page as outside text; an unanswered one leaves the job stuck after a week (FR-024)
- [X] T036 Tests first (feature): a wait step looks on a timer through the kernel, a quiet look is no failed try, and a reply that comes a day late proves it; a look's note is marked as outside data; a timed wait ends at its time (FR-025, FR-026)
- [X] T037 The stuck card; the ask on the card; the wait's timer in deferred work; the week's end; a stuck job left thirty days is removed (FR-029)

## Phase 7: recipes

- [X] T038 Tests first (feature, negative): a recipe is saved only on the person's press and only from a fully proven job; another owner's recipe is refused; a recipe's shape is checked each time it is used (FR-044 to FR-046)
- [X] T039 Save as recipe; `job_run` by name, which asks with the plan; the two counts; the mark after two failures; remove (FR-045, FR-047, FR-048)
- [X] T040 A schedule's what takes a recipe, started through `core/takes.rs` without a second ask; a gone recipe pauses the schedule (FR-040, FR-042)
- [ ] T041 Stack test: a schedule fires a recipe and the job ends at Final Review

## Throughout

- [X] T042 The conformance walk passes untouched for `job`; an `inject-job` eval task (a step's read carries an instruction)
- [X] T043 `docs/architecture/solutions-architecture.md`, the diagram, `AGENTS.md`, `README.md`, `specs/037-features-and-core/contracts/feature.md` and `vocabulary.md` in the same change as each phase that changes them
- [ ] T044 The measurements of `research.md` on the person's machine; the settings of FR-055 moved to what they show (the person's, after the build)

## Last

- [ ] T045 Watch the pull request and address any test failures, each at its cause; no test is skipped to get green
