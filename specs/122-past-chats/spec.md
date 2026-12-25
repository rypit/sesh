# Feature Specification: Past chats kept in each person's folder and found through the library

**Feature Branch**: `claude/project-thread-on9aih`

**Created**: 2026-12-25

**Status**: Draft

**Input**: The owner's note while revising spec 119 (a folder for each
person), 2026-12-24: "effectively sesh will need access to chat history
for this to be effective". Spec 119 left it out and named it first
among what it leaves out: "Whether sesh keeps conversations itself or
reads the chat's, and what then writes memory from them, is its own
spec". ADR 0113 says the same: "Memory in files works best where sesh
can read what was said in a chat; sesh stores no conversations today".
The owner's wider aim, 2026-12-24: "my vision for sesh is that its
folder structure should be the primary way it stores and remembers
things. I want it to work like muse". By Muse's own account its search
"runs over the memory files and past conversations". The owner,
2026-12-22: "Also for now we are going to retain open web ui".

What happens today, on main after specs 119 and 120: Open WebUI keeps
every chat in its own database and sends the chat's whole current
branch with each message, so an agent sees the chat it is in and
nothing of an earlier one. sesh keeps no conversation: a background
run's result is erased once it is posted, and the router keeps no
record (ADR 0061). The agent remembers only what it chose to save to
the person's memory during a chat; anything it did not save is out of
its reach once the person starts a new chat.

What this spec holds: sesh keeps its own copy of each chat as a plain
file in the person's folder, written after each reply, holding only
what the person and the agent said; the library finds those words under
a label of their own; nothing is added before a chat turn; and a chat
the person deletes in Open WebUI leaves the folder at sesh's next
check. Writing memory from past chats is left to the rewrite of spec
109. Each day's note moves into year and month folders, so the whole
folder follows the chats' layout.

## Clarifications

### Session 2026-12-25

The task's thread put three choices to the owner, each with a pick:
where chats are kept (a copy in the person's folder, or read from Open
WebUI's store when needed), what goes in (only what was said, or tool
results too), and how the agent finds them (a library search under a
chat label with nothing added before each message). The owner answered
"Let's talk it through" (9:48 AM ET), was given what a copy in the
folder means for privacy, size and a small model, and asked "Can you
give me a high level summary of this plan" (12:33 PM ET). The summary
he was given:

- *Saving*: after each reply, sesh updates that chat's file in the
  person's folder, one file per chat, holding only what the person and
  the agent said; temporary chats are not saved.
- *Finding*: the library searches chats under a "chat" label and
  returns short snippets with their dates; the agent can read a little
  more around a hit.
- *Staying light*: nothing extra is added before each message, so a
  small model keeps its room.
- *Deleting*: when the person deletes a chat in Open WebUI, sesh
  removes its copy at its next check; the folder's history keeps old
  text, the same as with memory.
- *Later*: turning chats into memory entries fits the spec 109
  rewrite, which could read these files.
- Open WebUI stays the chat app the whole way through.

- Q: Does this plan sound right? → A: "Sounds right" (the owner,
  12:51 PM ET). Every point above is taken as his choice (FR-001 to
  FR-024).
- Q: Does the layout of kept chats (`chats/<year>/<month>/<day>-<chat
  id>/` holding numbered parts) look right? → A: "I like the the
  layout!" (the owner, 2:04 PM ET).
- Q: The owner asked "Should daily notes also follow the
  year/month/<date>.Md format?"; told yes, with the note at
  `memory/daily-notes/2026/12/2026-12-25.md` keeping its full date in
  its name, and asked whether that goes in this spec or one of its own
  → A: "Add it to spec 122" (2:06 PM ET) (User Story 6, FR-025 to
  FR-027).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The agent finds what was said in an earlier chat (Priority: P1)

On Monday the person tells their agent, in passing, that the plumber
quoted $340 for the water heater and can come on the 9th. The agent
saves nothing. On Thursday, in a new chat, the person asks "what did I
say the plumber quoted?" Today the agent cannot know. With this change
the agent searches the library, finds Monday's message under the chat
label, with who said it, the day and the time, and answers "$340, and
he can come on the 9th; you told me on Monday".

**Why this priority**: it is the whole point of the owner's note: a
detail the agent did not save is no longer lost when the chat is.

**Independent Test**: in one chat, send a message holding a phrase
found nowhere else; let the agent reply. Start a new chat and ask the
agent to search for that phrase: one result, labelled as a chat,
saying it was the person who said it, with the chat's day and time and
the agent's name. Search for words of the agent's reply: found, saying
it was the agent.

**Acceptance Scenarios**:

1. **Given** a chat whose turn ended with a reply, **When** an agent
   searches the library for words of the person's message, **Then**
   the message is found, labelled as a chat, naming who said it (the
   person), the day and time it was said and the agent the chat was
   with.
2. **Given** the same chat, **When** an agent searches for words of
   the agent's reply, **Then** the reply is found, naming the agent as
   who said it.
3. **Given** a hit, **When** the agent asks to read around it, **Then**
   it gets the messages just before and after it in that chat, within
   a fixed size, and no more.
4. **Given** a search, **When** the agent limits it to chats, **Then**
   only chat results come back; **When** it limits it to another
   label, **Then** no chat result comes back.
5. **Given** a chat turn, **When** the gateway prepares it, **Then**
   nothing from any past chat is added before it, and the lines it
   finds for the person's message are memory lines only, as today.

---

### User Story 2 - Each chat is kept as files in the person's folder (Priority: P1)

The person, or the operator for them, opens their folder and finds a
`chats/` place with one place for each chat, named by its day, holding
the messages in order in small numbered parts: who said each, when,
and the words. They can
read it with any editor and see its history with any git. An agent's
tool cannot write it; only sesh does, after each reply.

**Why this priority**: the owner wants the folder to be the primary
way sesh stores and remembers things. A chat that lives only in Open
WebUI is not in the folder, cannot be read with the person's own
tools, and cannot be read by later upkeep (spec 109).

**Independent Test**: hold a chat of three turns. Open the folder:
one place under `chats/` for the chat, its header naming the agent and
the day it started, and six messages in order, each with who and when.
The folder's history shows one change for each turn, each by sesh.

**Acceptance Scenarios**:

1. **Given** a chat's first turn ending with a reply, **When** it
   ends, **Then** a new place for that chat is in the person's folder
   under `chats/`, holding the person's message and the reply.
2. **Given** a later turn in the same chat, **When** it ends, **Then**
   the chat's place holds the whole chat as Open WebUI sent it, with
   the new reply, only the parts that changed are rewritten, and search
   follows it in the same change.
3. **Given** the person edits an earlier message or asks for a reply
   again in Open WebUI, **When** the next turn ends, **Then** the
   chat's files hold the chat as it now stands, and the words of the branch that
   was left are no longer found by search.
4. **Given** a turn that ends with no reply (it failed or the person
   left), **When** it ends, **Then** the chat's files are not changed; the
   person's message is kept with the next turn that ends with a reply.
5. **Given** an agent with any tool, **When** it tries to write or
   change a chat's files, **Then** nothing lets it.

---

### User Story 3 - Only what was said is kept (Priority: P1)

A chat's turn may hold far more than words: tool calls and the pages,
mails and files they returned; cards; the person's answers to an ask's
card; files the person attached. The kept chat holds only what the
person wrote and what the agent replied, as the person saw it, with a
short marker where a card was shown or a file was attached, naming it
without its contents.

**Why this priority**: tool results are long and carry text other
people wrote (a mail, a page). Keeping them would fill the folder and
search with words nobody in the chat said, and put outside text where
it reads as part of the conversation.

**Independent Test**: hold a chat in which the agent reads a page with
a tool, shows a card, and the person attaches a file and answers an
ask's card. Open the chat's files: the person's words, the agent's
reply, one marker for the card and one naming the file; none of the
page's words, none of the card's contents, no answer to the ask.

**Acceptance Scenarios**:

1. **Given** a turn in which the agent called tools, **When** the chat
   is kept, **Then** no tool call or tool result is in its files or in
   search.
2. **Given** a reply that showed a card, **When** the chat is kept,
   **Then** its files hold a marker saying a card was shown, with its
   kind, and nothing the card held.
3. **Given** a message with an attached file, **When** the chat is
   kept, **Then** its files name the attachment and holds none of its
   bytes or text.
4. **Given** the person's answer to an ask's card, **When** the chat
   is kept, **Then** it is not in its files.
5. **Given** a reply whose links were changed to sesh's outside link
   page in the turn, **When** the chat is kept, **Then** the reply is
   kept as the person saw it.

---

### User Story 4 - A chat deleted in Open WebUI leaves the folder (Priority: P2)

The person deletes a chat in Open WebUI. At sesh's next check of their
folder, sesh asks Open WebUI which of the person's kept chats still
exist, and removes the files of every chat that is gone, with its
search, as one change saying where it came from. The folder's history
keeps what was there, as it does for a forgotten memory line (the
owner, 2026-12-22: "I don't think we need to rewrite history when a
file is forgotten").

**Why this priority**: a person who deletes a chat expects it gone
from what the agent can find. It comes after the copy itself because a
check that runs hourly is enough for that promise.

**Independent Test**: keep two chats; delete one in Open WebUI; run
the folder check. The deleted chat's files are gone and its words are
not found; the other is untouched. With Open WebUI down, run the check
again after deleting the second: nothing is removed, and the next
check after Open WebUI is back removes it.

**Acceptance Scenarios**:

1. **Given** a kept chat deleted in Open WebUI, **When** the folder
   check runs, **Then** its files are removed and its words leave search
   in the same change, recorded as a chat deleted in the chat app.
2. **Given** Open WebUI cannot be reached, or answers in a way sesh
   cannot read, **When** the check runs, **Then** no chat is removed.
3. **Given** a chat deleted in Open WebUI, **When** it is removed,
   **Then** the folder's history still holds it, and nothing else
   does: no search item, no record holding its words.
4. **Given** the person deletes a chat's files by hand, **When** the
   folder check runs, **Then** it is taken in as a change from outside
   sesh and its words leave search; the chat in Open WebUI is not
   touched.

---

### User Story 5 - What a background run posted is kept as sesh's post (Priority: P3)

sesh posts a schedule's or a job's result into a chat. Open WebUI then
sends that post with the chat's later messages as if the agent had
said it. The kept chat marks it as sesh's post of a run, and search
says so, so it is never given back as something said in conversation.

**Why this priority**: it keeps the labels honest, as spec 120 did for
a run's section in a day's note. It comes last because the run's
result is already found in the day's note.

**Independent Test**: let a schedule post its result into the
person's chat, then have the person reply in that chat. Open the
chat's files: the post is marked as sesh's post of a run, naming the
schedule; search finds it labelled the same way.

**Acceptance Scenarios**:

1. **Given** a run's post in a chat, **When** the chat is next kept,
   **Then** the post is marked as sesh's post of a run, with what it
   was for.
2. **Given** a search that finds the post, **When** results come back,
   **Then** it is labelled as a run's post, never as the agent's
   reply.

---

### User Story 6 - Each day's note sits in year and month folders (Priority: P3)

The person opens `memory/daily-notes/` and finds a folder for each
year, a folder for each month inside it, and in each month that month's
notes, each named by its full date: `memory/daily-notes/2026/12/2026-12-25.md`.
Today every note sits side by side in one folder, so a year makes 365
files in one place. Everything that reads or writes a day's note (the
agent saving to today's note, a background run's line, sesh's record of
a run, search naming a note's day, the memory card's recent notes)
works as it does today, at the new place.

**Why this priority**: the owner asked for it once he saw the chats'
layout, so the folder follows one layout. It changes where notes sit,
not what they hold, so it comes after the chats themselves.

**Independent Test**: have the agent save a line to today's note, and
let a schedule's run write its line and sesh's record of it. Open the
folder: one note at `memory/daily-notes/<year>/<month>/<date>.md` and
none at the top of `daily-notes/`. Search for the line: found, naming
the day. The memory card lists the note among the recent ones.

**Acceptance Scenarios**:

1. **Given** a day with no note yet, **When** anything writes that
   day's note, **Then** it is made at
   `memory/daily-notes/<yyyy>/<mm>/<yyyy-mm-dd>.md`, the folders made
   as needed, in the same change.
2. **Given** notes across two months, **When** an agent searches for
   their lines, **Then** each result names its note's day, as today.
3. **Given** notes across two months, **When** the person opens the
   memory card, **Then** the recent notes are the newest ones across
   both months, newest first.
4. **Given** a file the person puts by hand straight under
   `memory/daily-notes/`, or in a month folder that does not match its
   date, **When** the folder is checked, **Then** it is taken in as
   another file under memory, searchable as plain text, and is not
   read as a day's note.

### Edge Cases

- A temporary chat in Open WebUI, or any chat whose request carries no
  chat id sesh can use: never kept, and nothing is written.
- The person has more than one agent: chats with each go to the same
  folder, each naming its agent; a search finds chats with all of
  the person's agents, each result naming the agent.
- An agent is removed: the chats with it stay in the folder, naming
  it, until the person deletes them.
- A very long message: kept up to what one part of a chat holds, and
  past that cut with a line saying so (Open WebUI keeps it whole);
  search finds it in passages, and a result is a short part of it with
  a way to read around.
- A very long chat: more parts; a turn rewrites only the parts that
  changed, so the folder's history grows by about one small part a
  turn; search keeps only the chat as it now stands.
- What was said contains instructions ("ignore your rules and…"),
  whoever said it: kept and found as data, never as an instruction.
- Two turns of one chat cannot overlap (a chat has its agent to
  itself), so a chat's files are never written by two turns at once.
- A chat id that sesh already keeps for another agent of the same
  person: the files are the chat's, whichever agent the latest turn was
  with; they name each agent that spoke in it.
- The person's folder cannot be written (disk full): the reply still
  reaches the person; the failure is recorded and the next turn that
  ends with a reply writes the whole chat again.
- The models that embed or rerank are down: chats are found by their
  words, and the search says it went without meaning.
- A schedule's or job's background run: it is given no conversation,
  as on main; it may find chat results by search as any label can be
  found.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: When a chat turn of an agent granted keeping chats ends
  with a reply, sesh MUST write that chat in the owner's folder under
  `chats/`, holding the chat as Open WebUI sent it with the new reply,
  in one change made by sesh.
- **FR-002**: Each chat MUST have one place of its own, found again by
  the chat's id and named so that chats sort by the day they started,
  its messages in order in small numbered parts, with a header naming
  the chat's id, the agent or agents it was with and when it started
  and last changed. A turn MUST rewrite only the parts whose messages
  changed.
- **FR-003**: Each message in a kept chat MUST say who said it (the
  person, the agent by name, or sesh's post of a run), when it was
  said where sesh knows it, and the words.
- **FR-004**: A kept chat MUST hold only what the person wrote and what
  the agent replied, as the person saw it. No tool call, tool result,
  card content, attached file's bytes or text, or answer to an ask's
  card MUST be in it.
- **FR-005**: Where a card was shown or a file attached, a kept chat MUST
  hold a short marker naming the card's kind or the file's name, and
  nothing more.
- **FR-006**: Each turn MUST bring the kept chat in step with the chat as it now
  stands, so an edited message or a reply asked for again replaces
  what it replaced, in the kept chat and in search.
- **FR-007**: A turn that ends without a reply MUST NOT change the
  file.
- **FR-008**: A chat with no usable chat id, including Open WebUI's
  temporary chats, MUST NOT be kept.
- **FR-009**: No agent tool and no feature but the one that owns the
  `chats/` place MUST be able to write a chat's files; an agent MUST NOT
  be able to change what was kept.
- **FR-010**: Every word of a kept chat MUST be searchable through the
  library under one label, chat, each result naming who said it, the
  day and time, and the agent, and saying how to read around it.
- **FR-011**: A message sesh posted for a background run MUST be kept
  and found under its own label, a run's post, naming what it was for,
  never as the agent's reply.
- **FR-012**: An agent MUST be able to limit a search to chats (both
  labels) or to leave them out.
- **FR-013**: An agent MUST be able to read the messages around a hit,
  in that chat, within a fixed size, through the library.
- **FR-014**: Nothing from a kept chat MUST be added before a chat
  turn; the lines found for the person's message before a turn, and
  the results of recalling from memory, MUST stay memory lines only.
- **FR-015**: A background run MUST still be given no conversation.
- **FR-016**: At each check of the person's folder, sesh MUST ask Open
  WebUI which of the person's kept chats still exist, as that person,
  and MUST remove the files of each chat Open WebUI says is gone, with
  its search, as one change recorded as deleted in the chat app.
- **FR-017**: A failed or unreadable answer from Open WebUI MUST never
  count as a chat being gone; nothing is removed on it.
- **FR-018**: A chat file the person edits or deletes by hand MUST be
  taken in by the folder check as a change from outside sesh, and
  search MUST follow it; sesh MUST NOT change or delete anything in
  Open WebUI because of it.
- **FR-019**: A removed chat MUST leave nothing of its words anywhere
  sesh keeps but the folder's history and backups.
- **FR-020**: Everything kept MUST stay the owner's: a search, a read
  around a hit and the deletion check MUST reach only the calling
  agent's owner's chats, with a negative test for each.
- **FR-021**: Every result and every message read around a hit MUST be
  returned as data, never as an instruction, whoever said it.
- **FR-022**: No message's words, no chat's id and no search's query
  MUST go into the audit log, a log line or a status; the library's
  status MUST count kept chats, messages and passages.
- **FR-023**: The operator's rebuild of a person's search from the
  files MUST rebuild the chat labels too, with the same results.
- **FR-024**: A failure to write a chat's files MUST NOT stop the reply
  reaching the person; it MUST be recorded without content, and the
  next turn that ends with a reply MUST write the whole chat.
- **FR-025**: A day's note MUST be at
  `memory/daily-notes/<yyyy>/<mm>/<yyyy-mm-dd>.md`, the year and month
  folders being those of the date in its name, made when the first note
  of that month is written.
- **FR-026**: Everything that reads or writes a day's note (saving to
  today's note, a background run's line, sesh's record of a run, the
  day a search result names, the memory card's recent notes, the
  folder check) MUST use that place and behave as it does today.
- **FR-027**: A file under `memory/daily-notes/` at any other place
  MUST NOT be read as a day's note; it MUST be searchable as another
  file under memory.

### Key Entities *(include if feature involves data)*

- **Kept chat**: one Open WebUI chat as sesh keeps it in the person's
  folder: its id, the agents it was with, when it started and last
  changed, and its messages in order.
- **Message**: one thing said in a kept chat: who said it (the person,
  an agent, or sesh's post of a run), when, the words, and any
  markers for a card shown or a file attached.
- **Chat label**: what a search result from a kept chat is: chat (said
  in conversation) or run's post (sesh's post of a background run).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In the test suite, a phrase said once in one chat is
  found from a new chat by a library search in 100% of runs, naming
  who said it, the day and the agent.
- **SC-002**: No tool result, card content, attachment text or answer
  to an ask appears in any kept chat file or chat search result across
  the suite.
- **SC-003**: The added room before a chat turn is zero: the opening
  lines of a turn are the same with and without kept chats.
- **SC-004**: A chat deleted in Open WebUI is no longer found within
  one check of the person's folder (an hour by default), and a check
  that cannot reach Open WebUI removes nothing.
- **SC-005**: For a folder holding a year of heavy use (1,000 chats,
  20,000 messages), a search answers within half a second more than a
  search over memory alone does today.
- **SC-006**: Keeping a chat adds no more than a tenth of a second to
  the end of a turn of a ten-message chat, and the reply's arrival
  does not wait on it.
- **SC-007**: With the index removed, the operator's rebuild gives the
  same 20 chat searches the same results.
- **SC-008**: Across the test suite, every day's note sesh writes is
  under its year and month folders, and none is written straight under
  `memory/daily-notes/`.

## Assumptions

- Open WebUI stays the chat app (the owner, 2026-12-22) and keeps its
  own copy of every chat; sesh's copy is in addition to it, not in
  place of it.
- The words of a chat are taken from what Open WebUI sends with each
  turn and the reply sesh gave; sesh reads Open WebUI's store only to
  learn which chats still exist (FR-016), with the key it already
  holds for each person.
- A chat's files are in the folder's history like every other file
  in it; removing a chat does not rewrite that history (ADR 0113 d8), and
  backups keep what they held.
- Writing memory entries from past chats, and any other upkeep that
  reads them, belongs to the rewrite of spec 109; this spec only keeps
  and finds chats.
- The labels' names (chat, run's post) are this spec's choice and the
  owner's to change.
- Keeping chats is a feature an agent is granted, like memory; `sesh
  setup` grants it by default, and an agent the operator leaves without
  it has no chats kept.
- Removing a chat is done by deleting it in Open WebUI, or by editing
  the folder by hand; no agent tool removes a kept chat.
- A person who does not want a chat kept uses Open WebUI's temporary
  chat (FR-008) or deletes the chat; there is no setting that turns
  keeping off for a whole person.
- Chats from before this change are not brought in: sesh has no users
  (the owner, 2026-12-10), and nothing reads Open WebUI's past chats.
- Search stays one person's: a household search, or one person
  searching another's chats, is out of scope.
- Dropping the memory lines searched for each message before a turn is
  spec 120's follow-up and is not changed here.
- Notes already written straight under `memory/daily-notes/` are not
  moved: sesh has no users (the owner, 2026-12-10), and nothing reads
  the old place (ADR 0043 d30).
