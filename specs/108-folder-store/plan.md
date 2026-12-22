# Implementation Plan: Each person has a folder

**Branch**: `claude/project-thread-493ia5` | **Date**: 2026-12-22 | **Spec**: [spec.md](spec.md) | **ADR**: 0104 (to write, T001)

**Input**: Feature specification from `specs/108-folder-store/spec.md`

The number 108 leaves 107 to the review's phase 4 (install profiles),
being specified at the same time; ADR 0103 is left to it too.

## Summary

Measure first: `sesh eval` gains bench cases and measures, merged to
main alone, so main can be measured. Then each person gets a volume with a
git-versioned folder; memory becomes Markdown files in it, found by the
library before every turn; a forget is a plain edit (owner: no history rewrite); files'
bytes move into the folder with a secrets check before indexing;
skills and schedules become files; topics are smaller copies of the
folder, each its own entry in Open WebUI's picker. Open WebUI stays the
chat.

## Technical Context

**Language/Version**: Rust (stable, `#![forbid(unsafe_code)]`); the
runtime's JavaScript unchanged.
**Primary Dependencies**: tokio, tokio-postgres; new: `gix` (R1),
`oncalendar` or sesh's own parser for systemd calendar lines (R8),
gitleaks's rules as data (R6).
**Storage**: a volume per person (R2) holding a git repository and
`files/`; Postgres for the index, versions list, change intents, audit,
jobs and firing state.
**Testing**: `cargo test` (core, features, conformance walk, CLI);
stack groups (`household_stack` gains the folder steps); the
benchmark run on the owner's Mac (measures only).
**Target Platform**: the household Mac (Docker Desktop); CI on Linux.
**Project Type**: the gateway (web service) and its CLI.
**Performance Goals**: none set; speed and memory use are measured against main and judged by the owner (spec SC-001, SC-002).
**Constraints**: no path or text in the audit log or a commit message;
memory's pre-turn limit 4,000 characters; the tool list under 41 KiB;
built as if fresh.
**Scale/Scope**: a household, a few people, hundreds of memory lines
each.

## Constitution Check

- **I. Control plane trusted**: only the gateway mounts the volumes;
  git, the secrets rules and calendar parsing run inside it. PASS.
- **II. One way out**: agents reach the folder only through memory's,
  library's and job's actions. PASS.
- **III. Agents never see secrets**: a file with a secret is kept out of
  the index, so no search returns it, and an agent reads it with each
  value replaced by its kind; it isn't passed to another tool. PASS.
- **IV. Per-user isolation**: amended by US9 (MAJOR, T100): a person may
  share a folder by their own grant, and approve a grantee's agent's
  change to it under `ask`; nothing else is shared. Grants are
  checked before the owner's transaction; negative tests for a third
  person and a revoked grant.
  Before US9: every path comes from the transaction's
  owner (`cx.folder`), never an argument; negative tests for another
  owner's path, version and forget in the conformance walk. PASS once
  T100 amends IV.
- **V. Side effects need approval**: profile changes (a forget from the
  profile included), skill and schedule changes ask; other memory adds,
  edits and forgets don't, as `memory.remember` and `memory.forget` of an
  ordinary fact don't today (owner, 2026-12-22). PASS.
- **VI. Agent content is data**: memory loads under the memory label;
  skills run only through the plan's checks; a search hit is never
  loaded as memory or a skill (FR-015). PASS.
- **VII. Local-first**: nothing new leaves the server. PASS.
- **VIII. Adopt before build**: `gix`, the calendar parser and gitleaks's rules each
  through one module, each a row in the component map. PASS.
- **X. Executable**: each guarantee's check is named in tasks.md.
- **XI. sesh knows what it did**: local disk, not outside; R4's intent
  record follows the same pattern. PASS.
- **Repository boundaries (ADR 0003)**: the per-person repositories are
  on the server's volumes, never in this repository. The CLI creates the
  volume; the gateway makes the repository in it. PASS.

## Decisions

- **D1 Benchmark first**: its own pull request on main (Phase 2), so
  main is measured with the same cases (research R7).
- **D2 `cx.folder`**: a narrowed handle, like `cx.files`, with `read`,
  `write_new`, `edit`, `forget`, `versions`, bound to the transaction's
  owner and to the top folders the feature declares
  (`Feature::folders`).
- **D3 Change intents**: `folder_changes`, written and committed before
  the disk, settled with the index and audit after; recovered on start
  (R4).
- **D4 Forget**: a plain edit that takes the text out of the current
  file and the index (owner, 2026-12-22: no history rewrite). Was: history rewrite from the first version holding the
  text, then deletion of the replaced loose objects (R3).
- **D5 Pre-turn order**: profile, recall, the memory file names (made by
  the core), cut from the end within 4,000 characters.
- **D6 Files**: `core/blobs.rs` keeps its interface; its root becomes the
  person's `files/`; the secrets check runs before `cx.index.put` for
  files.
- **D7 Skills and schedules**: the job feature reads skills from
  `skills/`; the schedule feature reads definitions from `schedules/`,
  keeping its firing logic and table for state.

## Delivery

The owner, 2026-12-22: "Use a feature branch".

1. **Benchmark** (Phase 2): eval cases, speed and memory measures,
   compare's table; no checks. Straight to main, first; the owner then
   runs `sesh eval --only bench --times 3` on main on his Mac.
2. **Folder, memory, forget, files** (Phases 3 to 7, US2 to US5), into
   `feature/folder-store`.
3. **Plans, skills, schedules, topics** (Phases 8 to 10, US6 to US8),
   into `feature/folder-store`.
4. **Roles and sharing** (Phase 11, US9), with the constitution's
   amendment (principle IV) and its ADR, into `feature/folder-store`, as
   a draft, since it changes a principle.

`feature/folder-store` is cut from main after 1 merges, and main is
merged into it whenever main moves, so it never falls far behind. Each
of 2 to 4 is green on its own against the branch. When 4 is in, the
owner runs the bench on the branch and on main of that day, and the
branch merges to main once, on his word, with the comparison in its
pull request. Main never holds a half-moved store.

## Choices for the owner

Settled 2026-12-22:

- The benchmark has no bars; it only measures and compares.
- Topics are in (US8). Which topic a chat is in: each topic is its own
  entry in Open WebUI's model picker (research R10; proposed, not yet
  questioned).
- An agent's forget asks only for the profile; other memory is the
  agent's own to manage.
- One volume per person, with roles and sharing (US9, research R11); a
  person's own agents read and write everything by default; a grant can
  make another person's agents ask the owner.
- Any folder can be shared, `memory/` included.
- Schedules say when in systemd's calendar format (research R8).
- Four pull requests, 2 to 4 into `feature/folder-store` (Delivery).
- No index.md: the core lists the memory file names before each turn;
  the 4,000-character limit stays.

- No `plans/` folder: a job's plan stays in its record and on its card.
- A forget doesn't rewrite history, for a file or a memory: it is a
  plain edit; earlier versions and backups keep the text.

Open: none.

## Project Structure

### Documentation (this feature)

```text
specs/108-folder-store/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, tasks.md
├── contracts/ (folder.md, tools.md, benchmark.md, topics.md, access.md)
├── checklists/ (requirements.md, analysis.md)
```

### Source Code (repository root)

```text
crates/sesh-gateway/src/core/folders/     # new: mod.rs (cx.folder), git.rs (gix, the one module), paths.rs, forget.rs, intents.rs
crates/sesh-gateway/src/core/secret_scan.rs  # new: gitleaks rules, the one reader
crates/sesh-gateway/src/core/blobs.rs     # root moves to the person's files/
crates/sesh-gateway/src/features/memory/  # rewritten over cx.folder
crates/sesh-gateway/src/features/job/     # skills/ (recipes go); plans stay in the record
crates/sesh-gateway/src/features/schedule/ # definitions from schedules/
crates/sesh-gateway/src/features/files/   # withheld state and its card
crates/sesh-gateway/src/features/topic/   # new: topics, their table and cards
crates/sesh-gateway/src/core/relay/       # a topic's picker entry, the topic on each turn
crates/sesh-gateway/src/core/folders/access.rs  # roles, grants, agent settings
crates/sesh-cli/src/eval/                 # bench cases, measures, compare's table
crates/sesh-cli/src/user.rs, render.rs    # a volume per person
crates/sesh-cli/tests/principles.rs       # component map rows: gix, the calendar parser, gitleaks rules
deploy/compose.yaml                       # per-person volumes (rendered)
docs/decisions/0104-*.md, docs/architecture/*  # ADR, architecture and diagram
AGENTS.md                                 # the files rule names the folder
```

## Complexity Tracking

| Item | Why needed | Simpler alternative rejected because |
| --- | --- | --- |
| Change-intent table | a disk write and a Postgres transaction can't be one | without it a crash can leave the index and the file disagreeing |
| A volume per person | the owner's decision | one volume is simpler (settled: per person) |
| Amending principle IV | the owner asked for sharing with people and their agents | keeping no sharing would refuse what he asked |
