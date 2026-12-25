# Implementation Plan: Search across each person's folder, each result labelled for what it is

**Branch**: `claude/project-thread-6lgpq3` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/120-folder-search/spec.md`, with the owner's three answers of 2026-12-25 (its Clarifications)

## Summary

On main after spec 119, the library finds memory lines (one kind,
`memory`) and the files a person sends (`file`); nothing of a schedule,
a skill or the run sections sesh writes in a day's note can be found.

This plan:

- gives a kind two optional parts: a **group** a search may name for
  several kinds at once, and **about**, which says from a hit's
  reference, title and fields where it is in words (research R2, R3);
- makes memory index the run sections of a day's note (kind `run`) and
  any other file under `memory/` (`memory-other`), from the same one
  function that keeps memory lines in step, and gives memory lines an
  `about` naming their page;
- makes schedule index a schedule's brief, state and each log line
  (`schedule-brief`, `schedule-state`, `schedule-log`, group
  `schedule`) and other files under `schedules/` (`schedule-other`),
  from a new `features/schedule/search.rs` called after every write,
  with a `changed` for its place so a hand edit reaches search;
- makes job index each skill (`skill`) and other files under `skills/`
  (`skill-other`), from a new `features/job/search.rs`;
- lets `library.search` take a group, returns `about` with each
  result, and says in its words which kinds are sesh's record, which a
  run kept and which an agent wrote and the person approved;
- adds the core's folder command `reindex`, which rebuilds every
  place's kinds from the files through `Place::changed`, in place of
  `sesh memory reindex`.

Before a turn and memory's recall stay memory lines only (FR-004).

Tests come first at each interface: the index's groups and `about`
through the core's test kit; each feature's items through the kernel;
the library's reply over a folder holding every kind; the conformance
walk untouched but for the check that a group is well named.

## Technical Context

**Language/Version**: Rust (stable, pinned), `#![forbid(unsafe_code)]`, in the core and three features; no change to the runtime.

**Primary Dependencies**: none new. The index (`core/index/`), the folder store (`core/folders/`) and the features' readers (`features/schedule/file.rs`, `features/job/skill.rs`, `features/memory/store.rs`) as they are.

**Storage**: the index's two tables, unchanged in shape; new values in `index_items.kind`. No migration (ADR 0043 d30).

**Testing**: `cargo test -p sesh-gateway-core` (index groups and `about`, folder `reindex`), `-p sesh-feature-memory`, `-p sesh-feature-schedule`, `-p sesh-feature-job`, `-p sesh-feature-library`, `-p sesh-features` (conformance, tool list in a turn), `-p sesh-cli --test principles --test specs`; `make check`. Stack groups in CI as they run today.

**Target Platform**: the gateway in its container.

**Project Type**: one service's core and four of its features.

**Performance Goals**: a write puts or removes only the items of the file it changed; a log line appended puts one item and removes at most the line that fell off the end; a search reads the same candidates as today (SC-005).

**Constraints**: nothing of a passage, title or query in the audit log or a log (FR-017); the tool list still fits a turn; no feature names another; the core names no feature; INDEX.md and `.git` never indexed.

**Scale/Scope**: a household. Touched: `core/declare.rs` (`Kind`), `core/index/mod.rs` (groups, `about` in hits), `core/commands.rs` and `core/folders/mod.rs` (`reindex`), `core/testing/conformance.rs` (group names), `core/testing/probe.rs` (its kinds); `features/memory` (`actions.rs`, `store.rs`, `lib.rs`, tests); `features/schedule` (`search.rs` new, `actions.rs`, `source.rs`, `lib.rs`, tests); `features/job` (`search.rs` new, `actions.rs`, `lib.rs`, tests); `features/library` (`lib.rs`, tests); `features/files` (its `Kind` literal); `sesh-stub-llm` only if a fake names `memory.reindex`; `docs/architecture/solutions-architecture.md`; `README.md` and `AGENTS.md` where they name `memory reindex` or the index's kinds.

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1.*

- **I. The control plane is the only trusted zone**: the gateway alone
  writes the index; what is indexed is decided by each feature's code
  from the file's path, never by a file's words. PASS.
- **II. One way out**: no new tool, listener or outside service;
  search stays `library.search` through the gateway. PASS.
- **III. Agents never see secrets**: no credential is in a folder or
  the index. PASS.
- **IV. Per-user isolation**: every item has its owner under forced
  row-level security, as today; each feature's handle puts only its
  own kinds; a search reads only the caller's owner. Negative tests: a
  second person's schedule, skill, run section and other file are never
  found (FR-015). PASS.
- **V. Side effects need approval**: search reads; `sesh folder
  reindex` is the operator's and changes only the index. Nothing an
  agent writes changes. PASS.
- **VI. Agent-authored content never becomes trusted implicitly**:
  every result is returned as data under a kind that says who wrote
  it; the library's words say so (FR-016); a hostile state found by
  search comes back as data (a unit test); nothing found is read as an
  instruction or configuration, and being findable gives no agent a
  way to write anything. PASS.
- **VII. Local-first**: the index is in the home's Postgres. PASS.
- **VIII. Adopt before build**: nothing new is adopted or built beyond
  two optional parts of a kind. PASS.
- **IX. Swappable inference**: untouched; the new passages are
  embedded by the same alias. PASS.
- **X. Every guarantee is executable**: each FR has a test (tasks.md);
  the conformance walk gains the check on group names; no check is
  weakened. `memory.reindex`'s test moves to `folder reindex`. PASS.
- **XI. sesh knows what it did**: untouched; the record of a run is
  findable, not changed. PASS.

No ADR: no principle, component boundary, scoping or approval rule
changes, and the threat model's rule for search (F28) holds as it is.

## Project Structure

### Documentation (this feature)

```text
specs/120-folder-search/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── search.md
├── checklists/
└── tasks.md
```

### Source Code (repository root)

```text
crates/sesh-gateway-core/src/
├── declare.rs              # Kind { group, about }
├── index/mod.rs            # a search's kind may be a group; Hit.about
├── commands.rs             # folder reindex
├── folders/mod.rs          # reindex: Place::changed with every path
└── testing/conformance.rs  # a group is well named and no kind's id
crates/features/memory/src/
├── store.rs                # sections of a note; other files
├── actions.rs              # sync: run and memory-other; about
└── lib.rs                  # kinds run, memory-other; reindex gone
crates/features/schedule/src/
├── search.rs               # new: a schedule's items, in step
├── actions.rs, source.rs   # call search after each write
└── lib.rs                  # kinds, Place::changed
crates/features/job/src/
├── search.rs               # new: a skill's items, in step
├── actions.rs              # call search after each write; changed
└── lib.rs                  # kinds
crates/features/library/src/lib.rs   # groups, about, words
```

**Structure Decision**: the work stays in the features that own each
place, plus two optional parts of a kind in the core (research R1).

## Complexity Tracking

None.
