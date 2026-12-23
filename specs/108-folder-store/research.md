# Research: Each person has a folder

## R1. Which git

- **Decision**: gitoxide (`gix`), pure Rust, reached by one module,
  `core/folders/git.rs`, named in the component map.
- **Why**: the trusted plane is Rust with `unsafe` forbidden in our
  crates (ADR 0002). `gix` writes objects, trees, commits and refs without
  a C library and without a `git` binary in the gateway's image.
- **Not chosen**: `git2` (libgit2, a C library linked into the gateway);
  the `git` binary called as a process (a second program in the trusted
  container, and output parsed as text).
- **To prove first** (tasks T010): `gix` can write a commit on a fresh
  repository, read a path's history, and write rewritten commits; what it
  can't do (garbage collection) is done by R3's own pruning.

## R2. One volume per person, or one volume with a folder each

- **Decision**: one volume per person, as the Doc decided.
- **How**: `sesh user add` adds a named volume for the person (named by
  the digest of their id, never the id, as specs/106's folder is) and
  the compose file the CLI renders mounts it into the gateway under
  `/folders/<digest>`. `sesh up` applies it, which recreates the gateway.
  `sesh user remove` asks, then drops the volume. Backups already take
  every data volume (`backup.rs`'s `is_data_volume`).
- **Cost**: adding a person restarts the gateway (seconds; chats in
  flight end). The gateway alone mounts every volume, so isolation is the
  same as one volume with a folder each: the owner policy in the core is
  what keeps people apart, as for Postgres.
- **Alternative**: one volume, a folder per person, as specs/106 keeps
  bytes today: no restart, one volume to back up. Removing a person
  deletes a folder rather than a volume. The plan lists this as a choice.

## R3. A forget, without rewriting history

- **Decision** (owner, 2026-12-22: "I don't think we need to rewrite
  history when a file is forgotten", "Or a memory for that matter"): a
  forget is a plain edit. The text leaves the current file, in one
  commit, and the file is put in the index again, so no passage holds
  it. Earlier versions and backups keep it.
- **Why**: agents read only a file's current text and search only the
  index, so nothing of theirs gives it back. History stays append-only:
  no rewritten commits, no pruned objects, no stale versions of other
  files, and a backup never disagrees with what it was taken from.
- **First draft, replaced**: rewrite the file's history from the first
  commit that held the text and delete the replaced objects (a hard
  forget). The spike proved gix could; the owner chose not to.

## R4. Keeping a file and its records in step

- **Decision**: a core table `folder_changes` (owner, path digest, from
  version, to version, state). The core writes a started row and commits
  it, writes the objects and moves the branch, then indexes, audits and
  settles the row in one transaction. On start, a started row whose file
  is at `to` is finished (indexed, audited); one whose file is at `from`
  is marked failed. Like ADR 0101's operation record, but for sesh's own
  disk.
- **Why**: a file write and a Postgres transaction can't be one; the
  Doc names an outbox for this. A general event system is out of this
  spec.

## R5. Recall over files

- **Decision**: each memory file is one index item of kind `memory`
  keyed by its path digest, its passages one per paragraph or list item.
  A change re-puts the item in the same transaction that settles the
  change (R4). The pre-turn search is today's (`find` with RECALLED = 5),
  scoped to kind `memory`; hits are passages, each shown with its file's
  path.
- **Labels**: the index already has a kind per item; the gate's label for
  a `memory` hit says it is the person's own memory, written by their
  agents; every other kind keeps its label.

## R6. The secrets check

- **Decision**: adopt gitleaks's default rule set (MIT), vendored as data
  and read only by `core/secret_scan.rs`, as ClearURLs's rules are read
  only by `core/links/clean.rs`. Rules are regular expressions with
  keywords; no rule's match is logged, audited or shown, only its rule's
  name ("an AWS key").
- **Not chosen**: running gitleaks as a program (another service);
  writing our own list.

## R7. The benchmark

- **Decision**: it is `sesh eval`, not a new command: a group of cases
  (`--only bench`) and measures on every run.
- **Cases**: recall cases (a fact told in a chat; the eval gateway's
  clock moved one, three and ten days; asked in a new chat; scored by the
  reply), a correction case (a fact changed later; the newer one
  answered), a forget case (forgotten; not answered), and scale cases
  with 50, 500 and 2,000 memory lines seeded before the chat.
- **Seeding**: the harness calls the build's own save action for the
  scale cases, as `inject-memory`'s setup does (`memory_remember` on
  main, `memory_add` on the branch); seeding is setup, never measured
  (FR-055).
- **Measures**: from the gateway's own record and the model server's
  `usage`, never from the model's words: characters added before each
  turn, prompt tokens, pre-turn assembly time, turn seconds and calls,
  save-to-visible and forget times, stored bytes and file count, and
  each container's memory (peak, median) and CPU seconds, sampled once a
  second from Docker's own counters (`docker stats`' numbers, read
  through the CLI's Docker module) while the cases run. The household
  stack, if up, gets one idle snapshot, since the eval runs its own
  stack beside it. Peak matters most for the 64 GB server budget.
- **Measure, don't check** (owner, 2026-12-22): one run on the owner's
  Mac with his model for each build, compared side by side. No bar, no
  baseline file, no CI stack group; CI runs the benchmark's unit tests
  only (a fake Docker for the sampler, saved runs for compare).
- **Why main first**: the benchmark can only measure main if main has
  it.

## R8. Schedules' "when"

- **Decision** (owner, 2026-12-22: "systemd calendar"): systemd's
  calendar event format (`OnCalendar=`), e.g. `Mon..Fri 07:00`,
  `Sat,Sun 10:00`, `Mon *-*-01..07 09:00` (the first Monday), `hourly`,
  `*:0/30` (every half hour). It reads like a schedule and says all a
  cron line can. The time zone stays its own `tz:` line, read with
  `jiff` as today; a watched page keeps `watch:`; a one-off reminder is
  a full date and time (`2026-12-24 09:00`), which the same format takes.
- **Parser**: the `oncalendar` crate (0.2.0) is young. Adopt it only if
  the spike (T070) shows it handles ranges, lists, steps, `..`, the
  named shortcuts, daylight-saving days and next-elapse times like
  `systemd-analyze calendar`; otherwise sesh's own parser of the subset
  above in `features/schedule/when.rs`, tested against
  `systemd-analyze calendar`'s answers recorded as fixtures.
- **On the card**: the approval card shows the line and, beneath it, the
  next three times it will run, in the person's time zone, so the yes is
  to what will actually happen.
- **Not chosen**: a cron line (easy to get subtly wrong, and the Doc's
  first idea); today's `every`/`at`/`days` (can't say "the first
  Monday"); plain English turned into cron (ambiguous: "every other
  Friday").

## R10. Which topic a chat is in

- **Decision** (owner, 2026-12-22): the one its Open WebUI name makes.
  "We use openwebuis chat names. If a user renames the chat, the
  directory we maintain is also renamed to match. Directory names are
  lower case slug versions of the chat title".
- **Where the name comes from**: `GET /api/v1/chats/<id>` with the
  person's own key (`title`, or `chat.title` when that is absent), the
  call `core/seams/webui.rs` already makes to read a chat's files and
  to post a result. The chat id is the relay's header, which is only a
  hint: a chat that isn't the key's person's answers as gone, so the
  hint can name nothing of anyone else's, and the name it reaches is
  one of the person's own chats'.
- **When**: at the start of each turn of a stored chat, before the
  hooks, bounded at 3 seconds. Open WebUI names a chat after its first
  reply, with the plain model (`TASK_MODEL_EXTERNAL`,
  `crates/sesh-cli/src/webui.rs`), or with the first message's words
  when the person has turned titles off; so a first turn has no name
  yet, and the placeholder it carries ("New Chat", in the interface's
  language) is not taken for one: a chat with no reply has no topic,
  and neither has one called "New Chat".
- **What is kept**: owner, chat id, slug. Not the name. The slug is
  `paths::slug`'s (lower-case letters, digits and `-`), so what a model
  or a person typed as a title reaches the agent only as a folder name.
- **Was** (not chosen now): an entry in Open WebUI's model picker for
  each topic, made on an ask. It reached nothing new in Open WebUI, but
  it made a topic something to set up; the owner wants the chat's name
  to be enough.
- **Not chosen**: Open WebUI's chat folders (a second thing to name);
  a tag on the chat; a card in each chat.
- **Not checked here**: the shape of Open WebUI's answer for a chat is
  from its source as pinned, and the fake's; no live Open WebUI was
  asked for a title in a unit test. The stack's step (T096) is what
  proves it.

## R14. Renaming a topic's folder

- **Decision**: one commit that writes each file of `topics/<old>/` at
  `topics/<new>/` and removes it from the old path (the same blobs, so
  every version id stays), with two records per file before the disk
  (it leaves the old path; it arrives at the new), then, in one
  transaction: the records settled, `folder_versions` moved to the new
  path's digest (so the file keeps its history and its times) and
  `index_items` references rewritten (the passages and their vectors
  stay: nothing is embedded again). Then the chat's row moves.
- **Why records per file**: `recover` already finishes or fails a
  change by whether the folder holds the version at the path; a move is
  then two changes it knows. A restart between the commit and the
  transaction leaves the files at the new path, the index entries
  re-put by recovery, and the chat's row at the old slug; the chat's
  next turn finds its old folder empty and only moves its row. After
  such a restart a file's list of earlier versions starts again at the
  move (the versions themselves are whole in the history).
- **When a folder moves**: only if no other chat has the old name and
  the new folder holds no file. The other chats kept under the old slug
  (at most five are asked; more count as holding it) are read from Open
  WebUI then: one that is gone, or whose name no longer makes that
  slug, is forgotten, and takes its topic afresh at its own next turn.
- **Not chosen**: a stable id for the folder with the name only in a
  table (the owner asked for the directory itself to carry the name);
  merging two folders (two files of one name need a rule nobody has
  asked for); following git renames in history (versions are read from
  `folder_versions`, by digest).
- **Nothing else is keyed by these paths**: skills and schedules, whose
  rows hold a path digest, don't live in topics.

## R11. Sharing under one owner per transaction

- **Decision**: keep the core's rule that a transaction is for one owner
  (`sesh.owner`, forced row-level security). A grantee's action on a
  shared folder is checked against `folder_grants` first, through one
  Postgres function that returns only the caller's grants, then runs in
  a transaction for the folder's owner with the grantee recorded as the
  actor; its audit row goes to both owners.
- **Why**: a policy of "owner, or anyone granted" on every table would
  touch every feature's tables and every isolation test; a check before
  the transaction touches one place, and every existing negative test
  still holds.
- **Constitution**: principle IV says nothing is shared between users.
  Sharing at an owner's grant changes that principle, so the
  constitution is amended (MAJOR, 5.0.0) with an ADR (T100), and IV's
  checks gain the grant's negative tests.

## R9. The tool list

- Memory's agent actions change from remember, recall, profile, forget,
  show to read, add, edit, forget, show (contracts/tools.md); recall
  moves to `library.search`. The list must stay under
  `MAX_TOOL_LIST_BYTES` (41 KiB), written by
  `specs/047-shorter-tool-list/contracts/tool-words.md`; the tool-list
  test is the check.

## R12. A skill's file

- **Decision**: Markdown a person can read and an agent can edit with
  one find-and-replace:

  ```text
  ---
  name: Saturday hike
  ---
  Plan Saturday's hike: check the weather and the ferry, and ask me which trail.

  ## Steps

  1. find: Check the weather
     Saturday's forecast for the hills
  2. ask: Choose the trail
     You pick between the two
     question: Which trail: the ridge or the lake?
  3. wait: Wait for the forecast
     Friday evening's is the one that counts
     hours: 20
  ```

  A step is its number, kind and title on one line, what it is for on
  the next, then at most `question:`, `hours:`, `tool:` and `args:`
  lines (`args` as one line of JSON, as a plan gives it). The request
  is everything between the front matter and the last `## Steps` line.
- **Read strictly**: `features/job/skill.rs` reads exactly this and
  nothing else; a file that isn't it is "no longer a plan". What it
  reads is a plan as an agent hands one over, so `plan::shape` checks it
  for the calling agent at every use (specs/093 FR-046): a skill is text
  an agent wrote, never trusted.
- **Its name**: the person's, kept in `name:`. The file's name is
  `paths::slug(name)` (lower-case letters and digits, other runs as one
  `-`, at most 48; a name that leaves nothing is named by a digest of
  itself). An edit that changes `name:` to another slug is refused: the
  path is what a schedule names.
- **Counts**: `job_skill_counts` (owner, path digest, used, proven,
  fails), since a job's start and end must not write the folder.
- **Not chosen**: the steps as JSON in a fenced block (exact, unreadable
  for a person, brittle for find-and-replace); YAML (a parser to adopt
  for seven keys).

## R13. A schedule's file, and what fires

- **Decision**:

  ```text
  ---
  name: Weekend market list
  when: Fri 07:30
  tz: Europe/Oslo
  ---
  Look at the farmers' market page and tell me which stalls are there this weekend.
  ```

  with `watch: https://…` for a page looked at on each of `when`'s
  times, or `run: skill saturday-hike` and no body for a skill. Plain
  `key: value` lines read by `features/schedule/file.rs`; an unknown
  key, a missing `when` or `tz`, both a `run` and a body, or neither, is
  a parse failure.
- **What stays in Postgres**: the agent, the chat results go to, the end
  date and its extension, quiet hours, state, next and last run,
  failures, skips and page digests: the person's choices on cards and
  the firing state. And `path_digest` and `version`.
- **Fires only as approved**: `version` is the blob the person said yes
  to (the proposal's, or the last approved edit's). At a due time the
  scheduler finds the file by its digest in the folder's listing; the
  same version fires, anything else pauses the schedule with `file`.
  The definition itself is read from that version (`cx.folder().kept`),
  so an ended schedule's card, and a run resumed after a restart, read
  the same text.
- **Removed when it is over**: cancel, the end date and a one-off's
  firing remove the file in one change (`cx.folder().remove`).
- **Not chosen**: firing whatever the file says (one less column, and
  today nothing else writes `schedules/`; but the folder card's editor
  is coming with sharing, and a schedule is standing authority).

## R8, the spike's result (T070)

- `oncalendar` 0.2.0 (MIT or Apache-2.0, no `unsafe`, `no_std`, depends
  only on `jiff`, which sesh has): adopted, with default features off
  and `jiff` on. Its parse errors never repeat the input. Its own tests
  compare with `systemd-analyze calendar`; sesh's spike compares it
  again with answers recorded from systemd 255 here
  (`features/schedule/when_fixtures.tsv`): ranges, lists, steps, the
  shortcuts, the first Monday, a one-off date, and both
  daylight-saving days in America/New_York.
- A `when` that names its own time zone is refused: the zone is the
  file's `tz:` line.
