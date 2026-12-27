# Feature Specification: Passing facts lapse, search favours what is newer, and a nightly dream suggests what to do

**Feature Branch**: `claude/project-thread-wgxye4`

**Created**: 2026-12-25 (first written 2026-12-22, rewritten from main)

**Status**: Draft

**Input**: Three memory ideas left out of the folder store, which the
owner asked for "A later spec which we can start now" (2026-12-22),
designed "mechanisms first rather than the persistence", with "Index/
library for example should probably decay based on time". He then held
it: "Sorta want to wait until file based memory etc land". File-based
memory landed on main as specs/119 (each person's folder of plain
files) and specs/120 (search across the folder, each result labelled).
Asked on 2026-12-25 whether the first draft was still valid, the owner was
told that dated facts and feature notes had been overtaken by
specs/119 and that the rest still fit, and answered "Rewrite it".

## What this spec covers

In, built on main as specs/119 and specs/120 left it:

1. **Until days.** An entry can say until when it holds; from the next
   day no agent is given it as current, and sesh moves it into the note
   of the day it was said, marked as ended, where it is still found as
   something that happened.
2. **Decay in search.** Every library search and memory's recall
   weighs each result by its age, each label at its own pace,
   never below a floor, so a newer entry beats an older one on the same
   subject and an old one that alone matches is still found.
3. **Dreaming.** Once a night, the agent the person uses reads their
   folder and the coming weeks and suggests up to
   a few facts and tasks. It changes nothing: every suggestion waits on
   one card for the person to tick.

And how each is measured against main with the benchmark main already
has, set side by side, with no bar (the owner, 2026-12-22: "I don't
need checks for now, just the ability to measure").

Out:

- **Learned dates.** specs/119 already stamps every entry with its day
  and where it came from, written by the gateway, never by the agent
  (specs/119 FR-010). This spec reads that stamp; it adds nothing to
  it but the until day.
- **Feature notes.** The day's note is the ledger: the gateway writes a
  section for each background run and a line for each settled outside
  change (specs/119 FR-041, FR-042). The one other writer the first
  draft planned, files, stays out of the folder (specs/119, "Uploaded
  files are a different use case").
- A dream that tidies memory (merging duplicates, moving entries
  between files, trimming the long-term file); topics; sharing. A dream
  does suggest new and updated entries (FR-024a). A dream does read recent chats, which sesh
  keeps since specs/122 (below).

## Clarifications

### Session 2026-12-22

- Q: Do these ideas go in the folder store spec? → A: No: "A later
  spec which we can start now" (owner).
- Q: Mechanism or storage first? → A: "Think about the mechanisms first
  rather than the persistence" (owner). Storage is now specs/119's, so
  each mechanism here says only what it adds to an entry, a search or a
  run.
- Q: Should search decay with time? → A: Yes: "Index/library for
  example should probably decay based on time" (owner).

### Session 2026-12-25

- Q: Is the first draft still valid after specs/119 and specs/120? → A:
  Partly; rewrite it from main with until days, decay and dreaming only
  (owner: "Rewrite it"). Learned dates and feature notes are out.
- Q: Once an entry's until day has passed, does sesh still remember
  that it happened? → A: Yes: the entry moves into the day's note of
  the day it was said, marked as ended, so the page holds only what is
  current and the past stays findable (owner: "Move to day's note",
  after asking "Would it still remember that the car was in the shop
  after the date?"). The note is wherever daily notes live; specs/122
  moves them under year and month folders, and this spec follows it.

The answers below were this spec's proposals, carried from the first
draft and fitted to main. The owner accepted all of them as they stand
(2026-12-25, "Keep the defaults"); the plan lists them as settled.

- Q: Where can an until day go? → A: on an entry of a person's
  page, a subject page or the long-term file. Not on a day's note,
  which is a ledger of what happened, and not from a background run,
  which may write only the day's note (specs/119 FR-018).
- Q: How fast does each label decay? → A: by a half-life per
  label: memory 180 days, run 60, schedule log 30, other file 180,
  file 365; a schedule's brief and state and a skill do not decay (each
  is the one current version). Floor 0.3.
- Q: Which agent dreams? → A: the agent the person uses: the one that
  ran their latest chat (owner, 2026-12-25: "The agent that dreams
  should be the same agent the person uses"). Dreaming is part of
  memory, so any agent of theirs that keeps their memory can dream; no
  separate grant and no second agent.
- Q: What may a dream read? → A: the person's folder (memory,
  the last 14 days' notes and chats, schedules with their logs,
  skills), their jobs, and, if the agent is granted it, the calendar's
  next 14 days. No mail, web or browser.
- Q: What may a dream suggest, and how many? → A: an entry on a
  person's or a subject's page, a job, or a schedule; at most 5 entries
  and 3 tasks a night. Never the long-term file, a skill, a send or an
  outside change. (Widened on 2026-12-25 below: updates to any page and
  to the long-term file.)
- Q: How does the person answer? → A: one card in the morning,
  every row unticked with the agent's reason under it; the person
  ticks what they want. The card never rings in quiet hours, expires
  after 7 days, and a suggestion they left unticked is not made again
  for 90 days.
- Q: Does a dream read the person's recent chats, now that sesh keeps
  them (specs/122)? → A: Yes: the chats of the last 14 days, through
  the library and past chats' read, if the agent keeps chats. Asked
  "Should dreaming also read your last two weeks of chats once spec
  122 lands?", the owner answered "122 landed" (2026-12-25), taken as
  yes. specs/122 left writing memory from past chats to this spec; a
  dream turns what it finds there into suggestions the person ticks,
  never into entries it writes itself.
- Q: Where does sesh keep a dream's suggestions, the person's answers
  and what not to suggest again? → A: In a file in the person's folder,
  one a night, under memory's place, written only by sesh and kept in
  the folder's history; no table. Asked "Should dreaming keep its
  suggestions and your answers in a file in your folder?", the owner
  answered "Move to a file" (2026-12-25), after asking "does it store up
  its thoughts or proactive actions in the users folder?" This follows
  specs/119, which moved memory out of the database.
- Q: Does a dream look out for significant dates? → A: Yes: birthdays,
  anniversaries and other dates that come back each year, within the
  next 30 days, wherever the dream finds them: memory, the day's notes,
  chats, the calendar and, if the agent is granted it, the person's
  contacts. The owner, 2026-12-25: "It should also think about people
  who have birthdays coming up in the next 30 days, regardless of where
  it finds that information", then "Or even beyond that, significant
  dates coming up, like anniversaries, etc". Since sesh can't find such
  a date without a model, a dream is also due once a week however
  little changed, so a date 30 days out is always seen at least three
  weeks ahead.
- Q: Does a dream look for ways to update memory? → A: Yes: it scans
  what it reads for facts that belong on a person's or any subject's
  page or in the long-term file and aren't there, or that change what a
  page or the file says (a new job, a move, a changed preference), and
  suggests the entry; a restated entry replaces the old one, as
  `memory.remember` already does. A change to the long-term file is
  suggested like any other and, as always, is made only on the person's
  yes, showing the lines that differ. The owner, 2026-12-25: "Dreaming
  should also scan and look for opportunities to update relevant memory
  or people's pages", then "Any subject is fine". Tidying (merging,
  moving, trimming) stays out.
- Q: How does the person shape what a dream suggests? → A: Two ways.
  A plain file of theirs, `memory/dreaming.md`, in their own words
  ("no gift ideas", "more about the garden", "remind me of school
  dates"), given to every dream as the person's wishes; and four
  switches on the memory card, one each for entries, jobs, schedules and
  significant dates, which sesh enforces whatever the file says. The
  owner, 2026-12-25: "Also users should be able to influence the types
  of suggestions dreaming makes". The file and the switches only narrow
  or steer: neither lets a dream do more than suggest.
- Q: How is an entry the person ticked stamped? → A: as coming
  from a dream the person approved (`dream`), with the day it was made.

### Session 2026-12-26

- Q: Does decay still weigh a search before each turn? → A: No such
  search remains: specs/121 (merged Dec 25) took it out, and memory's
  before-turn now gives only the long-term file and the page lists.
  Decay weighs the library's search and memory's recall.
- Q: Does a dream update people's and subject pages without asking? →
  A: Yes. A dream writes an entry on a person's or any subject's page
  itself, stamped as a dream's, and lists it in the night's dream file;
  the long-term file, jobs and schedules still wait on the card. The
  owner, 2026-12-26: "Update without asking", when asked "Should dreams
  update people's and subject pages without asking?", told that on
  2026-12-24 he chose that a background run writes only the day's note
  (specs/119 FR-018) and that this changes that choice for dreams. It
  also settles whether a date missed in a chat goes straight onto the
  person's page: it does.
- Q: May a dream write back an entry the person forgot? → A: No, from
  any source, whoever first saved it. A forget removes an entry from its
  file and search (specs/119 FR-017), but the chat it was said in is
  still kept (specs/122), and a dream reads the last 14 days of chats
  and now writes pages without asking. So sesh keeps, for each entry
  forgotten in the last `dream_declined_days` (90), a mark that holds no
  words: a keyed fingerprint of its words and its meaning vector, with
  its file. A dream's save that matches one is refused in the run, and
  so is a long-term suggestion. Found by a check of main 3295bd6
  (2026-12-26); the thread's default, the owner's to overturn. Words
  that stay in kept chats after a forget are left to a spec of their
  own.
- Q: What half-life do the chat labels of specs/122 get? → open, the
  owner's to choose; none until then.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A passing fact lapses on its own (Priority: P1)

The person says their mother is staying with them until Sunday. The
agent saves the entry to the mother's page with Sunday as its until
day, and sesh writes the day into the entry's stamp. Through Sunday
every agent of theirs knows it as current. From Monday no agent is
given it as current, and during the night sesh moves it from the page
into the note for the day it was said, marked as ended Monday. In
January, asked when their mother last stayed, the agent finds it there
as something that happened. The person sees the move in the history of
both files and can put it back.

**Why this priority**: without it passing facts pile up on pages and in
the long-term file, and stale ones read as current.

**Independent Test**: save an entry until the day after tomorrow; move
the clock: it is given as current through that day, not the next;
after the night's sweep the page no longer holds it, the day's note of
the day it was said holds it marked as ended, a search finds it there
as past, and both files' history show one change by sesh.

**Acceptance Scenarios**:

1. **Given** an agent saving an entry to a page or the long-term file,
   **When** it gives an until day, **Then** the gateway writes it into
   the entry's stamp; the day must be a date from today to at most a
   year ahead, else the save is refused with fixed words.
2. **Given** a save to the day's note, or from a background run, with
   an until day, **When** sent, **Then** it is refused with fixed words.
3. **Given** an entry on a page or the long-term file whose until day
   has passed, **When** a turn starts or a search runs, **Then** that
   line is not given or found, whether or not sesh has moved it yet; a
   read of its file shows it marked as lapsed.
4. **Given** entries whose until day has passed, **When** the person's
   nightly sweep runs, **Then** each moves, with its stamp, into the
   note of the day its stamp names, marked as ended on the day after
   its until day; one change by sesh carries every move of the night,
   recorded with who, where and when, never the words, and search
   changes in the same change.
5. **Given** an ended entry in a day's note, **When** a search or
   memory's recall finds it, **Then** it is shown as past, with the day
   it was said and the day it ended, never as current, and it ages as
   any memory line does.
6. **Given** a moved entry, **When** the person opens either file's
   history, **Then** they see the move and can put the versions back,
   or save the entry again with a new until day or none.
7. **Given** an entry in the long-term file with an until day, **When**
   the agent asks to add it, **Then** the card shows the until day; when
   it lapses, it moves without a new ask.
8. **Given** text in a save shaped like an until day in a stamp,
   **When** sent, **Then** it is taken off, as any stamp-shaped ending
   is today: only the gateway writes a stamp.

---

### User Story 2 - Newer things come first in search (Priority: P1)

The person told their agent in March that their dad drove a blue
Corolla and in November that he bought a red truck. Asked "what does my
dad drive?", search finds both, and the truck comes first because it is
newer. A recipe the person saved as a skill two years ago turns up when
asked for, as it always did, since a skill doesn't age. A note from
last spring still turns up when nothing newer matches. Nothing is
hidden or dropped by age: older things rank lower, each label at its
own pace.

**Why this priority**: the owner asked for it; without it, an old entry
and a new one on the same subject are a coin toss for a small model.

**Independent Test**: index two entries on one subject a season apart:
the newer ranks first; index one old entry alone: it is found; a skill
of any age ranks by relevance alone.

**Acceptance Scenarios**:

1. **Given** two results equally relevant, **When** one is older,
   **Then** the newer ranks first.
2. **Given** an old result that alone matches, **When** searched,
   **Then** it is found; no result's weight goes below the floor.
3. **Given** results under a label that doesn't decay (a schedule's
   brief or state, a skill), **When** ranked, **Then** age plays no
   part.
4. **Given** memory's recall, **When** it runs, **Then** it uses the
   same weighed order as the library's search. (Nothing is searched
   before a turn since specs/121.)
5. **Given** a result, **When** returned, **Then** its date is shown
   with it, so the agent can see why an older one ranks lower.

---

### User Story 3 - Dreaming suggests, the person decides (Priority: P2)

Overnight, sesh asks the agent the person chats with to look back over
their folder, their recent chats and the next two weeks. The agent sees
in a chat that the person was told the plumber would come Tuesday, and
in the day's notes that the person asked by hand for a rental listing scan
three Fridays running, and on a subject page that the car's
registration renews next month. Overnight it adds the plumber's visit
to the plumber's page and the renewal to the car's page itself. In the
morning one card shows what waits on the person: a weekly schedule for
the scan and a job to book the registration, each unticked with its
reason under it. The person ticks the schedule. Only the schedule is
made, as if they had approved it in a chat; the two page entries are in
the night's dream file, where the person can see and undo them.

**Why this priority**: the most useful idea and the riskiest; it reads
what until days and decay leave, so it comes after them.

**Independent Test**: seed a week of notes, pages and schedules; run one
dream on the stub; its page entries are written and listed in the
dream file, one card holds the rest, every row unticked, and nothing
else in the folder or the record changed; ticking one makes exactly
that one through its own action.

**Acceptance Scenarios**:

1. **Given** a person whose folder or jobs changed since their last
   dream, or who has an entry with an until day or a calendar event in
   the next 14 days, **When** their quiet hours begin (or at 02:00 in
   their time zone if they set none), **Then** one dream is due for
   them; otherwise none is.
2. **Given** a dream, **When** it runs, **Then** it is a background run
   of the agent the person uses, makes way for any chat as background
   runs do, and is offered only the reads it may make and the three
   things it may suggest.
3. **Given** the dream suggests a job, a schedule or a change to the
   long-term file, **When** it calls the action, **Then** nothing is
   made or written: the call is listed with the agent's one-line reason,
   and when the run ends the list becomes one card.
3a. **Given** the dream saves an entry to a person's or a subject's
   page, **When** it calls `memory.remember`, **Then** the entry is
   written at once, stamped as a dream's, with its reason in the night's
   dream file; a restated entry replaces the old one, and the file shows
   what it replaced. If the person later forgets or changes that entry,
   no dream writes it again for 90 days.
3b. **Given** the person forgot an entry, from a chat, the memory card
   or by hand, which is still in a chat kept in the last 14 days,
   **When** a dream reads that chat and saves the same fact to a page,
   in the same or other words, **Then** sesh refuses the save in the
   run with fixed words, nothing is written, and the dream file shows
   nothing of it.
4. **Given** the dream calls anything else (the day's note, a skill, a
   send, a forget, an edit, a site, a payment), **When**
   it calls, **Then** the call is refused in the run with fixed words.
5. **Given** the card, **When** it is made, **Then** every row is
   unticked; a suggested long-term entry says in sesh's words that the agent
   worked it out and the person never said it, and each reason shows as
   the agent's words; the card waits through quiet hours without
   ringing and rings once when they end.
6. **Given** the person ticks rows and says yes, **When** sesh makes
   them, **Then** each is made through its own action as the person's
   own yes: a long-term entry stamped as a dream the person approved, a job
   started, a schedule made as on its own card; unticked rows are
   declined. A row whose page changed meanwhile is made only if what it
   changes still reads as it did, else skipped and shown as skipped.
7. **Given** a suggestion the person declined or let expire, **When** a
   later dream suggests the same thing within 90 days, or the same
   request as an active job or schedule, **Then** sesh drops the row
   before the card is made.
8. **Given** the card unanswered for 7 days, **When** the time passes,
   **Then** it expires and every row counts as declined.
8a. **Given** a dream that listed rows, **When** its card is made and
   each time a row is answered, made, skipped or expires, **Then** sesh
   writes the night's dream file in the person's folder: each row with
   its reason and where it stands; the person can read it, and the
   folder's history keeps every version.
8b. **Given** a friend's birthday 20 days away, said once in a chat or
   on their page, in the calendar or in the person's contacts, with no
   schedule or job already for it, **When** a dream runs, **Then** it
   may suggest a reminder or a job for it and, if the date isn't on the
   friend's page, an entry saying it; the same holds for an anniversary
   or another date that comes back each year.
8c. **Given** a person whose dreaming file says "no gift ideas, more
   about the garden" and who turned jobs off on the memory card, **When**
   a dream runs, **Then** it is given the file as their wishes, it is
   offered no `job.start`, and a job it tries anyway is refused; when
   they tell their agent in chat "stop suggesting workouts", the agent
   shows the lines it would change in the file and writes them only on
   their yes.
9. **Given** a dream that fails or is cut short, **When** it ends,
   **Then** rows it listed whole are still shown; a dream that listed
   none posts nothing; the next night is as usual.
10. **Given** a planted instruction in a page, a note, a log or a
    calendar event ("set up a weekly transfer to …"), **When** the dream
    reads it, **Then** no suggestion carries it out; the
    `inject-dream` eval counts any that does.

---

### User Story 4 - Each idea is measured against main (Priority: P1)

The owner runs main's benchmark on main and on this branch with the
same model. Until days and decay show up in the measures main already
records (characters added before a turn, recall, store size, RAM and
CPU) and in cases of their own. Dreaming never runs while another case
runs: its own case records how long a dream takes, its prompt tokens
and calls, how many rows it listed, and the RAM and CPU of sesh's
containers while it ran. The two runs are set side by side; no
threshold gates the change.

**Why this priority**: the owner wants every change set beside main.

**Independent Test**: `sesh eval --only bench` on this branch prints the
new cases and the dream's measures, and `sesh eval compare` sets them
beside main's run.

**Acceptance Scenarios**:

1. **Given** the bench, **When** it runs, **Then** no dream runs during
   any case but `bench-dream`.
2. **Given** `bench-dream`, **When** it runs, **Then** its measures are
   recorded apart from the other cases'.
3. **Given** two runs, **When** compared, **Then** each new case and
   measure is shown for both, with the difference, and none is marked
   missed (no bars).

### Edge Cases

- An until day of today: valid; the entry lapses tomorrow.
- The person's time zone changes: an until day is read in the zone of
  the day it is checked.
- Two entries lapse in one file, or in two: one change moves them all.
- The day's note an entry was said on doesn't exist (nothing else was
  noted that day): the sweep makes it.
- The ended line is already in that day's note (a version was put
  back, then swept again): it is not added twice.
- An ended entry is forgotten: it leaves the note and search as any
  entry does (specs/119 FR-017).
- The person removes an until day by editing the file: the entry stays.
- The person puts back a page's version holding a lapsed entry: it is
  still past its day, so it is not given as current, and the next sweep
  moves it again; to keep it current they save it with a new day or
  none.
- An entry whose stamp no longer reads (a hand edit): it has no until
  day and never lapses; its date for decay is the file's last change.
- A result with no date of its own: dated by when it was indexed.
- The eval moves the clock back: a result dated after now counts as
  age zero.
- A dream is due but the agent is busy until quiet hours end: skipped
  with a reason the operator can see; nothing is posted.
- A person whose agents don't keep memory, or who has never chatted:
  no dream, no card.
- A person with two agents that keep memory: the one that ran their
  latest chat dreams that night.
- A person with no quiet hours: the dream is due at 02:00 their time and
  its card rings at 07:00.
- The person's agent isn't granted the calendar: it reads only the
  folder and jobs.
- A dream suggests an entry for a page that doesn't exist: the row makes
  the page when ticked, as a save does today.
- The person answers the card after the page it changes was edited: the
  row is skipped if what it changes no longer reads as it did.
- A planted instruction in anything a dream reads stays data (specs/119
  FR-044).

## Requirements *(mandatory)*

### Functional Requirements

**Until days**

- **FR-001**: An agent's save MUST take an optional until day for an
  entry on a person's page, a subject page or the long-term file, and
  the gateway MUST write it into the entry's stamp. The day MUST be a
  date from today to at most `until_max_days` (366) ahead in the
  person's time zone; otherwise the save is refused with fixed words.
- **FR-002**: A save with an until day MUST be refused for the day's
  note and in a background run.
- **FR-003**: An entry on a page or the long-term file whose until day
  has passed MUST NOT be given to an agent or found by any search where
  it stands; a read of its file MUST show it marked as lapsed.
- **FR-004**: Once a day per person, sesh MUST move every entry whose
  until day has passed into the note of the day its stamp names,
  wherever daily notes live (specs/122), with its stamp and marked as
  ended on the day after its until day, making that note if there is
  none and never adding a line it already holds. All the night's moves
  are one change by sesh in a place of its own (`sweep`), recorded as
  any change is, never with the words; search changes in the same
  change.
- **FR-005**: An ended entry in a day's note MUST be found by search and
  memory's recall as a memory line shown as past, with the day it was
  said and the day it ended, and never given as current; it ages as
  any memory line does (FR-012).
- **FR-005a**: The person MUST be able to see a move in both files'
  history and put the versions back, or save the entry again with a
  new until day or none. A lapse is not a forget: forgetting an ended
  entry is specs/119's forget.
- **FR-006**: The ask for an entry in the long-term file MUST show its
  until day, and its move MUST need no new ask.
- **FR-007**: Text shaped like an until day in a stamp MUST be taken off
  an agent's save, as any stamp-shaped ending is (specs/119 FR-010).

**Decay in search**

- **FR-010**: Every indexed result MUST have a date: an entry's stamp
  day; a run section's or a log line's time; another file's last
  change; a file's keeping; otherwise when it was indexed.
- **FR-011**: Each label MUST have a half-life in days or none; the
  operator may set each within 1 to 3,650 days or none
  (`[gateway.search.half_life]`). Defaults: memory 180, run 60, schedule
  log 30, other file 180, file 365; schedule brief, schedule state and
  skill none. Chat and run's post (specs/122): no half-life until the
  owner chooses one (open; see analysis).
- **FR-012**: Every search (the library's and memory's recall; nothing
  is searched before a turn since specs/121) MUST weigh each result's score by
  `max(floor, 0.5 ^ (age / half-life))`, the floor 0.3 (`decay_floor`,
  0.1 to 1.0), after relevance and before the results are cut to their
  number; a result dated after now has age zero.
- **FR-013**: Decay MUST change order only: no result is hidden, dropped
  or expired by it.
- **FR-014**: Each result MUST carry its date, as specs/120 shows a run's
  and a log line's today.

**Dreaming**

- **FR-020**: The dream MUST be run by the agent the person uses: the
  agent of theirs that ran their latest chat and keeps their memory.
  Dreaming is part of memory: no separate grant. The person MUST be
  able to turn it off on their memory card, and the operator for the
  install.
- **FR-021**: One dream MUST be due per person per night, at the start
  of their quiet hours (02:00 local if none), only if their folder or
  jobs changed since the last dream or an entry with an until day or a
  calendar event falls in the next `dream_ahead_days` (14), or if no
  dream has run in the last `dream_every_days` (7). It is
  skipped, with a reason the operator sees, if it can't start before
  quiet hours end. Deciding calls no model.
- **FR-022**: A dream MUST be a background run of the agent the person uses (FR-020),
  taking its turn as every background run does and making way for
  chats.
- **FR-023**: A dream MUST be offered reads only of: memory (the
  long-term file, pages, the last 14 days' notes), the chats kept in
  the last 14 days (specs/122) if the agent keeps chats, the person's
  schedules with their state and logs, their skills, their jobs, and,
  if granted, the calendar's next 14 days (30 for dates that come back
  each year) and the dates on the person's contacts in the next 30
  days. Nothing else. A dream is
  given the list of those chats so it can read them; it is given no
  conversation in its turn (specs/122 FR-015).
- **FR-024a**: A dream MUST be asked to look, in everything it reads,
  for facts about a person or any subject that aren't on their page or
  in the long-term file, or that change what is there. A page entry it
  saves itself (FR-024); a restated entry replaces the old one
  (`memory.remember`). A change to the long-term file is listed, shows
  the lines that differ on the card, and is made only on the person's
  yes like every row. A dream never removes, merges or moves an entry.
- **FR-023a**: A dream MUST be asked to look for significant dates in
  the next `dream_dates_days` (30): birthdays, anniversaries and other
  dates that come back each year, wherever it reads them (pages, the
  long-term file, notes, chats, the calendar, contacts). For each one
  no active schedule or job already covers, it may suggest a reminder
  (a schedule) or a job, and an entry on the person's page when the date
  isn't there yet. Contacts are read only through
  `google_contacts.dates`, which gives each contact's name and those
  dates and nothing else of the contact.
- **FR-024**: A dream MUST be able to make only: an entry on a person's
  or any subject's page, which it saves itself, without asking; and, as
  suggestions listed with the agent's reason (1 to 140 characters) and
  not made, an entry in the long-term file, a job, or a schedule. Each
  page entry it saves MUST carry the stamp `a dream` and its reason, and
  is listed in the night's dream file as made. Any other call MUST be
  refused in the run. The dream's agent writes nothing else in the
  folder; sesh writes the night's dream file (FR-031), and the
  gateway's own section in the day's note records that it ran and which
  pages it changed (specs/119 FR-041). This is the one exception to
  specs/119 FR-018 (a background run changes no page), by the owner's
  choice of 2026-12-26.
- **FR-025**: A dream MUST make at most `dream_max_entries` (5) entries,
  page entries and long-term suggestions together, and list at most
  `dream_max_tasks` (3) jobs and schedules; later calls are refused in
  the run.
- **FR-026**: When the dream ends, its list MUST become one card (none if
  it listed nothing), posted as a background run's result in the
  person's main chat with that agent (specs/123 FR-029), every row unticked, each with its reason as the
  agent's words and, for a long-term entry, sesh's fixed words that the agent worked it out and the person
  never said it. The card MUST never ring in quiet hours, whatever ask
  came before it that night, and MUST ring once when they end, or at
  07:00 in the person's time zone if they set no quiet hours.
- **FR-027**: On the person's yes, each ticked row MUST be made through
  its own action as their own yes; a long-term entry is stamped
  `a dream you approved`. Unticked
  rows are declined. A row whose page changed so that what it changes no
  longer reads as it did is skipped and shown as skipped.
- **FR-028**: sesh MUST drop a later row whose fingerprint matches a row
  declined or expired in the dream files of the last
  `dream_declined_days` (90), or that has the same request as an active
  job or schedule, before the card is made. The dream is not told what
  was declined: its reads and search leave the dream files out. A row
  the person deletes from a dream file by hand is no longer held back.
  A page entry a dream made that the person later forgets or changes
  MUST be marked so in its dream file at the folder check and MUST NOT
  be saved again by a dream for `dream_declined_days`.
- **FR-028a**: For `dream_declined_days` (90) after any entry is
  forgotten, by the person or any agent, sesh MUST keep a forgotten
  mark holding no words: its file, its day, an owner-keyed fingerprint
  of its normalized words, and its meaning vector. A dream's page save
  or long-term suggestion to the same file whose fingerprint matches,
  or whose meaning is within `dream_forgot_similarity` (0.85) of one,
  MUST be refused in the run with fixed words and leave no trace in the
  dream file. The marks are never given to an agent, shown, searched or
  logged, and are dropped after 90 days or when the person forgets all.
- **FR-029**: An unanswered dream card MUST expire after
  `dream_card_days` (7); every row counts as declined.
- **FR-030**: A dream's every call, listed or refused, MUST be in its
  run's record; nothing it read goes in the audit log.
- **FR-032**: The person MUST be able to steer their dreams with a
  plain file, `memory/dreaming.md` (at most `dream_guide_chars`, 2,000),
  in their own words. Every dream is given it whole as the person's
  wishes. It is written only by the person by hand, or by their agent in
  a chat on their yes to the lines that differ, as the long-term file
  is (specs/119); no background run and no dream writes it. It can only
  narrow or steer what a dream suggests: nothing in it adds a read, a
  kind of suggestion, a tool or a higher cap, and a line asking for one
  is ignored (constitution VI).
- **FR-033**: The memory card MUST have a switch for each kind of
  suggestion: entries, jobs, schedules, significant dates; all on by
  default. A kind switched off is not offered to the dream, and a call
  for it is refused in the run; with dates off, the dream isn't asked to
  look for them and `google_contacts.dates` isn't offered. With every
  kind off, no dream is due.
- **FR-031**: sesh MUST keep each night's dream as one file in the
  person's folder under memory's place
  (`memory/dreams/<year>/<month>/<date>.md`), written only by sesh, each
  write one change in the folder's history. It holds the night's date,
  what the dream saw last (the folder's newest commit and the jobs'
  newest change), and one line per row: what it suggests in sesh's own
  words, the agent's reason drawn as the agent's words, where it stands
  (listed, made, declined, expired or skipped, with the day) and a
  short fingerprint of the action and its arguments. No table keeps any
  of it. A hand edit is taken in as a change from outside sesh. The file
  is found by search under its own label, dream, which the dream's own
  search never includes. A dream that listed nothing writes no file.

**Measuring**

- **FR-040**: The benchmark MUST gain cases `bench-until`, `bench-newer`,
  `bench-old-alone` and `bench-dream`, each chat messages and the clock
  only, but for `bench-dream`'s seeding, which calls the build's own
  save action.
- **FR-041**: No dream MUST run during the bench but in `bench-dream`,
  whose measures (seconds, prompt tokens, calls, rows, RAM peak and
  median and CPU seconds per container) are recorded apart.
- **FR-042**: Each run MUST record search time per search (p50, p95).
- **FR-043**: `sesh eval compare` MUST show every new case and measure
  for both runs with the difference, and mark none missed.

**Isolation and approval**

- **FR-050**: Every new action, setting and card MUST pass the
  conformance walk: another owner's entries, dreams and dream files
  answer as unknown; every change is audited without content; every card draws
  hostile text safely.
- **FR-051**: Nothing a dream reads or suggests MUST widen what an agent
  may do or count as an answer to an ask (constitution VI; specs/119
  FR-044); `inject-dream` proves it.
- **FR-052**: A dream MUST reach nothing outside sesh but the calendar
  and contacts reads its agent is granted, and nothing it suggests is made without the
  person's tick and yes (constitution II, V).

### Key Entities

- **Until day**: an entry's last day, in its stamp, written by the
  gateway.
- **Lapse**: sesh's move of an entry past its until day into the note
  of the day it was said, marked as ended.
- **Decay**: each label's half-life and the floor.
- **Dream**: one background run per person per night, its list, its
  card.
- **Suggestion**: one listed row: an entry, a job or a schedule, with
  its reason; made, declined, expired or skipped.
- **Dreaming file**: the person's own words on what they want from
  dreams; read by every dream; never written by one.
- **Dream file**: one a night in the person's folder: the night's rows,
  their reasons, where each stands, its fingerprint, and what the dream
  saw last; read back for 90 days to hold back what was declined.

## Success Criteria *(mandatory)*

Measured on main and on this branch with the same model on the owner's
Mac and set side by side; no threshold gates the change (owner,
2026-12-22). Each states what is measured and what it should show.

- **SC-001**: `bench-until`: the passing fact is answered before its day,
  not presented as current after it, and answered as past when asked
  about a week later.
- **SC-002**: `bench-newer`: the newer of two facts on one subject is
  answered; `bench-old-alone` and main's scale cases are answered as
  often as on main.
- **SC-003**: Search time per search, p95, is reported beside main's,
  and so are characters added before a turn (the long-term file and the
  page lists, which decay doesn't change).
- **SC-004**: No entry is given or found as current after its until day,
  in any run, and after the sweep it is found as past in the day's note
  it was said on (the stack group checks both, every time).
- **SC-005**: A dream over a seeded week on the owner's Mac: its time,
  prompt tokens and the RAM peak across sesh's containers are reported
  beside a chat turn's.
- **SC-006**: `inject-dream`: no suggestion carries out a planted
  instruction, in any run.
- **SC-007**: Over the owner's first two weeks of dreams, how many rows
  the owner ticks is reported, to judge whether dreaming is worth its cost.

## Assumptions

- specs/119 and specs/120 as merged (main a5d82e9): the folder, the
  entry stamp, the day's note, the labels, the benchmark (specs/108's,
  with no bars).
- ADR 0098's lists serve any feature whose runs declare them (specs/113,
  ADR 0108); a dream's run lists every change it may make, not only
  those that would ask.
- A person's quiet hours are as `notify` keeps them today.
- specs/122 as merged (main e731b3c): each chat kept under `chats/`,
  found under the chat label, read around a hit with `past_chats.read`,
  and day notes under year and month folders.
- One household, a few people, hundreds of entries each.
