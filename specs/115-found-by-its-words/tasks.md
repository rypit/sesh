---

description: "Task list for spec 115"
---

# Tasks: A file of the corpus is found by its words, on every run

**Input**: Design documents from `specs/115-found-by-its-words/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/found.md, quickstart.md

**Tests**: test-first, as the constitution asks: the rule's own test is
written against the step's rule as it is on main and seen failing
before the rule, and the stack step is seen failing at the photo on the
old fixture (SC-003) before the new one is committed.

**Organization**: by user story. Story 3's lines go in with story 1,
before story 2, so that the one failing run of the step says what was
read; its phase is where that run is read.

## Format: `[ID] [P?] [Story] Description`

## Phase 1: Setup

- [ ] T001 Start the tests' Postgres (`make test-db`) and run the feature tier's corpus test as it is (`cargo test --locked -p sesh-gateway --lib corpus`), to have main's result before any change
- [ ] T002 Remove the temporary probe `.github/workflows/ocr-probe.yml` (plan D6; FR-010); its result is research.md R2 and R4

## Phase 2: Foundational

No shared code: each story's change is in its own lines.

## Phase 3: User Story 1 - a red corpus step means the change broke reading or finding a file (P1)

**Goal**: a file counts as found only by its words or a quoted phrase, at both tiers.

**Independent Test**: `cargo test --locked -p sesh-cli --test stack found_by` passes, having failed in T003; `cargo test --locked -p sesh-gateway --lib corpus` passes.

- [ ] T003 [US1] The rule's test in `crates/sesh-cli/tests/stack/files_corpus.rs`, not ignored (plan D2): `a_file_is_found_by_its_words_or_a_phrase_never_by_meaning_alone`, over the table of `contracts/found.md` and a result for another file. Written against `found_by_its_words(results, file)` holding the step's rule as on main (any result for the file) and run: it fails at the meaning-only case
- [ ] T004 [US1] `found_by_its_words` in `crates/sesh-cli/tests/stack/files_corpus.rs` counts a result for the file only when its `matched` holds `words` or `phrase` (plan D1; FR-001, FR-002), and `the_file_corpus` uses it; T003 passes. The module's opening comment says what found means (plan D5)
- [ ] T005 [P] [US1] The same rule at step 5 of `crates/sesh-gateway/src/features/files/corpus_tests.rs` (FR-003), with its comment; `cargo test --locked -p sesh-gateway --lib corpus` passes with no row's `today` changed. A row that was found only by meaning is named in the pull request (FR-006)

## Phase 4: User Story 3 - when a row differs, the failure says what was read (P2)

**Goal**: a difference's line holds the start of the file's text and, for a file not found, how the search answered.

**Independent Test**: the pull request's first `stack (household_stack)` job, on the old photo, fails with the photo's line as `contracts/found.md` gives it.

- [ ] T006 [US3] `Found` in `crates/sesh-cli/tests/stack/files_corpus.rs` keeps the text's start (200 characters, whitespace runs made one space) and each answer's `matched` for the file; every difference's line ends with the text's start, and a difference of `found` says how many answers the search gave for the file and their ways (plan D4; FR-007; `contracts/found.md`). `Found::toml` is unchanged, so a passing row prints what it printed. A unit test beside T003's, `a_difference_says_how_the_text_starts_and_how_the_search_answered`, holds the lines
- [ ] T007 [US3] Push T002 to T006 and open the draft pull request. Read its `stack (household_stack)` job: it fails at `photo-of-page` with the line of quickstart.md step 4, which is the step seen failing on the old photo (SC-003) and the cause seen in the real stack (research R2). Record the run in the pull request

## Phase 5: User Story 2 - the photo of a printed page is read, and found by what is printed on it (P1)

**Goal**: the corpus's photo is one the reader reads word for word.

**Independent Test**: the pull request's `stack (household_stack)` job passes with `photo-of-page: real = { chat = "read", words = ["Invoice 4471"], found = true }` among its steps' lines.

- [ ] T008 [US2] `scripts/file-corpus.py`: `picture` and `page` take `margin` (20 by default), and the photo is `page(PAGE[:3], margin=100)` with a comment saying that text meant to be read stands a printed page's margin from the edge and why (plan D3; FR-004, FR-009; research R4). Run `python3 scripts/file-corpus.py` for every fixture: only `fixtures/files/photo-of-page.jpg` and its `sha256` in `fixtures/files/corpus.toml` change (FR-006); a second run changes nothing
- [ ] T009 [US2] The row in `fixtures/files/corpus.toml`: `made_by` says "with a page's margin", `real = { chat = "read", words = ["Invoice 4471"], found = true }` (data-model.md; FR-005), and the manifest's opening comment says what `found` means (plan D5). `cargo test --locked -p sesh-gateway --lib corpus` passes (the checksum check among it)
- [ ] T010 [US2] Push, and read the pull request's `stack (household_stack)` job: it passes, with the photo's line as above. If the real services give the new photo anything else than the probe read, the row's `real` records what they give and the pull request explains the difference; the job is never simply run again

## Phase 6: Polish

- [ ] T011 quickstart.md's steps 1, 2, 3 and 5 run as written (`make check` last); the results go in the pull request (SC-005)
- [ ] T012 Every check of the pull request is green on its latest commit, also after any merge with main; the household job is run a second time on that commit and gives the same lines (US1 scenario 4)

## Dependencies

- T003 before T004. T005 and T006 are independent of each other and follow T004 (T006 edits the same file as T004).
- T007 needs T002 to T006 and comes before T008 to T010, so the step is seen failing on the old photo.
- T008 before T009 (the script writes the checksum the row then holds).
- T011 and T012 last.

## Parallel Example

T005 (`corpus_tests.rs`) beside T006 (`files_corpus.rs`): different files, no shared code.

## Implementation Strategy

Story 1 and story 3 first, in one push, for the one run that fails on
purpose; then story 2 in a second push. Each push's checks are read to
the end before the next step.
