# 0113. Each person has a folder, and its files are the truth of what sesh remembers and of its schedules

- **Status**: Proposed; amended by 0118
- **Date**: 2026-12-24
- **Feature**: specs/119-folder-first
- **Supersedes / Amends**: amends ADR 0102 (the gateway's volume is
  mounted at `/var/lib/sesh` and holds each person's folder under
  `folders/` beside the files a person sends under `files/`, named by
  the same rule); builds on ADR 0112 (what a schedule keeps between runs,
  which that record left open); takes up the decisions of ADR 0104,
  which was written for specs/108 on `feature/folder-store` and never
  reached main

## Context

What sesh remembered about a person was rows: short facts in
`memories`, a schedule's request in `schedules`, a saved plan in
`job_recipes`. A person could not open any of it, read it whole, edit
it with their own tools or see how it had changed. A scheduled run
started fresh every time and kept nothing between runs (ADR 0112 d7),
so it could say what a page says now and never what changed.

The owner asked for the folder to be the primary way sesh stores and
remembers things, working as Meta's Muse does by its own account: a
long-term file that is always read, pages for people and subjects, a
note a day, and a schedule that is a time plus a brief with its own
state and log. (What Muse does rests on what it said of itself, which
nothing here checks; this record decides what sesh does.)

An earlier branch (specs/108, ADR 0104) built a store for this with a
volume for each person and text kept only inside a git repository. It
never reached main, which moved on by seven specs. This record takes
its decisions that still hold and changes the ones the owner changed
on 2026-12-24.

## Decision

1. **A directory for each person on the gateway's one volume.** Under
   the folders root (`SESH_FOLDERS_DIR`, default
   `/var/lib/sesh/folders`, on `gateway-data`, which is mounted at
   `/var/lib/sesh` and keeps the files a person sends under `files/`
   as before) each person has
   `<root>/<owner_folder>/`, named by the digest ADR 0102 already uses
   for their files, never by their id. It is made on first use. The
   files in it are plain text a person can open, and they are the
   truth: Postgres keeps the search index, the record of changes, the
   asks, the runs and the audit log, and nothing in it outranks a
   file.
2. **One module names the folder, and one place checks a path.** Only
   `core/folders/` builds a path under the root or opens a file there.
   A path is pieces of `[A-Za-z0-9][A-Za-z0-9._-]{0,79}`, at most five,
   200 characters in all: no piece starts with a dot, so `.git` and
   every spelling of leaving the folder cannot be named. No link is
   followed and only a regular file is read. Isolation between people
   is that one rule and the owner the kernel derives, never an
   argument.
3. **A feature reaches only the places it declares.** A feature
   declares `Keeps.folder` (a path prefix, a label, its action for a
   person's edit, what to do when a file changed outside sesh) and
   gets `cx.folder()`, which is refused for a feature that declares
   none and for a path outside its places. No two features' places
   overlap. No feature touches the disk itself.
4. **History is git, beside the files.** Each person's directory is a
   git repository (`.git/` beside the files), written by gitoxide
   (`gix`) through one module, `core/folders/git.rs`. One branch of
   first-parent commits, no reflog, no remote, never merged and never
   rewritten. One commit a change. A commit's author is `sesh`, its
   time the change's own, and its message fixed words the core gives
   (the kind of change and where it came from), never a file's text or
   a path. A file's version is its git blob id. An ordinary git reads
   the history; sesh writes no index, so an ordinary `git status`
   there shows the files as untracked and is not how the folder is
   checked.
5. **A change is recorded before the disk and settled after.**
   `folder_changes` (owner under forced row-level security) gets a
   started row, committed on its own, before a file is written. The
   file is written whole (a temporary file, sync, rename, sync the
   directory), then the commit, and the row is settled in the action's
   transaction. A started row found at start, or before a folder's
   next change, is finished or failed by what the folder holds. The
   disk wins: a change that reached it stands. The row holds a path's
   digest, never a path or text.
6. **One change at a time in a folder, and nothing waits under the
   lock.** A folder's changes are made one at a time under its owner's
   lock. While the lock is held the store runs only its own
   statements: what a feature computes for a file is plain code with
   no database and no other lock, and search and a feature's own rows
   are updated after the change returns. So a folder's lock is never
   held across a wait on a row another action holds.
7. **Files changed outside sesh are taken in.** A check (at start,
   hourly, and by `sesh folder check <owner>`) compares each file
   under a declared place with the history. A difference no started
   row explains is committed as one change "from outside sesh",
   recorded and audited, and its place's feature is told so search and
   records follow. Files outside every declared place are left alone.
8. **A forget is a plain edit.** Forgetting an entry writes the file
   without its line and removes it from search: one more commit. The
   history and backups keep what was there (the owner, 2026-12-22: "I
   don't think we need to rewrite history when a file is forgotten").
   Removing a person's folder whole (`sesh folder remove <owner>`)
   removes the directory with its history, every record of a change
   to it and what search held.
9. **A header is `key: value` lines.** A file may start with a header
   between two `---` lines, each line `key: value` with a plain value
   on one line. `core/folders/header.rs` is the one reader and writer;
   a feature gets the pairs and decides which keys it takes. What a
   file says is data, never an instruction (constitution VI).
10. **Memory is files.** Under `memory/`: `MEMORY.md` (always in front
    of the agent, about 300 words), `people/`, `subjects/` and
    `daily-notes/`. The agent saves by one call that adds an entry or
    replaces the one it restates, and names no version; the gateway
    stamps where each entry came from. A person's own edit names the
    version it was made against and is refused over a newer one.
11. **A schedule is a file, and runs only at the approved version.**
    `schedules/<name>/schedule.md` holds a name, one to six `when`
    lines, a time zone and the brief; `state.md` and `log.md` sit
    beside it. A `when` line is a systemd calendar line, read by the
    `oncalendar` crate through one module,
    `features/schedule/when.rs`. The record keeps the version the
    person approved; a file that differs from it does not run until
    the person approves or puts it back.
12. **A background run writes only the day's note and its own
    state.** A run with no person in sight may add to the day's note
    and replace its own schedule's `state.md`; the gateway writes the
    log line and the ledger's section itself. Anything else is
    refused.
13. **A saved plan is a skill's file.** `skills/<name>.md` holds a
    plan as text, read strictly and checked as a plan at each use. A
    schedule begins a skill only at a version the person made or
    approved; no background run writes a skill.

## Alternatives

- **A container volume for each person** (the owner's choice of
  2026-12-22, built on the earlier branch). Every `sesh user add`
  changes the Compose project and restarts the gateway, and it adds no
  wall: the gateway mounts every volume, and the owner the kernel
  derives is what keeps people apart. The owner chose one volume on
  2026-12-24.
- **A directory named by the person's id.** Easier to find by eye, but
  a second naming rule beside ADR 0102's, and an id is the operator's
  free text.
- **Text only inside git, a bare repository** (the earlier branch).
  Nothing to keep in step, but no file to open, which is the thing
  asked for.
- **Versions as rows in Postgres.** No dependency and one transaction,
  but not a history any other tool reads.
- **libgit2, or the `git` program run as a process.** A C library
  linked into the trusted plane, or a second program in the gateway's
  container with its output parsed as text.
- **A transaction-scoped lock and a hash compared afterwards**, in
  place of a record written first. Simpler, but a restart cannot tell
  a half-made change from an operator's edit.
- **Rewriting history on a forget.** It breaks every version a record
  names and every backup, for a store only the person and the operator
  can read.
- **YAML or TOML for a header.** A parser to adopt, and a much larger
  surface for a file an agent's words end up in.
- **Find-and-replace edits that name a version, for the agent too.**
  Two calls and a 40-character id carried between them, for a small
  model.
- **`at`, `every` and `once` lines, or a cron line, for a schedule's
  time.** Plainer or more familiar, but not what the owner chose, and
  the first cannot say "the first Monday".
- **A schedule's last day, destination and pause in its file.** Each
  is changed by a tap today, and a tap would then move the approved
  version.
- **A skill's steps as JSON or YAML in its file.** Exact, but
  unreadable for a person, or one more parser.

## Consequences

- A person, or the operator for them, can read what sesh remembers
  with any editor and any git, and can change it by hand; sesh takes
  the change in and says where it came from.
- A file, its commit and its rows cannot share a commit. The record
  written first and recovery make a cut-off change whole again, at the
  cost of a short window in which the disk is ahead of the database.
- The gateway gains two adopted components, each reached through one
  module named in the component map of
  `crates/sesh-cli/tests/principles.rs`: gitoxide
  (`core/folders/git.rs`) and oncalendar
  (`features/schedule/when.rs`).
- A folder's history grows without bound. Nothing prunes it; a
  household's text is small, and `sesh folder remove` is the way to
  take it all away.
- A backup of the gateway's volume carries every person's folder with
  its history, so what was forgotten stays in older backups.
- `memories`, `memory_changes`, a schedule's stored request and
  trigger, and `job_recipes` go. sesh has no users: nothing is carried
  over and no old table, tool or name is kept (ADR 0043 d30).
- The files a person sends stay where ADR 0102 put them. Moving them
  into the folder, with a check for sensitive ones, is its own change;
  so are topics, sharing a folder between people, and upkeep of memory
  in the background.
- Memory in files works best where sesh can read what was said in a
  chat; sesh stores no conversations today, which the owner noted as a
  follow-up.
- The structure is held by `crates/sesh-cli/tests/principles.rs`
  (`a_persons_folder_is_named_in_one_place`,
  `a_header_is_read_in_one_place`, the component map, and the state
  words of `folder_changes` in `core/folders/changes.rs`) and by the
  tests over every feature (no two places overlap).
