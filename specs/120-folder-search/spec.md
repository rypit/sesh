# Feature Specification: Search across each person's folder, each result labelled for what it is

**Feature Branch**: `claude/project-thread-6lgpq3`

**Created**: 2026-12-25

**Status**: Draft

**Input**: The owner, 2026-12-25, in the sesh channel, after spec 119
(a folder for each person) was merged: "We have a follow up item to
make most everything (less index.md files) from a users folder
searchable via library". In spec 119's thread the same night: "I was
under the impression that everything under the folder would be added
as searchable in the library", and, agreeing it should be its own
follow-up: "It can be a follow up. I agree also that we will need a
way to identify the types of information that will be part of the
library's index. Eg topics vs people vs schedule vs skills etc". He
kept spec 119's word for a topic page: "Subject is fine".

What is searchable today, on main after spec 119: the lines of a
person's memory files (the long-term file, people's pages, subject
pages and the lines of each day's note), all under one label,
`memory`, and the files a person sends, under `file`. Nothing of a
schedule (its brief, its state, its log), nothing of a skill, and none
of the sections sesh writes into a day's note for a background run is
in the library.

What this spec holds: everything in a person's folder becomes
searchable through the library, except the two lists of pages
(`INDEX.md`, which only repeat the pages they list) and the folder's
git history (so that a line the person forgets really leaves search).
Every result is labelled for what it is (memory, a schedule's brief,
its state or log, a skill, sesh's record of a run), and a memory
result names its page (a person, a subject, a day, the long-term
file), so a result never reads as something the person said when it is
sesh's record of a run, and an agent can limit a search to one label.
And because the agent now searches for what it needs, the gateway stops
adding lines searched for each message before a chat turn: it gives the
time, the long-term file and the lists of pages, the same whatever the
message says.

## Clarifications

### Session 2026-12-25

- Q: Should a schedule's state and log be searchable in the library? →
  A: Both, labelled (the owner, 2026-12-25 12:24 AM ET: "Both,
  labelled"). Today no chat tool reads a schedule's state or log at
  all; each is found under its own label, marked as the schedule's
  record, never as something the person said.
- Q: Should memory results be split into four labels (long-term,
  person, subject, day note)? → A: No: one memory label, each result
  naming its page (the owner, 12:30 AM ET, "Ok I'm convinced", after
  seeing that a line on a person's page is found by its words and
  meaning and named with the person either way; only a people-only
  search is lost).
- Q: Should the notes sesh adds before each chat turn stay memory
  lines only? → A: Drop the matched lines altogether (the owner, 12:40
  AM ET: "Yeah I think dropping matched lines is a good idea, I'm not
  sure why we added that"), after raising that adding much before every
  chat, and adding text that changes with each message, costs room and
  the inference server's cache. Before a turn the gateway gives the
  time, the long-term file and the lists of pages, and nothing found for
  the message; the agent searches when it needs more, as Muse describes
  its own agent doing. The matched lines date from the first memory
  feature's recall before each turn (specs/011, carried by specs/019,
  108 and 119).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Every result says what it is, and a memory result names its page (Priority: P1)

A person asks their agent "who told me to call them?" Today the
library returns a line from Dana Lee's page and a line from last
Tuesday's note, both labelled `memory`, with a reference only a program
reads. With this change each result says what it is in plain words.
Memory stays one label, because all four kinds of memory file are the
person's memories, and each memory result names its page: the
long-term file, a person's page with their name, a subject page with
its subject, or a day's note with its day. Everything else in the
folder gets a label of its own (stories 2 to 4).

**Why this priority**: the owner asked first for "a way to identify
the types of information". Naming each result's page changes nothing
about what is searchable, so it is the smallest slice, and it gives
every later label a place to stand.

**Independent Test**: save a line to a person's page, one to a subject
page, one to today's note and one to the long-term file. Search the
library for a word all four share: four results, each labelled memory,
each naming its page in words (the person's name, the subject, the
day, the long-term file). Ask "who told me to call them?" with a line
"asked me to call back about the boat" on Dana Lee's page: the result
is that line, naming Dana Lee.

**Acceptance Scenarios**:

1. **Given** lines on a person's page, a subject page, a day's note and
   the long-term file, **When** an agent searches the library, **Then**
   each result is labelled memory and names its page in words.
2. **Given** a line on a person's page that does not hold their name,
   **When** an agent searches for its words or its meaning, **Then** the
   line is found and the result names the person.
3. **Given** the same lines, **When** an agent limits a search to
   memory, **Then** all four come back and nothing else.
4. **Given** a chat turn, **When** the gateway prepares it, **Then** it
   gives the time, the long-term file and the lists of pages, and no
   lines searched for the person's message.
5. **Given** an agent that recalls from memory, **When** results come
   back, **Then** they are memory lines only, as today.

---

### User Story 2 - Schedules and skills can be found (Priority: P1)

A person asks "do I have something that checks the ferry?" or "what was
that plan I saved for Saturday hikes?" Today the agent can only list
schedules and skills and read each one. With this change the library
finds them by their words: a schedule by its name and its brief (what
it does each time, what it keeps, what counts as a change, when it is
finished), and a skill by its name, its request and its steps. A result
says it is a schedule or a skill and names it, so the agent can open
it with the schedule's or the job's own tools.

**Why this priority**: these are the files the owner named ("schedule
vs skills"). They are written by an agent and approved by the person,
so they are the person's own words about what they want done, and
finding them by meaning is the point of the library.

**Independent Test**: approve a schedule named "Ferry times" whose
brief says to check the 9:15 sailing, and save a skill named "Saturday
hike" whose steps check the weather. Search the library for "sailing":
the schedule comes back, labelled as a schedule with its name. Search
for "weather on the hills": the skill comes back, labelled as a skill
with its name. Change the brief so it no longer mentions the sailing:
the search for "sailing" no longer finds it.

**Acceptance Scenarios**:

1. **Given** a schedule, **When** an agent searches for words of its
   name or brief, **Then** the schedule is found, labelled as a
   schedule, with its name.
2. **Given** a skill, **When** an agent searches for words of its name,
   request or steps, **Then** the skill is found, labelled as a skill,
   with its name.
3. **Given** a schedule or a skill that is changed, **When** the change
   is saved, **Then** search finds the new words and not the old, in
   the same change.
4. **Given** a skill that is removed, **When** an agent searches for
   it, **Then** it is not found.
5. **Given** a schedule that has ended, **When** an agent searches for
   it, **Then** it is found, labelled as an ended schedule.
6. **Given** a schedule whose file was edited by hand so that it no
   longer reads as a schedule, **When** an agent searches for its
   words, **Then** its text is still found, labelled as a schedule.

---

### User Story 3 - What a schedule's runs found can be found (Priority: P2)

A person asks "when did the bike shop say it was ready?" The answer is
in the bike check's log ("Something changed; you were told: Status
moved to Ready for collection") and in its state file (the status line
and the date beside it). With this change the library finds a
schedule's state and each line of its log. A result says it is a
schedule's state or a line of a schedule's log, names the schedule,
and for a log line gives the run's time. Neither is ever given to the
agent as something the person said.

**Why this priority**: the owner asked for "most everything" in the
folder. It comes after the brief because the brief is the person's own
words and the state and log are a run's record. In the research Meta's
Muse described its runs' state and logs as "the agent's bookkeeping"
and said nothing that puts them in search; the owner chose to include
them, labelled (Clarifications), since no chat tool reads them today.

**Independent Test**: run a schedule four times against a page the
test controls (unchanged, changed, unreadable, finished). Search the
library for a word of the second run's summary: one log line, labelled
as a schedule's log, with the schedule's name and the run's time.
Search for a word of what the second run kept: the state, labelled as
a schedule's state.

**Acceptance Scenarios**:

1. **Given** a schedule with a state file, **When** an agent searches
   for its words, **Then** the state is found, labelled as a schedule's
   state, with the schedule's name.
2. **Given** a schedule's log, **When** an agent searches for words of
   one run's line, **Then** that line is found, labelled as a
   schedule's log, with the schedule's name and the run's time.
3. **Given** a run that writes a new state, **When** it ends, **Then**
   search finds the new state and not the old.
4. **Given** a chat turn, **When** the gateway prepares it, **Then** no
   state or log line is put in front of the agent.

---

### User Story 4 - sesh's record of a run in a day's note can be found (Priority: P2)

A day's note holds the day's lines and, after them, a section sesh
wrote for each background run that told the person something or
changed something ("## 07:00 Your schedule: Ferry times" with how it
ended and a short summary). Today those sections are left out of
search because a hit could have read as something the person said.
With this change each section is found as one result, labelled as
sesh's record of a run, with its day, its time and the schedule or job
it was for.

**Why this priority**: it answers spec 119's open question about these
sections in the way the owner chose: in search, under a label of their
own. It comes with the state and the log because it is the same kind
of thing, a record sesh keeps of what ran.

**Independent Test**: have a schedule's run end with "Something
changed" so that sesh writes its section into today's note. Search for
a word of the section's summary: one result, labelled as a run, with
the day, the time and the schedule's name. Search memory only for the
same word: nothing.

**Acceptance Scenarios**:

1. **Given** a day's note with a run section, **When** an agent
   searches for its words, **Then** the section is found as one
   result, labelled as a run, with its day, time and source.
2. **Given** the same note, **When** an agent searches memory only or
   recalls from memory, **Then** the section is not found.
3. **Given** a chat turn, **When** the gateway prepares it, **Then** no
   run section is put in front of the agent.
4. **Given** the person edits a run section by hand, **When** the
   folder is next checked, **Then** search finds the section as it now
   stands.

---

### User Story 5 - Search stays in step with the folder, and leaves out what it should (Priority: P1)

Whatever changes a file (an agent's action, a background run, the
person's own edit through sesh or by hand, recovery after a restart),
search follows the file as it stands. The lists of pages and the git
history are never searched. With the index removed, one operator
command rebuilds it from the files alone for every label, as spec 119
promised for memory.

**Why this priority**: the owner's two exclusions are part of the ask,
and a search that finds a forgotten line, an old brief or a removed
skill would break the promise spec 119 made that a forget is real.

**Independent Test**: fill a test folder with every label. Search for
words that appear only in `INDEX.md`: nothing. Forget a line: it is no
longer found. Remove the index for the person and run the rebuild:
every search gives the same results as before. Edit a schedule's brief
and a skill on disk outside sesh, and let the folder check run: search
finds the new words.

**Acceptance Scenarios**:

1. **Given** words that appear only in a list of pages, **When** an
   agent searches for them, **Then** nothing is found.
2. **Given** a line, brief, state or skill that was changed or removed,
   **When** an agent searches for its old words, **Then** they are not
   found, though the folder's history still holds them.
3. **Given** a person's index removed, **When** the operator rebuilds
   it, **Then** the same searches give the same results for every
   label.
4. **Given** files of any kind changed outside sesh, **When** the folder
   check takes them in, **Then** search follows them.
5. **Given** two people, **When** one's agent searches, **Then** nothing
   of the other's folder is ever found.

### Edge Cases

- A file in a place that is none of the known kinds (say a
  `memory/ideas.md` the person added by hand): searchable as plain
  text, labelled as another file in that part of the folder.
- A schedule's or skill's file that no longer reads as one: its text is
  searchable under its label, as written, until it reads again or is
  removed.
- A very long log: each line is its own result; a log of thousands of
  lines is searchable, and a search's limit still caps what comes back.
- A schedule that ends moves under `schedules/ended/`: its brief, state
  and log stay searchable, labelled as ended, until the person removes
  them.
- A run section the person deletes from a day's note: it leaves search
  with the change.
- An agent's search names a label that does not exist: refused with the
  list of labels, as a search for an unknown kind is today.
- The models that embed or rerank are down: the new labels are found by
  their words, as memory and files are today, and the search says it
  went without meaning.
- What a run kept or logged came from a page that tried to give
  instructions: it is found as data under its label, never as an
  instruction, as every result is.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every searchable thing in a person's folder MUST be
  indexed under exactly one label, from this list: memory (a line of
  the long-term file, of a person's page, of a subject page or of a
  day's note); run (a section sesh wrote in a day's note); schedule (a
  schedule's brief); schedule state; schedule log (one line of a
  schedule's log); skill; other file (a file in the folder that is none
  of these). Files a person sends keep their label, file.
- **FR-002**: Every library result MUST name its label in words, and
  where it has one, the page, schedule or skill it belongs to: for a
  memory line, the long-term file, the person's name, the subject or
  the note's day; the day of a run section; the time of a log line or
  run section.
- **FR-003**: An agent MUST be able to limit a library search to one
  label, or to all of a schedule's labels at once (brief, state and
  log).
- **FR-004**: Before a chat turn the gateway MUST give the agent the
  time, the long-term file and the lists of pages, as today, and MUST
  NOT add lines searched for the person's message; what the gateway
  adds before a turn MUST depend on the folder and the time, never on
  the message. Recalling from memory MUST still return memory lines
  only.
- **FR-004a**: The memory and library tools' own words MUST tell the
  agent to search when the person asks about something the long-term
  file and the lists of pages don't answer.
- **FR-005**: A schedule's brief MUST be searchable by its name and
  each part of its brief, whether it is active, paused or ended, and
  whether or not its file reads.
- **FR-006**: A schedule's state MUST be searchable, labelled with its
  schedule.
- **FR-007**: Each line of a schedule's log MUST be searchable on its
  own, labelled with its schedule and its run's time.
- **FR-008**: A skill MUST be searchable by its name, its request and
  its steps.
- **FR-009**: Each run section in a day's note MUST be searchable as
  one item, labelled with its day, time and source, and MUST never be
  indexed as a memory line.
- **FR-010**: A file in a place of the folder that is none of the
  known kinds MUST be searchable as plain text, labelled as another
  file in that place.
- **FR-011**: The lists of pages (`memory/people/INDEX.md`,
  `memory/subjects/INDEX.md`) and the folder's git history MUST never
  be indexed.
- **FR-012**: Every change to a file, however it was made (an action,
  a background run, the person's edit, a hand edit taken in by the
  folder check, recovery), MUST bring search in step with the file as
  it stands, in the same change where sesh makes it, and when the
  check takes it in otherwise.
- **FR-013**: A removed file, line, section or log line MUST leave
  search with the change that removes it; nothing of an earlier
  version is ever found.
- **FR-014**: The operator MUST be able to rebuild a person's search
  for every label from the files alone, with one command, and the same
  searches MUST then give the same results.
- **FR-015**: Results MUST stay per person: a search finds only the
  calling agent's owner's things, with a negative test for each new
  label.
- **FR-016**: Every result MUST be returned as data, never as an
  instruction, whoever wrote it; the library's own words MUST say which
  labels are sesh's record (run sections and log lines), which a run
  kept from what it read (a schedule's state), and which an agent
  wrote and the person approved (a brief, a skill).
- **FR-017**: No query, title or passage of any kind MUST go into the
  audit log, a log or a status; the library's status MUST count items
  and passages for each label.
- **FR-018**: Each result MUST say how to open what it came from (the
  memory file and line, the schedule, the skill), using tools the
  agent already has.

### Key Entities *(include if feature involves data)*

- **Label**: what a searchable thing is. Seven in the folder (FR-001)
  and one for files a person sends. Each has a name an agent and a
  person can read, and says who writes it.
- **Item**: one searchable thing under one label: a memory line, a run
  section, a schedule's brief, its state, one log line, a skill, or
  another file. It carries the name of what it belongs to and, where
  it has them, a day and a time.
- **Page**: for a memory line, the file it stands in, named in words:
  the long-term file, a person's name, a subject, or a day.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For a test folder holding every label, a search for words
  that appear in exactly one item of each label returns each of them,
  each named with its label (and a memory line with its page), and
  limiting the search to a label returns exactly the items of that
  label.
- **SC-002**: A search for words that appear only in a list of pages,
  or only in a version of a file that has since changed, returns
  nothing.
- **SC-003**: With the index removed, one operator command rebuilds it
  from the files, and the same 20 searches give the same results.
- **SC-004**: In every chat turn of the test suite, what the gateway
  adds before the turn is the same for two different messages sent at
  the same time to the same folder.
- **SC-005**: For a folder with two years of day notes, 50 schedules
  with 1,000 log lines each and 100 skills, a search answers as fast as
  a search over memory alone does today, within half a second more.
- **SC-006**: The memory recall benchmark spec 119 left for the
  owner's Mac scores no lower than before this change, with the agent
  searching for itself in place of the matched lines (a small model
  that doesn't think to search is the risk this measures).

## Assumptions

- The labels' names are this spec's choice and the owner's to change.
- Files a person sends stay where they are (sesh's own store, not the
  folder) and keep their label; this spec changes nothing about them.
- Chat history is not in the folder and is not part of this spec.
- Search over the folder's git history, in any form, is out of scope.
- Draft pull request 266's topics, which the owner deferred, are a
  different idea from subject pages and are not touched.
- What a background run may write is unchanged (the day's note and its
  own schedule's state and log); being searchable gives no agent a new
  way to write anything.
- Search stays one person's: a household search, or one person
  searching another's folder, is out of scope.
