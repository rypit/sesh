# Research: a folder for each person

Read from main at `1cd73a9` and from the research on Meta's Muse of
2026-12-24 (three write-ups in the owner's Docs; what Muse says of
itself is unverified, and nothing here depends on it). specs/108 and
its branch were not read for this file, on purpose: the owner asked for
a spec written fresh and compared afterwards.

## R1. Where a person's folder lives

- **Finding**: files a person sends are already kept on the gateway's
  volume (`gateway-data`, `/var/lib/sesh/files/<owner folder>/<id>`),
  in a folder only `core/blobs.rs` names (`owner_folder`: the first 32
  hex digits of the owner id's SHA-256). `sesh backup` copies every
  project volume and pauses its writer; the gateway mounts only
  `gateway-data` read-write.
- **Decision**: a person's folder is a directory on the same volume,
  `/var/lib/sesh/folders/<owner folder>/`, its root from
  `SESH_FOLDERS_DIR`, named by the same `owner_folder`. A new core
  module, `core/folders.rs`, is the only code that builds a path in it.
  `sesh folder where <owner>` prints it for the operator.
- **Rationale**: no new volume, image, network or Compose line; the
  backup and restore cover it as they stand (FR-007); one rule names a
  person's directory for bytes and for text.
- **Alternatives considered**: a container volume for each person:
  every `sesh user add` would change the Compose project and restart
  the gateway, and it buys nothing while one process is the only
  writer. A directory named by the user's id: easier to find by eye,
  but a second naming rule beside `owner_folder`, and an id is the
  operator's free text. File text in Postgres: transactional, but then
  the files are not files, which is the thing asked for.

## R2. How earlier versions are kept, and what a forget removes

- **Finding**: today a fact's history is `memory_changes`: who, where
  and when, never the text; a forget is a hard `DELETE`. Nothing in the
  gateway runs a process or links a git library, and its image holds
  only `ca-certificates`.
- **Decision**: the current text is the file. Each change writes one
  row in a core table, `folder_changes` (owner, path, when, where it
  came from, the agent and run if any, the kind of change), and the
  text the file had before, in `folder_versions`, both under forced
  row-level security. The page's "before and after" is worked out from
  two versions when it is shown. Versions older than
  `[gateway.folders] versions_days` (default 90) or beyond
  `versions_max` a file (default 50) are pruned by housekeeping. A
  forget removes the entry from the file and deletes every kept
  version of that file; the change rows stay, as they hold no text.
- **Rationale**: the history is a record about a file, like the audit
  log, and records are what Postgres holds in this design. It commits
  with the change's other rows, is isolated by the rule every feature
  table has, needs no new dependency and no process, and a forget is
  one `DELETE` whose completeness can be tested (SC-004). Dropping the
  whole file's versions on a forget is blunt and certain: any earlier
  version may hold the words in another wording.
- **Alternatives considered**: git in each folder: history, diffs and
  hashes for free, and the constitution foresees per-user
  repositories; but it needs either a process the gateway does not
  spawn today in a read-only image, or a large library; and a hard
  forget becomes a rewrite of history and a prune of objects, which is
  the hardest thing to prove complete. Copies in a hidden directory of
  the folder: plain files, but a second layout to guard, back up in
  step and scrub, and clutter in the one place the person browses. No
  versions at all, as today: simplest, but a small model editing a
  person's memory with no way back is the risk this story is there to
  cover (FR-005).

## R3. One writer, and a file and its rows that cannot share a commit

- **Finding**: ADR 0102 already accepts this for bytes: the row and
  the bytes are written apart, and hourly housekeeping drops bytes
  with no row.
- **Decision**: every write of a person's folder goes through
  `Folders::write` inside the action's transaction: take a
  transaction-scoped advisory lock for the owner's folder; read the
  file; insert the version and change rows and update search; write
  the new text to a temporary file, sync, rename, sync the directory;
  then the kernel commits. If the commit fails the old text is written
  back. A check (`Folders::check`, on start, hourly, and by `sesh
  folder check <owner>`) compares each file's SHA-256 with the last
  change row's and, where they differ, records a change "outside sesh"
  and brings search in step.
- **Rationale**: the lock makes two writers queue (FR-006); the rename
  makes a file whole; the check is the one place that repairs either
  half-step and is also how an operator's own edit is taken in
  (FR-020).

## R4. A header anyone can read, and who parses it

- **Finding**: `principles.rs` allows `toml::from_str` only in
  `main.rs`; no YAML crate is in the workspace.
- **Decision**: a file may start with a header between two `---`
  lines, each line `key: value`, a value being plain text on one line
  (a list is comma-separated). `core/folders/header.rs` is the one
  parser and writer; a feature gets a list of pairs. No dependency.
- **Rationale**: it is what Muse's files and most notes tools use, a
  person can type it, and the subset is small enough to own.
- **Alternatives considered**: full YAML front matter: a dependency
  and a much larger surface for a file an agent's words end up in.
  TOML: trips the structure check and is stranger to type.

## R5. An entry, its stamp, and how the agent names one

- **Finding**: today's fact is at most 500 characters, shown to the
  agent as `- {text} (updated YYYY-MM-DD)`, and `remember` replaces a
  fact the new text restates (same words, or close in meaning and
  sharing half the words). The recall benchmark seeds through
  `memory_remember {fact}`.
- **Decision**: an entry is one markdown list line: `- text (2026-12-24,
  chat)`; in a day's note `- 14:05 text (chat)`. The gateway appends
  the stamp; text an agent offers that ends in something shaped like a
  stamp has it removed. Where it came from is one of: `you` (the
  person's own edit), `chat`, the words the run's source declares
  (`Runs.called`, lower-cased: "your schedule", "your job"),
  `operator`, `outside sesh`. No id is written in the file. Search
  hands the agent each entry with its file, its line number and a
  short `ref` (the file's path and a hash of the line), good until
  that line changes. `remember` keeps its name and first argument and
  keeps replacing what it restates, within one file.
- **Rationale**: the file stays something a person would write by
  hand; the benchmark and the scripted chats keep their one seeding
  call; a correction needs no new tool.
- **Alternatives considered**: a hidden id on each line: lets a forget
  scrub one entry from old versions, but puts machine marks in a
  person's notes and breaks when they retype a line. Kinds and weights
  as Muse's entries have: written there by a background job this spec
  does not have.

## R6. What search holds

- **Decision**: one index item for each entry (kind `memory`, its
  `ref` the path and line hash, its title the file's title, a field
  for where it came from), and one for each section the gateway writes
  in a day's note. `Folders::check` and `sesh memory reindex` rebuild
  them from the files (SC-003).
- **Rationale**: it is the grain today's recall has, so the benchmark
  compares like with like (SC-002), and a hit is a line (FR-016).
- **Alternative**: one item a file: fewer rows, but a hit is a
  1,200-character passage, and a long day's note would crowd out the
  rest.

## R7. What is in front of the agent before a turn

- **Finding**: memory's hook has 4,000 characters (`TURN_MAX`); today
  it gives the profile (up to 20 facts, 2,000 characters) and up to 5
  recalled facts; a background run gets the profile only.
- **Decision**: the hook gives, in order: the long-term file whole
  (limit `long_max_chars`, default 2,000, and `long_max_lines`, 40);
  the two lists, most recently changed first, up to `lists_max_chars`
  (800) together; then up to 5 found entries, each with its file. A
  background run gets the first two. A long-term file over its limit
  (edited outside sesh) is given up to the limit, and the page says
  so.
- **Rationale**: the same room as today, split so the always-present
  part can never crowd out what was found.

## R8. A schedule's file, its record and its approval

- **Finding**: `schedules` holds the request, trigger, recipe and
  chat, none of which can be updated; `due` reads it in the
  scheduler's pass; `propose` always asks.
- **Decision**: `schedules/<name>/schedule.md` holds the header (name,
  on, when, last day, results) and the brief under fixed headings. The
  table keeps the folder name, `approved` (the SHA-256 of the file's
  text as the person approved it), a copy of the trigger and last day
  taken from that text (so the pass finds what is due without opening
  files), and the running state it has today. When a schedule is due,
  the source reads the file: if its hash is `approved` it runs; if
  not, the schedule waits (`paused_why: changed`), the person is told
  once, and its card shows the difference with Approve and Put back.
  A person's own edit on their page is approved by being theirs.
- **Rationale**: the file is the truth of what a schedule says, the
  record the truth of what the person agreed to; a schedule can never
  run on words nobody approved, whoever changed the file (FR-028).

## R9. When a schedule runs

- **Finding**: `Trigger` is `Every{minutes}` or `At{time, days}`.
- **Decision**: `At` takes one to six times of day; a third kind,
  `Once{at}`, a local day and time. Header lines: `at: 06:30, 12:30`
  with `days:`; `every: 8 hours`; `once: 2026-12-31 09:00`. A one-off
  that is overdue when the scheduler passes runs then, once; on its
  run's end the schedule is ended (`ended_by: once`) and filed.
- **Rationale**: several times of day is what made Muse need four
  jobs for one watch; with it one watch is one schedule with one
  state.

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
  declares it and writes the section into the day's note.
- **Rationale**: the core says what happened in its own words; memory
  only files it. No feature learns another's name.

## R12. The person's page

- **Decision**: one core card, `folder`, lists each place a feature
  declares (`Keeps.folder`) with the feature's own label and opens that
  feature's card. Memory's card lists its files by kind and opens one;
  a file's view, history, put-back and forget are drawn from blocks
  the core builds (`cx.folder().view(...)`), and their buttons run the
  owning feature's actions through the kernel.
- **Rationale**: one implementation of history and forget for every
  file, with each change still validated by the feature whose file it
  is; cards stay one model and fit a phone.

## R13. What must be measured before this is called done

- The recall benchmark (`sesh eval --only bench`) on main and on this
  branch, same model, for SC-002; its store-size query changes from
  counting rows to counting entries.
- A scripted watch in the eval for SC-005, played by the harness as it
  plays a job's sittings, against the stub's page.
- The turn budget on the inference stack's smallest context for
  SC-006 and SC-010.
