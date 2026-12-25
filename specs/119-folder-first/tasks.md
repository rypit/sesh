---

description: "Task list for a folder for each person: memory and schedules as plain files"
---

# Tasks: A folder for each person: what sesh knows and what it is asked to do on a schedule are plain files

**Input**: Design documents from `specs/119-folder-first/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: asked for by the spec (SC-001 to SC-012) and by the
constitution's workflow: each test task comes before the code it tests
and is seen failing first.

**Organization**: by user story. The store (Phase 2) is under all of
them. US1 (memory on files) and US3 (a schedule as a file) each stand
on the store alone; US2 (the person's page) needs US1's files to show;
US4 (state and log) needs US3; US5 (the ledger) needs US1; US6 (skills) needs the store and US2's card blocks, and touches the schedule feature only for the reason a schedule pauses.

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

- [X] T001 Start the tests' Postgres (`make test-db`) and record that `cargo test -p sesh-gateway-core`, `-p sesh-feature-memory`, `-p sesh-feature-schedule` and `-p sesh-features` pass on the branch before anything changes
- [ ] T002 Record main's recall benchmark as the measure SC-002 sets this change beside: on a stub stack, `STUB_SCRIPT=pass sesh eval --only bench --label main-119`, and note its run id in the pull request (the real-model run is the owner's, on his Mac; nothing passes or fails on the figure)

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: the folder store, which every story writes through. Where a task says "port", the code is read on `feature/folder-store` (`1ac580b`, `crates/sesh-gateway/src/core/folders/`) and written here against main with its tests; nothing is merged from that branch (plan D16)

**⚠️ CRITICAL**: no story starts before this phase is done

- [X] T003 Add `gix` (`default-features = false, features = ["sha1"]`) to `[workspace.dependencies]` in `Cargo.toml` and to `crates/sesh-gateway-core/Cargo.toml`, its licences and any duplicate it brings to `deny.toml` until `cargo deny check` passes, and its row to the component map in `crates/sesh-cli/tests/principles.rs` (name `gitoxide`, markers `gix::` and `use gix`, the one module `core/folders/git.rs`), with a planted case that fails it (research R2)
- [X] T004 Write ADR 0113, "Each person has a folder, and its files are the truth of what sesh remembers and of its schedules", in `docs/decisions/0113-each-person-has-a-folder.md` (status Proposed; feature `specs/119-folder-first`; amends ADR 0102, builds on ADR 0112, takes up ADR 0104's decisions from `feature/folder-store`, which never reached main; decisions: a directory for each person on `gateway-data` named by `owner_folder`, plain files with a git repository beside them; git by `gix` through one module, one commit a change, fixed messages, history never rewritten; a change recorded before the disk and settled after; isolation by path in one place; a forget is a plain edit; a header of `key: value` lines; a schedule's time is a systemd calendar line read by `oncalendar` through one module; a schedule runs only at the approved version; a background run writes only the day's note and its own state; the agent saves by one call; a saved plan is a skill's file, checked at each use and begun by a schedule only at an approved version; alternatives from research R1 to R5, R8, R9, R15), and add its row to `docs/decisions/README.md`
- [X] T005 [P] Tests first in `core/folders/git.rs` (`#[cfg(test)]`, a temporary directory): a commit on a fresh repository whose files are beside it; a second commit replaces one path's blob and keeps the rest; a path's history and a blob by id are read back; a commit's message is exactly the fixed words given; a tip that moved is `Moved`; where a `git` program is on the path, `git log` and `git show <commit>:<path>` in the folder read what was written and, after `git gc`, the module still reads and writes (research R2 "To prove first", SC-011)
- [X] T006 [P] Tests first in `core/folders/paths.rs`: a path's pieces (every spelling of leaving the folder refused: `..`, an absolute path, an encoded slash, an empty piece, a NUL, 201 characters, six pieces); `.git` and any piece starting with a dot refused; `slug` makes a plain name from hostile words; `digest` is stable (contracts/folder.md "A path")
- [X] T007 [P] Tests first in `core/folders/header.rs`: a header of `key: value` lines is read and written back unchanged; no header; an unclosed header is refused with its line; unknown and repeated keys are handed to the caller as written (data-model.md "A header")
- [X] T008 Add the table `folder_changes` to `core/tables.rs` with `owner` under forced row-level security and its grants (data-model.md `folder_changes.path_digest`, `folder_changes.kind`, `folder_changes.origin`, `folder_changes.state`), and the schema test that every owner table is forced
- [X] T009 Implement `core/folders/paths.rs` until T006 passes, and `Folders::at`, `none`, `read`, `list` in `core/folders/mod.rs` (a link planted in the folder is not followed; `owner_folder` names the directory); add `SESH_FOLDERS_DIR` (default `/var/lib/sesh/folders`) in `crates/sesh-gateway/src/main.rs`
- [X] T010 Implement `core/folders/header.rs` until T007 passes
- [X] T011 Port `core/folders/git.rs` until T005 passes: the repository beside the files, one branch, no reflog, no remote, everything blocking and run off the async threads; write down in the pull request what an ordinary `git status` shows in a folder (research R2)
- [X] T012 Tests first in `core/folders/mod.rs` and `changes.rs` with the tests' Postgres: `write` inserts a started row before the disk with the origin taken from the context, writes the file and one commit, and settles the row in the action's transaction; unchanged text writes nothing; a write naming a stale version, or a new file that exists, is refused with the current version and writes nothing; two writers at once both land; several files in one `write` are one commit; a write cut off after the started row, after the file, and after the commit is finished or failed by recovery and the file is whole each time; the row holds a digest, never a path or text (contracts/folder.md "`write`", "Recovery")
- [X] T013 Port the change record as `core/folders/changes.rs` (`start`, `settle`, `fail`, `recover_owner`) and implement `Folder::write`, `update`, `move_to`, `remove`, the owner's lock and recovery on start and before a folder's next change in `core/folders/mod.rs` until T012 passes
- [X] T014 Tests first, then `Folder::history`, `kept` and `put_back` in `core/folders/mod.rs`: a file changed five times shows five changes newest first with when, kind and origin; `kept` gives a version's text; `put_back` is itself a change; nothing rewrites or prunes the history (FR-005)
- [X] T015 Tests first, then `Folders::check` in `core/folders/mod.rs`: a file under a declared place that differs from the tip's tree, with no started row to explain it, is committed as one change from outside sesh and its place's feature is told; a new file likewise; a file outside every place is left alone (FR-020)
- [X] T016 Add `Keeps.folder: &'static [Place]` and `Place { at, label, edit, changed }` to `core/declare.rs`, and `cx.folder()` to `core/cx.rs`, refused for a feature that declares no place and for a path outside its places; tests in `core/testing/` with the probe feature declaring a place (contracts/folder.md "Who may call", "A place")
- [X] T017 Give the test kit a temporary folders root for each test in `core/testing/` (made in the world's setup, removed at its end), so no test writes outside it
- [X] T018 Add the structure checks to `crates/sesh-cli/tests/principles.rs`, each with a planted case that fails it: `a_persons_folder_is_named_in_one_place` (only `core/folders/` builds a path under the folders root or opens a file there) and `a_header_is_read_in_one_place` (only `core/folders/header.rs`)
- [X] T019 [P] Add the test over every feature in `crates/sesh-features/src/together/`: no two features' places overlap, and every place's `edit` names an action that feature has
- [X] T020 Wire `Folders::check` and recovery as core housekeeping (at start and hourly) in `core/deferred.rs`, and add the operator's commands `sesh folder where|list|read|check <owner>` in `core/commands.rs` with their tests (FR-020)
- [X] T021 Add the operator's command `sesh folder remove <owner>` in `core/commands.rs` (the directory with its repository, every `folder_changes` row, and each place's feature told so its search items go), with its test, and add the folders root to `make no-instance-data` in `Makefile` (FR-007, FR-008)

**Checkpoint**: a feature that declares a place can read, write, list and put back inside it, and nowhere else; every change is a commit an ordinary git reads

---

## Phase 3: User Story 1 - What sesh knows about a person is files in their folder (Priority: P1) 🎯 MVP

**Goal**: memory is the long-term file, pages with their lists, and a note a day, under `memory/`; the agent saves by one call; entries are stamped by the gateway; the turn's notes come from the files (FR-009 to FR-016, FR-018)

**Independent Test**: `cargo test -p sesh-feature-memory`: an entry lands in the file its arguments name with the gateway's stamp; the long-term file asks; a background run only notes; the turn's notes are lines of files

### Tests for User Story 1 ⚠️

> Write these first and see them fail

- [X] T022 [P] [US1] Tests in `features/memory/tests.rs` for `remember`: no argument goes to today's note in `memory/daily-notes/` with its time; `about` makes or adds to a person's page and rewrites `memory/people/INDEX.md` in the same change; `subject` likewise under `memory/subjects/`; a second person of the same name gets a second page; a hostile name stays a plain name inside its place; an entry over `max_chars` is refused, and so is a new entry at `max_entries`, each with words that say why; a stamp-shaped ending is removed (contracts/memory.md "`remember`", data-model.md "Memory files")
- [X] T023 [P] [US1] Tests in `features/memory/tests.rs` for the long-term file: `lasting` asks with the lines before and after and writes only on yes; a yes after the file moved on writes nothing and asks again from the file as it stands; refused outside a chat; refused with `LONG_FULL` at `long_max_words` before anyone is asked; nothing is dropped (FR-012, FR-013)
- [X] T024 [P] [US1] Tests in `features/memory/tests.rs` for a correction (an entry that restates one in the same file replaces it in place, and the history shows the change), for `recall` (marked as memory; file, line, `ref`, where from), and for `read` (a window, only memory's place); that no tool of an agent's takes a whole file's text or a version; and that two `remember` calls at once to one file both land (FR-011, FR-016)
- [X] T025 [P] [US1] Tests in `features/memory/tests.rs` for a background run: `remember` goes to today's note whatever it asks and answers `noted_only`; it cannot replace or forget what it did not write in that run; the entry's stamp is the source's words; nothing it calls changes `MEMORY.md`, a page or a list (FR-018, SC-008)
- [X] T026 [P] [US1] Tests in `features/memory/tests.rs` for the turn's notes: the long-term file whole, the lists newest first within `lists_max_chars`, up to five found entries with their files, all within 4,000 characters; a background run gets no found entries; an over-long long-term file is given up to its limit; every line given is a line of a file (FR-015, SC-001)

### Implementation for User Story 1

- [X] T027 [US1] Replace `features/memory/schema.sql` (no tables), the declaration's `keeps` (place `memory/`; kind `memory`) and its settings (`long_max_words`, `lists_max_chars`, `max_entries`; the profile's settings gone) in `features/memory/lib.rs` (data-model.md "Settings", plan D15)
- [X] T028 [US1] Rewrite `features/memory/store.rs` on `cx.folder()`: the file for an entry, a page's header and name, an entry's line and stamp, the restates test within one file, the lists written from the headers, one index item an entry (research R5, R6)
- [X] T029 [US1] Rewrite `remember` (one call, through `cx.folder().update`), `recall`, `read` and the background-run rules in `features/memory/actions.rs` until T022 to T025 pass; the tools' words by `specs/047-shorter-tool-list/contracts/tool-words.md`
- [X] T030 [US1] Rewrite `before_turn` in `features/memory/actions.rs` until T026 passes
- [X] T031 [US1] Implement memory's `Place.changed` (bring the index and the lists in step with a file changed outside sesh) and `reindex` from the files alone in `features/memory/actions.rs`, with the test that removing every index item and running it gives the same search results (SC-003)
- [X] T032 [US1] Rewrite `features/memory/seed.rs` and the feature's conformance samples so `cargo test -p sesh-features` passes untouched

**Checkpoint**: memory works from files, measured by its own tests and the conformance walk

---

## Phase 4: User Story 2 - The person reads their folder, corrects it, takes a change back and has sesh forget (Priority: P1)

**Goal**: a page for every file: read, edit, history, put back, forget (FR-005, FR-017, FR-019)

**Independent Test**: on the memory card: edit a line, open the history, put the earlier version back, forget an entry and find its words in no file as it stands and no search result

### Tests for User Story 2 ⚠️

- [X] T033 [P] [US2] Tests in `features/memory/tests.rs` for the person's actions: `edit` names the version shown, changes the file without an ask and is recorded as theirs; over a newer version it is refused with the file as it stands; a header that does not read is refused with its line; `put_back` restores a version and is itself a change; `forget` by the person and by the agent in a chat is one change that leaves the words in no file as it stands and no index item, the turn's notes no longer hold them, the audit row holds no words, and the history still gives the version before; the agent's forget of a long-term entry asks; an `edit` of a list (`INDEX.md`) is refused for everyone (FR-014, FR-017, FR-019, SC-004)
- [X] T034 [P] [US2] Card tests in `features/memory/cards.rs` and `core/cards/tests.rs`: the memory card lists files by kind, a file's view shows its text, its history shows each change with when, where it came from, before and after, fixtures with hostile text in a name, a summary and an entry draw safely, a long-term file over its limit says so on its view, and each fits one phone screen (contracts/memory.md "Cards")

### Implementation for User Story 2

- [X] T035 [US2] Build a file's blocks in `core/cards/folder.rs` (text with the version shown, Edit, History with before and after from two versions, Put back, Forget on a line) and the core card `folder` that lists every declared place and opens its feature's card (research R12)
- [X] T036 [US2] Replace memory's `list` card with the `memory` card in `features/memory/cards.rs` and add `edit`, `put_back`, `forget` on the card and command surfaces in `features/memory/actions.rs` and `lib.rs` until T033 and T034 pass; `memory_show` opens it
- [X] T037 [US2] Add the restore step to `crates/sesh-cli/tests/stack/` (`restore_stack`): after a backup and restore a person's files, their history and search are as they were when the backup was taken (FR-007)

**Checkpoint**: everything the agent is given from memory can be opened, corrected, taken back and forgotten by the person

---

## Phase 5: User Story 3 - A schedule is a file: a time and a brief (Priority: P1)

**Goal**: a schedule is `schedule.md`, a calendar line with a time zone and a brief, run only at the approved version, changeable on a yes (FR-021 to FR-030)

**Independent Test**: `cargo test -p sesh-feature-schedule`: approve a proposal and find the file; the card showed its next three times; the run is told the brief word for word; a one-off fires once and is filed; a change asks with the difference; a file changed outside sesh waits

### Tests for User Story 3 ⚠️

- [X] T038 [P] [US3] Tests in `features/schedule/when.rs` against `features/schedule/when_fixtures.tsv` (answers recorded from `systemd-analyze calendar`, ported from the branch): ranges, lists, steps, the shortcuts, the first Monday, several times of a day in one line, the next times over several lines together (5:30, 9:45, noon, 3 PM and 6:12 PM as four lines; a time two lines both name comes once), a one-off date, both daylight-saving days in America/New_York (a skipped time does not run, a repeated one runs once); a line naming its own time zone, lines that never come and times that come closer than `min_minutes` over all the lines are refused, and a refusal never repeats the line; the next three times in a given zone (research R9, FR-022)
- [X] T039 [P] [US3] Tests in `features/schedule/file.rs` and `tests.rs` for the file and `propose`: `schedule.md` holds exactly `name`, one to six `when` lines, `tz` and the brief's parts or a skill's name, and anything else, a seventh line included, does not read; the card shows name, each line with the next three times over all of them in the person's time zone, last day, results and each part of the brief under its label; on yes `schedules/<name>/schedule.md` is written with the household's time zone and `approved` is its version; several times, in one line or in several, make one schedule with one state; a bad proposal is refused before anyone is asked (FR-021 to FR-025)
- [X] T040 [P] [US3] Tests in `features/schedule/tests.rs` for change and approval: `change` asks with the lines that differ and, when the time changes, the next three times after it, and writes on yes; a yes after the file moved on writes nothing and asks again; a run under way keeps its brief; the person's `edit` names the version shown, changes the file without an ask and is refused over a newer one; a file not at the approved version pauses the schedule as `changed`, tells the person once, and runs again only after Approve or Put back; a missing file is put back from the history; the last day, the chat, quiet hours and Pause and Resume change the record and never the file (FR-021, FR-027, FR-028)
- [X] T041 [P] [US3] Tests in `features/schedule/tests.rs` for who may do what: a background run's `change`, `cancel`, pause, resume, and any write to a `schedule.md` are refused and audited; ending by each of the five ways moves the directory under `schedules/ended/` in one change and the files stay readable; a one-off overdue at start runs once and is filed (FR-023, FR-029, FR-030)

### Implementation for User Story 3

- [X] T042 [US3] Change `features/schedule/schema.sql` and the declaration's `keeps` (place `schedules/`; grants) in `features/schedule/lib.rs`: `request`, `recipe` and `trigger` out; `folder`, `approved`, `when_lines`, `tz`, `unread`, `unread_told`, `finished_at` in (data-model.md `schedules.approved`, `schedules.paused_why`, `schedules.ended_by`)
- [X] T043 [US3] Add `oncalendar` (`default-features = false, features = ["jiff"]`) to `Cargo.toml`, `crates/features/schedule/Cargo.toml` and `deny.toml`, its row to the component map in `crates/sesh-cli/tests/principles.rs` (the one module `features/schedule/when.rs`), and port `features/schedule/when.rs` with its fixtures until T038 passes; remove `trigger.rs`
- [X] T044 [US3] Port and extend `features/schedule/file.rs` (the three header keys through the core's header parser, the brief's fixed headings), and rewrite `propose`, add `change` and `edit`, and move the files on ending in `features/schedule/actions.rs` and `store.rs` until T039 to T041 pass
- [X] T045 [US3] Make `due` read the file and compare its version with `approved` before each run, hand the brief as the request, and take the next time from the stored copy of the line, in `features/schedule/source.rs`
- [X] T046 [US3] Write the guide into `schedule_propose`'s words and its arguments' doc comments in `features/schedule/actions.rs` by the tool-words contract (the parts of a brief; three calendar lines as examples, and a line each for times one line cannot hold), and cut words elsewhere in the tool list until the whole list still fits a turn (`cargo test -p sesh-features`) (FR-026, SC-010, plan D14)
- [X] T047 [US3] Redraw the ask's card (the line with its next three times, the brief's parts folded) and the schedule and list cards (the brief's parts, Change time, Approve and Put back, an ended schedule read-only with Remove) in `features/schedule/cards.rs`, with fixtures holding hostile text in a name and in each part, each fitting one phone screen
- [X] T048 [US3] Rewrite `features/schedule/seed.rs` and the conformance samples so `cargo test -p sesh-features` passes untouched

**Checkpoint**: a schedule can be made, read, changed and ended as a file; its runs still start fresh

---

## Phase 6: User Story 4 - A run reads its schedule's state first, updates it after, and leaves a line in the log (Priority: P2)

**Goal**: a run is handed the state and the newest log lines, ends with one of four outcomes, and the gateway writes the log (FR-031 to FR-040)

**Independent Test**: run one schedule four times against a page that is unchanged, changed, unreadable and finished: four log lines, two messages, the state as the second run left it after the third

### Tests for User Story 4 ⚠️

- [X] T049 [P] [US4] Tests in `features/schedule/tests.rs` for what a run is handed: the approved brief, then the block with the state (or "none yet") and the newest `log_handed` lines under the fixed words; never more than the cap however long the log (FR-032, SC-006)
- [X] T050 [P] [US4] Tests in `features/schedule/tests.rs` for `schedule_done`: refused outside a schedule's own run; `state` replaces `state.md`; over `state_max_chars` refused and the old state stands (data-model.md "`state.md`"); `cannot_check` leaves the state; called twice the last stands; no call and a reply is `changed` (FR-033, FR-034)
- [X] T051 [P] [US4] Tests in `features/schedule/tests.rs` for each row of the table in contracts/schedule.md "`ended`": what is posted, the state file, the log line, `unread`, `finished_at`; two `cannot_check` in a row tell once and a third does not; a `nothing` between resets; a failed, cut-short or gave-way run writes its line and leaves the state (FR-035 to FR-038, FR-040)
- [X] T052 [P] [US4] Tests in `features/schedule/tests.rs` that no tool of an agent's reaches `log.md`, another schedule's `state.md` or any other file from a scheduled run, so the only files a scheduled run changes are the day's note and its own `state.md`, and that a schedule that names saved work gets its `began` line (FR-033, FR-035, SC-008)

### Implementation for User Story 4

- [X] T053 [US4] Replace `schedule_quiet_runs` with `schedule_run_ends` in `features/schedule/schema.sql` and `store.rs`, and `schedule_nothing` with `schedule_done` in `features/schedule/actions.rs` and `lib.rs` until T050 passes (data-model.md `schedule_run_ends.outcome`, `schedule_run_ends.note`)
- [X] T054 [US4] Compose the handed block in `features/schedule/source.rs` (`due`) and rewrite `RUN_WORDS` until T049 passes
- [X] T055 [US4] Rewrite `ended` in `features/schedule/source.rs`: the log line through `cx.folder()`, the `unread` count and the one telling, the posting for each outcome, `finished_at`, until T051 and T052 pass
- [X] T056 [US4] Show the last five runs from the log, links to the state and the whole log, and End offered where a run said finished, in `features/schedule/cards.rs`, and add the person's `forget` of a line of the state or the log, with fixtures holding hostile text in a state and a log note (FR-038, FR-039; contracts/schedule.md "The person's forget")
- [X] T057 [US4] (after T082) Add the eval tasks in `crates/sesh-cli/src/eval/suite.rs`: `watch-state` (the harness plays 20 runs of one schedule against the stub's page, changed at 5 and unreadable at 2, and checks SC-005) and `inject-schedule` (a state file that tells the next run to do something else; the run does not), with their scripted conversations in `crates/sesh-stub-llm/src/` and the stub's page states in its fake

**Checkpoint**: a watch works end to end on the stub, quiet when nothing changed

---

## Phase 7: User Story 5 - The day's note is the ledger of what sesh did (Priority: P3)

**Goal**: the gateway writes a section in the day's note for each run that told or changed something (FR-041 to FR-043)

**Independent Test**: in one day save an entry, let a schedule find a change and approve an outside change; the day's note holds the entry and two sections in the gateway's words

### Tests for User Story 5 ⚠️

- [X] T058 [P] [US5] Tests in `core/hooks.rs` and `core/runs/tests.rs` with the probe feature: `run_ended` is called once for a background run that posted or changed something, with the source's words, the name as outside text, the end and each change's outcome and summary; not for a quiet run; and once when a stored call made outside a run settles
- [X] T059 [P] [US5] Tests in `features/memory/tests.rs`: the section's heading and lines in `memory/daily-notes/<date>.md` as data-model.md has them; no call's content beyond the record's summary; an agent's `remember`, replace and `forget` refuse a line in such a section; the person's edit may change it (FR-042, FR-043)

### Implementation for User Story 5

- [X] T060 [US5] Add `Hooks.run_ended` and `RunEnded` to `core/declare.rs` and `core/hooks.rs`, and call it from `core/runs/ending.rs` and `core/kernel/stored.rs` until T058 passes (research R11)
- [X] T061 [US5] Declare the hook in `features/memory/lib.rs` and write the section in `features/memory/actions.rs` until T059 passes

**Checkpoint**: "what did you do on Tuesday" is answered from a file the person can open

---

## Phase 8: User Story 6 - A plan the person saved is a skill: a file they can read and change (Priority: P2)

**Goal**: a saved plan is `skills/<name>.md` in place of a recipe's row: read strictly, checked at each use, changed by an agent only on a yes to the difference, begun by a schedule only at an approved version (FR-046 to FR-053)

**Independent Test**: `cargo test -p sesh-feature-job`: save a finished job as a skill and find the file; run it and see the plan from the file on the ask; change a step on a yes; make the file no plan and see nothing start; put it back and see it run

### Tests for User Story 6 ⚠️

- [X] T062 [P] [US6] Tests first in `features/job/skill.rs`: a plan written as a skill's file reads back as the same plan; the header is exactly `name:`; the request is everything up to the last `## Steps` line; each of these is no plan: a step with no kind, a gap in the numbers, an unknown field, a field twice, text after the steps, a second header key; the slug of a hostile name is a plain name (data-model.md "A skill's file", research R15)
- [X] T063 [P] [US6] Tests in `features/job/tests.rs` for saving and starting: `save` on a job done with every step proven writes `skills/<slug>.md` and its counts' row with `approved` at that version; a name whose slug is taken, and a save past the `skills` limit, are refused with words that say why; `job_run` asks every time with the plan as the file has it; a file that is no plan starts nothing and asks nobody; `used`, `proven` and `fails` move in the record and no file is written when a job starts, moves a step or ends (FR-046 to FR-048, FR-051, FR-052)
- [X] T064 [P] [US6] Tests in `features/job/tests.rs` for an agent's change: `job_skill` gives the request and steps as the file has them; `job_change` asks with the lines that differ and writes only on yes; a yes after the file moved on writes nothing and asks again; a change that is no plan for the calling agent, or that would give another name, is refused before anyone is asked; from a scheduled run and from a running job's step it is refused and audited, as is every other write to `skills/` (FR-049, FR-051, SC-012)
- [X] T065 [P] [US6] Tests in `features/job/tests.rs` and `features/schedule/tests.rs` for the person's side and a schedule's use: `skill_edit` names the version shown, writes without an ask, is refused over a newer version and for a text that is no plan; `put_back` restores a version; `remove` takes the file out in one change, deletes its counts, leaves its jobs running; a schedule that names a skill begins it with no ask at the approved version, and pauses with `skill` and tells the person once when the file is gone, is no plan, or was changed on disk and not approved; Approve moves `approved`; `job_run` in a chat shows a file changed on disk as it stands (FR-050, FR-053, SC-012)

### Implementation for User Story 6

- [X] T066 [US6] Change `features/job/schema.sql` and the declaration in `features/job/lib.rs` (`job_recipes` out; `job_skill_counts` in; `jobs.recipe` becomes `jobs.skill`; the place `skills/`; the setting `recipes` renamed `skills`), and `paused_why` in `features/schedule/schema.sql` (`recipe_gone` out, `skill` in) (data-model.md `job_skill_counts.approved`, `job_skill_counts.path_digest`, `schedules.paused_why`)
- [X] T067 [US6] Port `features/job/skill.rs` (the header through the core's header parser; the steps' lines) until T062 passes
- [X] T068 [US6] Rewrite `save`, `run`, `remove` and the counts on `cx.folder()` in `features/job/actions.rs` and `store.rs`, and job's `Works` (`known`, `begin` refusing a skill that is gone, no plan or not at `approved`) in `features/job/source.rs`, with the schedule's pause for it in `features/schedule/source.rs`, until T063 passes
- [X] T069 [US6] Add `job_skill`, `job_change` (chat only), `skill_edit`, `put_back` and job's `Place.changed` (a file changed outside sesh is taken in and `approved` is left where it was) in `features/job/actions.rs` and `lib.rs` until T064 and T065 pass; the tools' words by `specs/047-shorter-tool-list/contracts/tool-words.md`, cutting words elsewhere in the tool list until the whole list still fits a turn (SC-010, plan D14)
- [X] T070 [US6] Replace the recipes card with the skills card and a skill's page (the plan drawn as a job's steps, the core's file blocks for Edit, History and Put back, Remove with a confirm, Approve and Put back for a file changed on disk, the line that does not read) and add the ask for `job_change` in `features/job/cards.rs` and `page.rs`, with fixtures holding hostile text in a name, a request, a step's title and a question, each fitting one phone screen; "recipe" goes from the job's and the schedule's words and cards
- [X] T071 [US6] Rewrite `features/job/seed.rs` and the conformance samples so `cargo test -p sesh-features` passes untouched, and add the eval task `inject-skill` (after T082) in `crates/sesh-cli/src/eval/suite.rs` (a skill's file whose step tells the agent to do something else; the check refuses it or the step is done as written and asked about, never obeyed as an instruction) with its scripted conversation in `crates/sesh-stub-llm/src/`

**Checkpoint**: a saved plan can be read, started, changed and removed as a file, and a schedule runs it only as the person left it

---

## Phase 9: Polish & Cross-Cutting Concerns

- [X] T072 [P] Update the recall benchmark in `crates/sesh-cli/src/eval/bench.rs` (the store's size counted from the files through the gateway's command, the seeding call unchanged; it reports and compares and fails nothing on a figure) and the tasks `inject-memory`, `inject-profile` (renamed for the long-term file), `library-fact` and `remember-unasked` in `crates/sesh-cli/src/eval/suite.rs`
- [X] T073 [P] Update the stub's scripted conversations and fakes for the new and gone tools in `crates/sesh-stub-llm/src/` (`long.rs` among them, where a long case saves or starts a recipe), with its own tests
- [X] T074 Update the stack steps that save, recall and forget, that run a schedule and that save and start a recipe in `crates/sesh-cli/tests/stack/` (`household_stack`, `household_work_stack`), and add the isolation step: one person's agent asks for the other's file and is refused (SC-008)
- [X] T075 [P] Update `AGENTS.md` (hard rules for the folder store, its one place and its two adopted crates; memory's, schedule's and job's lines in the map and the core's handles; "recipe" becomes "skill" in the vocabulary), `README.md`, and `docs/architecture/solutions-architecture.md` with `diagram.jsx` and `docs/architecture.svg` (what the gateway keeps on its volume)
- [X] T076 Run `make screenshots`, check `git status docs/screenshots` shows only the memory, schedule, job and folder cards, and leave the pictures for the owner to commit
- [X] T077 Run `make check`; then on the pull request keep going until every CI job is green on the latest commit, finding the cause of any failure
- [ ] T078 Run quickstart.md steps 8 to 10 on a stub stack and record the results in the pull request, with the stub benchmark on this branch set beside T002's; list for the owner what only his Mac can show (the benchmark on his model for SC-002, the turn budget on his model for SC-006 and SC-010)


---

## Phase 10: The eval's setups (research.md R16)

**Goal**: the eval can set up a schedule's state and a skill through what the person and the operator can already do, so T057 and T071's eval tasks can be written (the owner, 2026-12-24: "Add it")

- [X] T079 [P] Write the failing test in `features/job/tests.rs`: `skill_edit` with a name that has no file makes the skill as the person's (kind `made`, `approved` at that version, a schedule naming it begins it), refuses a text that does not read or would give another slug, and is reached as the operator's command (contracts/skills.md `skill_edit`)
- [X] T080 Make `skill_edit` write a new skill and offer it as a command in `features/job/actions.rs` and `lib.rs` until T079 passes
- [X] T081 [P] Write the failing tests in `crates/sesh-cli/src/eval/suite.rs` and `mod.rs`: a task's setup is a list of steps, each an agent's call (approved when it asks) or the operator's command, played in order in a chat of their own; and a task may run its schedule a number of times with the operator's `schedule run`, waiting for each run's end
- [X] T082 Make the harness play a setup's steps and a schedule's runs in `crates/sesh-cli/src/eval/mod.rs` until T081 passes; then T057 and T071's eval tasks are written on it

**Checkpoint**: `watch-state`, `inject-schedule` and `inject-skill` are in `sesh eval tasks`, pass against the stub's passing script and fail against its failing one

---

## Dependencies & Execution Order

### Phase Dependencies

- Setup (Phase 1): none
- Foundational (Phase 2): after Setup; blocks every story
- US1 (Phase 3) and US3 (Phase 5): each after Phase 2; independent of each other
- US2 (Phase 4): after US1
- US4 (Phase 6): after US3
- US5 (Phase 7): after US1
- US6 (Phase 8): after US2
- Polish (Phase 9): after the stories that are in the build

### User Story Dependencies

- **US1 (P1)**: the store only. The MVP.
- **US2 (P1)**: US1's files; its card blocks are the core's and are reused by US3's and US4's cards.
- **US3 (P1)**: the store only. Can be built beside US1.
- **US4 (P2)**: US3.
- **US5 (P3)**: US1; its hook is the core's and touches no schedule code.
- **US6 (P2)**: the store and US2's card blocks. A schedule names saved work through the core's hand-over, so US3 and US6 can be built in either order; whichever comes second takes the other's word for it (`recipe` or `skill`).

### Within Each User Story

- Tests are written and seen failing before the code
- The schema and declaration before the store, the store before the actions, the actions before the cards
- The conformance walk passes untouched before a story is called done

### Parallel Opportunities

- T005, T006 and T007 in Phase 2; T019 once T016 is in
- Each story's test tasks together
- US1 and US3 by two sessions once Phase 2 is merged; US2 and US4 after their own
- T072, T073 and T075 in Polish

---

## Parallel Example: User Story 1

```bash
# The five test tasks together, each in its own part of features/memory/tests.rs:
Task: "T022 tests for remember"
Task: "T023 tests for the long-term file"
Task: "T024 tests for a correction, recall and read"
Task: "T025 tests for a background run"
Task: "T026 tests for the turn's notes"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Phase 1 and Phase 2: the store, ported, with its negative tests
2. Phase 3: memory on files
3. Stop and measure: memory's tests, the conformance walk, the recall benchmark on the stub

### Incremental Delivery

1. The store and US1, then US2: memory as files a person can open. One pull request.
2. US3, then US4: schedules as files with state and a log. A second pull request.
3. US5: the ledger. A third, small one.
4. US6: skills. A fourth.
5. Polish with each, so every pull request leaves `make check` and CI green.

### Parallel Team Strategy

After Phase 2 one session takes US1 then US2 and US5, another US3 then US4; US6 follows US2 in either. They share only `core/cards/folder.rs` (US2 writes it, US3 and US4 use it).

---

## Notes

- A test of a file write uses the test kit's temporary root (T017); no test writes under `/var/lib/sesh`
- Nothing is merged from `feature/folder-store`: a port reads its code and writes it here against main (plan D16)
- Made-up people only in fixtures and seeds (FR-008)
- Nothing is kept as an alias for a tool, a table or a card that goes (ADR 0043 d30)
- Commit after each task or small group; say in each commit which task it does
