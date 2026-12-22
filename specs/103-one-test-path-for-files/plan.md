# Implementation Plan: One test path for every kind of file

**Branch**: `claude/project-thread-tnq7uc` | **Date**: 2026-12-21, rerun 2026-12-22 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/103-one-test-path-for-files/spec.md`

## Summary

A committed corpus of 28 made-up files and its manifest, one
feature-tier test that takes every row through the steps a file takes
in sesh today, and a stack step that sends the same files through the
real Open WebUI and Paperless. Only tests, fixtures, a script and the
fake router change; no behaviour of sesh does.

## Technical Context

**Language/Version**: Rust (stable, `#![forbid(unsafe_code)]`) for the tests; Python 3 with Pillow, pillow-heif, python-docx, openpyxl and python-pptx for the corpus script, run by a developer only.
**Primary Dependencies**: `toml`, `serde`, `sha2`, `base64` (already the gateway's and the CLI's).
**Storage**: committed files in `fixtures/files/`; no table changes.
**Testing**: `cargo test` (feature tier on the tests' Postgres), the stack tier in CI (`household_stack`).
**Target Platform**: CI on Linux; the developer's machine for the script.
**Project Type**: tests for the gateway (a web service) and its stack.
**Performance Goals**: the feature test runs in seconds; the stack step adds at most about ten minutes to `household_stack`. Measured on PR 246: about 6 minutes, which makes `household_stack` (about 12 minutes of steps, 16.5 for the job) the longest group, setting a pull request's wall time at about 17 minutes.
**Constraints**: 256 KB a fixture and 2 MB in all; no household data (ADR 0003); the stack jobs stay at 12 (`the_stack_jobs_are_the_groups`).
**Scale/Scope**: 31 rows (28 files, 3 made).

## Constitution Check

- **I. The control plane is the only trusted zone**: no trusted-plane code changes but tests; the script is a developer's tool outside sesh. PASS.
- **II. One way out**: no new route. PASS.
- **III. Agents never see secrets**: the stand-in Paperless password is a fixed test value, as in `docs`' tests. PASS.
- **IV. Per-user isolation**: every row is checked against another person's agent. PASS (strengthened).
- **V. Side effects need approval**: unchanged. PASS.
- **VI. Agent-authored content never becomes trusted implicitly**: the injected picture's text is checked to be kept as data, and no row's words reach the audit log. PASS.
- **VII. Local-first**: no outside service. PASS.
- **VIII. Adopt before build**: no new component; the corpus's stack step uses the stack's own Open WebUI and Paperless. PASS.
- **IX. Swappable inference**: the fake router answers by request; nothing ties to a model. PASS.
- **X. Every guarantee is executable**: this spec is a guarantee made executable. PASS.

No ADR: nothing touches a principle, a boundary, scoping, approval or the threat model (AGENTS.md step 3).

## Decisions

### D1. The corpus is committed, with its hashes (FR-001 to FR-004)

`fixtures/files/` holds the files and `corpus.toml`; `scripts/file-corpus.py`
made them and writes their hashes. `core/testing/corpus.rs` reads the
manifest and checks it against the directory. See [research.md](research.md) R1 to R3.

### D2. One test, every row, every difference (FR-005 to FR-007)

`features/files/corpus_tests.rs` runs a world with `files`, `library`
and `docs`, the fake model serving `sesh-vision`, and a stand-in
Paperless that files whatever it is sent. The fake router answers each
picture by its own bytes and each document by its words (`chat_by`).
Each step records into `Differences`; the test fails once.

### D3. The real services in `household_stack` (FR-008)

`crates/sesh-cli/tests/stack/files_corpus.rs` uploads every fixture as
sam, reads each through the gateway, files the scans and the typed PDF
in Paperless, and checks each row's `real`. See research R4 and R5.

## Project Structure

### Documentation (this feature)

```text
specs/103-one-test-path-for-files/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── tasks.md
└── checklists/
    ├── requirements.md
    └── corpus.md
```

No `contracts/`: the corpus is internal to the repository's tests.

### Source Code (repository root)

```text
fixtures/files/                     # the corpus and corpus.toml
scripts/file-corpus.py              # how the corpus was made
crates/sesh-gateway/src/core/testing/
├── corpus.rs                       # the manifest, its check, Differences
└── fakes.rs                        # the fake router's chat_by
crates/sesh-gateway/src/features/files/
└── corpus_tests.rs                 # the one test path
crates/sesh-cli/tests/stack/
├── files_corpus.rs                 # the real services' step
├── household.rs                    # household_stack calls it
└── main.rs                         # its source in the guards' list
```

**Structure Decision**: tests and fixtures only, beside the code they test; nothing under `features/` but a test module.

## Complexity Tracking

None: no constitution check fails.
