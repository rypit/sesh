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
skills and schedules become files; a chat's name in Open WebUI is its
topic, a folder of the same name with memory of its own. Open WebUI
stays the chat.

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
- **Topics (pull request 3b)**, against the same principles. II: no new
  way for an agent; memory's own actions take a topic in the path. IV:
  the chat's name is read with the person's own key, and a chat id
  that isn't theirs answers as gone, so a topic is only ever the
  owner's; `chat_topics` is an owner table under forced row-level
  security; negative tests for another person's chat and another
  topic's memory. V: a rename changes no file's text and reaches
  nobody; it is the core's own change, recorded like any change, and
  asks nothing. VI: a title is written by a model or typed by a person,
  so only its slug (`[a-z0-9-]`) is kept and shown, and nothing reads
  it as an instruction. VIII: Open WebUI is still reached by
  `core/seams/webui.rs` alone. XI: a rename is recorded before the
  disk and finished or failed at start. PASS.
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
- **D8 A skill's file** (pull request 3, research R12): `name:` in its
  front matter, the request as the body, `## Steps` and the numbered
  steps. `features/job/skill.rs` alone writes and reads the format; a
  read file is a plan as an agent gives one, checked by `plan::shape`
  at each use. Its file name is `paths::slug(name)`, made by the core.
  Counts stay in Postgres (`job_skill_counts`, by path digest).
- **D9 Reading and changing a skill**: `job.skill` (a read) and
  `job.edit` (a change that always asks, in any run, no standing rule:
  takes out, puts in). `job.save` and `job.remove` stay the person's.
- **D10 A schedule's file** (research R13): `name`, `when`, `tz`, and
  optionally `watch` and `run`, then the request. `features/schedule/
  file.rs` alone writes and reads it. The row keeps `path_digest` and
  `version`: the scheduler reads the definition from the version the
  row names (`cx.folder().kept`), and fires only while the folder's
  file is that version.
- **D11 The calendar parser**: the `oncalendar` crate (research R8, the
  spike of T070), reached only by `features/schedule/when.rs`, with its
  row in the component map. It gives the next times in the file's `tz`;
  `when.rs` adds the words a card says for the common shapes and the
  check on the shortest gap.
- **D12 The folder handle grows by two**: `remove` (one change that
  takes a file out, recorded like any change) and `kept` (the text of a
  version this feature wrote under this top folder, found through
  `folder_changes`, so one feature can't read another's by a version).

- **D13 A topic is a chat's name** (pull request 3b; research R10,
  owner 2026-12-22): `topics/<slug>/`, the slug `paths::slug` of the
  name Open WebUI holds for the chat. `core/topics.rs` keeps which
  topic each chat is in (`chat_topics`) and asks Open WebUI for the
  name through a seam of its own (`ChatNames`), which
  `core/seams/webui.rs` answers with the person's key, at the start of
  each of that chat's turns, from the relay. No feature, no action, no
  card: the core does it, and names no feature in doing it.
- **D14 The run carries its topic**: a run's row is read with its
  chat's topic beside it, so a handler's `cx.run.topic` says it for a
  chat's run and for a background run that posts to a chat, with no
  call to Open WebUI.
- **D15 The folder handle reaches a topic**: a top folder is declared
  to live in topics too (`FolderDecl::topics`); `cx.folder().within(
  slug)` is the same handle under `topics/<slug>/`, with the same path
  rule beneath it, and a write may name a topic for each of its files,
  so one change can take text from the person's file to a topic's. A
  topic file's index reference is `topics/<slug>/<path>`.
- **D16 A rename is one change** (research R14): every file under the
  old folder written at its new path and removed from the old in one
  commit, each recorded before the disk as a file leaving and a file
  arriving, then its versions' records and index references moved in
  the same transaction that moves the chat. `recover` finishes or
  fails it like any other change.
- **D17 Memory says the place in the path**: `topic/<path>` (this
  chat's topic), `topics/<slug>/<path>` (a topic by name) or a plain
  path (the person's own), read by `features/memory/place.rs` alone.
  No new argument and no new tool, so the tool list keeps its size.
- **D18 Recall's reach**: the index's search takes where to look
  (`Options::place`): everywhere, the person's top level alone, or the
  top level and one topic. Memory's pre-turn search uses the last two;
  `library.search` stays everywhere.

## Delivery

The owner, 2026-12-22: "Use a feature branch".

1. **Benchmark** (Phase 2): eval cases, speed and memory measures,
   compare's table; no checks. Straight to main, first; the owner then
   runs `sesh eval --only bench --times 3` on main on his Mac.
2. **Folder, memory, forget, files** (Phases 3 to 7, US2 to US5), into
   `feature/folder-store`.
3. **Skills and schedules** (Phases 8 and 9, US6 and US7), into
   `feature/folder-store`. Topics (Phase 10, US8) were planned with
   them and follow as their own pull request, 3b: a chat's name is its
   topic (the owner, 2026-12-22), with memory in it.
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
- Topics are in (US8). Which topic a chat is in: the one its Open
  WebUI name makes (owner, 2026-12-22: "We use openwebuis chat names.
  If a user renames the chat, the directory we maintain is also renamed
  to match. Directory names are lower case slug versions of the chat
  title"). Was proposed: an entry in the model picker for each topic.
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

Open, from pull request 3 (each built as proposed, so it can be seen
working; the spec's clarifications of that session say why):

1. **A skill's file**: name, request, numbered steps (research R12).
   Other way: the plan as JSON in a code block; exact, but not something
   a person reads or an agent edits by find-and-replace.
2. **Skill counts stay in Postgres.** Other way: drop the counts, and
   with them the card's "did not end fully proven the last 2 times".
3. **An agent may change a skill**, with the person's yes each time
   (`job.edit`). Other way: only the person changes one, which waits
   for the folder card's editor (pull request 4).
4. **A schedule's file is what runs and when**; where results go, the
   end date, quiet hours and paused or active stay in Postgres. Other
   way: `ends:` and `post:` lines in the file too, which makes Extend
   and the quiet-hours switch file edits.
5. **A schedule fires only the version the person approved**, and is
   paused otherwise. Other way: fire whatever the file says, simpler
   and safe today, since only approved changes write `schedules/`.
6. **A cancelled or ended schedule's file is removed**; its card reads
   the last version from history. Other way: keep the file with the
   row marked ended, and never reuse its name.
7. **A watched page is looked at on its `when` times.** Other way: a
   separate `every:` line for watches only.
8. **The shortest gap stays `min_minutes`** (30 by default).
9. **systemd's daylight-saving rule**: a time the clocks skip doesn't
   run that day. Other way: sesh's old rule (run just after the gap),
   which needs a parser of our own.
10. **Topics as pull request 3b**, not in this one.
11. **The Start card lost its note** ("It runs again each time, while
    you are away, until it ends or you cancel it"): with the next three
    times on it the card was 659 pixels tall on a phone, and the limit
    is 600 (specs/101). The times sit under the schedule's name, as
    days alone where its words already say the time. Other ways: keep
    the note and fold the next times away, or raise the limit to 640.
12. **An agent may change a schedule's file**, with the person's yes
    each time (`schedule.edit`). Other way: only cancel and propose
    again, as before.
13. **The tool list is 8 bytes under its bound** (41,976 of 41,984)
    after shortening the job's and the schedule's words for the three
    new tools. The next new tool needs words cut elsewhere, or the
    bound raised.

Open, from pull request 3b (topics; each built as proposed, the
spec's session on topics says why):

1. **Chats of one name share a folder.** Other way: a folder each
   (`rentals`, `rentals-2`), so a topic is one chat.
2. **A chat has no topic until Open WebUI has named it**: not on its
   first turn, and not while it is called "New Chat". Other way: a
   `new-chat` folder every new chat passes through.
3. **A folder is renamed only while one chat has it.** If another chat
   still has the old name, the folder stays with it and the renamed
   chat goes to the folder of its new name. Other way: the folder
   always follows the renamed chat, and the other chat loses it.
4. **A rename onto a name whose folder holds files joins that folder**,
   and the old folder stays as it is. Other way: merge the two.
5. **A deleted chat's folder stays**, found by search and picked up by
   a chat given that name. Nothing removes a topic yet. Other way: an
   operator's command or a card that removes one.
6. **A topic holds memory only.** Uploads, skills and schedules stay
   the person's own in every chat, since with every chat a topic a
   skill or schedule kept in one chat's folder would be out of reach in
   every other. Other way: each lands in its chat's topic, as first
   planned.
7. **A fact goes to the topic only when the agent says so**
   (`topic/<file>`); the default is the person's own memory. Other
   way: the topic by default, which would leave little in the memory
   every chat shares.
8. **A search covers everything of the person's from any chat.** Other
   way: the chat's topic and the person's own memory unless the search
   names other topics, which needs a new argument on a tool list with 8
   bytes to spare.
9. **An agent changes only its chat's topic** (and the person's own
   memory); it reads any topic's file. Other way: it changes any.
10. **Open WebUI is asked for the chat's name at each turn's start**,
    within 3 seconds, or the chat keeps the topic it had. Each turn is
    one more read of the chat, beside the one the files feature makes.
11. **No bench case for topics yet**: the eval's chats have no stored
    chat in Open WebUI, so no name. Other way: give the eval a named
    chat, with pull request 4's stack step.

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
crates/sesh-gateway/src/features/job/     # skills/ (recipes go); plans stay in the record; skill.rs is the file's format
crates/sesh-gateway/src/features/schedule/ # definitions from schedules/: file.rs (the format), when.rs (oncalendar, the one module)
crates/sesh-gateway/src/core/folders/     # remove, kept; paths::slug
crates/sesh-gateway/src/features/files/   # withheld state and its card
crates/sesh-gateway/src/core/topics.rs    # new: a chat's name is its topic; chat_topics; the rename
crates/sesh-gateway/src/core/seams/webui.rs # answers ChatNames: a chat's title, with the person's key
crates/sesh-gateway/src/core/relay/       # asks for the chat's topic before the hooks
crates/sesh-gateway/src/features/memory/place.rs # topic/ and topics/<slug>/ in a memory path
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
