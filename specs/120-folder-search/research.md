# Research: search across each person's folder

Everything here was read on main at 91616ca (spec 119 merged).

## R1. What the index holds today, and who may put what

- `core/index/` keeps one owner's items, each of a kind a feature
  declares in `Keeps.searchable` (`Kind { id, ttl, read }`). `put`,
  `remove`, `remove_all` and `held` take only the calling feature's own
  kinds; `search` reads its own, or every registered feature's for a
  feature declared `Searches::Every` (the library), narrowed for an
  agent to the features it may use (threat model F28).
- Kinds today: `memory` (the memory feature: one item per memory line,
  run sections left out), `file` (the files feature) and
  `library-check` (the library's question set, never an agent's).
- A schedule's three files and a skill's file are in no index. The
  schedule's place declares no `changed`, so a hand edit of a schedule
  reaches nothing but the next run.

**Decision**: each feature indexes what lies in its own place: memory
its memory lines, run sections and other files under `memory/`;
schedule a schedule's brief, state, log lines and other files under
`schedules/`; job a skill and other files under `skills/`. The core
gains no knowledge of any of them.

**Alternatives considered**: the core indexing every file under a place
itself. Rejected: only the owning feature can read its formats (a
brief's parts, a skill's steps, a run section's heading), and the core
names no feature.

## R2. Labels are index kinds, with a group a search can name

The spec's labels (FR-001) map one to one onto index kinds, so the
library's existing `kind` filter limits a search to one label. Two
needs a single kind can't meet: "all of a schedule's labels at once"
(FR-003) and one label, "other file", that three features each put.

**Decision**: `Kind` gains `group: Option<&'static str>`. A search's
`kind` names a kind or a group; a group reads every readable kind in
it. The kinds:

| Kind | Feature | Group | What |
|------|---------|-------|------|
| `memory` | memory | | a memory line (as today) |
| `run` | memory | | a run section of a day's note |
| `memory-other` | memory | `other` | another file under `memory/` |
| `schedule-brief` | schedule | `schedule` | a schedule's name and brief |
| `schedule-state` | schedule | `schedule` | its state file |
| `schedule-log` | schedule | `schedule` | one line of its log |
| `schedule-other` | schedule | `other` | another file under `schedules/` |
| `skill` | job | | a skill's name, request and steps |
| `skill-other` | job | `other` | another file under `skills/` |
| `file` | files | | a file the person sent (as today) |

The conformance walk checks a group is lower-case letters and `-` and
is no kind's id.

**Alternatives considered**: one `other` kind owned by one feature
(another feature could not put it); string fields naming the label
(a field's string values become a searchable passage, so every item
would match its own label's word).

## R3. A result names its page, its schedule or its skill

The library's reply gives a hit's kind, ref, passage and title. A
memory line's title is its page's name for a person or a subject and
empty otherwise, on purpose: a title is a searchable passage, and a
day's or the long-term file's name would add one to every line
(`search_title`). FR-002 asks every result to name its page in words.

**Decision**: `Kind` gains `about: Option<fn(&str, &str, &Value) ->
Value>`: from a hit's ref, title and fields, the short words that say
where it is (`{"person": "Dana Lee"}`, `{"day": "2026-12-24"}`,
`{"page": "long-term"}`, `{"schedule": "Ferry times", "ended": false}`,
`{"skill": "Saturday hike"}`, `{"run": "Your schedule: Ferry times",
"day": "2026-12-24", "time": "07:00"}`). The library's reply carries it
as `about`. Nothing is added to what is searched.

**Alternatives considered**: returning the raw fields (internal marks
such as memory's `run` would leak into a reply); putting the page in
the title (adds a passage to every line).

## R4. Item shapes and references

- **memory**: unchanged (`<key>:<digest>`).
- **run**: one item per section: ref `<note key>:r:<digest of the
  section>`; title the heading after its time (`Your schedule: Ferry
  times`); body the section's lines; the time kept as minutes in the
  fields (`{"minute": 420}`): a number, so not a searchable passage;
  `about` gives it back as `07:00`, and the day from the note's name.
- **schedule-brief**: ref the schedule's directory; title its name;
  body the brief under its headings, or `Skill: <name>`; a file that
  does not read: title the directory's name, body its text as written;
  fields `{"ended": bool}`.
- **schedule-state**: ref `<dir>state.md`; title the schedule's name;
  body the state.
- **schedule-log**: ref `<dir>log.md:<digest of the line>`; title the
  schedule's name; body the line.
- **skill**: ref the skill's path; title its name; body its request and
  steps as the file has them; a file that does not read: title the
  file's name, body as written.
- **\*-other**: ref the path; title the file's name; body its text.

A digest-keyed ref means an edited line is a new item and its old one
leaves, as memory does today.

## R5. Keeping in step

`Folders::write`'s contract already leaves search to the caller,
inside the action's transaction. Every write of the three features
goes through one function per feature that takes a path's old and new
text and puts and removes items: memory's existing `sync` grows run
sections and other files; schedule and job gain `search.rs` with the
same shape. A run's end (memory's `run_ended`, schedule's log and
state) calls it like any action. A hand edit reaches each feature
through `Place::changed`: schedule's place gains one.

## R6. One rebuild for every label

`sesh memory reindex` rebuilds memory alone. FR-014 needs every label.

**Decision**: the core's folder commands gain `reindex`: for each
place of the person's folder whose feature declares `changed`, it calls
`changed` with every path of that place, which brings that feature's
kinds in step with the files (each feature's `changed` already, or now,
rebuilds from the files and removes items no file stands behind).
`memory.reindex` goes (ADR 0043 d30: one way, no alias).

**Alternatives considered**: a `Place::reindex` beside `changed`
(two functions doing the same); the library calling each feature (a
feature names no other).

## R7. What comes before a turn and recall

Memory's `before_turn` and `recall` search `kind: memory` only today;
neither reads `run` or `memory-other`. Nothing to change (FR-004).

## R8. Who may find what

`readable()` gives an agent only the kinds of features it may use. An
agent without `schedule` finds no schedule item; without `job`, no
skill. That is the rule today and it stays (F28).

## R9. Trust

Schedule state and run sections can carry words a run read on a page.
They already reached chats through memory lines a run saved. Each is
returned as data under a kind that says who wrote it; the library's
words name the three cases (sesh's record, kept by a run, written by an
agent and approved). The existing `inject-schedule` and `inject-skill`
eval tasks cover a hostile brief and skill; a hostile state found by
search is a unit test of the library's reply staying data.

## R10. Sizes

A log is capped at 1,000 lines (`LOG_MAX`), a state at
`state_max_chars`, a brief at 2,000 characters, a skill at 8,000. A
folder at SC-005's size holds about 50,000 log items; each is one short
passage. Search's own limits (candidates, results) are unchanged.
