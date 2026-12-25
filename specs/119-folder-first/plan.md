# Implementation Plan: A folder for each person: what sesh knows and what it is asked to do on a schedule are plain files

**Branch**: `claude/project-thread-vxr6n2` | **Date**: 2026-12-24 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/119-folder-first/spec.md`, as revised on 2026-12-24 with the owner's answers (its Clarifications, the sessions after the first)

## Summary

On main a person's memory is rows in `memories` with a profile mark,
shown on one card; a schedule is a row whose request can never change;
a scheduled run starts fresh and keeps nothing from the run before;
and nothing a person can open says what sesh did on a given day.

This plan:

- adds `core/folders/` (`Folders`), the one place that names and
  writes a person's folder: a directory of plain files on the
  gateway's one volume that is its own git repository, written by
  `gix` through one module, with a record of each change written
  before the disk and settled after, a small header parser, a check
  that takes in a file changed outside sesh, and `cx.folder` for a
  feature that declares a place in the folder;
- rebuilds `memory` on files under `memory/`: a long-term file given
  whole before each turn (a change asks), pages for people and
  subjects with lists the gateway writes, and a note for each day in
  `daily-notes/`; one save call for the agent; entries stamped by the
  gateway with where they came from; a forget that is a plain edit;
- makes a schedule a file, a calendar line with a time zone and a
  brief under fixed headings, run only on the version the person
  approved, changeable on their yes;
- gives each schedule a state file its run is handed and may replace,
  and a log the gateway writes a line to for every run, with four
  outcomes stated through one closing tool;
- adds one hook, `run_ended`, through which memory writes the day's
  ledger from the core's own record of a run;
- makes a saved plan a skill, a file in `skills/` in place of a row in
  `job_recipes`: read strictly, checked as a plan at each use,
  changed by an agent only on the person's yes to the difference, and
  begun by a schedule only at a version the person made or approved;
- gives the person a page for every file: read, edit, history, put
  back, forget;
- records the decision as ADR 0113.

The store, the calendar line, the skill file's reader and the rule
that a schedule runs only on an approved version were built once on
`feature/folder-store` for specs/108. That branch cannot be merged (main has since moved every
feature into its own crate and rewritten the turn and the runs), so
its code is ported: read there, written here against main, with its
tests.

Tests come first at each interface: `Folders` against a temporary
directory and the tests' Postgres; memory and schedule through the
kernel with the test kit; the conformance walk untouched.

## Technical Context

**Language/Version**: Rust (stable, pinned) in the gateway's core, the two features, the CLI and the stub; `#![forbid(unsafe_code)]` as everywhere in the trusted plane. No change to the agent runtime's code.

**Primary Dependencies**: two new crates, each reached through one module. `gix` (gitoxide, pure Rust, `default-features = false, features = ["sha1"]`) by `core/folders/git.rs`: no C library and no `git` program in the gateway's image (research R2). `oncalendar` (`default-features = false, features = ["jiff"]`; no `unsafe`, depends only on `jiff`, which sesh has) by `features/schedule/when.rs` (research R9). Both get a row in the component map of `principles.rs` and their licences pass `cargo deny`. Otherwise `tokio` (`task::spawn_blocking`, as `core/blobs.rs` uses), `tokio-postgres`, `serde`, `jiff` as today. No YAML or TOML library; no process is spawned.

**Storage**: plain text files on the `gateway-data` volume under `/var/lib/sesh/folders/<owner folder>/`, each such directory a git repository (`.git/` beside the files; research R1, R2). Postgres: one new core table, `folder_changes`, under forced row-level security; `memories` and `memory_changes` go; `schedules` loses `request`, `recipe` and `trigger` and gains `folder`, `approved`, `when_lines`, `tz`, `unread`, `unread_told`, `finished_at`; `schedule_quiet_runs` becomes `schedule_run_ends`; `job_recipes` goes and `job_skill_counts` comes, and `jobs.recipe` becomes `jobs.skill`. No migration (ADR 0043 d30).

**Testing**: `cargo test -p sesh-gateway-core` for `folders` (paths, git, the change record and its recovery, a cut-off write, the check, history, put back) and the new hook; `-p sesh-feature-memory`, `-p sesh-feature-schedule`, `-p sesh-feature-job` for the features; `-p sesh-features` for the conformance walk, cards on one phone and the tool list in a turn; `-p sesh-cli --test principles` and `--test specs` for the structure checks; `-p sesh-stub-llm`; `make check`. Stack groups in CI: `household_stack`, `household_work_stack`, `restore_stack`, `eval_stack`. The eval's setups for `watch-state`, `inject-schedule` and `inject-skill` are a list of steps, an agent's call or the operator's command (research.md R16).

**Target Platform**: the gateway in its container, on its one read-write volume.

**Project Type**: one service's core and two of its features, with a new store beside the database.

**Performance Goals**: a turn reads at most three small files before it starts (the long-term file and two lists); a save is one file write, one commit and two short transactions; a scheduler pass opens no file for a schedule that is not due; rebuilding search for 2,000 entries finishes within the time `sesh memory reindex` takes today. The recall benchmark is run on main and on this change and reported side by side; no figure gates the change (SC-002).

**Constraints**: memory's room before a turn stays 4,000 characters; a scheduled run's request (brief, state, log lines) stays under 6,000 characters; the whole tool list still fits a turn (the test over every feature); a file is whole after any interruption; no path leaves a person's folder; nothing of a file's words or a path in the audit log, a commit's message, a table but the index, a log line of the gateway's, or this repository; a folder's history is never rewritten.

**Scale/Scope**: a household: a few people, a few thousand entries and a few dozen schedules each. New: `core/folders/` (`mod.rs`, `paths.rs`, `git.rs`, `changes.rs`, `header.rs`), `core/cards/folder.rs`, one core table, one hook, `Keeps.folder`, `cx.folder`, `features/schedule/when.rs` and `file.rs`. Rewritten: `features/memory` (`actions.rs`, `store.rs`, `cards.rs`, `schema.sql`, `lib.rs`, tests, seed), `features/schedule` (`actions.rs`, `store.rs`, `source.rs`, `trigger.rs` gone for `when.rs`, `cards.rs`, `schema.sql`, `lib.rs`, tests, seed). Changed in part: `features/job` (`skill.rs` new; `actions.rs`, `store.rs`, `source.rs`, `cards.rs`, `schema.sql`, `lib.rs`, tests, seed for skills in place of recipes; its plans, steps and runs untouched). Touched: `core/declare.rs`, `core/cx.rs`, `core/hooks.rs`, `core/runs/ending.rs`, `core/kernel/stored.rs`, `core/commands.rs`, `core/tables.rs`, `core/deferred.rs`, `core/testing/`; `sesh-gateway/src/main.rs` (the root); the workspace's `Cargo.toml` and `deny.toml`; `sesh-cli` (`eval/bench.rs`, `eval/suite.rs`, `tests/principles.rs`, `tests/stack/`); `sesh-stub-llm` (scripts and fakes); `deploy/` only if the directory needs making in the image; `AGENTS.md`, `README.md`, the architecture document and diagram, ADR 0113 and the decisions' index; card pictures.

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1 and again after the revision of 2026-12-24 (principle VIII's answer changed; the rest stand).*

- **I. The control plane is the only trusted zone**: the folder is
  written by the gateway alone; which file a call may write is decided
  in the core and the feature, never by a brief or a prompt. Where an
  entry came from is set by the gateway from the run's record. The
  log, the ledger and every commit's message are the gateway's words.
  PASS.
- **II. One way out**: no agent, script or runtime gets a file system
  or a git; every read and write of a folder is a declared action
  through the kernel. No listener, network or outside service is
  added; `gix` is used on the local disk only, with no remote, no
  fetch and no push; `memory` and `schedule` still reach nothing
  outside sesh (ADR 0112). PASS.
- **III. Agents never see secrets**: untouched. A folder holds no
  credential; the files' words are in no log. PASS.
- **IV. Per-user isolation**: files are not under row-level security,
  so isolation is `core/folders/`'s: the directory comes from the
  calling agent's owner, a relative path is checked piece by piece
  before the disk, no link is followed, `.git` is not a path, and a
  feature reaches only the places it declared. Negative tests: another
  owner's path by every spelling; a feature outside its place; a link
  planted in a folder; a path into `.git`. `folder_changes` has an
  `owner` column under forced row-level security and holds a path's
  digest, never the path. PASS.
- **V. Side effects need approval**: making a schedule asks every
  time, as today; changing one now asks with the difference where
  before it could not change. A change to the long-term file asks. An
  agent's change to a skill asks, and starting one asks as starting a
  recipe does. No standing rule is added. A run's limits are still the gateway's
  approvals whatever a brief says (FR-045). PASS.
- **VI. Agent-authored content never becomes trusted implicitly**:
  this is the principle the change leans on most. Everything read from
  a folder reaches an agent under the one context heading as data; the
  only file read into every turn takes the person's yes to change; a
  schedule runs only on the version the person approved, and begins a
  skill only at a version the person made or approved; a skill's file
  is checked as a new plan at every use; a background run can write
  only the day's note and its own state; a run's state
  is handed to the next run marked as data, and an adversarial eval
  task (`inject-schedule`) is added beside `inject-memory`. No file is
  ever read as configuration. PASS.
- **VII. Local-first**: the folder is on the home server. PASS.
- **VIII. Adopt before build**: history is not built: it is git, by
  `gix`, reached only by `core/folders/git.rs`; a calendar line is
  read by `oncalendar`, reached only by `features/schedule/when.rs`.
  Both are added to the component map of `principles.rs`. What stays
  built is small: a directory, a header of `key: value` lines, one
  table. PASS.
- **IX. Swappable inference**: untouched. PASS.
- **X. Every guarantee is executable**: new structure checks: only
  `core/folders/` builds a path under the folders root or opens a file
  there; only `core/folders/git.rs` names `gix`; only
  `core/folders/header.rs` reads a header; only
  `features/schedule/when.rs` names `oncalendar`; no agent action can
  write a log or a list. The recall benchmark, a scripted watch and
  the injection tasks run in `sesh eval`. No check is weakened:
  memory's and schedule's negative tests are rewritten against files
  with the same assertions, except the forget's, which now asserts
  what the owner chose (gone from the file, search and every turn;
  kept by history). PASS.
- **XI. sesh knows what it did**: the record of outside changes is
  untouched; the day's ledger is written from it and adds a place the
  person can read it. A change to sesh's own disk gets the same kind
  of record (`folder_changes`, started before, settled after), so a
  restart knows what was under way. PASS.
- **Repository boundaries (ADR 0003)**: a person's folder and its git
  repository are on the server, never in this repository; tests use
  made-up people in temporary directories; `make no-instance-data`
  gains the folders root. PASS.
- **Development Workflow**: specify, clarify, plan, tasks, analyze,
  checklist, then implement, test first.

**An ADR is needed** (AGENTS.md step 3): a new store beside the
database changes a component boundary (what the gateway keeps where),
the scoping rule for it (isolation by path, not by row), what a
background run may write, and adopts two components. **ADR 0113,
"Each person has a folder, and its files are the truth of what sesh
remembers and of its schedules"**, in `docs/decisions/`. It amends ADR
0102 (a second kind of thing on the gateway's volume) and builds on
ADR 0112 (what fills the gap the watcher left). It takes up the
decisions of ADR 0104, which was written for specs/108 on
`feature/folder-store` and never reached main: git by `gix` through
one module, a change recorded before the disk, a forget as a plain
edit, a calendar line; and says where it differs (one volume, plain
files beside the history, what a run may write, one save call). It is
written in its task (tasks.md), not here. No amendment to the
constitution: no principle changes and no check is weakened.

## Decisions

### D1. `core/folders/`: `Folders` (FR-001 to FR-008)

The kernel holds one `Folders`, rooted at `SESH_FOLDERS_DIR`. A
person's directory is `<root>/<owner_folder>/`, made on first use with
its repository. Only `core/folders/` builds a path under the root.
`paths.rs` checks a path before the disk: pieces of
`[A-Za-z0-9][A-Za-z0-9._-]{0,79}`, none `.` or `..`, at most five, so
no piece starts with a dot and `.git` cannot be named; it also makes a
name from offered words (`slug`) and a path's digest. A file is opened
with no link followed and must be a regular file. See
[contracts/folder.md](contracts/folder.md), research R1.

### D2. git, through one module (FR-001, FR-004, FR-005, SC-011)

`core/folders/git.rs` is the only module that names `gix`. Each
folder's history is one branch of first-parent commits, never merged
and never rewritten, with no reflog and no remote. A commit is written
from the tip's tree with the changed paths' blobs replaced; its author
is `sesh`, its time the change's own, its message fixed words the core
gives (the kind of change and where it came from), never a file's text
or a path. A file's version is its git blob id. Everything in it is
blocking and runs off the async threads. Research R2.

### D3. A change is recorded before the disk (FR-006, constitution XI)

`core/folders/changes.rs` keeps `folder_changes`. `Folder::write`
holds the owner's lock (one change at a time in a folder), checks the
version each write names if it names one, inserts a started record and
commits it on its own, writes each file (a temporary file, sync,
rename, sync the directory), writes the commit, and then, in the
action's transaction, settles the record, puts the files in the index
and audits. A started record found on start, or before the next
change to that folder, is finished or failed by what the folder holds.
The disk wins: a change that reached the disk and whose action then
failed is finished by recovery, not undone. Research R3.

### D4. Files changed outside sesh (FR-020)

`Folders::check(owner)` compares each file under a declared place
with the tip's tree. Where they differ and no started record explains
it, it commits what is there as one change "outside sesh", records it,
and tells each place's feature so search and records follow. It runs
at start, hourly as housekeeping, and by `sesh folder check <owner>`.
Files outside every declared place, and `.git`, are left alone.
Research R3.

### D5. A place, and `cx.folder` (FR-002, FR-003)

A feature declares `Keeps.folder: &[Place]`: a path prefix, a label,
its action for a person's edit, and what to do when a file changed
outside sesh. `cx.folder()` is refused for a feature that declares
none and reaches only its places. `memory` declares `memory/`;
`schedule` declares `schedules/`; `job` declares `skills/`. Two features declaring overlapping
places fail the test over every feature.

### D6. Where a change came from (FR-004, FR-010)

`Folder::write` takes no origin from its caller: it reads the actor
and the run from the `Cx` (a person's card, the operator, a chat's
run, a source's run with its declared words) and writes it to the
change record and into the commit's fixed message;
`cx.folder().stamp()` gives the same words for an entry's stamp.
Research R5.

### D7. History, put back and forget (FR-005, FR-017, FR-019)

`history(path, limit)` reads the settled records for a path's digest,
newest first; `kept(version)` reads that blob's text from git; the
card works out "before and after" from two versions. `put_back` is a
write of an earlier version's text. A forget is a write of the file
without the entry's line, with the index item removed in the same
transaction: one more commit, nothing rewritten, no special case in
the store. Nothing prunes a folder's history.

### D8. Memory on files (FR-009 to FR-018)

`features/memory` keeps no table. `remember {fact, about?, subject?,
lasting?}` is the agent's one call and picks the file: the day's note
by default; a person's page; a subject's page; the long-term file
(asks, with the lines before and after on the card; refused outside a
chat). Under the folder's lock it reads the file, replaces an entry
the new one restates or adds the line, and writes; the agent names no
version. A page that does not exist is made with a header. The lists
are rewritten from the headers in the same change. `recall` returns
entries marked as memory with file, line and `ref`; `read {file,
from?}` a window of a file; `forget {ref}`. A background run's
`remember` goes to the day's note whatever it asks, and it may forget
or replace only what it wrote in that run. The person's `edit {file,
text, version}` names the version they were shown and is refused over
a newer one. See [contracts/memory.md](contracts/memory.md), research
R5 to R7.

### D9. Before a turn (FR-015)

Memory's `before_turn` reads the long-term file and the two lists from
the folder and searches for the message, within the limits in research
R7. Each found entry is given with its file and its stamp.

### D10. A schedule is a file (FR-021 to FR-030)

`features/schedule` writes `schedules/<name>/schedule.md` on the
person's yes and stores its version as `approved`, with a copy of its
calendar lines and time zone so a scheduler pass opens no file.
`file.rs` composes and reads the file; `when.rs` reads calendar lines
and gives the next times over all of them. `propose` takes the brief's
parts as arguments (`each_time`, `keep`, `changed`, `not_a_finding`,
`finished`) or a skill's name, and `when`, one to six calendar lines
(the owner, 2026-12-24: "Several lines"); the time zone is the
household's. A line that does not parse, lines that never come, or
times that come closer than `min_minutes` over all the lines are
refused before anyone is asked. The ask's card shows each line and the
next three times. `change {id, ...}` is a chat-only tool that asks with the
difference and carries the version it was made against; a card button
does the same for the person without an ask. `due` compares the
file's version with `approved` before each run (research R8). The
last day, the chat results go to, quiet hours and a pause are the
record's, set on the card as today. Ending moves the directory under
`schedules/ended/<name>-<date>/` in one change. See
[contracts/schedule.md](contracts/schedule.md), research R8, R9.

### D11. State, the closing tool and the log (FR-031 to FR-040)

`Due.request` is the brief and then the handed block. `schedule_done`
replaces `schedule_nothing`. `ended` writes the log line through
`cx.folder()` as the core's actor, counts runs that could not check,
answers `Posting::Nothing` for `nothing` and `cannot_check`, the
gateway's one line after two in a row, and the schedule's card with
End offered on `finished`. No action of an agent's can write `log.md`.
Research R10.

### D12. The ledger hook (FR-041 to FR-043)

`Hooks.run_ended: Option<RunEndedFn>`, called from
`core/runs/ending.rs` and `core/kernel/stored.rs` (research R11).
Memory's handler adds a section to the day's note under a heading the
gateway owns; an agent's `remember`, `forget` and replace refuse a
line inside such a section.

### D13. The person's pages (FR-019, FR-020)

A core card `folder` lists the declared places. Memory's card replaces
its `list` card: files by kind, a file's text with Edit, its history
with Put back, an entry's Forget. The schedule card gains the brief's
parts, the calendar line with its next three times, the last five log
lines, links to the state and the whole log, Approve and Put back for
a changed file, and End where a run said finished. Operator commands:
`sesh folder where|list|read|check|remove <owner>` (core), `sesh
memory reindex <owner>`, as the gateway lists them. Research R12.

### D14. The scheduling guide (FR-026)

The guide is the `about` of `schedule_propose` and the doc comments of
its arguments, written by
`specs/047-shorter-tool-list/contracts/tool-words.md`, and the fixed
words a run is given (`RUN_WORDS`). It teaches the parts of a brief
and gives three calendar lines as examples. No file holds it and no
agent can change it. On the earlier branch the tool list was 8 bytes
under its bound after three new tools; this change adds four tools
(`memory_read`, `schedule_change`, `job_skill`, `job_change`), removes
one and gives `propose` more arguments, so words elsewhere in the list
are cut in the tasks that add them until the test passes.

### D15. What goes

`memories`, `memory_changes`, the profile mark and its settings
(`profile_max_facts`, `profile_max_chars`), `memory_profile`, `mark`,
`unmark`; `schedules.request`, `.recipe` and `.trigger`, `Trigger`
(`Every`, `At`) and `trigger.rs`, `schedule_quiet_runs`,
`schedule_nothing`; the memory `list` card; `job_recipes`,
`jobs.recipe`, the `recipes` card and command, the word "recipe" in
the job's and the schedule's words and cards, and `recipe_gone`.
Nothing is kept as an alias (ADR 0043 d30).

### D16. What is ported from `feature/folder-store`, and what is not

Ported, each rewritten against main with its tests: `folders/git.rs`
(as it is, but the repository gains its files beside it); the change
record (`intents.rs`, here `changes.rs`, one table where the branch
had two); `paths.rs` (with this spec's wider names); the calendar
parser's module and its fixtures (`when.rs`, `when_fixtures.tsv`); the
schedule file's reader (`file.rs`, with the brief's headings); the
rule that a time fires only at the approved version; the skill file's
reader (`features/job/skill.rs`) and its counts' table. Not ported: a
volume for each person; text kept only inside git; the agent's
find-and-replace edit tools, for memory and for skills; memory's
`profile.md` layout; an ended schedule's file removed; `watch:`;
files and the sensitive-file check, which the owner left out of this
spec (2026-12-24); topics and sharing.

### D17. A skill is a file (FR-046 to FR-053)

`features/job` declares the place `skills/` and keeps no recipe table.
`save {id, name}` (the person, on a finished job's card, as today)
writes `skills/<slug>.md` through `skill.rs`: a `name:` header, the
request, and `## Steps` with each step's kind and title on one line
and its other fields beneath. `run {name}` reads the file, checks it
with `plan::shape` for the calling agent and asks with the plan shown,
as today. `skill {name}` gives an agent the plan as the file has it.
`change {name, request?, steps}` is a chat-only tool: the gateway
composes the new file, refuses one that is not a plan or has another
name before anyone is asked, and asks with the lines that differ; the
stored call names the version it was made against. The person's
`skill_edit {name, text, version}` writes without an ask if the text
reads as a plan. `remove` is the person's and the operator's.
`job_skill_counts` (by the path's digest) keeps the counts and
`approved`, the version the person last made or approved: every write
through these actions moves it; a version the check took in from
outside sesh does not. The core's hand-over (`core/takes.rs`,
`Works::begin`) is unchanged in shape; job's `begin`, which a
schedule calls with no ask, refuses a skill whose file is not at
`approved`, and the schedule pauses (`paused_why: skill`) and tells
the person once. No action offered to a background run writes in
`skills/`. See [contracts/skills.md](contracts/skills.md), research
R15.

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
│   ├── schedule.md      # the schedule file, a run's block, the log
│   └── skills.md        # the skill file, its tools, a schedule's use
├── checklists/
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/sesh-gateway-core/src/
├── folders/mod.rs           # new: Folders, Folder, Place, write, check
├── folders/paths.rs         # new: the path rule, slug, digest
├── folders/git.rs           # new: the one module that names gix
├── folders/changes.rs       # new: the record of a change, and recovery
├── folders/header.rs        # new: the one header parser
├── cards/folder.rs          # new: the folder card, a file's blocks
├── declare.rs               # Keeps.folder, Hooks.run_ended
├── cx.rs                    # cx.folder()
├── hooks.rs                 # run_ended
├── runs/ending.rs           # calls run_ended
├── kernel/stored.rs         # calls run_ended for a stored call
├── commands.rs              # sesh folder ...
├── deferred.rs              # the check, as housekeeping
├── tables.rs                # folder_changes
└── testing/                 # a temporary folders root in the test kit

crates/features/memory/src/      # rewritten on files
crates/features/schedule/src/    # file.rs, when.rs; schedule.md, state.md, log.md
crates/features/job/src/         # skill.rs; skills in place of recipes

Cargo.toml, deny.toml            # gix, oncalendar
crates/sesh-gateway/src/main.rs  # SESH_FOLDERS_DIR
crates/sesh-cli/
├── src/eval/bench.rs, suite.rs  # the store size; watch and inject tasks
├── tests/principles.rs          # the component map; the structure checks
└── tests/stack/                 # household, restore steps
crates/sesh-stub-llm/src/        # scripts and fakes for the new tools

docs/decisions/0113-each-person-has-a-folder.md
docs/architecture/solutions-architecture.md, diagram.jsx, architecture.svg
AGENTS.md, README.md, docs/screenshots/cards/
```

**Structure Decision**: the store is the core's, because three features
keep files in one person's folder and a feature may not name another;
each feature declares its place and reaches only that. Nothing new is
a crate of sesh's own.

## Complexity Tracking

No violation to justify. Three things are heavier than they look and
are named so the tasks size them honestly:

| What | Why it is needed | The simpler way, and why not |
|------|------------------|------------------------------|
| A file write, its commit and its rows are not one commit | files are the truth (FR-001) and git is the history (the owner, 2026-12-24) | text in Postgres: transactional, but then there is no folder a person can open |
| `memory` and `schedule` are rewritten, not extended | their tables are what the files replace | keeping rows beside files: two truths, and sesh is built as if fresh |
| A large library (`gix`) in the trusted plane | history, versions and an ordinary git's view of a folder, without a C library or a `git` program | versions as rows in Postgres (this plan's first draft): no dependency, but not a git repository, which the owner chose |
