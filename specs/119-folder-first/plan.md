# Implementation Plan: A folder for each person: what sesh knows and what it is asked to do on a schedule are plain files

**Branch**: `claude/project-thread-vxr6n2` | **Date**: 2026-12-24 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/119-folder-first/spec.md`

## Summary

On main a person's memory is rows in `memories` with a profile mark,
shown on one card; a schedule is a row whose request can never change;
a scheduled run starts fresh and keeps nothing from the run before;
and nothing a person can open says what sesh did on a given day.

This plan:

- adds `core/folders.rs` (`Folders`), the one module that names and
  writes a person's folder on the gateway's volume, with a small
  header parser, a core record of each change and of the text before
  it, a check that brings search in step with the files, and
  `cx.folder` for a feature that declares a place in the folder;
- rebuilds `memory` on files: a long-term file given whole before each
  turn (a change asks), pages for people and subjects with lists the
  gateway writes, and a note for each day; entries stamped by the
  gateway with where they came from;
- makes a schedule a file, a time and a brief under fixed headings,
  run only on text the person approved, changeable on their yes, with
  three ways to run (times of day, every so often, once);
- gives each schedule a state file its run is handed and may replace,
  and a log the gateway writes a line to for every run, with four
  outcomes stated through one closing tool;
- adds one hook, `run_ended`, through which memory writes the day's
  ledger from the core's own record of a run;
- gives the person a page for every file: read, edit, history, put
  back, forget;
- records the decision as ADR 0113.

Tests come first at each interface: `Folders` against a temporary
directory and the tests' Postgres; memory and schedule through the
kernel with the test kit; the conformance walk untouched.

## Technical Context

**Language/Version**: Rust (stable, pinned) in the gateway's core, the two features, `sesh-core`, the CLI and the stub; `#![forbid(unsafe_code)]` as everywhere in the trusted plane. No change to the agent runtime's code.

**Primary Dependencies**: none new. `tokio` (`task::spawn_blocking`, as `core/blobs.rs` uses), `sha2`, `tokio-postgres`, `serde` as today. No YAML, TOML or git library; no process is spawned (research R2, R4).

**Storage**: plain text files on the `gateway-data` volume under `/var/lib/sesh/folders/<owner folder>/` (research R1). Postgres: two new core tables, `folder_changes` and `folder_versions`, under forced row-level security; `memories` and `memory_changes` go; `schedules` loses `request`, `recipe` and gains `folder`, `approved`, `unread`, `unread_told`, `finished_at`; `schedule_quiet_runs` becomes `schedule_run_ends`. No migration (ADR 0043 d30).

**Testing**: `cargo test -p sesh-gateway-core` for `folders` (paths, the lock, a cut-off write, the check, versions, forget) and the new hook; `-p sesh-feature-memory`, `-p sesh-feature-schedule` for the features; `-p sesh-features` for the conformance walk, cards on one phone and the tool list in a turn; `-p sesh-cli --test principles` and `--test specs` for the structure checks; `-p sesh-stub-llm`; `make check`. Stack groups in CI: `household_stack`, `household_work_stack`, `restore_stack`, `eval_stack`.

**Target Platform**: the gateway in its container, on its one read-write volume.

**Project Type**: one service's core and two of its features, with a new store beside the database.

**Performance Goals**: a turn reads at most three small files before it starts (the long-term file and two lists); a save is one file write and one transaction; a scheduler pass opens no file for a schedule that is not due; rebuilding search for 2,000 entries finishes within the time `sesh memory reindex` takes today.

**Constraints**: memory's room before a turn stays 4,000 characters; a scheduled run's request (brief, state, log lines) stays under 6,000 characters; the whole tool list still fits a turn (the test over every feature); a file is whole after any interruption; no path leaves a person's folder; nothing of a file's words in the audit log, a log line of the gateway's, or this repository.

**Scale/Scope**: a household: a few people, a few thousand entries and a few dozen schedules each. New: `core/folders.rs`, `core/folders/header.rs`, `core/cards/folder.rs`, two core tables, one hook, `Keeps.folder`, `cx.folder`. Rewritten: `features/memory` (`actions.rs`, `store.rs`, `cards.rs`, `schema.sql`, `lib.rs`, tests, seed), `features/schedule` (`actions.rs`, `store.rs`, `source.rs`, `trigger.rs`, `cards.rs`, `schema.sql`, `lib.rs`, tests, seed). Touched: `core/declare.rs`, `core/cx.rs`, `core/hooks.rs`, `core/runs/ending.rs`, `core/kernel/stored.rs`, `core/commands.rs`, `core/tables.rs`, `core/testing/`; `sesh-gateway/src/main.rs` (the root); `sesh-core` (a settings section); `sesh-cli` (`eval/bench.rs`, `eval/suite.rs`, `tests/principles.rs`, `tests/stack/`); `sesh-stub-llm` (scripts and fakes); `deploy/` only if the directory needs making in the image; `AGENTS.md`, `README.md`, the architecture document and diagram, ADR 0113 and the decisions' index; card pictures.

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1 (unchanged).*

- **I. The control plane is the only trusted zone**: the folder is
  written by the gateway alone; which file a call may write is decided
  in the core and the feature, never by a brief or a prompt. Where an
  entry came from is set by the gateway from the run's record. The
  log and the ledger are the gateway's words. PASS.
- **II. One way out**: no agent, script or runtime gets a file system;
  every read and write of a folder is a declared action through the
  kernel. No listener, network or outside service is added; `memory`
  and `schedule` still reach nothing outside sesh (ADR 0112). PASS.
- **III. Agents never see secrets**: untouched. A folder holds no
  credential; the files' words are in no log. PASS.
- **IV. Per-user isolation**: files are not under row-level security,
  so isolation is `core/folders.rs`'s: the directory comes from the
  calling agent's owner, a relative path is checked piece by piece, no
  link is followed, and a feature reaches only the places it declared.
  Negative tests: another owner's path by every spelling; a feature
  outside its place; a link planted in a folder. The two new tables
  have an `owner` column under forced row-level security. PASS.
- **V. Side effects need approval**: making a schedule asks every
  time, as today; changing one now asks with the difference where
  before it could not change. A change to the long-term file asks. No
  standing rule is added. A run's limits are still the gateway's
  approvals whatever a brief says (FR-045). PASS.
- **VI. Agent-authored content never becomes trusted implicitly**:
  this is the principle the change leans on most. Everything read from
  a folder reaches an agent under the one context heading as data; the
  only file read into every turn takes the person's yes to change; a
  schedule runs only on text whose hash the person approved; a run's
  state is handed to the next run marked as data, and an adversarial
  eval task (`inject-schedule`) is added beside `inject-memory`. No
  file is ever read as configuration. PASS.
- **VII. Local-first**: the folder is on the home server. PASS.
- **VIII. Adopt before build**: nothing is adopted; the component map
  gains no row. What is built (a directory, a header of `key: value`
  lines, two tables) is less than adopting git would bring (research
  R2). PASS.
- **IX. Swappable inference**: untouched. PASS.
- **X. Every guarantee is executable**: new structure checks: only
  `core/folders.rs` builds a path under the folders root or opens a
  file there; only `core/folders/header.rs` reads a header; no agent
  action can write a log or a list. The recall benchmark, a scripted
  watch and the injection tasks run in `sesh eval`. No check is
  weakened: memory's and schedule's negative tests are rewritten
  against files with the same assertions. PASS.
- **XI. sesh knows what it did**: the record of outside changes is
  untouched; the day's ledger is written from it and adds a place the
  person can read it. A local file write is audited as any change is.
  PASS.
- **Repository boundaries (ADR 0003)**: a person's folder is on the
  server; tests use made-up people in temporary directories; `make
  no-instance-data` gains the folders root. PASS.
- **Development Workflow**: specify, clarify, plan, tasks, analyze,
  checklist, then implement, test first.

**An ADR is needed** (AGENTS.md step 3): a new store beside the
database changes a component boundary (what the gateway keeps where),
the scoping rule for it (isolation by path, not by row), and what a
background run may write. **ADR 0113, "Each person has a folder, and
its files are the truth of what sesh remembers and of its
schedules"**, in `docs/decisions/`. It amends ADR 0102 (a second kind
of thing on the gateway's volume) and builds on ADR 0112 (what fills
the gap the watcher left). It is written in its task (tasks.md), not
here. No amendment to the constitution: no principle changes and no
check is weakened.

## Decisions

### D1. `core/folders.rs`: `Folders` (FR-001 to FR-008)

The kernel holds one `Folders`, rooted at `SESH_FOLDERS_DIR`. It alone
builds a path under the root. A path is a list of pieces, each matching
`[A-Za-z0-9][A-Za-z0-9._-]{0,79}` and none `.` or `..`; the file is
opened with no link followed and must be a regular file. `write` is
the one way a file changes (research R3): the owner's lock, the
version and change rows, the temporary file and rename. `check` brings
records and search in step with the files. See
[contracts/folder.md](contracts/folder.md), research R1 to R3.

### D2. A place, and `cx.folder` (FR-002, FR-003)

A feature declares `Keeps.folder: &[Place]`: a path prefix, a label,
and its action for a person's edit. `cx.folder()` is refused for a
feature that declares none and reaches only its places. `memory`
declares `MEMORY.md`, `people/`, `topics/`, `notes/`; `schedule`
declares `schedules/`. Two features declaring overlapping places fail
the test over every feature.

### D3. Where a change came from (FR-004, FR-010)

`Folders::write` takes no origin from its caller: it reads the actor
and the run from the `Cx` (a person's card, the operator, a chat's
run, a source's run with its declared words) and writes it to the
change row; `cx.folder().stamp()` gives the same words for an entry's
stamp. Research R5.

### D4. Versions and forget (FR-005, FR-017)

`folder_versions` holds the text before each change; `forget(path,
lines)` rewrites the file without those lines, deletes that path's
versions and removes the index items, in one write; the audit row says
an entry was forgotten. Housekeeping prunes by age and count. Research
R2.

### D5. Memory on files (FR-009 to FR-018)

`features/memory` keeps no table. `remember {fact, about?, topic?,
lasting?}` picks the file: the day's note by default; a person's page;
a subject's page; the long-term file (asks, with the lines before and
after on the card; refused outside a chat). It replaces an entry it
restates in the same file. A page that does not exist is made with a
header. The lists are rewritten from the headers in the same write
path. `recall` returns entries with file, line and `ref`; `read {file,
from?}` a window of a file; `forget {ref}`. A background run's
`remember` goes to the day's note whatever it asks, and it may forget
or replace only what it wrote in that run. See
[contracts/memory.md](contracts/memory.md), research R5 to R7.

### D6. Before a turn (FR-015)

Memory's `before_turn` reads the long-term file and the two lists from
the folder and searches for the message, within the limits in research
R7. Each found entry is given with its file and its stamp.

### D7. A schedule is a file (FR-021 to FR-030)

`features/schedule` writes `schedules/<name>/schedule.md` on the
person's yes and stores its hash as `approved`. `propose` takes the
brief's parts as arguments (`each_time`, `keep`, `changed`,
`not_a_finding`, `finished`) or a recipe's name, and `at` (one to six
times), `days`, `every_minutes` or `once`. `change {id, ...}` is a
chat-only tool that asks with the difference; a card button does the
same for the person without an ask. `due` checks the file's hash
before each run (research R8). Ending moves the directory under
`schedules/ended/<name>-<date>/`. See
[contracts/schedule.md](contracts/schedule.md), research R8, R9.

### D8. State, the closing tool and the log (FR-031 to FR-040)

`Due.request` is the brief and then the handed block. `schedule_done`
replaces `schedule_nothing`. `ended` writes the log line through
`cx.folder()` as the core's actor, counts runs that could not check,
answers `Posting::Nothing` for `nothing` and `cannot_check`, the
gateway's one line after two in a row, and the schedule's card with
End offered on `finished`. No action of an agent's can write `log.md`.
Research R10.

### D9. The ledger hook (FR-041 to FR-043)

`Hooks.run_ended: Option<RunEndedFn>`, called from
`core/runs/ending.rs` and `core/kernel/stored.rs` (research R11).
Memory's handler adds a section to the day's note under a heading the
gateway owns; an agent's `remember`, `forget` and replace refuse a
line inside such a section.

### D10. The person's pages (FR-019, FR-020)

A core card `folder` lists the declared places. Memory's card replaces
its `list` card: files by kind, a file's text with Edit, its history
with Put back, an entry's Forget. The schedule card gains the brief's
parts, the last five log lines, links to the state and the whole log,
Approve and Put back for a changed file, and End where a run said
finished. Operator commands: `sesh folder where|list|read|check|remove
<owner>` (core), `sesh memory reindex <owner>`, as the gateway lists
them. Research R12.

### D11. The scheduling guide (FR-026)

The guide is the `about` of `schedule_propose` and the doc comments of
its arguments, written by
`specs/047-shorter-tool-list/contracts/tool-words.md`, and the fixed
words a run is given (`RUN_WORDS`). No file holds it and no agent can
change it.

### D12. What goes

`memories`, `memory_changes`, the profile mark and its settings
(`profile_max_facts`, `profile_max_chars`), `memory_profile`, `mark`,
`unmark`; `schedules.request` and `.recipe`, `schedule_quiet_runs`,
`schedule_nothing`; the memory `list` card. Nothing is kept as an
alias (ADR 0043 d30).

## Project Structure

### Documentation (this feature)

```text
specs/119-folder-first/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── folder.md        # the store, a place, a header, a change
│   ├── memory.md        # memory's files, tools, the turn's notes
│   └── schedule.md      # the schedule file, a run's block, the log
├── checklists/
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/sesh-gateway-core/src/
├── folders.rs               # new: Folders, Place, write, check, forget
├── folders/header.rs        # new: the one header parser
├── cards/folder.rs          # new: the folder card, a file's blocks
├── declare.rs               # Keeps.folder, Hooks.run_ended
├── cx.rs                    # cx.folder()
├── hooks.rs                 # run_ended
├── runs/ending.rs           # calls run_ended
├── kernel/stored.rs         # calls run_ended for a stored call
├── commands.rs              # sesh folder ...
├── tables.rs                # folder_changes, folder_versions
└── testing/                 # a temporary folders root in the test kit

crates/features/memory/src/      # rewritten on files
crates/features/schedule/src/    # schedule.md, state.md, log.md

crates/sesh-gateway/src/main.rs  # SESH_FOLDERS_DIR
crates/sesh-core/src/            # [gateway.folders] settings
crates/sesh-cli/
├── src/eval/bench.rs, suite.rs  # the store size; watch and inject tasks
├── tests/principles.rs          # the new structure checks
└── tests/stack/                 # household, restore steps
crates/sesh-stub-llm/src/        # scripts and fakes for the new tools

docs/decisions/0113-each-person-has-a-folder.md
docs/architecture/solutions-architecture.md, diagram.jsx, architecture.svg
AGENTS.md, README.md, docs/screenshots/cards/
```

**Structure Decision**: the store is the core's, because two features
keep files in one person's folder and a feature may not name another;
each feature declares its place and reaches only that. Nothing new is
a crate.

## Complexity Tracking

No violation to justify. Two things are heavier than they look and are
named so the tasks size them honestly:

| What | Why it is needed | The simpler way, and why not |
|------|------------------|------------------------------|
| A file write and its rows are not one commit | files are the truth (FR-001) | text in Postgres: transactional, but then there is no folder a person can open |
| `memory` and `schedule` are rewritten, not extended | their tables are what the files replace | keeping rows beside files: two truths, and sesh is built as if fresh |
