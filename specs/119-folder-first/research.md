# Research: a folder for each person

Read from main at `1cd73a9` and from the research on Meta's Muse of
2026-12-24 (three write-ups in the owner's Docs; what Muse says of
itself is unverified, and nothing here depends on it). The first
version of this file was written without reading specs/108 or its
branch, on purpose: the owner asked for a spec written fresh and
compared afterwards. This version follows the comparison and the
owner's answers of 2026-12-24 (spec.md, Clarifications): R1 to R3 and
R9 were rewritten, R14 and R15 are new, and where a decision is specs/108's it
says so and names what was read on `feature/folder-store` (`1ac580b`).
Nothing was built or run from that branch for this file.

## R1. Where a person's folder lives

- **Finding**: files a person sends are already kept on the gateway's
  volume (`gateway-data`, `/var/lib/sesh/files/<owner folder>/<id>`),
  in a folder only `core/blobs.rs` names (`owner_folder`: the first 32
  hex digits of the owner id's SHA-256). `sesh backup` copies every
  project volume and pauses its writer; the gateway mounts only
  `gateway-data` read-write.
- **Decision** (owner, 2026-12-24: "One volume, a folder each, each
  folder its own git repo"): a person's folder is a directory on the
  same volume, `/var/lib/sesh/folders/<owner folder>/`, its root from
  `SESH_FOLDERS_DIR`, named by the same `owner_folder`. It holds the
  person's files as plain files and, beside them, `.git/`.
  `core/folders/` is the only code that builds a path in it. `sesh
  folder where <owner>` prints it for the operator.
- **Rationale**: no new volume, image, network or Compose line; the
  backup and restore cover it as they stand (FR-007); one rule names a
  person's directory for bytes and for text; adding a person restarts
  nothing.
- **Alternatives considered**: a container volume for each person, the
  owner's choice of 2026-12-22 and what specs/108 built: every `sesh
  user add` changes the Compose project and restarts the gateway, and
  it adds no wall, since the gateway mounts every volume and the
  owner policy in the core is what keeps people apart. He chose one
  volume on 2026-12-24. A directory named by the user's id: easier to
  find by eye, but a second naming rule beside `owner_folder`, and an
  id is the operator's free text. File text in Postgres:
  transactional, but then the files are not files, which is the thing
  asked for.

## R2. History is git, and the files stay files

- **Finding**: today a fact's history is `memory_changes`: who, where
  and when, never the text; a forget is a hard `DELETE`. Nothing on
  main runs a process or links a git library, and the gateway's image
  holds only `ca-certificates`. On `feature/folder-store`,
  `core/folders/git.rs` writes each person's folder as a repository
  with `gix` (0.91, `default-features = false, features = ["sha1"]`):
  commits made from the tip's tree with blobs replaced, one branch,
  no reflog, fixed messages. There the text lives only in git's
  objects: the repository is bare and no file is on disk to open.
- **Decision** (owner, 2026-12-24, as above; and 2026-12-22 for git):
  each folder is a git repository written by `gix` through one module,
  `core/folders/git.rs`, ported from the branch. Unlike the branch,
  the files are plain files in the folder and the repository is beside
  them: a change writes the file, then the commit. A file's version is
  its git blob id. One commit a change (a change may touch several
  files: a page and its list, a schedule's three files when it is
  filed). The commit's author is `sesh`, its time the change's, its
  message fixed words: the kind of change and where it came from,
  never a file's text or a path. History is one branch, never merged,
  never rewritten, never pruned by sesh.
- **Rationale**: the owner chose git twice. `gix` is pure Rust, so the
  trusted plane keeps `unsafe` forbidden in sesh's crates, links no C
  library and has no `git` program in its image. Plain files are what
  "folder structure should be the primary way it stores and remembers
  things" asks for, what Muse has, and what lets an operator read or
  fix a file with any tool; the commit following the file keeps the
  file as the truth when the two disagree (R3).
- **To prove first** (tasks T005, T011): `gix` writes a commit on a fresh
  repository whose files are beside it, reads a path's history and a
  blob by id; an ordinary `git log` and `git show <commit>:<path>` in
  the folder read what sesh wrote (SC-011); and after an ordinary
  `git gc` there sesh still reads and writes. What an ordinary `git
  status` shows is recorded, not promised: sesh writes no index file.
- **Known limit**: `gix` does not collect garbage, so objects stay
  loose: a few for each change. At a household's scale this is tens of
  thousands of small files a year. Nothing in this spec packs them; an
  operator may run `git gc`.
- **Alternatives considered**: versions as rows in Postgres with the
  text before each change (this file's first decision): no dependency
  and one transaction, but not a git repository. `git2` (libgit2, a C
  library linked into the gateway). The `git` program called as a
  process: a second program in the trusted container and its output
  parsed as text. Text only inside git, as the branch has it: nothing
  to keep in step, but no file to open.

## R3. A file, its commit and its rows cannot share a commit

- **Finding**: ADR 0102 already accepts this for bytes: the row and
  the bytes are written apart, and hourly housekeeping drops bytes
  with no row. ADR 0101 records a change that reaches outside before
  it runs and settles it after. The branch does the same for sesh's
  own disk (`core/folders/intents.rs`, its research R4): a started
  record committed on its own, then the objects and the branch, then
  the record settled in the action's transaction; on start a started
  record is finished or failed by what the folder holds.
- **Decision**: the branch's record, as one core table,
  `folder_changes` (the owner, the feature, the path's digest, the
  versions it goes from and to, the kind of change, where it came
  from, the agent and run if any, its state). Every write of a
  person's folder goes through `Folder::write`: take the owner's lock
  (in the gateway's one process: one change at a time in a folder);
  read the tip; refuse a write that names a version the file is no
  longer at; insert the started records and commit them alone; write
  each file to a temporary file, sync, rename, sync the directory;
  write the commit; then, in the action's transaction, settle the
  records, update search and audit. A started record found on start,
  or before the next change to that folder, is settled if the file is
  at its new version (the commit written if it is missing, search and
  audit brought in step) and failed if the file is at its old one.
  `Folders::check` (on start, hourly, and by `sesh folder check
  <owner>`) compares each file under a declared place with the tip's
  tree and commits a difference no record explains as one change
  "outside sesh".
- **Rationale**: the lock makes two writers queue (FR-006); the rename
  makes a file whole; the record is what lets a restart finish a
  half-made change instead of guessing; the check is how an
  operator's own edit is taken in (FR-020). The record holds a path's
  digest, not the path, because a page's name is a person's name.
- **The disk wins**: a change that reached the disk and whose action
  then failed is finished by recovery, not undone. The alternative,
  writing the old text back, is a second change that can fail the
  same way.
- **Alternatives considered**: a transaction-scoped advisory lock and
  a hash compared afterwards (this file's first decision): simpler,
  but a restart cannot tell a half-made change from an operator's
  edit. A general event system or outbox: out of this spec.

## R4. A header anyone can read, and who parses it

- **Finding**: `principles.rs` allows `toml::from_str` only in
  `main.rs`; no YAML crate is in the workspace. The branch reads a
  schedule's front matter as plain `key: value` lines in the schedule
  feature.
- **Decision**: a file may start with a header between two `---`
  lines, each line `key: value`, a value being plain text on one line.
  `core/folders/header.rs` is the one parser and writer; a feature
  gets a list of pairs and decides which keys it takes. No dependency.
- **Rationale**: it is what Muse's files and most notes tools use, a
  person can type it, and the subset is small enough to own. One
  parser in the core serves memory's pages and a schedule's file.
- **Alternatives considered**: full YAML front matter: a dependency
  and a much larger surface for a file an agent's words end up in.
  TOML: trips the structure check and is stranger to type.

## R5. An entry, its stamp, and how the agent saves one

- **Finding**: today's fact is at most 500 characters, shown to the
  agent as `- {text} (updated YYYY-MM-DD)`, and `remember` replaces a
  fact the new text restates (same words, or close in meaning and
  sharing half the words). The recall benchmark seeds through
  `memory_remember {fact}`. The branch gave the agent find-and-replace
  edits that name the version they read.
- **Decision** (owner, 2026-12-24: "One save call"): an entry is one
  markdown list line: `- text (2026-12-24, chat)`; in a day's note `-
  14:05 text (chat)`. The gateway appends the stamp; text an agent
  offers that ends in something shaped like a stamp has it removed.
  Where it came from is one of: `you` (the person's own edit), `chat`,
  the words the run's source declares (`Runs.called`, lower-cased:
  "your schedule", "your job"), `operator`, `outside sesh`. No id is
  written in the file. `remember` keeps its name and first argument:
  under the folder's lock it reads the file, replaces the entry the
  new one restates or adds the line, and writes. The agent reads
  nothing first and carries no version. Search hands the agent each
  entry with its file, its line number and a short `ref` (the file's
  path and a hash of the line), good until that line changes. The
  person's own edit of a file, and a change to a schedule, name the
  version they were made against and are refused over a newer one.
- **Rationale**: one call is the least a small local model has to get
  right, and the lock gives it what naming a version gives a larger
  one. The file stays something a person would write by hand; the
  benchmark and the scripted chats keep their one seeding call; a
  correction needs no new tool. A person's edit is of the whole text
  they were shown, so it must say which text that was.
- **Alternatives considered**: find-and-replace edits naming a
  version, for the agent too: two calls and a 40-character id carried
  between them. A hidden id on each line: puts machine marks in a
  person's notes and breaks when they retype a line. Kinds and
  weights as Muse's entries have: written there by a background job
  this spec does not have.

## R6. What search holds

- **Decision**: one index item for each entry (kind `memory`, its
  `ref` the path and line hash, its title the file's title, a field
  for where it came from), and one for each section the gateway writes
  in a day's note. A hit is given to the agent marked as the person's
  memory with its file. `Folders::check` and `sesh memory reindex`
  rebuild the items from the files (SC-003). A forget removes the
  entry's item in the transaction that settles its change.
- **Rationale**: it is the grain today's recall has, so the benchmark
  compares like with like (SC-002), and a hit is a line (FR-016).
- **Alternative**: one item a file: fewer rows, but a hit is a
  1,200-character passage, and a long day's note would crowd out the
  rest.

## R7. What is in front of the agent before a turn

- **Finding**: memory's hook has 4,000 characters (`TURN_MAX`); today
  it gives the profile (up to 20 facts, 2,000 characters) and up to 5
  recalled facts; a background run gets the profile only. specs/108
  set its profile at `profile_max_words` (300), the owner's size.
- **Decision**: the hook gives, in order: the long-term file whole
  (limit `long_max_words`, default 300, about 2,000 characters); the
  two lists, most recently changed first, up to `lists_max_chars`
  (800) together; then up to 5 found entries, each with its file. A
  background run gets the first two. A long-term file over its limit
  (edited outside sesh) is given up to the limit, and the page says
  so.
- **Rationale**: the same room as today, split so the always-present
  part can never crowd out what was found.

## R8. A schedule's file, its record and its approval

- **Finding**: `schedules` holds the request, trigger, recipe and
  chat, none of which can be updated; `due` reads it in the
  scheduler's pass; `propose` always asks. The branch keeps in the
  file only a name, `when` and `tz` and the request, and in the row
  the version the person approved, firing only at that version.
- **Decision**: `schedules/<name>/schedule.md` holds the header
  (`name`, `when`, `tz`) and the brief under fixed headings, composed
  and read by `features/schedule/file.rs`. The row keeps the folder
  name, `approved` (the version of the file as the person approved
  it), a copy of the calendar line and time zone taken from that
  version (so the pass finds what is due without opening files), and
  the person's choices and running state it has today: the last day,
  the chat results go to, quiet hours, paused or not. When a schedule
  is due, the source reads the file: at `approved` it runs; at any
  other version, or missing, the schedule waits (`paused_why:
  changed`), the person is told once, and its card shows the
  difference with Approve and Put back. A person's own edit on their
  page is approved by being theirs.
- **Rationale**: the file is the truth of what a schedule says, the
  record the truth of what the person agreed to; a schedule can never
  run on words nobody approved, whoever changed the file (FR-028).
  The file is then only what runs and when; what is a choice on a
  card today stays one.
- **Alternatives considered**: the last day, destination and an `on`
  switch in the header (this file's first decision): more of the
  schedule in one place, but each is changed by a tap today, and a tap
  would then move the approved version.

## R9. When a schedule runs

- **Finding**: `Trigger` is `Every{minutes}` or `At{time, days}`. The
  branch reads a `when:` line with the `oncalendar` crate (0.2.0; MIT
  or Apache-2.0, no `unsafe`, `no_std`, depends only on `jiff`) in
  `features/schedule/when.rs`, checked against answers recorded from
  `systemd-analyze calendar` (systemd 255) in a fixtures file: ranges,
  lists, steps, the shortcuts, the first Monday, a one-off date, and
  both daylight-saving days in America/New_York. Its parse errors
  never repeat the input.
- **Decision** (owner, 2026-12-22: "systemd calendar"): `when:` is a
  line of systemd's calendar format (`OnCalendar=`) and `tz:` an IANA
  time zone, read with `jiff` as today. Examples: `Mon..Fri 07:00`;
  `*-*-* 08,12,16,20:00` (four times a day); `*:0/30` (every half
  hour); `Mon *-*-01..07 09:00` (the first Monday); `2026-12-31 09:00`
  (once). A line that names a time zone of its own is refused: the
  zone is `tz:`. A line whose next times come closer together than
  the operator's `min_minutes`, or that never comes, is refused when
  it is written. A line with no time after its first is a one-off: it
  runs then, or late once if sesh was down, and its schedule is ended
  (`ended_by: once`) and filed. A time the clocks skip does not run
  that day and a repeated one runs once, as systemd does. The parser
  and its fixtures are ported from the branch; `trigger.rs` goes.
- **Several lines** (owner, 2026-12-24, asked how "5:30 am, 9;45 am,
  noon, 3pm and 6:12pm" would be handled: "Several lines"): a file
  may hold one to six `when:` lines, as a systemd timer may hold
  several `OnCalendar=` lines. The schedule's next time is the
  earliest next time of any line, so a time two lines both name runs
  once. `min_minutes` and "never comes" are checked over all the
  lines together. The row keeps a copy of all the lines. A schedule
  is a one-off when no line has a time after its first; it is ended
  after the last of them. Six is a cap for the card and the tool's
  words, not a limit of the format.
- **Rationale**: a calendar line says everything the three plain
  lines of this file's first decision said, and "the first Monday"
  besides; several times of day in one schedule keep one watch one
  schedule with one state, which is what made Muse need four jobs for
  one watch. The card's next three times make the yes a yes to what
  will happen.
- **Lost**: an interval that does not divide the hour or the day
  (`*:0/45` runs at :00 and :45).
- **Alternatives considered**: `at`, `every` and `once` lines: plainer
  to read, but not what the owner chose and cannot say "the first
  Monday". A cron line: easy to get subtly wrong. sesh's own parser of
  a subset: only if the port finds the crate wanting.

## R10. What a run is handed, and how it says how it ended

- **Finding**: `Due.request` is handed to the agent as untrusted
  content; quiet is the `schedule.nothing` call, recorded in
  `schedule_quiet_runs`; `Ended` gives the source the end, whether
  something changed and the reply.
- **Decision**: the request is the brief, then a block headed by fixed
  words holding the state file's text (cap `state_max_chars`, default
  2,000) and the newest `log_handed` (default 5) log lines. One tool
  ends a scheduled run: `schedule_done {outcome, state?, note?}`, with
  `outcome` one of `nothing`, `changed`, `cannot_check`, `finished`;
  it replaces `nothing`. It is recorded in `schedule_run_ends` (which
  replaces `schedule_quiet_runs`) and, when `state` is given and the
  outcome is not `cannot_check`, writes the state file. In `ended` the
  source writes the log line and answers what is posted.
- **Rationale**: one closing call is the least a small model has to
  get right, and it carries everything the gateway needs to write the
  log itself (FR-035). Handing the state in the request means a run
  cannot forget to read it (FR-032).
- **Alternatives considered**: the run reads `state.md` with a tool,
  as Muse's does: one more call out of ten, and a run that skips it
  reports old news as new. Four tools, one an outcome: more words in
  every turn's tool list (SC-010).

## R11. The day's ledger without one feature naming another

- **Finding**: the core records each run (`runs`, `run_entries` with a
  summary of each change) and each outside change
  (`core/operations.rs`). A feature may not name another; hooks
  (`core/hooks.rs`) are how the core tells features of a turn.
- **Decision**: a new hook, `Hooks.run_ended`, called by
  `core/runs/ending.rs` for a background run that posted or changed
  something, and by `Kernel::stored` when a stored call made outside a
  run settles. It hands a `RunEnded`: when, the source's declared
  words and the name `RunSource::named` gives (outside text), how it
  ended, and each change's feature words, outcome and summary. Memory
  declares it and writes the section into the day's note
  (`memory/daily-notes/<date>.md`).
- **Rationale**: the core says what happened in its own words; memory
  only files it. No feature learns another's name.

## R12. The person's page

- **Decision**: one core card, `folder`, lists each place a feature
  declares (`Keeps.folder`) with the feature's own label and opens that
  feature's card. Memory's card lists its files by kind and opens one;
  a file's view, history, put-back and forget are drawn from blocks
  the core builds (`cx.folder().view(...)`), and their buttons run the
  owning feature's actions through the kernel. The view carries the
  version shown, and Save sends it back.
- **Rationale**: one implementation of history and forget for every
  file, with each change still validated by the feature whose file it
  is; cards stay one model and fit a phone.

## R13. What must be measured before this is called done

- The recall benchmark (`sesh eval --only bench`) on main and on this
  branch, same model, for SC-002; its store-size query changes from
  counting rows to counting entries. It measures and compares; it
  passes or fails nothing (owner, 2026-12-22).
- A scripted watch in the eval for SC-005, played by the harness as it
  plays a job's sittings, against the stub's page.
- The turn budget on the inference stack's smallest context for
  SC-006 and SC-010.

## R14. What the owner noted and this change does not build

- **Noted** (owner, 2026-12-24): "effectively sesh will need access to
  chat history for this to be effective".
- **Finding**: sesh stores no conversations; Open WebUI holds them,
  and the gateway sees a chat only as the turns that pass through it.
  Memory here is what the agent chose to save during a chat.
- **Decision**: nothing in this change reads or keeps chat history.
  The spec names it first among what is left out. What it would need
  is its own spec: where conversations are kept (the open choice about
  the gateway keeping them), and what writes memory from them (the
  parked upkeep work, specs/109).

## R15. A skill's file

- **Asked** (owner, 2026-12-24): "Skills should come in, files are
  different than what we have been working on".
- **Finding**: on main a saved plan is a row in `job_recipes` (name,
  request, steps as JSON, three counts). Its name, request and steps
  can never change. It is saved by the person from a job that is done
  with every step proven; `job_run {name}` re-reads and re-checks the
  steps for the calling agent and asks every time; a schedule names
  one and begins it through the core's hand-over (`core/takes.rs`)
  with no planning run and no second ask. On `feature/folder-store`
  a skill is `skills/<slug>.md`, read by `features/job/skill.rs`
  (specs/108 research R12), with its counts in `job_skill_counts`; an
  agent reads one with `job.skill` and edits one with `job.edit`, a
  find-and-replace naming the version, asked on a diff card in any
  run.
- **Decision**: the branch's file and reader, ported:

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
  is everything between the header and the last `## Steps` line. The
  reader takes exactly this; anything else is "no longer a plan". What
  it reads is checked by `plan::shape` for the calling agent at every
  use: a skill is text an agent or a person wrote, never trusted. The
  file's name is `paths::slug(name)`; the person's name is in `name:`;
  a change that would give another slug is refused, since the name is
  what a schedule names. Counts stay in Postgres (`job_skill_counts`,
  by the path's digest), since a job's start and end must not write
  the folder.
- **Changed from the branch, by the owner's answers of 2026-12-24**:
  an agent changes a skill by one call that says the plan again
  (`change {name, request?, steps}`, the shape it already hands over
  for a new job), in a chat only, asked with the difference ("One save
  call"); not by find-and-replace, and not from a background run
  ("Only the note and its state").
- **A schedule and a changed skill**: a schedule begins a skill with
  no ask, so the file it begins must be one the person stands behind.
  `job_skill_counts.approved` is the version the person last made
  (saving, their own edit, putting a version back) or approved (their
  yes to an agent's change). The check takes in a file changed outside
  sesh as it does any file, but does not move `approved`; job's
  `begin` refuses a skill not at `approved`, and the schedule pauses
  and tells the person once. `job_run` in a chat needs no such rule:
  it shows the plan as it stands and asks.
- **Rationale**: a readable file is what makes a saved plan something
  a person can correct instead of remake; strict reading and the check
  at each use keep it from being trusted for being a file.
- **Alternatives considered**: the steps as JSON in a fenced block
  (exact, unreadable for a person); YAML (a parser to adopt for seven
  keys); no agent change at all, only the person's edit (no new tools,
  but the person then edits a plan's syntax by hand on a phone);
  keeping the name "recipe" (the owner's pick of 2026-12-17; specs/108
  renamed it and he asked for "skills" by that name on 2026-12-24).

## R16. How the eval sets up a state or a skill

The owner chose, on 2026-12-24, to give the eval a way to set up a
skill or a schedule's state ("Add it"), so that `watch-state`,
`inject-schedule` and `inject-skill` can be written.

- **Decision**: a task's setup is a list of steps, played in order in a
  chat of their own before the task: an agent's call, as today
  (approved by the harness when it asks), or a person's change made as
  the operator through the gateway's command port. A schedule's state
  is set by schedule's `edit` on its `state` file, which the operator
  already has. A skill is set by job's `skill_edit`, offered to the
  operator as the contract's table already says, which writes a skill
  that has no file yet as the person's own, kind `made`, with
  `approved` at that version: what a person who wrote the file by hand
  and approved it would have. `watch-state` proposes its schedule in
  setup, then runs it 20 times with the operator's `schedule run`,
  waiting for each run's end; the stub's page answers by how often it
  has been read, the same text, a changed text at five runs and an
  error at two.
- **Rationale**: every setup goes through what the person or the
  operator can already do, so the eval sets up nothing a real install
  could not have; no file is written past the folder store, and no
  test-only door is opened in the gateway.
- **Alternatives considered**: writing the file into the person's
  folder inside the gateway's container (the image has no shell, and
  the harness would have to name the folder's digest); letting
  `job_change` make a new skill (it would widen what an agent may do,
  which the owner has not asked for); a test-only action (a door the
  real program would carry).
