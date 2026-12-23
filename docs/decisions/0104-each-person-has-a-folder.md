# 0104. Each person has a folder

- **Status**: Proposed
- **Date**: 2026-12-22
- **Feature**: specs/108-folder-store
- **Supersedes / Amends**: amends ADR 0034 (memory is files in the
  person's folder, found through the index, not rows of `memories`),
  ADR 0102 (a file's bytes are kept in the person's folder, under
  `files/`, outside its history), ADR 0029 (what a schedule does and
  when is a file the person approved, its times a systemd calendar
  line; an agent may change it with the person's yes), ADR 0089 (a
  saved plan is a skill, a file in the person's folder) and, with
  decision 12, what ADR 0029 lets the gateway read from Open WebUI (a
  chat's name, beside ids and `pinned`)

## Context

A person's memory was short facts in Postgres; their skills (recipes)
and schedules were rows too; their files' bytes were on the gateway's
volume. The owner asked for one place per person that holds what sesh
knows and keeps for them, readable as files, with history, and with a
forget that leaves nothing behind. It had to be measured against main
before it replaced anything (specs/108 US1, merged first as PR 263).

## Decision

1. **A volume per person.** `sesh user add` adds a named volume for the
   person, named by the digest of their id (the first 32 hex digits of
   its SHA-256, as `core/blobs.rs` names a folder); the compose file the
   CLI renders mounts it into the gateway at `/folders/<digest>`. Only
   the gateway mounts it. `sesh user remove` asks, then drops it.
   Backups take it with every data volume.
2. **A git repository, written by gix alone.** Each volume holds a bare
   repository (`.git`) for its text folders (`memory/`, later `skills/`,
   `schedules/`, `topics/`), written by gitoxide through one module,
   `core/folders/git.rs`, named in the component map. No C library, no
   `git` binary. History is one branch of first-parent commits, never
   rewritten; there is no reflog. A commit's message is fixed words
   the core writes (action, who, place), never text or a path.
3. **`cx.folder`.** A feature reaches the folder only through a handle
   bound to the transaction's owner and to the top folders it declares
   (`Feature::folders`). Paths are checked before the disk (segments of
   `[a-z0-9_-]`, at most four, no `..`, no link). An edit names the
   version it read; a stale one is refused with the current text.
4. **A change is recorded before the disk.** `folder_changes` (owner,
   path digest, from and to version, state) is written and committed
   first, then the objects and the branch, then the index, the audit
   and the row's settling in one transaction. On start, a started row
   whose file is at its `to` is finished; one at its `from` is failed.
   No path or text is in any table but the index.
5. **A forget is a plain edit.** The text leaves the file's current
   version, in one commit, and the file is put in the index again, so no
   agent is given it or finds it. Earlier versions and backups keep it:
   history stays append-only (owner, 2026-12-22: "I don't think we need
   to rewrite history when a file is forgotten", "Or a memory for that
   matter"). The first draft rewrote the file's history and deleted the
   replaced objects; gix could, and the owner chose not to.
6. **Memory is Markdown files, found through the index.** `memory/`
   holds `profile.md` (loaded every turn, under a word cap) and files of
   the agent's choosing. Each file is one index item of kind `memory`.
   Before each turn the core adds the profile, the recalled passages and
   the memory files' names, newest first, cut from the end within 4,000
   characters; nobody keeps an index file. A change to the profile asks
   in a chat and is refused in a background run; other memory is the
   agent's own to keep.
7. **Files' bytes live in the folder, outside git.** `core/blobs.rs`
   keeps its interface; its root is the person's `files/`. Before a file
   is indexed, gitleaks's rules (vendored data, read only by
   `core/secret_scan.rs`) look for a key; a file with one is kept but
   not indexed, and its card names the file and the kind of key, never
   the value.
8. **A found value can move into the secret store.** On the person's
   press, `files.to_secrets` keeps each found value through
   `Secrets::keep_found` (a key named for the feature, a digest of the
   file's id and the value's place), indexes the text with each value
   replaced by its kind, and leaves the file's bytes as they are. This
   is a new way a value reaches the secret store: only the person's
   card starts it (no agent is offered the action), the gateway alone
   reads the store, and no action returns a kept value. Forgetting the
   file forgets them. Until the person moves the values or says the
   file is fine, and after a move, an agent's read of the file and its
   hand-over to another tool ask every time, with no standing rule.
   Cleaned copies of a file, identifiers in documents and showing a
   kept value to the person are a later spec's.
9. **A skill is a file.** A plan the person saves from a proven job is
   `skills/<name>.md`: `name:` in its front matter, the request as its
   body, and its steps as a numbered list under `## Steps`, read back
   whole or not at all. `job_recipes` is gone; how often a skill ran
   and how it ended stay rows (`job_skill_counts`, by the path's
   digest), since they change at every run and are nobody's words. An
   agent reads a skill (`job.skill`) and changes one only by a
   find-and-replace the person approves every time, in any run, with
   no standing rule (`job.edit`): a skill runs while the person is
   away, so a change to one is a change to what an agent will do
   unasked. A running job writes nothing to the folder; its plan is
   its record (the owner dropped `plans/`).
10. **A schedule is a file, and fires only as approved.**
    `schedules/<name>.md` holds `name`, `when`, `tz`, an optional
    `watch` and either `run: skill <file name>` or the request as its
    body. The row keeps what the gateway alone decides or counts (its
    agent, chat, end date, quiet hours, state, times and counts) and
    two things of the file: its path's digest and the version the
    person approved. A time fires only while the folder's file is that
    version; one that is gone, changed or unreadable pauses the
    schedule (`file`) and the person is told. So a file edited outside
    sesh, or by another feature's bug, can't change what runs unasked:
    the approval is of a version, not of a path. `schedule.propose`
    writes the file and the row on the person's yes; `schedule.edit`
    writes a new version and moves the row to it on their yes. When a
    schedule is cancelled, ends or has had its only time, its file is
    removed in one change and its row stays; its card reads its name
    and request from the version the row names, which the history
    keeps. This amends ADR 0029, where nothing of an approved schedule
    could change.
11. **Times are systemd calendar lines, read by `oncalendar`.** `when:`
    is a line as `systemd-analyze calendar` reads it (`Mon..Fri 07:00`,
    `*:0/30`, `2026-12-24 09:00`), in the zone `tz:` names; a line
    names no zone of its own. `features/schedule/when.rs` is the one
    module that reaches the `oncalendar` crate (its row in the
    component map), checked against twenty cases recorded from systemd
    255, both of 2026's daylight-saving days in New York among them.
    Times follow systemd's rules: one that doesn't exist on the day the
    clocks go forward doesn't run that day, and one that comes twice
    runs once. A watched page is looked at on its `when` times. The
    operator's shortest interval (`min_minutes`) is the shortest gap
    between a line's next times, checked when it is written.

12. **A chat's name in Open WebUI is its topic.** The owner,
    2026-12-22: "We use openwebuis chat names. If a user renames the
    chat, the directory we maintain is also renamed to match. Directory
    names are lower case slug versions of the chat title". A topic is a
    folder `topics/<slug>/` in the person's folder, the slug made by
    the core from the chat's name. At the start of each turn of a
    stored chat the relay asks `core/topics.rs` which topic the chat is
    in; it asks Open WebUI for the name through `core/seams/webui.rs`
    (still the one module that reaches Open WebUI), with the person's
    own key, so the chat id the relay was given, which is only a hint,
    can name nothing of anyone else's. This is one thing more the
    gateway reads from Open WebUI: a chat's `title`, and whether the
    chat has a reply yet (Open WebUI names a chat after its first one).
    Of the name only the slug is kept (`chat_topics`: owner, chat,
    slug): the name is a model's or a person's words, so it is never
    stored, shown on a card, logged, audited or read as an instruction
    (constitution VI). Nothing is made, asked or picked to have a
    topic; there is no topic feature and no tool. Was proposed, and not
    chosen: an entry in the model picker for each topic.
13. **A topic holds memory, reached by the path.** A top folder is
    declared to live in topics too (`FolderDecl::topics`; memory's
    is), and `cx.folder().within(slug)` is the folder handle there. In
    a memory path `topic/` is the chat's topic, `topics/<slug>/` a
    topic by name, and a plain path the person's own: no argument and
    no tool was added. Before a turn only the person's own memory and
    the chat's topic load; an agent changes only those two; a search
    finds every topic's file under its full path, where any chat may
    read it. Skills, schedules and uploads stay the person's own in
    every chat.
14. **A rename is one change, made only while one chat has the name.**
    When a chat's name makes another slug, the chat moves. Its folder
    is renamed with it (every file at its new path in one commit, the
    same versions, their records and index references following,
    recorded before the disk and recovered at start like any change)
    only if no other chat still has the old name, asked of Open WebUI
    then, and the new folder holds no file. A folder outlives its
    chats; nothing removes a topic yet.

## Consequences

- Adding a person recreates the gateway (`sesh up`), seconds of
  downtime; the owner chose a volume per person over one volume.
- gix adds about 900 lines to `Cargo.lock`; its unsafe code is its own,
  not the trusted plane's crates.
- The benchmark (`sesh eval --only bench`) compares the branch with main
  before it merges; nothing passes or fails on a number.
- An earlier version keeps a forgotten text; the operator can read it
  (`sesh memory versions`), and a backup holds it.
- Sharing a folder (specs/108 US9) amends constitution principle IV and
  has its own ADR (0105).
- An agent can now ask to change a skill or a schedule; before, only
  the person's card and the operator changed either. Each change is one
  ask with what goes and what comes on the card.
- A schedule set for "every 60 minutes" ran an hour after it last ran;
  `hourly` runs on the hour. A person who edits a schedule's file by
  hand pauses it: the card says to put it back or set it up again.
- `oncalendar` is one more crate in the trusted plane (pure Rust, over
  `jiff`, which the gateway already used).
- Every chat's turn now starts with one more read of the chat from
  Open WebUI, bounded at 3 seconds; when it fails, the chat keeps the
  topic it had. The read is proven against the real Open WebUI only by
  the household stack's step.
- With every chat a topic, chats of one name share notes, and a chat
  Open WebUI named by itself has a folder nobody chose the name of. A
  topic is cheap: a folder that exists once a file is in it.
- Two more tools are listed (`job_skill`, `job_edit`) and one more for
  schedules (`schedule_edit`); their words and the ones beside them
  were shortened so the whole list still fits its bound.
