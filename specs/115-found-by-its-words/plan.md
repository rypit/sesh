# Implementation Plan: A file of the corpus is found by its words, on every run

**Branch**: `claude/project-thread-op2a92` | **Date**: 2026-12-23 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/115-found-by-its-words/spec.md`

## Summary

The household stack group's corpus step
(`crates/sesh-cli/tests/stack/files_corpus.rs`, `the_file_corpus`)
searches for each row's `found_by` within its file and counts the file
as found when `library_search` answers with it at all. For the photo of
a printed page the answer, when there is one, is a match by meaning
only: Tesseract reads the fixture's first line as "5joholm Marine
Service" on every machine (30 CI runners of 7 processor models, and
this session's), so the word "sjoholm" is not in the text; but the stub
model server's stand-in embeddings hash "sjoholm" and "photo" into the
same one of 384 buckets, the file is named `photo-of-page.jpg`, a
passage is embedded with its title, and the cosine, 1/√17 = 0.2425,
clears a stub stack's floor of 0.2. That match exists only once the
index's deferred embedding work has run for the file, and the step
searches as soon as the file reads as read: with the embedding it
passes (30 of 38 runs), without it it fails (8 of 38). See
[research.md](research.md) for the runs, the probe and the reproduction.

Three changes, in tests and a fixture only:

1. The step counts a file as found only when an answer for it is
   matched by its words or by a quoted phrase (`matched` holds `words`
   or `phrase`); the feature tier's corpus test asks the same. One small
   function in each, with a unit test of the stack tier's that runs in
   `make check` and fails first.
2. The photo is drawn again by `scripts/file-corpus.py` with a printed
   page's margin, so the turned page's dark edge is clear of the text.
   Tesseract then reads its three lines word for word (30 of 30 runners
   in the probe). Its row's `real` becomes read, "Invoice 4471" in its
   text, found.
3. A row's difference says how the text read from the file starts, and
   for a file not found, the answers the search gave and how each
   matched.

The first and third go in before the second, so the group is seen
failing at the photo on every run (SC-003), then passing.

## Technical Context

**Language/Version**: Rust (stable, the pinned toolchain) for the two tests; Python 3 with Pillow for the corpus's script, run by a developer, never by CI.

**Primary Dependencies**: none new. No crate, no package, no image.

**Storage**: none. One fixture's bytes and its row of `fixtures/files/corpus.toml`.

**Testing**: `cargo test --locked -p sesh-cli --test stack found_by` for the rule's unit test (not ignored, so `make check` runs it); `cargo test --locked -p sesh-gateway --lib corpus` for the feature tier's corpus test and the manifest's checksum check, with `make test-db`; `make stack-test STACK_TESTS=household_stack` for the step itself, which this session cannot run (its images need Debian's package host, which the session's network refuses), so CI's `stack (household_stack)` job is where it is seen; `make check` for everything else.

**Target Platform**: the tests, on a developer's machine, a coding session's and GitHub's runners.

**Project Type**: a fix to one test step and one fixture.

**Performance Goals**: none. The step makes the same calls as today.

**Constraints**: the step still sends, reads and compares every row and still fails the group on a difference (FR-008); no other fixture's bytes change (FR-006), which the script's own checksums show; nothing of the gateway, the converter, the stub model server or a stub stack's settings changes.

**Scale/Scope**: two test files, one script, one fixture and its manifest row; some 60 lines of Rust and 10 of Python.

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1 (unchanged).*

- **I. The control plane is the only trusted zone**: no product code changes. PASS.
- **II. One way out**: untouched. PASS.
- **III. Agents never see secrets**: untouched; the failure's new line prints the start of a fixture's text, which is made-up content in this repository (ADR 0003). PASS.
- **IV. Per-user isolation**: untouched; the corpus step's and the feature test's checks that another person's agent gets none of the files stay as they are. PASS.
- **V. Side effects need approval**: untouched. PASS.
- **VI. Agent-authored content never becomes trusted implicitly**: untouched. PASS.
- **VII. Local-first**: untouched. PASS.
- **VIII. Adopt before build**: nothing added; the component map is untouched. PASS.
- **IX. Swappable inference**: the step no longer rests on how a particular stand-in embeds words, which is this principle's spirit: a check that holds whatever serves `sesh-embed`. PASS.
- **X. Every guarantee is executable**: this is what the change is for. The check "a photo of a page is read and found by its words" is made to say the same thing on every run, and is strengthened: its record now also holds the invoice's number in the text, where it held no word. No check is weakened or removed, so the constitution is not amended. PASS.
- **XI. sesh knows what it did**: untouched. PASS.
- **Development Workflow**: specify, clarify, plan, tasks, analyze, checklist, then implement, test first: the rule's unit test fails before the rule, and the stack step fails on the old photo before the new one.

No ADR is needed (AGENTS.md step 3): no principle, component boundary,
scoping or approval rule, and nothing of the threat model changes. Two
tests and a fixture change.

## Decisions

### D1. Found means matched by words or a phrase (FR-001, FR-002, FR-003)

`library_search`'s reply gives each result's `matched`: `phrase`,
`words`, `meaning`, any of them (`features/library/mod.rs`, `reply`).
The words and phrase lists come from the passage's `tsv`, written in the
same transaction as the passage (`core/index/mod.rs`, `put`), so they
are there the moment a file reads as read; the meaning list needs the
passage's embedding, made later by the index's deferred work. The step
keeps its search as it is and counts a result for the file only when
its `matched` holds `words` or `phrase`. `files_corpus.rs` gets
`found_by_its_words(results, file) -> bool` beside `result`; the feature
tier's `corpus_tests.rs` gets the same test of a result at its step 5.
Two crates' tests cannot share a helper without a new dependency, so
each has its three lines; the contract
([contracts/found.md](contracts/found.md)) is the one statement. Research
R3 (why not wait for the embeddings; why not change the stand-ins).

### D2. The rule's own test, not ignored (FR-001; principle X)

`files_corpus.rs` gains a `#[test]` without `#[ignore]`, as `main.rs`'s
guards are, so `cargo test` and `make check` run it with no Docker: a
result for the file matched by words is found; by a phrase, found; by
meaning alone, not found; by words but for another file, not found; no
results, not found. Written first against the step's rule as it is on
main (any result for the file), where the meaning-only case fails.

### D3. The photo with a page's margin (FR-004, FR-005, FR-009)

`scripts/file-corpus.py`: `picture` and `page` take a `margin` (20 by
default, so every other fixture's bytes are what they are), and the
photo is `page(PAGE[:3], margin=100)`, turned 3 degrees and made
425 by 550 as today. On the 850 by 1100 page that is a printed page's
margin; the text no longer touches the wedge the turn fills with the
table's colour. A comment where the photo is made says why. The script
writes the new checksum into the manifest; the row's `made_by` says
"with a page's margin", and its `real` is
`{ chat = "read", words = ["Invoice 4471"], found = true }`, which is
what the probe read on 30 runners and what the step then records.
Research R4 (margins and sizes tried).

### D4. A difference says what was read (FR-007)

`Found` in `files_corpus.rs` keeps the start of the file's text (200
characters, whitespace runs made one space) and, for each result the
search gave for the file, its `matched`. Neither is part of
`Found::toml`, so a passing row prints what it prints today. A
difference's line ends with `; its text starts "<start>"`, and a
found-difference also says `the search gave <n> for the file` with each
one's ways. [contracts/found.md](contracts/found.md) has the lines.

### D5. The step's words (FR-001)

The module's opening comment in `files_corpus.rs`, the manifest's
opening comment and the feature test's step comment each say what found
means. Other specs' folders are history and are not touched; this
spec's contract is where the rule is written down.

### D6. The probe goes (FR-010)

`.github/workflows/ocr-probe.yml`, pushed to this branch to read the
fixture on thirty runners, is deleted in the first commit of the
implementation. Its result is in research.md.

## Project Structure

### Documentation (this feature)

```text
specs/115-found-by-its-words/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── found.md
├── checklists/
└── tasks.md
```

### Source Code (repository root)

```text
crates/sesh-cli/tests/stack/files_corpus.rs               # found_by_its_words, its test, what a difference says
crates/sesh-gateway/src/features/files/corpus_tests.rs    # the same rule at the feature tier's step 5
scripts/file-corpus.py                                    # a margin for picture and page; the photo's
fixtures/files/photo-of-page.jpg                          # drawn again
fixtures/files/corpus.toml                                # the row's checksum, made_by and real; what found means
.github/workflows/ocr-probe.yml                           # removed
```

**Structure Decision**: the two tests that ask whether a file is found,
each in its own tier's file; the fixture through the script that makes
every fixture. No product code.

## Complexity Tracking

No violation to justify.
