# Feature Specification: A chat turn that starts the same way each time, so the model's server can reuse what it already read

**Feature Branch**: `claude/project-thread-qhpkur`

**Created**: 2026-12-25

**Status**: Draft

**Input**: The owner, 2026-12-25, in spec 120's thread, after raising
that text sesh adds before every chat, and text that changes with each
message, costs room and the inference server's cache: "Yeah I think
dropping matched lines is a good idea, I'm not sure why we added that",
then "For this pr option 1 is fine" (so spec 120 kept the lines and
named dropping them as a follow-up). The owner then handed over the
task "Keep sesh quick in long chats". The owner runs a local model
(Qwen on oMLX on Apple Silicon), where the server keeps what it read
of a request's start and reads again only from the first word that
differs from the request before (prefix caching).

What a chat turn sends today, on main after spec 120 (read from the
code, 2026-12-25):

1. **System text**: the gateway's identity block, a background run's
   fixed words, the gateway's notices (news since the agent last
   heard, such as what came of an ask), and the chat app's own system
   text, joined. The notices come and go from one turn to the next.
2. **The conversation**: the newest messages that fit the history's
   share. With the model's context limit known (every real install),
   the share is half of what the system text, the tools and the reply's
   room leave; with none known, 40 messages or 24,000 characters.
3. **The latest message**, opened by the gateway's line with the time
   and its context block: memory's long-term file, the lists of people
   and subject pages, the lines search found for this message ("Found
   for this message"), and the files of the conversation.

Three things make the server read a long chat again from near its
start on many turns:

- **The history slides.** Once a chat passes its share, every new turn
  drops its oldest message or two, so the first message after the
  system text changes every turn and the server reads all the kept
  history again. On a real install with a 32,768-token window and
  every feature's tools, the share is near 9,000 tokens by sesh's
  count; a chat of a few dozen messages passes it, and from then on
  every reply waits for the whole kept history to be read again.
- **The notices are system text.** On a turn with news, and on the
  turn after it (when the news is gone), the system text differs from
  the turn before, so the server reads everything again.
- **The context block moves and changes.** It opens the latest
  message, so on the next turn that message is in the history without
  it: the server reads again from there. Its found lines differ with
  every message, and they are most of its size; the rest (the
  long-term file, the lists, the files) is the same from turn to turn
  but is read again every turn because it sits at the end.

What this spec holds: dropping the found lines (the owner's choice),
putting what stays of the context where it is read once and kept, and
cutting a long chat's history in steps, so that its start holds still
for many turns.

## Clarifications

### Session 2026-12-25

- Q: Where should the memory notes (the long-term file, the lists of
  pages, the conversation's files) sit in a chat turn? → A: At the
  start of the kept history, read once and kept, still in one of the
  person's messages and never system text (the owner, 2:28 PM ET, "Ok
  that sounds good", after asking what the notes are and whether the
  long-term file is system text, and being told it stays data).
- Q: How far should a long chat be cut back once its history is longer
  than its share? → A: Back to half its share (the owner, 2:29 PM ET,
  "Back to half").
- Q: Where should the gateway's notices (what came of an ask, a change
  a restart left unknown, a session given back) go? → A: With the
  latest message (the owner, 2:31 PM ET, "1", after asking what the
  news is).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A long chat answers as quickly on its hundredth message as on its thirtieth (Priority: P1)

A person has chatted with their agent all week in one conversation. It
is far past the history's share. Today each reply waits while the
local model reads the kept history again from the start, because its
oldest message changed. With this change the kept history starts at
the same message for many turns in a row, so the server reads only
the new messages, and the reply starts about as soon as it does in a
short chat.

**Why this priority**: This is the slowness the owner raised. It grows
with every message once a chat is long, and long chats with a
schedule's results are sesh's normal use.

**Independent Test**: Send a conversation longer than the share, then
the same conversation with one more exchange; the messages the
runtime sends the model for the two turns share the same start (the
system text and every kept message but the newest), except on the
turn where the cut moves.

**Acceptance Scenarios**:

1. **Given** a chat past its share, **When** the person sends one more
   message, **Then** the model is sent the same first kept message as
   on the turn before, unless the kept history has grown past its
   share again.
2. **Given** a chat whose kept history has grown past its share,
   **When** the person sends one more message, **Then** the cut moves
   forward once, far enough that it then holds for many turns, and
   the kept history again fits its share.
3. **Given** a chat that fits its share whole, **When** the person
   sends a message, **Then** every message is sent, as today.
4. **Given** any cut, **When** the model is sent the history, **Then**
   it starts at one of the person's messages, never mid-answer, and
   the latest message is always kept, as today.

---

### User Story 2 - The agent no longer gets search results it didn't ask for in front of each message (Priority: P1)

Today the gateway searches the person's memory with every message they
send and puts what it found in front of the message. The lines differ
with every message, cost room, and keep the server from reusing what
it read. With this change the agent gets the long-term file and the
lists of pages as before, and finds anything else with memory's
recall or the library when the message calls for it.

**Why this priority**: The owner chose it ("a good idea"). It is what
makes the rest of the context the same from turn to turn.

**Independent Test**: A chat turn's context holds no "Found for this
message" part, whatever the person wrote; memory's recall and the
library still find the same lines when asked.

**Acceptance Scenarios**:

1. **Given** a person's memory with lines that match their message,
   **When** they send it in a chat, **Then** the context holds the
   long-term file and the lists, and none of the matching lines.
2. **Given** the same message, **When** the agent calls memory's
   recall, **Then** it finds those lines, as today.
3. **Given** a background run, **When** it starts, **Then** its
   context is as today (it never had found lines).

---

### User Story 3 - What stays of the context is read once and kept (Priority: P2)

The long-term file, the lists of pages and the conversation's files
are the same on most turns. With this change they sit where the server
reads them once and keeps them, so a turn reads only what is new:
the time, and the person's latest message. They stay data under the
gateway's untrusted heading, never instructions.

**Why this priority**: It turns the dropped lines into speed. Without
it the block is still read again on every turn.

**Independent Test**: Two turns of the same chat with no change to
memory send the context in the same place with the same words, and
everything before the latest message is the same.

**Acceptance Scenarios**:

1. **Given** two turns with no change to memory or the chat's files,
   **When** each is sent, **Then** the context's text and place are
   the same in both, and only the time and the latest message differ
   from the request before: the context opens the first kept
   message of the history.
2. **Given** a change to the long-term file between two turns, **When**
   the second is sent, **Then** its context shows the change.
3. **Given** any turn, **When** the context is sent, **Then** it is
   under the gateway's untrusted heading in one of the person's
   messages, never in the system text (threat model F8, as today).

---

### User Story 4 - News for the agent doesn't make the server read everything again (Priority: P2)

When an ask is answered, the gateway tells the agent on its next turn.
Today that note is system text, so that turn and the one after read
the whole chat again. With this change the agent still hears the news
on that turn, in the gateway's own words, without changing what comes
before the conversation.

**Why this priority**: It happens on fewer turns than the cut, but
each time it costs a whole read of the chat, twice.

**Independent Test**: A turn with notices and the turn after it send
the same system text as a turn without; the notices are in the latest
message, once.

**Acceptance Scenarios**:

1. **Given** news for the agent, **When** its next turn is sent,
   **Then** the system text is the same as on a turn without news, and
   the news is with the latest message, under the gateway's notices
   heading.
2. **Given** that turn, **When** the agent reads it, **Then** the news
   reads as the gateway's notices, apart from the untrusted context.
3. **Given** a background run with notices, **When** it is sent,
   **Then** the notices are in the same place as a chat's.

---

### Edge Cases

- A single message larger than the share: kept alone, as today; the
  turn is refused as too long only where it is today.
- A chat app that changes an earlier message (the person edits it):
  the server reads again from that message; nothing sesh can avoid.
- The model's context limit unknown (test stacks): the same stepped
  cut, against the 40-message and 24,000-character bounds.
- The kept history at exactly its share: no cut; one more message past
  it moves the cut once.
- Memory changes on every turn (the agent saves a note each time): the
  context changes, and the server reads again from where it sits; the
  cut and the system text still hold.
- A context block larger than its bound: cut as today, from its end,
  the same way on every turn so it stays the same.
- A history that doesn't start with one of the person's messages (a
  chat sent whole that opens with a posted result): the context still
  comes first, before that message, in a message of the person's role.
- A chat with one message: the context opens it, as it opens the
  latest message today.
- A tool call within a turn: each step resends the turn's request with
  the steps so far, as today; nothing here changes that.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The context the gateway gives a chat turn MUST NOT hold
  lines found by searching memory for the person's message. Memory's
  part of the context MUST be the long-term file and the lists of
  people and subject pages, within their bounds as today.
- **FR-002**: Memory's recall and the library MUST find the same lines
  as before for the same question; nothing about search changes.
- **FR-003**: When a chat's history is longer than its share, the
  runtime MUST cut it at a point that holds still from one turn to the
  next: the cut MUST move only when the kept history would no longer
  fit its share, and then MUST move far enough that the kept history
  is at most half of its share, give or take the newest exchange and
  the messages a cut point lands on (Clarifications), so it then holds
  until the history has grown by another half of its share.
- **FR-004**: The cut MUST depend only on the conversation's messages
  and the share, so the same conversation is cut at the same message
  on every turn; the runtime keeps nothing between turns (it holds no
  chat, as today).
- **FR-005**: A cut history MUST start at one of the person's messages
  and MUST keep the latest message, as today; a history that fits
  MUST be sent whole.
- **FR-006**: The system text MUST be the same on every turn of a chat
  while the identity block, the agent's tools and the chat app's own
  system text are the same: nothing that changes from turn to turn
  (the time, the notices, the context) MUST be in it.
- **FR-007**: The gateway's notices MUST reach the agent on the turn
  they are taken, in the gateway's own words and under their own
  heading, with the latest message, apart from the untrusted context.
- **FR-008**: The context MUST be sent in one of the person's messages
  under the gateway's untrusted heading, never as system text: it MUST
  open the first kept message of the history (Clarifications), and
  MUST be in the same place with the same words on two turns between
  which nothing it holds changed and the cut didn't move.
- **FR-009**: The time line MUST open the latest message, as today.
- **FR-010**: A background run's request MUST keep the same order and
  rules (system text unchanging, notices and time with the request).
- **FR-011**: Since nothing is searched for the agent before a turn,
  memory's own words (carried on every turn, the same each time) MUST
  tell the agent that it finds what it knows of the person with
  memory's recall when a message may touch on it.

### Key Entities

- **Share**: the room a turn gives the chat's history: half of what is
  left after the system text, the tools and the reply's room, or the
  fixed bounds when the limit is unknown.
- **Cut point**: the first message of the history the model is sent;
  everything before it is left out of the turn.
- **Context**: the gateway's notes for the turn (memory's long-term
  file and lists, the conversation's files), untrusted data.
- **Notices**: the gateway's own news for the agent, in its fixed
  words.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a chat past its share, on at least 9 turns of every
  10, everything the model is sent before the previous exchange is
  the same as on the turn before.
- **SC-002**: A turn with notices, and the turn after it, send the
  same system text as a turn without.
- **SC-003**: No chat turn's context holds lines found for the person's
  message; the context of two turns with no change to memory reads the
  same.
- **SC-004**: On the owner's own install, a reply deep in a long chat
  starts about as soon as one in a short chat (checked by the owner on
  their machine; the stack's tests prove SC-001 to SC-003).
- **SC-005**: The kept history never exceeds its share, and a chat that
  fits is sent whole, as today.

## Assumptions

- Prefix caching is the inference server's (oMLX, llama.cpp and most
  others keep a request's start); sesh only makes the start hold still
  and adds no cache of its own.
- The chat app (Open WebUI) sends the whole conversation each turn, its
  earlier messages unchanged, and its own system text unchanged; a
  system text that the chat app makes change (a date in it) is the
  operator's to turn off.
- The agent's tools are the same from turn to turn in a chat; a tool
  list that changes (a new grant) changes what comes before the
  conversation, and that is rare.
- Leaving fewer messages in the history on average (the stepped cut)
  is the price of speed; nothing in the history is lost to the person,
  only to the model's view of the chat, as today.
- The latest exchange is read again on each turn (the latest message
  carries the time when it is sent, and not when it is history); that
  is a small part of a long chat.
- Summarising cut history, or keeping chats in sesh, is out of scope:
  sesh stores no conversations.
