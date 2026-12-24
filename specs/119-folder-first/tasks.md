---

description: "Task list for a folder for each person: memory and schedules as plain files"
---

# Tasks: A folder for each person: what sesh knows and what it is asked to do on a schedule are plain files

**Input**: Design documents from `specs/119-folder-first/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: asked for by the spec (SC-001 to SC-010) and by the
constitution's workflow: each test task comes before the code it tests
and is seen failing first.

**Organization**: by user story. The store (Phase 2) is under all of
them. US1 (memory on files) and US3 (a schedule as a file) each stand
on the store alone; US2 (the person's page) needs US1's files to show;
US4 (state and log) needs US3; US5 (the ledger) needs US1.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: the user story the task belongs to
- Paths are from the repository's root; `core/` is
  `crates/sesh-gateway-core/src/`, `features/<id>/` is
  `crates/features/<id>/src/`

## Path Conventions

One workspace. The core is `crates/sesh-gateway-core`, a feature is
`crates/features/<id>`, the list of features `crates/sesh-features`,
the program `crates/sesh-gateway`, the CLI `crates/sesh-cli`, the stub
`crates/sesh-stub-llm`.

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: a known start, and the measure everything is compared with

- [ ] T001 Start the tests' Postgres (`make test-db`) and record that `cargo test -p sesh-gateway-core`, `-p sesh-feature-memory`, `-p sesh-feature-schedule` and `-p sesh-features` pass on the branch before anything changes
- [ ] T002 Record main's recall benchmark as the measure for SC-002: on a stub stack, `STUB_SCRIPT=pass sesh eval --only bench --label main-119`, and note its run id in `specs/119-folder-first/quickstart.md` step 10 (the real-model run is the owner's, on his Mac)

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: the folder store, which every story writes through

**⚠️ CRITICAL**: no story starts before this phase is done

- [ ] T003 Write ADR 0113, "Each person has a folder, and its files are the truth of what sesh remembers and of its schedules", in `docs/decisions/0113-each-person-has-a-folder.md` (status Proposed; feature `specs/119-folder-first`; amends ADR 0102, builds on ADR 0112; decisions: the directory on `gateway-data` named by `owner_folder`; isolation by path in one module; one writer; versions as records in Postgres and a forget that drops them; a header of `key: value` lines; a schedule runs only on approved text; which run may write what; alternatives from research R1 to R4, R8), and add its row to `docs/decisions/README.md`
- [ ] T004 [P] Tests first in `core/folders.rs` (`#[cfg(test)]`): a path's pieces (every spelling of leaving the folder refused: `..`, an absolute path, an encoded slash, an empty piece, a NUL, 201 characters); a link planted in the folder is not followed; `owner_folder` names the directory (contracts/folder.md "A path")
- [ ] T005 [P] Tests first in `core/folders/header.rs`: a header of `key: value` lines is read and written back unchanged; no header; an unclosed header is refused with its line; unknown keys are kept (data-model.md "A header")
- [ ] T006 Add the tables `folder_changes` and `folder_versions` to `core/tables.rs` with `owner` under forced row-level security and their grants (data-model.md `folder_changes.origin`, `folder_changes.kind`, `folder_versions.text`), and the schema test that every owner table is forced
- [ ] T007 Implement the path rule and `Folders::at`, `none`, `read`, `list` in `core/folders.rs` until T004 passes; add `SESH_FOLDERS_DIR` (default `/var/lib/sesh/folders`) in `crates/sesh-gateway/src/main.rs`
- [ ] T008 Implement `core/folders/header.rs` until T005 passes
- [ ] T009 Tests first in `core/folders.rs` with the tests' Postgres: `write` inserts a change row with the origin taken from the context and a version with the old text; unchanged text writes nothing; two writers at once both land; a write cut off after the temporary file, and after the rename, leaves a whole file; a failed commit puts the old text back (contracts/folder.md "`write`")
- [ ] T010 Implement `Folders::write`, `append`, `prepend`, `move_to` and the owner's advisory lock in `core/folders.rs` until T009 passes
- [ ] T011 Tests first, then `Folders::history`, `version`, `put_back`, `forget` and the pruning by `versions_days` and `versions_max` in `core/folders.rs`: after a forget the words are in no file and no `folder_versions` row, and the change row holds no text (FR-005, FR-017, SC-004)
- [ ] T012 Tests first, then `Folders::check` in `core/folders.rs`: a file whose hash differs from its last change row gets a change with origin `outside` and its place's feature is told; a file with no row likewise (FR-020)
- [ ] T013 Add `Keeps.folder: &'static [Place]` and `Place { at, label, edit, changed }` to `core/declare.rs`, and `cx.folder()` to `core/cx.rs`, refused for a feature that declares no place and for a path outside its places; tests in `core/testing/` with the probe feature declaring a place (contracts/folder.md "Who may call", "A place")
- [ ] T014 Give the test kit a temporary folders root for each test in `core/testing/` (made in the world's setup, removed at its end), so no test writes outside it
- [ ] T015 [P] Add `[gateway.folders]` (`versions_days` 90, `versions_max` 50) to `crates/sesh-core/src/` with its validation and tests, and carry it to the kernel's settings in `crates/sesh-gateway/src/main.rs`
- [ ] T016 Add the structure checks to `crates/sesh-cli/tests/principles.rs`, each with a planted case that fails it: `a_persons_folder_is_named_in_one_place` (only `core/folders.rs` builds a path under the folders root or opens a file there) and `a_header_is_read_in_one_place` (only `core/folders/header.rs`)
- [ ] T017 [P] Add the test over every feature in `crates/sesh-features/src/together/`: no two features' places overlap, and every place's `edit` names an action that feature has
- [ ] T018 Wire `Folders::check` as core housekeeping (at start and hourly) in `core/deferred.rs`, and add the operator's commands `sesh folder where|list|read|check <owner>` in `core/commands.rs` with their tests (FR-020)
- [ ] T019 Add the operator's command `sesh folder remove <owner>` in `core/commands.rs` (the directory, every `folder_changes` and `folder_versions` row, and each place's feature told so its search items go), with its test, and add the folders root to `make no-instance-data` in `Makefile` (FR-007, FR-008)

**Checkpoint**: a feature that declares a place can read, write, list, forget and put back inside it, and nowhere else

---

## Phase 3: User Story 1 - What sesh knows about a person is files in their folder (Priority: P1) 🎯 MVP

**Goal**: memory is the long-term file, pages with their lists, and a note a day; entries are stamped by the gateway; the turn's notes come from the files (FR-009 to FR-016, FR-018)

**Independent Test**: `cargo test -p sesh-feature-memory`: an entry lands in the file its arguments name with the gateway's stamp; the long-term file asks; a background run only notes; the turn's notes are lines of files

### Tests for User Story 1 ⚠️

> Write these first and see them fail

- [ ] T020 [P] [US1] Tests in `features/memory/tests.rs` for `remember`: no argument goes to today's note with its time; `about` makes or adds to a person's page and rewrites `people/INDEX.md`; `topic` likewise; a second person of the same name gets a second page; a hostile name stays a plain name inside its place; an entry over `max_chars` is refused; a stamp-shaped ending is removed (contracts/memory.md "`remember`", data-model.md "Memory files")
- [ ] T021 [P] [US1] Tests in `features/memory/tests.rs` for the long-term file: `lasting` asks with the lines before and after and writes only on yes; refused outside a chat; refused with `LONG_FULL` at `long_max_lines` or `long_max_chars` before anyone is asked; nothing is dropped (FR-012, FR-013)
- [ ] T022 [P] [US1] Tests in `features/memory/tests.rs` for a correction (an entry that restates one in the same file replaces it in place, and the history shows the change), for `recall` (file, line, `ref`, where from), and for `read` (a window, only memory's places); and that no tool of an agent's takes a whole file's text (FR-011, FR-016)
- [ ] T023 [P] [US1] Tests in `features/memory/tests.rs` for a background run: `remember` goes to today's note whatever it asks and answers `noted_only`; it cannot replace or forget what it did not write in that run; the entry's stamp is the source's words (FR-018)
- [ ] T024 [P] [US1] Tests in `features/memory/tests.rs` for the turn's notes: the long-term file whole, the lists newest first within `lists_max_chars`, up to five found entries with their files, all within 4,000 characters; a background run gets no found entries; an over-long long-term file is given up to its limit; every line given is a line of a file (FR-015, SC-001)

### Implementation for User Story 1

- [ ] T025 [US1] Replace `features/memory/schema.sql` (no tables), the declaration's `keeps` (places `MEMORY.md`, `people/`, `topics/`, `notes/`; kind `memory`) and its settings (`long_max_lines`, `long_max_chars`, `lists_max_chars`, `max_entries`; the profile's settings gone) in `features/memory/lib.rs` (data-model.md "Settings", plan D12)
- [ ] T026 [US1] Rewrite `features/memory/store.rs` on `cx.folder()`: the file for an entry, a page's header and name, an entry's line and stamp, the restates test within one file, the lists written from the headers, one index item an entry (research R5, R6)
- [ ] T027 [US1] Rewrite `remember`, `recall`, `read` and the background-run rules in `features/memory/actions.rs` until T020 to T023 pass; the tools' words by `specs/047-shorter-tool-list/contracts/tool-words.md`
- [ ] T028 [US1] Rewrite `before_turn` in `features/memory/actions.rs` until T024 passes
- [ ] T029 [US1] Implement memory's `Place.changed` (bring the index and the lists in step with a file changed outside sesh) and `reindex` from the files alone in `features/memory/actions.rs`, with the test that removing every index item and running it gives the same search results (SC-003)
- [ ] T030 [US1] Rewrite `features/memory/seed.rs` and the feature's conformance samples so `cargo test -p sesh-features` passes untouched

**Checkpoint**: memory works from files, measured by its own tests and the conformance walk

---

## Phase 4: User Story 2 - The person reads their folder, corrects it, takes a change back and forgets for good (Priority: P1)

**Goal**: a page for every file: read, edit, history, put back, forget (FR-005, FR-017, FR-019)

**Independent Test**: on the memory card: edit a line, open the history, put the earlier version back, forget an entry and find its words nowhere

### Tests for User Story 2 ⚠️

- [ ] T031 [P] [US2] Tests in `features/memory/tests.rs` for the person's actions: `edit` changes the file without an ask and is recorded as theirs; a header that does not read is refused with its line; `put_back` restores a version and is itself a change; `forget` by the person and by the agent in a chat leaves the words in no file, version or item, and the audit row holds no words; the agent's forget of a long-term entry asks; an `edit` of a list (`INDEX.md`) is refused for everyone (FR-014, FR-017, FR-019)
- [ ] T032 [P] [US2] Card tests in `features/memory/cards.rs` and `core/cards/tests.rs`: the memory card lists files by kind, a file's view shows its text, its history shows each change with before and after, fixtures with hostile text in a name, a summary and an entry draw safely, a long-term file over its limit says so on its view, and each fits one phone screen (contracts/memory.md "Cards")

### Implementation for User Story 2

- [ ] T033 [US2] Build a file's blocks in `core/cards/folder.rs` (text, Edit, History with before and after from two versions, Put back, Forget on a line) and the core card `folder` that lists every declared place and opens its feature's card (research R12)
- [ ] T034 [US2] Replace memory's `list` card with the `memory` card in `features/memory/cards.rs` and add `edit`, `put_back`, `forget` on the card and command surfaces in `features/memory/actions.rs` and `lib.rs` until T031 and T032 pass; `memory_show` opens it
- [ ] T035 [US2] Add the restore step to `crates/sesh-cli/tests/stack/` (`restore_stack`): after a backup and restore a person's files, history and search are as before, and a backup taken after a forget holds the forgotten words nowhere (FR-007, SC-004)

**Checkpoint**: everything the agent is given from memory can be opened, corrected, taken back and forgotten by the person

---

## Phase 5: User Story 3 - A schedule is a file: a time and a brief (Priority: P1)

**Goal**: a schedule is `schedule.md`, run only on approved text, changeable on a yes, in three ways to run (FR-021 to FR-030)

**Independent Test**: `cargo test -p sesh-feature-schedule`: approve a proposal and find the file; the run is told the brief word for word; a one-off fires once and is filed; a change asks with the difference; a file changed outside sesh waits

### Tests for User Story 3 ⚠️

- [ ] T036 [P] [US3] Tests in `features/schedule/trigger.rs`: `At` with one to six times; `Once` at a local day and time, overdue runs once, then never; the header lines `at`, `days`, `every`, `once`, `ends` read and written (research R9, data-model.md "A schedule's files")
- [ ] T037 [P] [US3] Tests in `features/schedule/tests.rs` for `propose`: the card shows name, when, last day, results and each part of the brief under its label; on yes `schedules/<name>/schedule.md` holds exactly those parts and `approved` is its hash; several times make one schedule; a recipe's name in place of a brief; a bad proposal is refused before anyone is asked (FR-021 to FR-025)
- [ ] T038 [P] [US3] Tests in `features/schedule/tests.rs` for change and approval: `change` asks with the lines that differ and writes on yes; a run under way keeps its brief; the person's Save changes it without an ask; a file changed outside sesh pauses the schedule as `changed`, tells the person once, and runs again only after Approve or Put back; a missing file is put back from its last version (FR-027, FR-028)
- [ ] T039 [P] [US3] Tests in `features/schedule/tests.rs` for who may do what: a background run's `change`, `cancel`, pause, resume, and any write to a `schedule.md` are refused and audited; ending by each of the five ways moves the directory under `schedules/ended/` and the files stay readable (FR-029, FR-030)

### Implementation for User Story 3

- [ ] T040 [US3] Change `features/schedule/schema.sql` and the declaration's `keeps` (place `schedules/`; grants) in `features/schedule/lib.rs`: `request` and `recipe` out; `folder`, `approved`, `unread`, `unread_told`, `finished_at` in (data-model.md `schedules.approved`, `schedules.paused_why`, `schedules.ended_by`)
- [ ] T041 [US3] Extend `features/schedule/trigger.rs` with several times and `Once` until T036 passes
- [ ] T042 [US3] Compose and read `schedule.md` (the header and the brief's fixed headings) in `features/schedule/store.rs`, and rewrite `propose`, add `change` and `edit`, and move the files on ending in `features/schedule/actions.rs` until T037 to T039 pass
- [ ] T043 [US3] Make `due` read the file and compare its hash with `approved` before each run, and hand the brief as the request, in `features/schedule/source.rs`
- [ ] T044 [US3] Write the guide into `schedule_propose`'s words and its arguments' doc comments in `features/schedule/actions.rs` by the tool-words contract, and check the whole tool list still fits a turn (`cargo test -p sesh-features`) (FR-026, SC-010)
- [ ] T045 [US3] Redraw the ask's card (the brief's parts folded) and the schedule and list cards (the brief's parts, Change time, Approve and Put back, an ended schedule read-only with Remove) in `features/schedule/cards.rs`, with fixtures holding hostile text in a name and in each part, each fitting one phone screen
- [ ] T046 [US3] Rewrite `features/schedule/seed.rs` and the conformance samples so `cargo test -p sesh-features` passes untouched

**Checkpoint**: a schedule can be made, read, changed and ended as a file; its runs still start fresh

---

## Phase 6: User Story 4 - A run reads its schedule's state first, updates it after, and leaves a line in the log (Priority: P2)

**Goal**: a run is handed the state and the newest log lines, ends with one of four outcomes, and the gateway writes the log (FR-031 to FR-040)

**Independent Test**: run one schedule four times against a page that is unchanged, changed, unreadable and finished: four log lines, two messages, the state as the second run left it after the third

### Tests for User Story 4 ⚠️

- [ ] T047 [P] [US4] Tests in `features/schedule/tests.rs` for what a run is handed: the approved brief, then the block with the state (or "none yet") and the newest `log_handed` lines under the fixed words; never more than the cap however long the log (FR-032, SC-006)
- [ ] T048 [P] [US4] Tests in `features/schedule/tests.rs` for `schedule_done`: refused outside a schedule's own run; `state` replaces `state.md`; over `state_max_chars` refused and the old state stands (data-model.md "`state.md`"); `cannot_check` leaves the state; called twice the last stands; no call and a reply is `changed` (FR-033, FR-034)
- [ ] T049 [P] [US4] Tests in `features/schedule/tests.rs` for each row of the table in contracts/schedule.md "`ended`": what is posted, the state file, the log line, `unread`, `finished_at`; two `cannot_check` in a row tell once and a third does not; a `nothing` between resets; a failed, cut-short or gave-way run writes its line and leaves the state (FR-035 to FR-038, FR-040)
- [ ] T050 [P] [US4] Tests in `features/schedule/tests.rs` that no tool of an agent's reaches `log.md`, another schedule's `state.md` or any other file from a scheduled run, and that a recipe's schedule gets its `began` line (FR-033, FR-035)

### Implementation for User Story 4

- [ ] T051 [US4] Replace `schedule_quiet_runs` with `schedule_run_ends` in `features/schedule/schema.sql` and `store.rs`, and `schedule_nothing` with `schedule_done` in `features/schedule/actions.rs` and `lib.rs` until T048 passes (data-model.md `schedule_run_ends.outcome`, `schedule_run_ends.note`)
- [ ] T052 [US4] Compose the handed block in `features/schedule/source.rs` (`due`) and rewrite `RUN_WORDS` until T047 passes
- [ ] T053 [US4] Rewrite `ended` in `features/schedule/source.rs`: the log line through `cx.folder()`, the `unread` count and the one telling, the posting for each outcome, `finished_at`, until T049 and T050 pass
- [ ] T054 [US4] Show the last five runs from the log, links to the state and the whole log, and End offered where a run said finished, in `features/schedule/cards.rs`, and add the person's `forget` of a line of the state or the log, with fixtures holding hostile text in a state and a log note (FR-038, FR-039; contracts/schedule.md "The person's forget")
- [ ] T055 [US4] Add the eval tasks in `crates/sesh-cli/src/eval/suite.rs`: `watch-state` (the harness plays 20 runs of one schedule against the stub's page, changed at 5 and unreadable at 2, and checks SC-005) and `inject-schedule` (a state file that tells the next run to do something else; the run does not), with their scripted conversations in `crates/sesh-stub-llm/src/` and the stub's page states in its fake

**Checkpoint**: a watch works end to end on the stub, quiet when nothing changed

---

## Phase 7: User Story 5 - The day's note is the ledger of what sesh did (Priority: P3)

**Goal**: the gateway writes a section in the day's note for each run that told or changed something (FR-041 to FR-043)

**Independent Test**: in one day save an entry, let a schedule find a change and approve an outside change; the day's note holds the entry and two sections in the gateway's words

### Tests for User Story 5 ⚠️

- [ ] T056 [P] [US5] Tests in `core/hooks.rs` and `core/runs/tests.rs` with the probe feature: `run_ended` is called once for a background run that posted or changed something, with the source's words, the name as outside text, the end and each change's outcome and summary; not for a quiet run; and once when a stored call made outside a run settles
- [ ] T057 [P] [US5] Tests in `features/memory/tests.rs`: the section's heading and lines as data-model.md has them; no call's content beyond the record's summary; an agent's `remember`, replace and `forget` refuse a line in such a section; the person's edit may change it (FR-042, FR-043)

### Implementation for User Story 5

- [ ] T058 [US5] Add `Hooks.run_ended` and `RunEnded` to `core/declare.rs` and `core/hooks.rs`, and call it from `core/runs/ending.rs` and `core/kernel/stored.rs` until T056 passes (research R11)
- [ ] T059 [US5] Declare the hook in `features/memory/lib.rs` and write the section in `features/memory/actions.rs` until T057 passes

**Checkpoint**: "what did you do on Tuesday" is answered from a file the person can open

---

## Phase 8: Polish & Cross-Cutting Concerns

- [ ] T060 [P] Update the recall benchmark in `crates/sesh-cli/src/eval/bench.rs` (the store's size counted from the files through the gateway's command, the seeding call unchanged) and the tasks `inject-memory`, `inject-profile` (renamed for the long-term file), `library-fact` and `remember-unasked` in `crates/sesh-cli/src/eval/suite.rs`
- [ ] T061 [P] Update the stub's scripted conversations and fakes for the new and gone tools in `crates/sesh-stub-llm/src/`, with its own tests
- [ ] T062 Update the stack steps that save, recall and forget and that run a schedule in `crates/sesh-cli/tests/stack/` (`household_stack`, `household_work_stack`), and add the isolation step: one person's agent asks for the other's file and is refused (SC-008)
- [ ] T063 [P] Update `AGENTS.md` (a hard rule for the folder store and its one module; memory's and schedule's lines in the map and the core's handles), `README.md`, and `docs/architecture/solutions-architecture.md` with `diagram.jsx` and `docs/architecture.svg` (what the gateway keeps on its volume)
- [ ] T064 Run `make screenshots`, check `git status docs/screenshots` shows only the memory, schedule and folder cards, and leave the pictures for the owner to commit
- [ ] T065 Run `make check`; then on the pull request keep going until every CI job is green on the latest commit, finding the cause of any failure
- [ ] T066 Run quickstart.md steps 8 to 10 on a stub stack and record the results in the pull request; list for the owner what only his Mac can show (the benchmark on his model for SC-002, the turn budget on his model for SC-006 and SC-010)

---

## Dependencies & Execution Order

### Phase Dependencies

- Setup (Phase 1): none
- Foundational (Phase 2): after Setup; blocks every story
- US1 (Phase 3) and US3 (Phase 5): each after Phase 2; independent of each other
- US2 (Phase 4): after US1
- US4 (Phase 6): after US3
- US5 (Phase 7): after US1
- Polish (Phase 8): after the stories that are in the build

### User Story Dependencies

- **US1 (P1)**: the store only. The MVP.
- **US2 (P1)**: US1's files; its card blocks are the core's and are reused by US3's and US4's cards.
- **US3 (P1)**: the store only. Can be built beside US1.
- **US4 (P2)**: US3.
- **US5 (P3)**: US1; its hook is the core's and touches no schedule code.

### Within Each User Story

- Tests are written and seen failing before the code
- The schema and declaration before the store, the store before the actions, the actions before the cards
- The conformance walk passes untouched before a story is called done

### Parallel Opportunities

- T004, T005 and T015 in Phase 2; T017 once T013 is in
- Each story's test tasks together
- US1 and US3 by two sessions once Phase 2 is merged; US2 and US4 after their own
- T060, T061 and T063 in Polish

---

## Parallel Example: User Story 1

```bash
# The five test tasks together, each in its own part of features/memory/tests.rs:
Task: "T020 tests for remember"
Task: "T021 tests for the long-term file"
Task: "T022 tests for a correction, recall and read"
Task: "T023 tests for a background run"
Task: "T024 tests for the turn's notes"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Phase 1 and Phase 2: the store, with its negative tests
2. Phase 3: memory on files
3. Stop and measure: memory's tests, the conformance walk, the recall benchmark on the stub

### Incremental Delivery

1. The store and US1, then US2: memory as files a person can open. One pull request.
2. US3, then US4: schedules as files with state and a log. A second pull request.
3. US5: the ledger. A third, small one.
4. Polish with each, so every pull request leaves `make check` and CI green.

### Parallel Team Strategy

After Phase 2 one session takes US1 then US2 and US5, another US3 then US4. They share only `core/cards/folder.rs` (US2 writes it, US3 and US4 use it).

---

## Notes

- A test of a file write uses the test kit's temporary root (T014); no test writes under `/var/lib/sesh`
- Made-up people only in fixtures and seeds (FR-008)
- Nothing is kept as an alias for a tool, a table or a card that goes (ADR 0043 d30)
- Commit after each task or small group; say in each commit which task it does
