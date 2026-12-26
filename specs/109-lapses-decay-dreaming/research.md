# Research: until days, decay and dreaming, on main

Main at a5d82e9: specs/119 (a folder of plain files per person, git
history, entries stamped by the gateway) and specs/120 (labelled search
over the folder) merged.

## R1. Where an until day lives

- **Decision**: in the stamp specs/119 already writes, as its last
  field: `(2026-12-20, chat, until 2026-12-28)`.
- **Why**: the stamp is the gateway's (an agent's stamp-shaped ending is
  taken off), it is in the file the person reads, and the index already
  reads it per entry. No new store, no second place to keep in step.
- **Alternative**: a table of until days by entry digest; rejected, as a
  hand edit of the file would leave it wrong.

## R2. Lapse: what becomes of the entry

- **Decision** (owner, 2026-12-25: "Move to day's note"): skipped where
  it stands from the next day, and moved nightly, with its stamp and an
  ended mark, into the note of the day it was said, as one commit by
  sesh.
- **Why**: skipping alone leaves stale lines in pages and in the
  long-term file's word limit; removing alone made sesh forget that it
  ever happened, since search never reads history ("Would it still
  remember that the car was in the shop after the date?"). The day's
  note is the ledger of what happened (specs/119), so an ended fact
  belongs there: the page holds what is current, and the past stays
  findable and ages by decay.
- **Not chosen**: removing it (the first proposal: forgotten by agents);
  marking it ended where it stands (pages fill with old lines).
- **Where the note is**: the store's own path for a day's note, so
  specs/122's year and month folders, or any later layout, need nothing
  from this spec.

## R3. Time decay

- **Decision**: exponential decay by half-life per label, applied to the
  final score (fused, or reranked where a reranker serves), with a
  floor, before the cut to the limit.
- **Why**: a half-life is the usual form for recency in retrieval
  (Elasticsearch's decay functions; the recency score of generative-agent
  memory); a half-life per label fits that memory, run records, logs
  and files age at different paces, and that a brief, a state and a
  skill are each the one current version, so they shouldn't age at all.
  The floor keeps an old entry that alone matches findable;
  `bench-old-alone` and main's scale cases watch it.
- **Where**: after relevance, so decay breaks near ties and never lifts
  an unrelated new result past a relevant old one by much: with a floor
  of 0.3, a very old result needs over three times a new one's score to
  stay ahead of it.
- **Alternative**: decay in the candidate query; rejected, as an old
  result could be cut before reranking sees it.
- **Cost**: one multiplication per candidate (30 by default).

## R4. Dreaming's shape on main

- **Decision**: runs the memory feature declares (`Runs`, ADR 0108): a
  dream is a background run of the agent the person uses. `Sittings` gains
  `list_all`, so every change the source allows is listed; `Tools::Only`
  offers exactly the named tools.
- **Why**: ADR 0108 makes a run's kind the feature that started it, so a
  dream needs no new kind in the core, only two options on what a
  feature declares. Lists (ADR 0098) already give "made only on the
  person's tick" and "skipped if it changed".
- **Rule kept**: "Only the note and its state" (owner, 2026-12-24): a
  dream writes nothing; the gateway's section in the day's note records
  that it ran and that a card is waiting.

## R9. Where a dream's records live

- **Decision**: a file a night in the person's folder,
  `memory/dreams/<year>/<month>/<date>.md`, written by sesh; the skip
  list and what the dream last saw are read back from those files.
- **Why**: specs/119 moved memory out of the database; the owner asked
  whether a dream stores its suggestions in the folder and chose "Move
  to a file" (2026-12-25). A file can be read, edited and kept in the
  folder's history; reading 90 small files a night is cheap.
- **Alternative**: owner-scoped tables (`dream_seen`, `dream_declined`),
  the first draft; rejected by the owner. One growing file; rejected, as
  a file a night matches daily notes and keeps each commit small.

## R10. Significant dates

- **Decision**: a dream looks for birthdays, anniversaries and other
  yearly dates in the next 30 days wherever it reads; contacts through a
  new `google_contacts.dates` read; a dream is due at least weekly.
- **Why**: the owner asked for it wherever the date is found, then for
  significant dates in general (2026-12-25). Google keeps contacts'
  birthdays and anniversaries in the People API (birthdays, events), and
  Google Calendar shows them on a birthdays calendar. Finding a date in
  a page or a chat takes a model, so the cheap due check can't see one;
  a weekly floor gives at least three weeks' notice for a 30-day window.
- **Alternatives**: parse dates from pages in `due` (fragile, wording
  varies); reading every contact through `find` and `get` (one call per
  contact, and it hands the dream notes and addresses it doesn't need).

## R11. How the person steers dreams

- **Decision**: a plain file of the person's (`memory/dreaming.md`)
  given to every dream, and four switches on the memory card, one per
  kind of suggestion.
- **Why**: the owner asked that people can influence the types of
  suggestions (2026-12-25). A file fits specs/119: the person reads and
  edits it, and their agent can change it in chat on their yes, as a
  schedule's brief is the person's words to its run. A small model may
  not follow a sentence, so the kinds are also switches sesh enforces.
- **Alternatives**: switches only (can't say "more about the garden");
  learning from what was declined (hidden and hard to correct; the skip
  list already holds back repeats); a "fewer like this" button per row
  (a later step if the file proves too coarse).

## R12. Updating memory

- **Decision**: a dream suggests new and updated entries for any page
  and the long-term file; a restated entry replaces the old one when
  made; the card shows the lines that differ.
- **Why**: the owner asked that dreams look for chances to update
  memory and people's pages, any subject (2026-12-25). The chat agent
  saves as it goes but misses things; the dream reads two weeks of notes
  and chats at once and can see what never reached a page.
- **Alternatives**: letting a dream remove or merge entries (tidying;
  left out, hard to show safely on one card); new entries only (misses
  changed facts, which go stale and mislead).

## R13. Pages without asking

- **Decision**: a dream writes page entries itself, stamped `a dream`,
  listed in the night's dream file; the long-term file, jobs and
  schedules stay on the card.
- **Why**: the owner chose "Update without asking" (2026-12-26), told
  it changes his choice of 2026-12-24 that a background run writes only
  the day's note. The chat agent saves to pages unasked already; the
  dream file and the folder's history make each entry visible and easy
  to undo, and an entry the person removes isn't written again.
- **Alternative**: every page entry on the card (the thread's lean,
  for keeping specs/119 FR-018 whole); not chosen.

## R14. What a forget leaves for a dream

- **Decision**: a forgotten mark per forget for 90 days, fingerprint and
  meaning vector, no words; a dream's matching save is refused.
- **Why**: main 3295bd6's `memory.forget` removes an entry from its file
  and memory's search only; specs/122 keeps the chat it was said in, and
  a dream reads those chats and writes pages unasked, so it could undo
  the forget (specs/119 FR-017, SC-004). The dream's own rows were
  already held back (FR-028); this covers every forget.
- **Alternatives**: exact fingerprint only (a reworded fact gets
  through); keeping forgotten words to compare (breaks specs/119
  SC-004); keeping dreams out of chats (loses most of what a dream
  adds); removing the words from kept chats (right, but a change to
  specs/122's copies and search, so a spec of its own).

## R5. What a dream reads

- **Decision**: memory (long-term file, pages, the last 14 days' notes,
  which hold the agent's entries and the gateway's run sections), the
  chats of the last 14 days (specs/122), schedules with state and logs,
  skills, jobs, and the calendar if granted.
- **Why**: the day's notes are sesh's ledger, and repeated requests show
  there; the chats hold what the person said that no agent saved, which
  is most of what a dream can add (the owner, 2026-12-24: "effectively
  sesh will need access to chat history for this to be effective").
  specs/122 left writing memory from past chats to this spec; a dream
  only suggests, so nothing from a chat becomes memory without a tick. The
  calendar is what "coming up" mostly means. Mail is the next most
  useful and the largest surface for a planted instruction: left out
  (choice 5).

## R6. Which agent dreams

- **Decision** (owner, 2026-12-25: "The agent that dreams should be the
  same agent the person uses"): the agent that ran the person's latest
  chat, if it keeps their memory. Dreaming is part of memory, so there
  is no separate grant and nothing to refuse.
- **Why**: the person knows that agent; its suggestions come in the same
  voice and with the same tools as the chats they have.
- **Not chosen**: a separate `dream` grant to one agent (the first
  default).

## R7. When a dream is due, and when its card rings

- **Decision**: at the start of quiet hours (02:00 local if none), when
  something changed or something dated is near; the card is a held ask
  that rings once when quiet hours end.
- **Why**: a quiet day has nothing new to see, and local inference costs
  power and heat. Today the first ask in quiet hours rings through them
  so it doesn't expire unanswered (`notify`); a dream's card has a week,
  so it waits.

## R8. Measuring

- **Decision**: main's benchmark (specs/108 on main), with new cases and
  measures, set side by side, no bars (owner, 2026-12-22).
- **Why**: specs/119's comparison with main stays readable: dreaming
  runs only in its own case; until days and decay show in the recall,
  characters-before-a-turn and search-time measures already there.
