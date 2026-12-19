# Tasks: Big jobs and one approval for many changes

Built on the owner's word of 2026-12-19 ("Can we take it through
speckit flow to pr with all checks passing?"). Each phase tests first.
A task is ticked when its tests pass.

## Phase 1: the documents

- [X] T001 spec.md, plan.md, tasks.md, checklists/requirements.md
- [X] T002 ADR 0098 (amends ADR 0089 d5, ADR 0069), AGENTS.md's contacts rule

## Phase 2: a script's budget in a job

- [X] T003 Tests first (agent surface): a capability issued for a job's run takes `job_max_calls` calls; one for a chat's run takes `max_calls` (FR-008)
- [X] T004 `GatewaySettings::job_max_calls`, `job_deadline_secs` with their bounds; the capability keeps its own limit; `execute` issues a job's run the job's budget (FR-008)

## Phase 3: listing

- [X] T005 Tests first (runs tier): a job's run calls a listed change three times, nothing is made, each answer says listed with its count; the same call twice is one row; a chat's run asks; a rule's refusal refuses; the 501st is refused (FR-001 to FR-003)
- [X] T006 `InJob::Listed`; `list_rows`; `core/lists.rs`; the gate lists in a job's run (FR-001 to FR-003)

## Phase 4: closing a list

- [X] T007 Tests first (runs tier): the run's end makes one ask for the list, its rows' "before" kept, the run ends waiting, the job waits; a run with no rows makes none (FR-004)
- [X] T008 The scheduler closes a background run's list before it reads the run's pending ask (FR-004)

## Phase 5: the list card

- [X] T009 Tests first (card): a list's card shows every row ticked, a row with no "before" unticked with its line, hostile text escaped, no standing rule; a fixture for the gallery (FR-005)
- [X] T010 `Block::Ticks`, its drawing and style; `card.js` sends the ticked values; `cards/list.rs`; `make screenshots`

## Phase 6: making a list

- [X] T011 Tests first (runs tier): a yes with rows unticked makes only the ticked; a row whose before changed is skipped; a no makes nothing; the entry is settled done with its count; the job's next run proves the step; a later same call is already done (FR-006, FR-007)
- [X] T012 `Kernel::answer` makes a list's ticked rows; `already_made` reads made rows; the sweep deletes ended lists' rows after 30 days (FR-006, FR-007, FR-009)

## Phase 7: contacts and words

- [X] T013 Tests first (feature): contacts add and change are `Listed`; the conformance walk passes untouched (FR-010)
- [X] T014 `job_start`'s words (FR-011); `specs/037-features-and-core/contracts/core.md`; `docs/architecture/solutions-architecture.md`

## Last

- [ ] T015 `make check`; the draft pull request with every decision and trade-off; watch it and fix each failure at its cause
