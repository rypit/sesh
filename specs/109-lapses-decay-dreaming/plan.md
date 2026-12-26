# Implementation Plan: Passing facts lapse, search favours what is newer, and a nightly dream suggests what to do

**Branch**: `claude/project-thread-wgxye4` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md) | **ADR**: 0115 (to write, T001)

**Input**: Feature specification from `specs/109-lapses-decay-dreaming/spec.md`

Built on main a5d82e9 (specs/119 and specs/120 merged). The first draft
of 2026-12-22, built on specs/108's branch, is replaced.

## Summary

Three mechanisms, each added to what specs/119 and specs/120 built,
without changing how anything is stored:

1. **Until days**: one more field in the stamp the gateway already
   writes on an entry; a filter where memory is given and searched; a
   nightly sweep that edits files as sesh.
2. **Decay**: a weight per result in the index's one search, by a
   half-life per label, after relevance and before the cut.
3. **Dreaming**: runs that the memory feature starts (ADR 0108), which list
   every change they may make and put the list to the person as one
   card in the morning.

## Technical Context

**Language/Version**: Rust (stable, `#![forbid(unsafe_code)]`); the
runtime unchanged.
**Primary Dependencies**: none new (`jiff` for dates, as today).
**Storage**: specs/119's folder for entries (an until day in the stamp);
the index's items carry a date; a dream file a night in the person's
folder (`memory/dreams/<year>/<month>/<date>.md`, sesh's place
`dreams`) for its rows, their state, fingerprints and what it last saw;
no new table; the core's lists for the live card.
**Testing**: `cargo test` (core, features, conformance walk, CLI); new
eval cases `bench-until`, `bench-newer`, `bench-old-alone`,
`bench-dream`, `inject-dream`; `household_stack` gains a lapse step;
`bench_stack` the new cases.
**Target Platform**: the household Mac (Docker Desktop); CI on Linux.
**Project Type**: the gateway (crates `sesh-gateway-core`, `features/*`)
and its CLI.
**Performance Goals**: measured beside main, no bar (spec, Success
Criteria).
**Constraints**: no words in the audit log; memory's room before a turn
unchanged; the tool list under `MAX_TOOL_LIST_BYTES`; a background run
writes only the day's note and its state (specs/119 FR-018, FR-033);
built as if fresh.
**Scale/Scope**: a few people, hundreds of entries each, one dream a
night each.

## Constitution Check

- **I. Control plane trusted**: the until day is written into the stamp
  by the gateway; half-lives and the floor are the operator's; what a
  dream may call is the core's and memory's. PASS.
- **II. One way out**: a dream is a run through the gate, offered only
  named reads and three listable actions; its one outside read is the
  calendar, if granted. PASS.
- **III. Agents never see secrets**: no change. PASS.
- **IV. Per-user isolation**: lapses, decay and dreams run in a
  transaction bound to one owner; the dream runs on the agent the person uses, an
  agent of theirs; negative tests in the conformance walk (T024, T048).
  PASS.
- **V. Side effects need approval**: a dream makes nothing; each ticked
  row is made through its own action on the person's yes (ADR 0098). A
  lapse moves only an entry saved with that until day, which the ask
  showed for the long-term file. PASS.
- **VI. Agent content is data**: a dream's reasons are the agent's words
  on the card; what it reads arrives as notes that are not instructions
  (specs/119 FR-044); `inject-dream`. PASS.
- **VII. Local-first**: nothing new leaves the server. PASS.
- **VIII. Adopt before build**: nothing new adopted. PASS.
- **X. Executable**: each guarantee's check is named in tasks.md.
- **XI. sesh knows what it did**: a dream's calls are in its run's
  record; a lapse is a commit by sesh. PASS.
- **Repository boundaries (ADR 0003)**: no person's files here; tests use
  made-up people (specs/119 FR-008). PASS.

## Decisions

- **D1 The until day is in the stamp.** `memory.remember` takes
  `until` (a date). The store writes it as the stamp's last field:
  `- Mom staying with us (2026-12-20, chat, until 2026-12-28)`. The
  stamp reader learns the field; text shaped like it in an agent's
  words is taken off with the rest of a stamp-shaped ending (FR-007).
  Refused for `daily-notes/` and in a background run (FR-002).
- **D2 Lapsed is read at use.** Memory's before-turn, recall, and the
  index's memory items skip a page's or the long-term file's entry whose
  until day is before today in the owner's zone; `memory.read` marks it
  `(lapsed)` after its stamp. The index item keeps the until day as a
  field so search can skip it without reading the file.
- **D3 The sweep moves, as memory's housekeeping.** Once a day per
  owner: each lapsed entry leaves its file and is added, with its stamp
  and the mark `ended <date>` as the stamp's last field, to the note of
  the day its stamp names, at the path specs/119's store gives a day's
  note (specs/122 moves it under year and month; the sweep asks the
  store, never builds the path). The note is made if missing; a line it
  already holds is not added twice. All the night's moves are one
  commit through `core/folders`, place `sweep`, actor sesh; index and
  audit as for any change. A file changed outside sesh is taken in
  first, as specs/119 FR-020 does.
- **D3a An ended line is past.** The index puts an ended line as a
  memory item with fields `ended` and its stamp day as `dated_at`, so it
  decays from when it was said; recall and the library show it
  as past (`said <day>, ended <day>`), never as current. An agent's save
  can't write an `ended` field: it is stamp-shaped and taken off.
- **D4 Decay in `core/index`.** `Kind` gains `half_life: Option<u32>`
  (days); `Put` gains `dated_at`; the search weighs the fused or
  reranked score by `max(floor, 0.5^(age/half_life))` over the same
  candidates (`[gateway.search] candidates`, 30 today), then sorts and
  cuts to the limit. `[gateway.search.half_life]` (per label, by kind
  id) and `decay_floor` in `sesh-core`'s settings, checked at `sesh up`.
  Each feature dates its items: memory by the entry's stamp day, a run
  section and a log line by their time, a schedule's other file and
  memory's other files by their last change, a kept file by when it was
  kept.
- **D5 Dreams are memory's runs.** The memory feature declares `Runs`
  (ADR 0108) with a dream source (`crates/features/memory/src/dream.rs`),
  `called` ("Your nightly suggestions"), its settings, a toggle on the
  memory card and no table: what a dream saw last and what was declined
  are read from the dream files (D9). Its `due` names the agent
  that ran the owner's latest chat, from the core's run record
  (`cx.runs()`), if that agent still keeps memory (owner, 2026-12-25:
  "The agent that dreams should be the same agent the person uses").
- **D6 Due is cheap.** The source's `due` compares the folder's newest
  commit time and the jobs' newest change with the `seen` line of the
  newest dream file (commits by place `dreams` don't count), and looks
  for until days or calendar events (if granted) within
  `dream_ahead_days`, at the start of the owner's quiet hours; and a
  dream is due anyway when the core's run record shows none in the last
  `dream_every_days` (7), because a significant date can't be found
  without a model (owner, 2026-12-25: birthdays "regardless of where it
  finds that information"). No model.
- **D7 A dream lists every change.** `Sittings` gains `list_all: bool`:
  in such a run the kernel lists every change the source allows, not
  only those declared `InStep::Listed` where they would ask. The
  source's `allows` lets through only the named reads and the three
  suggestions, and enforces the caps; `tools` offers exactly those
  (`Tools::Only`, a new variant). Each suggestion is offered with one
  more argument, `why` (1 to 140 characters), kept on its row.
- **D8 The dream's card.** `core/lists.rs` closes the run's rows into one
  ask with two options a job's list doesn't use: every row starts
  unticked, and the ask is held (`notify` gains a held ask that never
  takes the night's one ringing ask and rings once when quiet hours
  end, or at 07:00 local for a person who set none). It expires after `dream_card_days`. A ticked entry is saved with
  the stamp `a dream you approved`, a word `stamp_words` learns.
- **D9 The dream file.** sesh writes `memory/dreams/<year>/<month>/<date>.md`
  through `core/folders` (place `dreams`, actor sesh) when the card is
  made and again each time a row's state moves (answered, made, skipped,
  expired), each one commit; the agent has no action that writes it
  (owner, 2026-12-25: "Move to a file"). A row's line: sesh's fixed
  words for what it suggests, the reason as outside text, its state and
  day, and `key` = the first 12 hex digits of SHA-256 over the action
  and its normalized arguments, `why` left out. The list drops a later
  row whose key is declined or expired in the files of the last
  `dream_declined_days`, or that repeats an active job or schedule, as
  it closes. The files are an index kind of memory's, `dream` (no
  half-life), which the dream's `library.search` never names and
  `memory.read` refuses under `dreams/`. A hand edit is taken in by
  memory's `changed` as any file under `memory/`. This is a second
  writer beside the day's note's run sections: sesh, not the background
  run, writes it, so specs/119's "Only the note and its state" for a
  run's own writes stands; ADR 0115 records it and the AGENTS.md line on
  what a background run writes gains "sesh writes a dream's file".
- **D10 What a dream reads.** `memory.read`, `memory.recall`,
  `library.search` (labels memory, run, schedule, schedule state,
  schedule log, skill, chat), `past_chats.read` if the agent keeps
  chats, `job.list`, `schedule.list`, `google_calendar.events` if the
  agent holds it (up to `dream_dates_days` ahead), and
  `google_contacts.dates` if it holds that. The run's request gives the dates of the last 14
  days' notes and the references of the chats kept in those days (from
  the index's `chat` items), so it knows what to read; no chat is put in
  its turn (specs/122 FR-015).
- **D12 Significant dates.** The run's fixed words ask the dream to look
  for birthdays, anniversaries and other yearly dates in the next
  `dream_dates_days` (30) in everything it reads, and to suggest for
  each one nothing active already covers. `google_contacts` gains one
  read action, `dates` (days ahead, 1 to 60): each contact's name with
  their birthday and the People API's dated events (anniversary and the
  others), next occurrence within the window, through its own
  `client.rs` and grant (People REST API, as today, `personFields`
  names, birthdays and events only); nothing else of a contact. It is
  an ordinary read, so a chat may use it too. Owner, 2026-12-25: "Or
  even beyond that, significant dates coming up, like anniversaries,
  etc".
- **D16 Nothing forgotten comes back.** `memory.forget` (any actor) and
  memory's `changed` (a hand delete) write a forgotten mark: the file,
  the day, HMAC-SHA-256 of the normalized words under an owner key the
  gateway keeps in the secret store, and the entry's meaning vector, as
  an index item of a hidden memory kind, `forgotten` (never searched,
  never given, `ttl` `dream_declined_days`), never its words. In a
  dream's run memory's `allows` refuses a page save or a long-term
  suggestion to the same file whose fingerprint matches or whose vector
  is within `dream_forgot_similarity` (0.85) of a mark. `forget_all`
  drops every mark. specs/119 FR-017 and SC-004 hold: no words are kept.
  Kept chats still hold the words (specs/122); that gap is a spec of its
  own.
- **D15 Pages without asking.** In a dream's run `memory.remember` to a
  person's or subject's page is not listed: `Sittings::list_all` lists
  every change but that one, which runs as the dream's own call, stamped
  `a dream` (a word `stamp_words` learns), its `why` kept in the dream
  file with what it replaced. Memory's run_ended section names the pages
  changed. `with lasting` it is listed as before. Memory's `changed`
  marks a dream-stamped line the person forgot or changed as `removed`
  or `changed` in its dream file; its key is held back
  `dream_declined_days`. specs/119 FR-018 and the AGENTS.md line on what
  a background run writes gain this one exception; ADR 0115 records it.
  Owner, 2026-12-26: "Update without asking".
- **D14 Updating memory.** The run's fixed words ask the dream to look
  for facts about people and subjects missing from memory or changing
  what it says. `memory.remember` is listed for any page and, with
  `lasting`, for the long-term file; when the entry restates one already
  there, the row carries the entry it replaces (`Suggestion.replaces`)
  and the card shows the lines that differ, the same view the
  long-term ask uses. A long-term row is unticked like every row; the
  person's yes on the card is the long-term ask's yes. No forget, edit,
  merge or move is offered. Owner, 2026-12-25: "Dreaming should also
  scan and look for opportunities to update relevant memory or people's
  pages", "Any subject is fine".
- **D13 Steering.** The person's file `memory/dreaming.md` is put in the
  dream's request whole, under fixed words saying it is the person's
  wishes and can't widen what the dream may do; memory's existing edit
  writes it in chat on the person's yes to the lines that differ, as for
  the long-term file, and refuses it to a background run (the dream's
  `Tools::Only` has no edit anyway). Four owner-scoped settings on the
  memory card, `dream_entries`, `dream_jobs`, `dream_schedules`,
  `dream_dates`, shape `tools` and `allows`; all off makes `due` say
  none. The file steers, the switches enforce: a model may ignore a
  sentence, never a missing tool. Owner, 2026-12-25: "Also users should
  be able to influence the types of suggestions dreaming makes".
- **D11 Bench.** `bench_stack` turns dreaming off but in `bench-dream`,
  which seeds a week through the build's own save action and runs one
  dream with the clock at the person's quiet hours. Its measures go
  under `dream` in `run.json`; `search_ms` per search for every case.
  `sesh eval compare` prints them; no bars.

## Delivery

Three pull requests, each green alone and each benchmarked against main
of its day (the owner's to run, on the reference Mac):

1. **Until days** (Phase 3).
2. **Decay** (Phase 4).
3. **Dreaming** (Phase 5), which reads what the first two leave.

The first two are independent and could be one pull request (choice 8: three).
Until days follow wherever daily notes live: if specs/122 (notes under
year and month folders) merges first, the sweep uses its path through
the store; nothing here names the path.

## Choices the owner settled

All eight as below (owner, 2026-12-25: "Keep the defaults"), with
"Move to day's note" for a lapsed entry before them.

1. **Until days go on** pages and the long-term file only, never the
   day's note or from a background run.
2. **Half-lives**: memory 180 days, run 60, schedule log 30, other file
   180, file 365; brief, state and skill don't decay; floor 0.3.
3. **Which agent dreams**: the agent the person uses, the one that ran
   their latest chat and keeps their memory; dreaming is part of memory,
   with no separate grant (owner, 2026-12-25, overturning the first
   default).
4. **What a dream reads**: the folder, jobs and the calendar; not mail,
   web or browser.
5. **What a dream suggests**: page entries, jobs and schedules; never
   the long-term file or a skill.
6. **Caps and timing**: at most 5 entries and 3 tasks a night; every row
   unticked; the card waits until quiet hours end, expires after 7
   days; a declined suggestion stays out for 90 days.
7. **The stamp** on an entry the person ticked: `a dream you approved`.
8. **Pull requests**: three (until days, decay, dreaming), not until days
   and decay together.

## Project Structure

### Documentation (this feature)

```text
specs/109-lapses-decay-dreaming/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, tasks.md
├── contracts/ (until.md, decay.md, dream.md, bench.md)
└── checklists/ (requirements.md, analysis.md, mechanisms.md)
```

### Source Code (repository root)

```text
crates/features/memory/src/        # until in the stamp, lapsed at use, the sweep
crates/sesh-gateway-core/src/index/  # half-lives, dated_at, the weight
crates/sesh-gateway-core/src/runs/source.rs  # Sittings::list_all, Tools::Only
crates/sesh-gateway-core/src/kernel/lists.rs # every change listed in such a run
crates/sesh-gateway-core/src/lists.rs, cards/list.rs  # unticked rows, held ask
crates/sesh-gateway-core/src/notify.rs   # a held ask
crates/features/memory/src/dream.rs  # new: the dream source, settings, the dream file
crates/features/google_contacts/src/  # new read action dates (D12)
crates/features/schedule/, job/, files/  # date their items; Listing on schedule.propose, job.start
crates/sesh-core/src/lib.rs        # [gateway.search] half_life, decay_floor
crates/sesh-cli/src/eval/          # new cases, search_ms, the dream's measures
crates/sesh-stub-llm/src/fakes/dream.rs  # the stub's dream
docs/decisions/0115-*.md, docs/architecture/*  # ADR, architecture and diagram
```

## Complexity Tracking

| Item | Why needed | Simpler alternative rejected because |
| --- | --- | --- |
| Lapsed read at use and moved | an entry past its day is never given as current (FR-003) and is still found as past (FR-005) | a sweep alone leaves up to a day; removing forgets it happened |
| A dream's every change listed | constitution V for a run nobody watches | asking per change would ring the person at night |
| A held ask | the dream's card has a week; nothing about it is urgent | today's first ask in quiet hours rings through them |
