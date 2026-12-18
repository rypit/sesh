# Tasks: Jobs and the gate

Draft. None is started; the person says when. Each phase is one change,
tests first.

## Phase 0: the goal feature goes

- [ ] T001 Tests first (kernel): the guard against a change made twice has a test that does not depend on the goal feature (a probe source), and it passes before and after the removal (FR-038)
- [ ] T002 Remove `features/goal/`, its registry line, cards, fixtures, screenshots, eval tasks and `goal.checkpoint` (FR-053)
- [ ] T003 Remove the goal's run kind from the core, keeping `already_made` and `repeated` behind the probe; `so_far` stays for a follow-up run (FR-054)
- [ ] T004 Remove the words about goals from the runtime's instructions, `AGENTS.md`, `README.md`, the architecture doc and the diagram; `make check` passes

## Phase 1: a yardstick

- [ ] T005 Tests first (eval): a long task's pass script and fail script score as expected; a false finish and a repeat are counted (FR-056, FR-057)
- [ ] T006 The stand-in's twelve cases as eval tasks: each case's world in the features' fakes, its request as the task, its own limits, and which action plays each stand-in tool that sesh has no action for; written against sesh's tools as FR-056's table has them; the eight that need no job (weather, dinner, plumbers, electricians, store, send, pancakes, manual) with pass and fail scripts now, the four that need one (quote, visit, prices, parts) scored as failing until phase 3 (FR-056)
- [ ] T007 Each task run several times; `sesh eval show` and `compare` give the spread (FR-057)

## Phase 2: the gate

- [ ] T008 Tests first (unit): one test for each label from an outcome and a record; the order the labels are tried in, so a failed or empty call made again keeps its label; the default rule for empty; a line never holds outside text (FR-002 to FR-004, FR-006)
- [ ] T009 Tests first (kernel): a scripted run that repeats a call three times gets the line, then loses its calls, and still replies; the call budget closes at its end and warns at two left; once closed, only `job_start` or a reply works, and the closed line names the tool only where a feature takes long work (FR-005, FR-007 to FR-009)
- [ ] T010 `core/agents/observe.rs`; every result built through it in `mcp.rs` and `call.rs` (FR-001)
- [ ] T011 A read action's own rule for empty in the declaration; conformance requires an empty sample for every read action (FR-004)
- [ ] T012 The budget in the gateway; the runtime's step limit becomes a ceiling (FR-007)
- [ ] T013 ADR 0089 d1 and d2 in `contracts/core.md`; an `inject-` eval task still passes with the lines on

## Phase 3: the job core

- [ ] T014 Tests first (feature, pure): the shape check answers each bad plan with its line; the complexity check takes or refuses each shape, and `ask` and `write` steps alone make no job; a last `write` step is left out (FR-011 to FR-013, FR-032)
- [ ] T015 Tests first (feature, pure): proof for each kind from a step's entries; a failed or empty entry is never proof, and neither is a read whose result the job already holds, whatever its arguments; a first step's proof counts what was made before the job and says so, and a change made before the plan was taken is not made again (FR-016, FR-034, FR-038)
- [ ] T016 Tests first (scenario files): the twelve cases of the stand-in as job pages, with the held results on each page with scripted calls and the marks expected (FR-019 to FR-023, FR-027)
- [ ] T017 Tests first (kernel, negative): another owner's job is refused from every surface; a change in a job's run asks as in a chat; the same change in a later run is not made again; a change outside a `do` step, or by another tool than the step names, is neither asked nor made; a change that only reads, and a note of sesh's own, are made in any step; a job asks about a site once across its sittings (FR-010, FR-036, FR-038, FR-059, FR-066, FR-067)
- [ ] T018 `features/job/`: declaration, schema, `job_start`, one step a run, the note, extra sittings, two tries, Final Review, the status line
- [ ] T019 `SourceKind::Job`; the guard asks about a job; `sesh job page|list|stop`
- [ ] T020 Stack test with the real runtime: a scripted job from `job_start` to Final Review (FR-058)

## Phase 4: the tracker card

- [ ] T021 Tests first (card): fixtures for each state (not started, running, proven, stuck, skipped, waiting, finished); hostile titles and notes draw escaped; no button carries agent text (FR-049, FR-051)
- [ ] T022 `Block::Steps` with a state for each step; the marks, the line and the turning blue arc in `style.css`, still under reduced motion (FR-050)
- [ ] T023 The start card with Start and Not now, per decision 1 (FR-014); Stop while running (FR-029)
- [ ] T024 `make screenshots`; the person commits the pictures

## Phase 5: the second check, and schedules

- [ ] T025 Tests first (kernel): a run that reaches six calls gets the hand-over line, and only when the agent has a feature that takes long work; a plan after it is always a job, and what the run read is the first step's record (FR-033, FR-034)
- [ ] T026 Tests first (card): a chat's run that used up its calls with no plan posts the continue card, under the reply if there is one, saying how many results the record holds; Continue starts a run with the record on its page (FR-035)
- [ ] T027 `Feature::takes` and `core/takes.rs` (ADR 0089 d6)
- [ ] T028 A schedule's run may hand over a plan; the job posts where the schedule posts (FR-041, FR-043)

## Phase 6: stuck, ask and wait

- [ ] T029 Tests first (scenario files): each stuck path with Retry, Skip and Stop; a skipped step is never proven and the job offers no recipe (FR-018, FR-022, FR-023, FR-044)
- [ ] T030 Tests first (feature): an ask step makes no model run and waits; a wait step looks on a timer through the kernel, a quiet look is no failed try, and a reply that comes a day late proves it; a look's note is marked as outside data (FR-024 to FR-026)
- [ ] T031 The stuck card; the ask on the card; the wait's timer in deferred work; the week's end

## Phase 7: recipes

- [ ] T032 Tests first (feature, negative): a recipe is saved only on the person's press and only from a fully proven job; another owner's recipe is refused; a recipe's shape is checked each time it is used (FR-044 to FR-046)
- [ ] T033 Save as recipe; `job_run` by name; the two counts; the mark after two failures; remove (FR-045, FR-047, FR-048)
- [ ] T034 A schedule's what takes a recipe; a gone recipe pauses the schedule (FR-040, FR-042)
- [ ] T035 Stack test: a schedule fires a recipe and the job ends at Final Review

## Throughout

- [ ] T036 The conformance walk passes untouched for `job`; an `inject-job` eval task (a step's read carries an instruction; a recipe's step carries one)
- [ ] T037 `docs/architecture/solutions-architecture.md` and the diagram in the same change as each phase that changes what talks to what
- [ ] T038 The measurements of `research.md` on the person's machine; the settings of FR-055 moved to what they show
- [ ] T039 The words of `job_start` and the one line in the agent's instructions, by the tool-words contract; the eval task whose answer can only come later fails on a promise with no job (FR-056, FR-060, FR-061)
- [ ] T040 Tests first (eval): the pass and fail scripts of quote, visit, prices and parts score as expected; the score counts runs that reached the closed line, the continue card and the refusal of a change outside its step (FR-056, FR-062)
- [ ] T043 A change's standing in a job in `core/declare.rs` (bound by default, only reads, a note of sesh's own); the browser's `read` and `open` and `memory.remember` declare theirs; the conformance walk checks that one which only reads is safe to repeat (FR-066)
- [ ] T044 The eval keeps plans refused before one was taken, seconds a sitting and how full each job page makes the context (FR-062)
- [ ] T042 Tests first (CLI): `sesh eval --only long` runs the twelve cases alone and an unknown name is refused; `sesh eval show` prints a case's route, steps, proofs, labels and changes (FR-065)
- [ ] T041 The eval's own stack shortens a wait (a look every few seconds, an hour a second); a test that an install's settings cannot go below the floor (FR-063)
