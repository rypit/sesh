---
description: "Task list for spec 103: one test path for every kind of file"
---

# Tasks: One test path for every kind of file

**Input**: `specs/103-one-test-path-for-files/` (spec, plan, data model)

**Tests**: test-first (the constitution). This spec is itself tests; each task's test fails before its fixtures or code exist.

## US1: One table says what happens to each kind of file (P1)

- [ ] T001 `core/testing/corpus.rs`, failing: the corpus check (FR-002) on an empty `fixtures/files/` with a one-row manifest fails, naming the missing file.
- [ ] T002 `scripts/file-corpus.py`: makes the pictures, text documents, scans and hostile files of `data-model.md` from made-up content (FR-003, FR-004), and writes each row's `file`, `kind`, `sha256` and `made_by`.
- [ ] T003 `fixtures/files/corpus.toml`: every row's expectations for today, read from the code (`files/read.rs`, `docs/client.rs`), and its `later`. T001 passes.

## US2: Every file takes the same steps in one test (P1)

- [ ] T004 `core/testing/fakes.rs`: the fake model's reply chosen by the image it is sent; the fake Paperless files any kind it is sent.
- [ ] T005 `features/files/tests.rs`, failing first: `every_file_in_the_corpus_takes_the_same_path` with steps 1 to 9 of FR-005 and the table of differences (FR-006); then the loop, until every row passes.
- [ ] T006 Made rows (FR-007): `made-md`, `made-pdf`, `made-xlsx` made by their actions, then through the loop.
- [ ] T007 SC-002 by hand: change one row's `today.chat`, see one difference in the table, change it back.

## US3: The same rows on the real services (P2)

- [ ] T008 `crates/sesh-cli/tests/stack/files_corpus.rs`, `main.rs`: `files_corpus_stack` (FR-008), with `SESH_CORPUS_RECORD=1` to print what it found.
- [ ] T009 Run it once with `SESH_CORPUS_RECORD=1`; fill each row's `real`.
- [ ] T010 `.github/workflows/ci.yml`, `AGENTS.md`: the new group.

## Done

- [ ] T011 `make check`.
- [ ] T012 CI: every check, `files_corpus_stack` included.
- [ ] T013 The owner: the choices in the spec's Clarifications, and a photo from his own phone tried on his install (not committed) to see whether its location arrives.
