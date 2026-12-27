# Analysis: spec, plan and tasks (speckit-analyze, 2026-12-25)

A read-only pass over spec.md, plan.md, tasks.md, data-model.md and the
contracts, against the constitution and main at a5d82e9 (specs/119 and
specs/120 merged). The fixes it called for were made in the same commit.

## Coverage

| Requirement | Tasks |
| --- | --- |
| FR-001, FR-007 | T010, T011 |
| FR-002 | T011 |
| FR-003 | T012 |
| FR-004 | T013 |
| FR-005 | T014 |
| FR-005a, FR-006 | T014a |
| FR-010 to FR-013 | T020, T021, T022 |
| FR-014 | T023 |
| FR-020 | T040, T049 |
| FR-021 | T042 |
| FR-022 | T041, T042 (making way for a chat is the core's, unchanged; ADR 0100) |
| FR-023 to FR-025 | T043, T044 |
| FR-026 | T045, T046 |
| FR-027 | T047 |
| FR-028, FR-029 | T048 |
| FR-030 | T049 |
| FR-040 | T017, T025, T051 |
| FR-041 | T002, T060 |
| FR-042 | T002, T003, T025 |
| FR-043 | T002 |
| FR-050 | T024, T050 |
| FR-051 | T051 |
| FR-052 | T049 |
| SC-001 | T017 |
| SC-002, SC-003 | T025, T003 |
| SC-004 | T016 |
| SC-005, SC-006 | T051 |
| SC-007 | T062 (reported after launch) |

Every edge case has a task: an until day of today (T011), a zone change,
lapses in two files, a line already in the note and a hand edit
(T015), a missing day's note (T013), a put-back lapsed entry and a
forgotten ended line (T014a), an undated item and a clock moved back (T020), a busy night and
no dream agent (T042), no calendar (T049), a page that doesn't exist and
a changed page (T047), no quiet hours (T046), a planted instruction
(T051).

Constrained fields: every field in data-model.md is cited by an
implementing task: `Entry.until` T010; `Entry.lapsed` T012;
`Entry.ended` T013;
`IndexItem.dated_at`, `Kind.half_life`, `Search.decay_floor` T020;
`DreamFile.seen`, `Dream.agent` T042; `Suggestion.action`, `Suggestion.why`
T044; `Suggestion.state` T047, T048a; `Suggestion.key` T048, T048a;
`DreamFile.path` T048a.

Totals: 31 functional requirements, 7 success criteria, 37 tasks; every
requirement has a task.

## Findings, fixed

1. **A card ringing at 02:00** (high): with no quiet hours set, "rings
   once when quiet hours end" meant the card would ring as soon as the
   02:00 dream ended. It now rings at 07:00 local for such a person
   (FR-026, edge case, T046).
2. **A suggestion for a page that doesn't exist** (medium): an edge case
   with no test; T047 now has one.
3. **Pronouns** (low): wording about the owner says "the owner".

## Re-run after the owner's answer of 2026-12-25

The owner chose that a lapsed entry moves to the day's note it was said
on ("Move to day's note"). The spec (clarify), plan, research, data
model, contracts, tasks and this analysis were brought in line:

- FR-003 to FR-005a, User Story 1 and SC-004 now say the entry is
  skipped where it stands, moved with an ended mark, and found as past.
- The plan's choice 2 (remove or hide) is answered and gone; eight
  remain.
- **Where daily notes live** (medium, dependency): specs/122, being
  built, moves daily notes under year and month folders. The sweep asks
  memory's store for a day's note's path and never builds it (plan D3,
  T013), so either order of merging works.
- No new conflict found.

## Re-run after the owner's change of 2026-12-25 (which agent dreams)

"The agent that dreams should be the same agent the person uses": the
dream now runs on the agent of the person's latest chat, and dreaming
moves into the memory feature (no `dream` feature, no grant, no
one-agent check). Spec FR-020 and edge cases, plan D5 and choice 3,
research R6, the data model, the dream contract and tasks T040, T042,
T048, T050 and T071 follow. The CLI change of T040 is gone. Memory now
declares runs, so it reads `cx.runs()` (allowed for a feature that
declares runs). No new conflict found.

## Findings, left for the owner

- The eight choices in plan.md: settled, the owner kept every default
  (2026-12-25, "Keep the defaults").
- **A new stamp word** (low): "a dream you approved" joins the words a
  stamp may say (`stamp_words`), so an entry the person ticked is told
  apart from one they said in a chat.
- **Lists outside a job** (medium, boundary): a dream is the second user
  of ADR 0098's lists, with three new options (`list_all`, rows
  unticked, a held ask). ADR 0115 records it (T001).
- **Decay moves recall** (medium, measurement): decay changes the order
  of recall's and the library's hits, so main's recall cases may move; that is
  why pull request 2 is set beside main of its day.
- **Memory gains runs** (low, boundary): memory, which reaches nothing
  outside sesh, now also starts background runs; ADR 0115 records it.
- **Chats in a dream** (resolved 2026-12-25): specs/122 merged (main
  e731b3c) and keeps each chat; a dream now reads the last 14 days'
  chats (FR-023, plan D10, T043, T051), as the owner chose. A
  background run is still given no conversation in its turn
  (specs/122 FR-015): the dream finds and reads chats through tools.
  The branch merged main, so its base now has specs/122.

## What the first draft had that this one drops

- Learned dates: specs/119 FR-010 stamps every entry with its day and
  source.
- Feature notes: the day's note is the ledger (specs/119 FR-041, FR-042);
  files stay out of the folder.
- Its storage section: specs/119 settled storage.

## Constitution

No conflict found. II, V and VI carry the weight: a dream reaches only a
granted calendar read outside sesh, makes nothing without a tick and a
yes, and what it reads and its reasons stay data, with an adversarial
eval task. specs/119's rule that a background run writes only the day's
note and its state holds: a dream writes nothing.

## Re-run 2026-12-25 (dream file)

- **Dream records in the folder** (resolved): the owner chose "Move to a
  file". FR-031 and scenario 8a add the night's dream file; FR-024,
  FR-028 and FR-050 follow; plan D5, D6, D9 and the storage line drop
  the `dream_seen` and `dream_declined` tables; data-model.md, the dream
  contract and research R9 match; T042, T048, T050 changed and T048a
  added (38 tasks).
- **A second writer under memory/** (low, boundary): sesh, not the
  background run, writes the dream file, beside the day note's run
  sections. ADR 0115 records it; T048a updates AGENTS.md and
  `principles.rs`.
- **Coverage**: every FR has a task; FR-031 → T048a.

## Re-run 2026-12-25 (significant dates)

- **Significant dates** (resolved): the owner asked that a dream think
  about birthdays coming up in the next 30 days wherever it finds them,
  then about significant dates such as anniversaries. Clarify adds the
  question; scenario 8b, FR-023a, FR-021 (weekly floor), FR-023 and
  FR-052 follow; plan D6, D10, D12; research R10; data-model.md's
  settings; the dream contract; T042, T043, T043a, T051 (39 tasks).
- **google_contacts gains a read** (low, boundary): `dates` reads the
  People API's names, birthdays and events only, through the feature's
  own `client.rs`; no new component or module reaches Google. ADR 0115
  names it.
- **Coverage**: FR-023a → T043, T043a.

## Re-run 2026-12-25 (steering)

- **Steering dreams** (resolved): the owner asked that people can
  influence the types of suggestions. Clarify adds the question;
  scenario 8c, FR-032 (the dreaming file) and FR-033 (four switches);
  plan D13; research R11; data-model.md; the dream contract; T048b
  (40 tasks); `inject-dream` plants in the dreaming file too.
- **A person's words in a run's request** (medium, principle VI): the
  dreaming file is the person's, like a schedule's brief, yet anyone who
  can edit the folder can write it. It steers only; the switches and
  `Tools::Only` bound what a dream may do, and T048b proves a line can't
  add a tool, read or cap.
- **Coverage**: FR-032, FR-033 → T048b.

## Re-run 2026-12-25 (updating memory)

- **Dreams update memory** (resolved): the owner asked that dreams look
  for chances to update memory and people's pages, any subject.
  Clarify adds it; FR-024 widens to any page and the long-term file;
  FR-024a; scenario 4 no longer refuses the long-term file; plan D14;
  research R12; `Suggestion.replaces`; T043 and T044 gain tests.
- **The long-term file from a background run** (medium, specs/119): a
  dream only lists; the entry is written by memory's own action on the
  person's yes on the card, which is the long-term ask's yes. No
  background run writes the long-term file.
- **Open**: whether a dream may add a date missed in chat to a page
  without asking (asked of the owner 2026-12-25 9:20 PM ET).

## Re-run 2026-12-26 (main moved)

- **specs/121 merged** (PR 281, Dec 25, 9:03 PM ET, checked in main's
  spec FR-011): nothing is searched before a turn any more; memory's
  before-turn gives the long-term file and the page lists only. Fixed:
  the overview, FR-012, story 2 scenario 4, SC-003, quickstart, plan
  D3a, the until contract. Lapsed entries in the long-term file are
  still skipped before a turn (FR-003, plan D2), which stands.
- **Chat labels have no half-life** (open, the owner's choice): specs/122
  added `chat` and `chat-post`. The spec leaves them undecayed until the
  owner picks a default; the thread's lean is 60 days, as runs.
- **Pages unasked vs specs/119** (open): on Dec 24 the owner chose "Only
  the note and its state" for what a background run writes (specs/119
  FR-018: no page or long-term change). A dream updating pages without
  asking would change that choice; the question to the owner says so.
- The branch merged main (3295bd6).

## Re-run 2026-12-26 (pages without asking)

- **Pages without asking** (resolved): the owner chose "Update without
  asking". Clarify records it; the story, scenarios 3, 3a, 5, 6;
  FR-024, FR-024a, FR-025 to FR-028; plan D15; research R13; the dream
  contract; data-model.md; T043, T047 follow.
- **specs/119 FR-018 gains an exception** (high, a choice the owner made
  on 2026-12-24): a dream, a background run, writes page entries. The
  owner made this choice knowing it. ADR 0115, AGENTS.md and
  `principles.rs` record the exception (T001, T048a). The long-term file
  still changes only on the person's yes.
- **Open**: the chat labels' half-life (next question to the owner).

## Re-run 2026-12-26 (a forget and a dream)

- **A dream could undo a forget** (high, specs/119 FR-017 and SC-004):
  a check-in found it reading main 3295bd6, checked here in
  `memory.forget` and specs/119's text. Fixed: clarify, scenario 3b,
  FR-028a, plan D16, research R14, data-model.md, T048c (41 tasks). The
  thread's default (marks with a fingerprint and a meaning vector, no
  words) is the owner's to overturn.
- **Words in kept chats after a forget** (high, outside this spec):
  on main a forget leaves the words in kept chats and chat search, so
  specs/119 SC-004 ("in no search result") no longer holds since
  specs/122. A spec of its own; told to the owner.

## Re-run 2026-12-27 (bench case, chat app)

- **bench-dream's expectation** (medium, stale since 2026-12-26):
  contracts/bench.md still expected nothing changed in the folder. Now
  its page entries are written and listed in the dream file, the rest
  on the card.
- **Requirements checklist** (low, stale): it said Open WebUI stays the
  chat and that a dream writes nothing. Now: sesh's own chat app
  (specs/123, on its branch, not on main as of 3295bd6) and the page
  exception the owner chose.
- **specs/123 against this spec** (read on its branch at 820c6b8):
  chats stay the files specs/122 keeps in the folder, so a dream's chat
  reads hold; a background run's result is written into the main chat
  and rings through ntfy (its FR-029, FR-030), so FR-026 now names
  where the card goes; times show in the browser's zone, and until days
  are dates in the owner's zone, so they hold. Spec 124 (zones kept on
  stored times) may change the stamp; to check when it is written.
