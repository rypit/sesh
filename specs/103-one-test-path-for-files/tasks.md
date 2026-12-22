---
description: "Task list for spec 103: one test path for every kind of file"
---

# Tasks: One test path for every kind of file

**Input**: `specs/103-one-test-path-for-files/` (spec, plan, research, data model, quickstart, checklists)

**Tests**: test-first (the constitution): each task's test fails before its code or fixtures exist. Run one `cargo test` process at a time.

**Organization**: grouped by user story; the spec kit steps were run again over the spec on 2026-12-22 (T020 to T024).

## Phase 1: Setup

- [x] T001 Start the tests' Postgres (`make test-db`) and install the corpus script's libraries (Pillow, pillow-heif, python-docx, openpyxl, python-pptx) on the developer's machine.

## Phase 2: Foundational

- [x] T002 `crates/sesh-gateway/src/core/testing/corpus.rs`, failing first: `the_check_names_a_missing_file_a_stray_one_and_a_changed_one`, `differences_are_all_told_at_once`, `the_committed_corpus_is_whole` (fails: no manifest). Then the manifest's rows (data-model.md `Row`), `check` and `Differences` (FR-002, FR-006).

**Checkpoint**: the corpus can be read and checked.

## Phase 3: User Story 1 - One table says what happens to each kind of file (P1) 🎯 MVP

**Goal**: every kind of file in one table, with what happens today.

**Independent Test**: `the_committed_corpus_is_whole` passes, and fails naming the file when one changes without its row.

- [x] T003 [US1] `scripts/file-corpus.py`: makes every fixture of data-model.md's table from made-up content into `fixtures/files/`, and writes each row's `sha256` (FR-003, FR-004).
- [x] T004 [US1] `fixtures/files/corpus.toml`: every row's `today`, read from `features/files/read.rs` and `features/docs/client.rs`, and its `later` (FR-001). T002's corpus test passes.

## Phase 4: User Story 2 - Every file takes the same steps in one test (P1)

**Goal**: one test, every row, every difference at once.

**Independent Test**: `every_file_in_the_corpus_takes_the_same_path` passes on main; one changed row gives one difference.

- [x] T005 [US2] `crates/sesh-gateway/src/core/testing/fakes.rs`: the fake router's `chat_by`, a reply chosen by what a request holds.
- [x] T006 [US2] `crates/sesh-gateway/src/features/files/corpus_tests.rs`, failing first: `every_file_in_the_corpus_takes_the_same_path` with FR-005's steps and a stand-in Paperless; then each row's `found_by` set as search really finds it (SC-001).
- [x] T007 [US2] Made rows in the same test (FR-007): `made-md`, `made-pdf`, `made-xlsx`.
- [x] T008 [US2] A photo's time and place checked as not kept (FR-005, US2 scenario 3).
- [x] T009 [US2] SC-002 by hand: change one row's `today.chat`, see one difference, change it back.

## Phase 5: User Story 3 - The same rows on the real services (P2)

**Goal**: what the real Open WebUI and Paperless give, in the table.

**Independent Test**: `household_stack` passes in CI with every row's `real` filled in.

- [x] T010 [US3] `crates/sesh-cli/tests/stack/files_corpus.rs`, `household.rs`, `main.rs`: the corpus step in `household_stack` (FR-008), printing a row without `real`, every row with `SESH_CORPUS_RECORD=1`.
- [x] T011 [US3] A file Open WebUI refuses at upload, and one Paperless won't file, recorded and not a failed step (US3 scenarios 2, 3; found by CI).
- [x] T012 [US3] `scripts/file-corpus.py`: the TIFF says its resolution, as a scanner writes it.
- [x] T013 [US3] Each row's `real` from the first full run (SC-003).

## Phase 6: Polish

- [x] T014 `make check` (FR-009: no behaviour changes, so `files`', `docs`' and `library`'s own tests pass untouched).
- [x] T015 CI: every check, `household_stack` with its corpus step included (SC-004).

## Phase 7: spec kit, run again (2026-12-22)

- [x] T020 Specify: `spec.md` in spec kit's template, with acceptance scenarios, key entities and assumptions; `checklists/requirements.md` in its format.
- [x] T021 Clarify: the spec scanned; no question that changes the build; recorded in Clarifications.
- [x] T022 Plan: `plan.md` in spec kit's template (constitution check, decisions, structure), `research.md`, `quickstart.md`; `data-model.md` gains its validation rules.
- [x] T023 [US1] `scripts/file-corpus.py`: makes only the fixtures named on its command line, so adding one leaves the others' bytes alone (quickstart's "Add a kind of file").
- [x] T024 Analyze and checklist (`checklists/corpus.md`) on the new artifacts; fix what they find.
- [ ] T025 CI green again on the new head.

## Dependencies

- T002 before every story; US1 before US2 (the test reads the table); US3 after US2 (the stack step reads what the test proved). T020 to T024 in order; T025 last.

## Owner's

- [ ] T030 The owner: the choices in the spec's Clarifications, and a photo from his own phone tried on his install (not committed) to see whether its location arrives.
